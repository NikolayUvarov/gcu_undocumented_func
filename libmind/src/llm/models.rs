//! Provider Models API discovery (`GET /v1/models`, `GET /v1/models/{id}`, `GET /v1beta/models`) and preflight token
//! counting (`POST /v1/messages/count_tokens`, `:countTokens`, and explicit estimated fallback; 260-AGT-0004).
//!
//! No model names or context limits are hardcoded here: metadata comes from the provider's Models API (parsed through
//! `JsonParser` / `SLOT_PARSE`, MC-11.11), and token counts explicitly report whether they are provider-exact or
//! estimated (MC-12.3).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::http::{Connection, Method, Parser as HttpParser, Source, Transport, Url};
use crate::http_coding;
use super::json::{JsonParser, JsonValue};
use super::{
    anthropic, gemini, parse_error_body, validate_request, ContentBlock, Error, PreparedRequest,
    Request, SecretKey, WireFormat, ERROR_BODY_MAX,
};

/// Maximum decoded bytes read from a Models API or token-count JSON response.
pub const MODELS_BODY_MAX: u64 = 256 * 1024;

/// Metadata for one model discovered through a provider's Models API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    pub display_name: Option<String>,
    pub context_window: Option<u64>,
    pub max_output_tokens: Option<u64>,
}

/// Whether a preflight token count came from the provider's token-counting API or a local heuristic estimate (MC-12.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenCountSource {
    /// Exact input token count returned by the provider (`/v1/messages/count_tokens` or `:countTokens`).
    ProviderExact,
    /// Local bounded heuristic estimate when the provider exposes no token-count endpoint (stated honestly per MC-12.3).
    Estimated,
}

impl TokenCountSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProviderExact => "provider-exact",
            Self::Estimated => "estimated",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenCount {
    pub input_tokens: u64,
    pub source: TokenCountSource,
}

impl TokenCount {
    pub fn describe(self) -> String {
        match self.source {
            TokenCountSource::ProviderExact => format!("{} (provider-exact)", self.input_tokens),
            TokenCountSource::Estimated => {
                format!("{} (estimated; provider exposes no token-count endpoint, MC-12.3)", self.input_tokens)
            }
        }
    }
}

fn valid_model_path_id(model_id: &str) -> bool {
    !model_id.is_empty()
        && model_id.len() <= 128
        && model_id != "."
        && !model_id.contains("..")
        && model_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

pub(crate) fn api_root_prefix<'a>(endpoint_path: &'a str, api_version: &str) -> &'a str {
    let no_query = endpoint_path.split('?').next().unwrap_or("").trim_end_matches('/');
    if no_query.is_empty() {
        return "";
    }
    let ver_models = format!("/{}/models/", api_version);
    if let Some(idx) = no_query.find(ver_models.as_str()) {
        return &no_query[..idx];
    }
    for suffix in [
        "/v1/messages/count_tokens",
        "/v1/messages",
        "/v1/chat/completions",
        "/v1/responses",
        "/v1/models",
    ] {
        if let Some(prefix) = no_query.strip_suffix(suffix) {
            return prefix;
        }
    }
    let ver_models_exact = format!("/{}/models", api_version);
    if let Some(prefix) = no_query.strip_suffix(ver_models_exact.as_str()) {
        return prefix;
    }
    let ver_exact = format!("/{}", api_version);
    if let Some(prefix) = no_query.strip_suffix(ver_exact.as_str()) {
        return prefix;
    }
    if let Some(prefix) = no_query.strip_suffix("/v1") {
        return prefix;
    }
    no_query
}

fn auth_headers_for_json(
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    has_json_body: bool,
) -> Result<Vec<(String, String)>, Error> {
    format.check_version(api_version)?;
    let mut headers = Vec::with_capacity(4);
    match format {
        WireFormat::AnthropicMessages => {
            let secret = key.ok_or(Error::MissingKey)?;
            headers.push((String::from("x-api-key"), String::from(secret.as_str())));
            headers.push((String::from("anthropic-version"), String::from(api_version)));
        }
        WireFormat::OpenAiChat | WireFormat::OpenAiResponses => {
            if let Some(secret) = key {
                headers.push((String::from("authorization"), format!("Bearer {}", secret.as_str())));
            }
        }
        WireFormat::Gemini => {
            let secret = key.ok_or(Error::MissingKey)?;
            headers.push((String::from("x-goog-api-key"), String::from(secret.as_str())));
        }
    }
    if has_json_body {
        headers.push((String::from("content-type"), String::from("application/json")));
    }
    headers.push((String::from("accept"), String::from("application/json")));
    Ok(headers)
}

pub fn prepare_list_models(
    endpoint_path: &str,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
) -> Result<PreparedRequest, Error> {
    let headers = auth_headers_for_json(format, api_version, key, false)?;
    let prefix = api_root_prefix(endpoint_path, api_version);
    let path = match format {
        WireFormat::Gemini => format!("{}/{}/models", prefix, api_version),
        WireFormat::AnthropicMessages | WireFormat::OpenAiChat | WireFormat::OpenAiResponses => {
            format!("{}/v1/models", prefix)
        }
    };
    Ok(PreparedRequest { path, headers, body: String::new() })
}

