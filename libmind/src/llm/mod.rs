//! Unified language-model provider interface and streaming SSE wire adapters (260-AGT-0001).
//!
//! No model name is hardcoded here: callers supply the model from user configuration. API versions are named constants
//! checked explicitly before any request is sent (MC-12.4). Secrets live in `SecretKey`, which redacts `Debug`, has no
//! `Display`, wipes its bytes on drop, and scrubs any echoed key from error messages (MC-10.3, MC-11.9). On MIND Core,
//! untrusted HTTP heads and JSON events are parsed through `SLOT_PARSE` (`mind::parse::Service` and `ParseService`,
//! MC-11.11).
pub mod anthropic;
pub mod gemini;
pub mod json;
pub mod models;
pub mod nnd;
pub mod openai;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::http::{self, Connection, Head, Method, Parser as HttpParser, RetryAfter, Source, Transport, Url};
use crate::http_coding;
use crate::sse::{self, Stream as SseStream};

#[allow(unused_imports)]
pub use anthropic::AnthropicAdapter;
#[allow(unused_imports)]
pub use gemini::GeminiAdapter;
#[cfg(target_os = "none")]
pub use json::ParseService;
#[allow(unused_imports)]
pub use json::{JsonParseError, JsonParser, JsonValue, JsonWriter, LocalJson};
#[allow(unused_imports)]
pub use models::{
    count_tokens, estimate_request_tokens, get_model, list_models, parse_model_info,
    prepare_count_tokens, prepare_get_model, prepare_list_models, ModelInfo, TokenCount,
    TokenCountSource, MODELS_BODY_MAX,
};
#[cfg(target_os = "none")]
pub use nnd::NndService;
#[allow(unused_imports)]
pub use nnd::{
    hex_encode_32, honest_generative_refusal, inspect_nnd, nnd_models_to_info, NndBackend,
    NndLoadedModel, NndServiceStatus, NND_VERSION_1_0,
};
#[allow(unused_imports)]
pub use openai::{OpenAiChatAdapter, OpenAiResponsesAdapter};

/// Pinned API versions per provider wire format; moving any of them requires an explicit change (MC-12.4).
pub const ANTHROPIC_VERSION_2023_06_01: &str = "2023-06-01";
pub const OPENAI_CHAT_VERSION_V1: &str = "v1";
pub const OPENAI_RESPONSES_VERSION_V1: &str = "v1";
pub const GEMINI_VERSION_V1BETA: &str = "v1beta";

/// Maximum size of a single SSE line or event payload, matching `parse.wit`'s `bytes<16384>` limit.
pub const SSE_EVENT_MAX: usize = 16 * 1024;
/// Maximum decoded bytes read from an HTTP error response body.
pub const ERROR_BODY_MAX: u64 = 16 * 1024;
/// Maximum decoded bytes read across one streaming turn response.
pub const STREAM_BODY_MAX: u64 = 16 << 20;

fn wipe_bytes(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0); }
    }
}

/// An API key held in memory, redacted in `Debug` and zeroized on drop (MC-10.3, MC-11.9).
pub struct SecretKey {
    bytes: Vec<u8>,
}

impl SecretKey {
    /// Wraps `raw` if it is non-empty visible ASCII without whitespace or control characters.
    pub fn new(raw: &str) -> Result<Self, Error> {
        if raw.is_empty() { return Err(Error::InvalidKey("API key is empty")); }
        if raw.len() > 16 * 1024 { return Err(Error::InvalidKey("API key exceeds 16 KiB")); }
        if !raw.bytes().all(|b| (0x21..=0x7E).contains(&b)) {
            return Err(Error::InvalidKey("API key contains whitespace or non-ASCII characters"));
        }
        Ok(Self { bytes: Vec::from(raw.as_bytes()) })
    }

    pub fn is_empty(&self) -> bool { self.bytes.is_empty() }
    pub fn len(&self) -> usize { self.bytes.len() }

    pub(crate) fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes).unwrap_or("")
    }
}

impl core::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SecretKey([REDACTED])")
    }
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        wipe_bytes(&mut self.bytes);
    }
}