pub fn prepare_get_model(
    endpoint_path: &str,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    model_id: &str,
) -> Result<PreparedRequest, Error> {
    let headers = auth_headers_for_json(format, api_version, key, false)?;
    let clean_id = model_id.strip_prefix("models/").unwrap_or(model_id);
    if !valid_model_path_id(clean_id) {
        return Err(Error::InvalidRequest("model identifier contains invalid path characters"));
    }
    let prefix = api_root_prefix(endpoint_path, api_version);
    let path = match format {
        WireFormat::Gemini => format!("{}/{}/models/{}", prefix, api_version, clean_id),
        WireFormat::AnthropicMessages | WireFormat::OpenAiChat | WireFormat::OpenAiResponses => {
            format!("{}/v1/models/{}", prefix, clean_id)
        }
    };
    Ok(PreparedRequest { path, headers, body: String::new() })
}

pub fn prepare_count_tokens(
    endpoint_path: &str,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    request: &Request,
) -> Result<Option<PreparedRequest>, Error> {
    format.check_version(api_version)?;
    validate_request(request)?;
    let prefix = api_root_prefix(endpoint_path, api_version);
    match format {
        WireFormat::AnthropicMessages => {
            let headers = auth_headers_for_json(format, api_version, key, true)?;
            let path = format!("{}/v1/messages/count_tokens", prefix);
            let body = anthropic::encode_count_tokens_body(request);
            Ok(Some(PreparedRequest { path, headers, body }))
        }
        WireFormat::Gemini => {
            let headers = auth_headers_for_json(format, api_version, key, true)?;
            let clean_id = request.model.strip_prefix("models/").unwrap_or(request.model.as_str());
            if !valid_model_path_id(clean_id) || clean_id.contains(':') {
                return Err(Error::InvalidRequest("Gemini model identifier contains invalid path characters"));
            }
            let path = format!("{}/{}/models/{}:countTokens", prefix, api_version, clean_id);
            let body = gemini::encode_count_tokens_body(request);
            Ok(Some(PreparedRequest { path, headers, body }))
        }
        WireFormat::OpenAiChat | WireFormat::OpenAiResponses => Ok(None),
    }
}

#[inline(never)]
fn execute_json_call<T: Transport>(
    connection: &mut Connection<T>,
    base_url: &Url<'_>,
    method: Method,
    mut prepared: PreparedRequest,
    key: Option<&SecretKey>,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
    now_unix_secs: Option<u64>,
) -> Result<JsonValue, Error> {
    let full_url = format!(
        "{}://{}{}",
        if base_url.https { "https" } else { "http" },
        base_url.authority,
        prepared.path
    );
    let target = Url::parse(&full_url)?;
    let mut response = {
        let header_refs: Vec<(&str, &str)> = prepared.headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        if method == Method::Post {
            let mut body_bytes: &[u8] = prepared.body.as_bytes();
            let len = body_bytes.len() as u64;
            connection.request(Method::Post, &target, &header_refs, Some((len, &mut body_bytes as &mut dyn Source)), http_parser, true)?
        } else {
            connection.request(Method::Get, &target, &header_refs, None, http_parser, true)?
        }
    };
    prepared.wipe_headers();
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

    let mut body = Vec::new();
    http_coding::decode(&mut response, MODELS_BODY_MAX, &mut |piece| {
        body.extend_from_slice(piece);
        true
    })?;
    Ok(json_parser.parse(&body)?)
}

pub fn parse_model_info(obj: &JsonValue) -> Option<ModelInfo> {
    let raw_id = obj
        .get("id")
        .or_else(|| obj.get("name"))
        .and_then(JsonValue::as_str)?
        .trim();
    if raw_id.is_empty() {
        return None;
    }
    let id = raw_id.strip_prefix("models/").unwrap_or(raw_id).to_string();
    let display_name = obj
        .get("display_name")
        .or_else(|| obj.get("displayName"))
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let context_window = obj
        .get("max_input_tokens")
        .or_else(|| obj.get("inputTokenLimit"))
        .or_else(|| obj.get("context_window"))
        .or_else(|| obj.get("context_length"))
        .or_else(|| obj.get("max_context_length"))
        .or_else(|| obj.get("max_model_len"))
        .and_then(JsonValue::as_u64)
        .filter(|&n| n > 0);
    let max_output_tokens = obj
        .get("max_tokens")
        .or_else(|| obj.get("outputTokenLimit"))
        .or_else(|| obj.get("max_output_tokens"))
        .or_else(|| obj.get("max_completion_tokens"))
        .and_then(JsonValue::as_u64)
        .filter(|&n| n > 0);
    Some(ModelInfo { id, display_name, context_window, max_output_tokens })
}

/// Lists models advertised by the provider (`GET /v1/models` or `GET /v1beta/models`).
pub fn list_models<T: Transport>(
    connection: &mut Connection<T>,
    base_url: &Url<'_>,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
    now_unix_secs: Option<u64>,
) -> Result<Vec<ModelInfo>, Error> {
    let prepared = prepare_list_models(base_url.path, format, api_version, key)?;
    let doc = execute_json_call(connection, base_url, Method::Get, prepared, key, http_parser, json_parser, now_unix_secs)?;
    let arr = doc
        .get("data")
        .or_else(|| doc.get("models"))
        .and_then(JsonValue::as_array)
        .ok_or(Error::Protocol("models response missing 'data' or 'models' array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(info) = parse_model_info(item) {
            out.push(info);
        }
    }
    Ok(out)
}

/// Fetches metadata (`max_input_tokens` / context window) for a single model (`GET /v1/models/{id}` or `GET /v1beta/models/{id}`).
pub fn get_model<T: Transport>(
    connection: &mut Connection<T>,
    base_url: &Url<'_>,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    model_id: &str,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
    now_unix_secs: Option<u64>,
) -> Result<ModelInfo, Error> {
    let prepared = prepare_get_model(base_url.path, format, api_version, key, model_id)?;
    let doc = execute_json_call(connection, base_url, Method::Get, prepared, key, http_parser, json_parser, now_unix_secs)?;
    parse_model_info(&doc).ok_or(Error::Protocol("model metadata response missing model identifier"))
}

fn estimate_str_tokens(text: &str) -> u64 {
    let mut tokens = 0u64;
    let mut ascii_word_run = 0u64;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ascii_word_run += 1;
            if ascii_word_run == 4 {
                tokens += 1;
                ascii_word_run = 0;
            }
        } else {
            if ascii_word_run > 0 {
                tokens += 1;
                ascii_word_run = 0;
            }
            if ch.is_ascii_whitespace() {
                // Usually merged with adjacent word piece by BPE tokenizers.
            } else if ch.is_ascii() {
                tokens += 1;
            } else {
                // Multi-byte UTF-8 codepoints average ~1.5-2 BPE tokens; overestimate conservatively.
                tokens += 2;
            }
        }
    }
    if ascii_word_run > 0 {
        tokens += 1;
    }
    tokens
}

/// Computes a bounded local token estimate across system prompt, tool definitions and messages (labeled `Estimated`, MC-12.3).
pub fn estimate_request_tokens(request: &Request) -> TokenCount {
    let mut total = 4u64; // conversation framing
    for sys in &request.system {
        total = total.saturating_add(4).saturating_add(estimate_str_tokens(&sys.text));
    }
    for tool in &request.tools {
        let schema_json = tool.input_schema.to_json_string();
        total = total
            .saturating_add(8)
            .saturating_add(estimate_str_tokens(&tool.name))
            .saturating_add(estimate_str_tokens(&tool.description))
            .saturating_add(estimate_str_tokens(&schema_json));
    }
    for msg in &request.messages {
        total = total.saturating_add(4);
        for block in &msg.content {
            match block {
                ContentBlock::Text { text, .. } => {
                    total = total.saturating_add(estimate_str_tokens(text));
                }
                ContentBlock::Thinking { thinking, .. } => {
                    total = total.saturating_add(4).saturating_add(estimate_str_tokens(thinking));
                }
                ContentBlock::ToolUse { id, name, input, .. } => {
                    let args_json = input.to_json_string();
                    total = total
                        .saturating_add(6)
                        .saturating_add(estimate_str_tokens(id))
                        .saturating_add(estimate_str_tokens(name))
                        .saturating_add(estimate_str_tokens(&args_json));
                }
                ContentBlock::ToolResult { tool_use_id, content, .. } => {
                    total = total
                        .saturating_add(6)
                        .saturating_add(estimate_str_tokens(tool_use_id))
                        .saturating_add(estimate_str_tokens(content));
                }
            }
        }
    }
    TokenCount { input_tokens: total, source: TokenCountSource::Estimated }
}

/// Preflight token count: queries `/v1/messages/count_tokens` (Anthropic) or `:countTokens` (Gemini) for an exact count,
/// or returns an explicit `TokenCountSource::Estimated` count when the wire protocol exposes no token-count endpoint (MC-12.3).
pub fn count_tokens<T: Transport>(
    connection: &mut Connection<T>,
    base_url: &Url<'_>,
    format: WireFormat,
    api_version: &str,
    key: Option<&SecretKey>,
    request: &Request,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
    now_unix_secs: Option<u64>,
) -> Result<TokenCount, Error> {
    let Some(prepared) = prepare_count_tokens(base_url.path, format, api_version, key, request)? else {
        return Ok(estimate_request_tokens(request));
    };
    let doc = execute_json_call(connection, base_url, Method::Post, prepared, key, http_parser, json_parser, now_unix_secs)?;
    let count = doc
        .get("input_tokens")
        .or_else(|| doc.get("totalTokens"))
        .and_then(JsonValue::as_u64)
        .ok_or(Error::Protocol("count_tokens response missing token count"))?;
    Ok(TokenCount { input_tokens: count, source: TokenCountSource::ProviderExact })
}