/// Scrubs any echoed copy of `secret` out of an untrusted error message before storing or formatting it (MC-10.3, MC-11.9).
pub(crate) fn scrub_secret(text: &str, secret: Option<&SecretKey>) -> String {
    let mut out = match secret.map(SecretKey::as_str).filter(|s| !s.is_empty()) {
        Some(needle) if text.contains(needle) => text.replace(needle, "[REDACTED]"),
        _ => String::from(text),
    };
    if out.len() > 512 {
        let mut cut = 512;
        while !out.is_char_boundary(cut) { cut -= 1; }
        out.truncate(cut);
    }
    out
}

/// Provider wire protocol selected by user configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireFormat {
    AnthropicMessages,
    OpenAiChat,
    OpenAiResponses,
    Gemini,
}

impl WireFormat {
    pub fn parse(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("anthropic") || name.eq_ignore_ascii_case("anthropic-messages") {
            Some(Self::AnthropicMessages)
        } else if name.eq_ignore_ascii_case("openai") || name.eq_ignore_ascii_case("openai-chat") {
            Some(Self::OpenAiChat)
        } else if name.eq_ignore_ascii_case("openai-responses") || name.eq_ignore_ascii_case("responses") {
            Some(Self::OpenAiResponses)
        } else if name.eq_ignore_ascii_case("gemini") || name.eq_ignore_ascii_case("google-gemini") {
            Some(Self::Gemini)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AnthropicMessages => "anthropic",
            Self::OpenAiChat => "openai-chat",
            Self::OpenAiResponses => "openai-responses",
            Self::Gemini => "gemini",
        }
    }

    pub fn default_version(self) -> &'static str {
        match self {
            Self::AnthropicMessages => ANTHROPIC_VERSION_2023_06_01,
            Self::OpenAiChat => OPENAI_CHAT_VERSION_V1,
            Self::OpenAiResponses => OPENAI_RESPONSES_VERSION_V1,
            Self::Gemini => GEMINI_VERSION_V1BETA,
        }
    }

    /// Refuses unknown API versions explicitly (MC-12.4).
    pub fn check_version(self, version: &str) -> Result<(), Error> {
        let expected = self.default_version();
        if version == expected {
            Ok(())
        } else {
            Err(Error::UnsupportedApiVersion { format: self, version: String::from(version), expected })
        }
    }

    pub fn prepare_request(
        self,
        endpoint_path: &str,
        api_version: &str,
        key: Option<&SecretKey>,
        request: &Request,
    ) -> Result<PreparedRequest, Error> {
        match self {
            Self::AnthropicMessages => AnthropicAdapter.prepare_request(endpoint_path, api_version, key, request),
            Self::OpenAiChat => OpenAiChatAdapter.prepare_request(endpoint_path, api_version, key, request),
            Self::OpenAiResponses => OpenAiResponsesAdapter.prepare_request(endpoint_path, api_version, key, request),
            Self::Gemini => GeminiAdapter.prepare_request(endpoint_path, api_version, key, request),
        }
    }
}

/// Configured provider backend: either a remote HTTPS wire format or the local `nnd` service (`SLOT_NN`, 260-AGT-0004).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Remote(WireFormat),
    Nnd,
}

impl ProviderKind {
    pub fn parse(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("nnd") || name.eq_ignore_ascii_case("local-nnd") {
            Some(Self::Nnd)
        } else {
            WireFormat::parse(name).map(Self::Remote)
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remote(wf) => wf.as_str(),
            Self::Nnd => "nnd",
        }
    }

    pub fn default_version(self) -> &'static str {
        match self {
            Self::Remote(wf) => wf.default_version(),
            Self::Nnd => NND_VERSION_1_0,
        }
    }

    pub fn check_version(self, version: &str) -> Result<(), Error> {
        match self {
            Self::Remote(wf) => wf.check_version(version),
            Self::Nnd => {
                if version == NND_VERSION_1_0 {
                    Ok(())
                } else {
                    Err(Error::UnsupportedBackendVersion {
                        backend: "nnd",
                        version: String::from(version),
                        expected: NND_VERSION_1_0,
                    })
                }
            }
        }
    }
}

/// Prompt-caching marker on stable prefixes (tools, system prompt, earlier turns).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheControl {
    Ephemeral,
}

pub(crate) fn write_cache_control(w: &mut JsonWriter, cache_control: Option<CacheControl>) {
    if let Some(CacheControl::Ephemeral) = cache_control {
        w.key("cache_control").begin_object().field_str("type", "ephemeral").end_object();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemBlock {
    pub text: String,
    pub cache_control: Option<CacheControl>,
}

impl SystemBlock {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), cache_control: None }
    }

    pub fn cached(text: impl Into<String>) -> Self {
        Self { text: text.into(), cache_control: Some(CacheControl::Ephemeral) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: JsonValue,
    pub strict: bool,
    pub cache_control: Option<CacheControl>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContentBlock {
    Text {
        text: String,
        cache_control: Option<CacheControl>,
    },
    Thinking {
        thinking: String,
        signature: Option<String>,
    },
    ToolUse {
        id: String,
        name: String,
        input: JsonValue,
        cache_control: Option<CacheControl>,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
        cache_control: Option<CacheControl>,
    },
}

impl ContentBlock {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into(), cache_control: None }
    }

    pub fn text_cached(text: impl Into<String>) -> Self {
        Self::Text { text: text.into(), cache_control: Some(CacheControl::Ephemeral) }
    }

    pub fn tool_use(id: impl Into<String>, name: impl Into<String>, input: JsonValue) -> Self {
        Self::ToolUse { id: id.into(), name: name.into(), input, cache_control: None }
    }

    pub fn tool_result(tool_use_id: impl Into<String>, content: impl Into<String>, is_error: bool) -> Self {
        Self::ToolResult { tool_use_id: tool_use_id.into(), content: content.into(), is_error, cache_control: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

impl Message {
    pub fn user_text(text: impl Into<String>) -> Self {
        Self { role: Role::User, content: alloc::vec![ContentBlock::text(text)] }
    }

    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self { role: Role::Assistant, content: alloc::vec![ContentBlock::text(text)] }
    }

    pub fn tool_results(results: Vec<ContentBlock>) -> Self {
        Self { role: Role::User, content: results }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub model: String,
    pub system: Vec<SystemBlock>,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDefinition>,
    pub max_tokens: u32,
    pub temperature_milli: Option<u32>,
    pub stop_sequences: Vec<String>,
}

impl Request {
    pub fn new(model: impl Into<String>, max_tokens: u32, messages: Vec<Message>) -> Self {
        Self {
            model: model.into(),
            system: Vec::new(),
            messages,
            tools: Vec::new(),
            max_tokens,
            temperature_milli: None,
            stop_sequences: Vec::new(),
        }
    }
}

pub(crate) fn validate_request(req: &Request) -> Result<(), Error> {
    if req.model.trim().is_empty() { return Err(Error::MissingModel); }
    if req.max_tokens == 0 { return Err(Error::InvalidRequest("max_tokens must be greater than zero")); }
    if req.messages.is_empty() { return Err(Error::InvalidRequest("messages must not be empty")); }
    for tool in &req.tools {
        if tool.name.trim().is_empty() {
            return Err(Error::InvalidRequest("tool definition name must not be empty"));
        }
        if !tool.input_schema.is_object() {
            return Err(Error::InvalidRequest("tool definition input_schema must be a JSON object"));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    ToolUse,
    MaxTokens,
    PauseTurn,
    Refusal,
    StopSequence,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EndTurn => "end_turn",
            Self::ToolUse => "tool_use",
            Self::MaxTokens => "max_tokens",
            Self::PauseTurn => "pause_turn",
            Self::Refusal => "refusal",
            Self::StopSequence => "stop_sequence",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_input_tokens: u64,
    pub cache_read_input_tokens: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamEvent {
    MessageStart { id: String, model: String, usage: Usage },
    TextDelta(String),
    ThinkingDelta(String),
    ToolUseStart { index: usize, id: String, name: String },
    ToolInputDelta { index: usize, partial_json: String },
    ToolUseDone { index: usize, id: String, name: String, input: JsonValue },
    Usage(Usage),
    Ping,
    MessageStop { stop_reason: StopReason, usage: Usage },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TurnResponse {
    pub id: String,
    pub model: String,
    pub content: Vec<ContentBlock>,
    pub stop_reason: StopReason,
    pub usage: Usage,
}

impl TurnResponse {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for block in &self.content {
            if let ContentBlock::Text { text, .. } = block {
                out.push_str(text);
            }
        }
        out
    }

    pub fn thinking(&self) -> String {
        let mut out = String::new();
        for block in &self.content {
            if let ContentBlock::Thinking { thinking, .. } = block {
                out.push_str(thinking);
            }
        }
        out
    }

    pub fn tool_calls(&self) -> impl Iterator<Item = (&str, &str, &JsonValue)> {
        self.content.iter().filter_map(|block| match block {
            ContentBlock::ToolUse { id, name, input, .. } => Some((id.as_str(), name.as_str(), input)),
            _ => None,
        })
    }

    /// Converts this assistant response directly into a conversation `Message` for the next turn.
    pub fn into_assistant_message(self) -> Message {
        Message { role: Role::Assistant, content: self.content }
    }
}

/// Classification of non-2xx HTTP responses for retry and display decisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpErrorClass {
    /// HTTP 429: rate-limited; retry after `Retry-After` or backoff.
    RateLimited,
    /// HTTP 529 (Anthropic overloaded) or 503: service temporarily overloaded.
    Overloaded,
    /// Other HTTP 5xx server failures.
    Server,
    /// HTTP 400 or 422: malformed or invalid request parameters; do not retry.
    BadRequest,
    /// HTTP 401 or 403: authentication or permission failure; do not retry.
    Unauthorized,
    /// HTTP 404: endpoint or model not found; do not retry.
    NotFound,
    /// Any other HTTP 4xx client error.
    Client,
    /// Non-2xx status outside 4xx/5xx.
    Unexpected,
}

impl HttpErrorClass {
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::RateLimited | Self::Overloaded | Self::Server)
    }
}

pub fn classify_http_status(status: u16) -> HttpErrorClass {
    match status {
        429 => HttpErrorClass::RateLimited,
        529 | 503 => HttpErrorClass::Overloaded,
        500..=599 => HttpErrorClass::Server,
        400 | 422 => HttpErrorClass::BadRequest,
        401 | 403 => HttpErrorClass::Unauthorized,
        404 => HttpErrorClass::NotFound,
        400..=499 => HttpErrorClass::Client,
        _ => HttpErrorClass::Unexpected,
    }
}

/// Computes the `Retry-After` wait in seconds from a parsed HTTP `Head` (delta-seconds or HTTP-date minus server `Date` / `now_unix_secs`).
pub fn retry_delay_secs(head: &Head, now_unix_secs: Option<u64>) -> Option<u64> {
    match head.retry_after? {
        RetryAfter::Seconds(secs) => Some(secs),
        RetryAfter::Date(until) => {
            let base = head.date.or(now_unix_secs)?;
            Some(until.saturating_sub(base))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub status: u16,
    pub class: HttpErrorClass,
    pub retry_after_secs: Option<u64>,
    pub kind: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidKey(&'static str),
    MissingKey,
    MissingModel,
    InvalidRequest(&'static str),
    UnsupportedApiVersion { format: WireFormat, version: String, expected: &'static str },
    UnsupportedBackendVersion { backend: &'static str, version: String, expected: &'static str },
    Http(http::Error),
    Sse(sse::Error),
    Json(JsonParseError),
    Protocol(&'static str),
    IncompleteStream,
    Api(ApiError),
    StreamError { kind: String, message: String },
}

impl From<http::Error> for Error {
    fn from(e: http::Error) -> Self { Self::Http(e) }
}

impl From<sse::Error> for Error {
    fn from(e: sse::Error) -> Self { Self::Sse(e) }
}

impl From<JsonParseError> for Error {
    fn from(e: JsonParseError) -> Self { Self::Json(e) }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidKey(why) => write!(f, "INVALID API KEY: {}", why),
            Self::MissingKey => f.write_str("NO API KEY PROVIDED FOR THIS PROVIDER"),
            Self::MissingModel => f.write_str("NO MODEL CONFIGURED (CHOOSE A MODEL IN CONFIG OR WITH -m)"),
            Self::InvalidRequest(why) => write!(f, "INVALID REQUEST: {}", why),
            Self::UnsupportedApiVersion { format, version, expected } => {
                write!(f, "API VERSION {:?} FOR {} REFUSED: EXPECTED {:?} (MC-12.4)", version, format.as_str(), expected)
            }
            Self::UnsupportedBackendVersion { backend, version, expected } => {
                write!(f, "INTERFACE VERSION {:?} FOR {} REFUSED: EXPECTED {:?} (MC-12.4)", version, backend, expected)
            }
            Self::Http(e) => write!(f, "HTTP ERROR: {:?}", e),
            Self::Sse(e) => write!(f, "SSE STREAM ERROR: {:?}", e),
            Self::Json(e) => write!(f, "JSON PARSE REFUSED: {:?}", e),
            Self::Protocol(why) => write!(f, "PROVIDER PROTOCOL ERROR: {}", why),
            Self::IncompleteStream => f.write_str("STREAM ENDED BEFORE STOP REASON"),
            Self::Api(api) => {
                write!(f, "HTTP {} ({:?})", api.status, api.class)?;
                if !api.kind.is_empty() { write!(f, " [{}]", api.kind)?; }
                if !api.message.is_empty() { write!(f, ": {}", api.message)?; }
                if let Some(wait) = api.retry_after_secs { write!(f, " (retry-after {}s)", wait)?; }
                Ok(())
            }
            Self::StreamError { kind, message } => write!(f, "STREAM ERROR [{}]: {}", kind, message),
        }
    }
}

/// A serialized HTTP request ready to send over `mind::http::Connection`; drops zeroize header values.
pub struct PreparedRequest {
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl PreparedRequest {
    pub fn wipe_headers(&mut self) {
        for (_, value) in &mut self.headers {
            // Safety: zeroizing ASCII header bytes leaves valid UTF-8 NUL bytes before clearing.
            unsafe { wipe_bytes(value.as_bytes_mut()); }
            value.clear();
        }
        self.headers.clear();
    }
}

impl core::fmt::Debug for PreparedRequest {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreparedRequest")
            .field("path", &self.path)
            .field("headers_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .finish()
    }
}

impl Drop for PreparedRequest {
    fn drop(&mut self) {
        self.wipe_headers();
    }
}

/// Wire adapter contract implemented by Anthropic, OpenAI Chat, OpenAI Responses and Google Gemini.
pub trait ProviderAdapter {
    fn format(&self) -> WireFormat;
    fn prepare_request(
        &self,
        endpoint_path: &str,
        api_version: &str,
        key: Option<&SecretKey>,
        request: &Request,
    ) -> Result<PreparedRequest, Error>;
}

enum DecoderState {
    Anthropic(anthropic::AnthropicState),
    OpenAiChat(openai::OpenAiChatState),
    OpenAiResponses(openai::OpenAiResponsesState),
    Gemini(gemini::GeminiState),
}

/// Incremental SSE + JSON stream decoder for any `WireFormat`, resilient to arbitrary byte-boundary splits.
pub struct StreamDecoder {
    sse: SseStream,
    state: DecoderState,
}

impl StreamDecoder {
    pub fn new(format: WireFormat, event_limit: usize) -> Self {
        let state = match format {
            WireFormat::AnthropicMessages => DecoderState::Anthropic(anthropic::AnthropicState::default()),
            WireFormat::OpenAiChat => DecoderState::OpenAiChat(openai::OpenAiChatState::default()),
            WireFormat::OpenAiResponses => DecoderState::OpenAiResponses(openai::OpenAiResponsesState::default()),
            WireFormat::Gemini => DecoderState::Gemini(gemini::GeminiState::default()),
        };
        Self { sse: SseStream::new(event_limit), state }
    }

    pub fn feed(
        &mut self,
        bytes: &[u8],
        parser: &mut dyn JsonParser,
        secret: Option<&SecretKey>,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), Error> {
        let mut failed: Option<Error> = None;
        let state = &mut self.state;
        let res = self.sse.feed(bytes, &mut |event| {
            let step = match state {
                DecoderState::Anthropic(s) => s.on_event(&event, parser, secret, emit),
                DecoderState::OpenAiChat(s) => s.on_event(&event, parser, secret, emit),
                DecoderState::OpenAiResponses(s) => s.on_event(&event, parser, secret, emit),
                DecoderState::Gemini(s) => s.on_event(&event, parser, secret, emit),
            };
            if let Err(err) = step {
                failed = Some(err);
                return false;
            }
            true
        });
        if let Some(err) = failed { return Err(err); }
        res?;
        Ok(())
    }

    pub fn finish(
        self,
        parser: &mut dyn JsonParser,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<TurnResponse, Error> {
        match self.state {
            DecoderState::Anthropic(s) => s.finish(),
            DecoderState::OpenAiChat(s) => s.finish(parser, emit),
            DecoderState::OpenAiResponses(s) => s.finish(),
            DecoderState::Gemini(s) => s.finish(emit),
        }
    }
}

pub(crate) fn parse_error_body(
    head: &Head,
    raw_body: &[u8],
    parser: &mut dyn JsonParser,
    secret: Option<&SecretKey>,
    now_unix_secs: Option<u64>,
) -> ApiError {
    let class = classify_http_status(head.status);
    let retry_after_secs = retry_delay_secs(head, now_unix_secs);
    let mut kind = String::new();
    let mut message = String::new();
    if let Ok(doc) = parser.parse(raw_body) {
        let err_obj = doc.get("error").unwrap_or(&doc);
        if let Some(k) = err_obj.get("type").or_else(|| err_obj.get("code")).or_else(|| err_obj.get("status")).and_then(JsonValue::as_str) {
            kind = scrub_secret(k, secret);
        }
        if let Some(m) = err_obj.get("message").and_then(JsonValue::as_str) {
            message = scrub_secret(m, secret);
        }
    }
    if message.is_empty() {
        if let Ok(text) = core::str::from_utf8(raw_body) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                message = scrub_secret(trimmed, secret);
            }
        }
    }
    ApiError { status: head.status, class, retry_after_secs, kind, message }
}

#[inline(never)]
fn open_response<'c, T: Transport>(
    connection: &'c mut Connection<T>,
    target: &Url<'_>,
    prepared: &mut PreparedRequest,
    http_parser: &mut impl HttpParser,
) -> Result<http::Response<'c, T>, Error> {
    let response = {
        let header_refs: Vec<(&str, &str)> = prepared.headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let mut body_bytes: &[u8] = prepared.body.as_bytes();
        let len = body_bytes.len() as u64;
        connection.request(Method::Post, target, &header_refs, Some((len, &mut body_bytes as &mut dyn Source)), http_parser, true)?
    };
    // Wipe header copies (including API key headers) right after the request head is sent.
    prepared.wipe_headers();
    Ok(response)
}

/// Sends one streaming language-model turn over `connection`, classifying HTTP errors and reassembling SSE deltas.
pub fn stream_turn<T: Transport>(
    connection: &mut Connection<T>,
    base_url: &Url<'_>,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    request: &Request,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
    now_unix_secs: Option<u64>,
    on_event: &mut dyn FnMut(StreamEvent),
) -> Result<TurnResponse, Error> {
    let mut prepared = format.prepare_request(base_url.path, api_version, key, request)?;
    let full_url = format!(
        "{}://{}{}",
        if base_url.https { "https" } else { "http" },
        base_url.authority,
        prepared.path
    );
    let target = Url::parse(&full_url)?;
    let mut response = open_response(connection, &target, &mut prepared, http_parser)?;
    drop(prepared);

    let head = response.head;
    if !(200..300).contains(&head.status) {
        let mut err_bytes = Vec::new();
        let _ = http_coding::decode(&mut response, ERROR_BODY_MAX, &mut |piece| {
            err_bytes.extend_from_slice(piece);
            true
        });
        return Err(Error::Api(parse_error_body(&head, &err_bytes, json_parser, key, now_unix_secs)));
    }

    let mut decoder = StreamDecoder::new(format, SSE_EVENT_MAX);
    if head.encoding == http::Encoding::Identity {
        // Keep the 4 KiB read buffer on the heap so `parse.wit`'s `JsonPage` IPC frame fits comfortably in 64 KiB stacks.
        let mut buf = alloc::vec![0u8; 4096];
        let mut total = 0u64;
        loop {
            let n = response.read(&mut buf)?;
            if n == 0 { break; }
            total += n as u64;
            if total > STREAM_BODY_MAX { return Err(Error::Http(http::Error::TooLarge)); }
            decoder.feed(&buf[..n], json_parser, key, on_event)?;
        }
    } else {
        // Decompress coded SSE responses first so `http_coding::decode`'s stack buffer is popped before `parse.json`.
        let mut decoded_bytes = Vec::new();
        http_coding::decode(&mut response, STREAM_BODY_MAX, &mut |piece| {
            decoded_bytes.extend_from_slice(piece);
            true
        })?;
        decoder.feed(&decoded_bytes, json_parser, key, on_event)?;
    }
    decoder.finish(json_parser, on_event)
}
