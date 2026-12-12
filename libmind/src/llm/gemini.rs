//! Google Gemini API wire adapter (`streamGenerateContent?alt=sse`, `x-goog-api-key`, `functionCall` / `functionResponse`; 260-AGT-0001).
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::sse::Event;
use super::json::{JsonParser, JsonValue, JsonWriter};
use super::{
    scrub_secret, validate_request, ContentBlock, Error, PreparedRequest, ProviderAdapter,
    Request, Role, SecretKey, StopReason, StreamEvent, TurnResponse, Usage, WireFormat,
};

pub struct GeminiAdapter;

fn valid_model_segment(model: &str) -> bool {
    !model.is_empty() && model.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

impl ProviderAdapter for GeminiAdapter {
    fn format(&self) -> WireFormat { WireFormat::Gemini }

    fn prepare_request(
        &self,
        endpoint_path: &str,
        api_version: &str,
        key: Option<&SecretKey>,
        request: &Request,
    ) -> Result<PreparedRequest, Error> {
        WireFormat::Gemini.check_version(api_version)?;
        validate_request(request)?;
        let secret = key.ok_or(Error::MissingKey)?;
        let model_id = request.model.strip_prefix("models/").unwrap_or(request.model.as_str());
        if !valid_model_segment(model_id) {
            return Err(Error::InvalidRequest("Gemini model identifier contains invalid path characters"));
        }
        let path = build_gemini_path(endpoint_path, api_version, model_id);
        // Send the key exclusively in `x-goog-api-key`, never in the URL query string (MC-10.3, MC-11.9).
        let headers = alloc::vec![
            (String::from("x-goog-api-key"), String::from(secret.as_str())),
            (String::from("content-type"), String::from("application/json")),
            (String::from("accept"), String::from("text/event-stream")),
        ];
        Ok(PreparedRequest { path, headers, body: encode_body(request) })
    }
}

fn build_gemini_path(endpoint_path: &str, api_version: &str, model_id: &str) -> String {
    if endpoint_path.contains(":streamGenerateContent") {
        if endpoint_path.contains("alt=sse") {
            return String::from(endpoint_path);
        }
        let sep = if endpoint_path.contains('?') { '&' } else { '?' };
        return format!("{}{}alt=sse", endpoint_path, sep);
    }
    let trimmed = endpoint_path.trim_end_matches('/');
    let ver_suffix = format!("/{}", api_version);
    if trimmed.is_empty() {
        format!("/{}/models/{}:streamGenerateContent?alt=sse", api_version, model_id)
    } else if trimmed.ends_with(ver_suffix.as_str()) {
        format!("{}/models/{}:streamGenerateContent?alt=sse", trimmed, model_id)
    } else {
        format!("{}/{}/models/{}:streamGenerateContent?alt=sse", trimmed, api_version, model_id)
    }
}

fn find_tool_name<'a>(messages: &'a [super::Message], tool_use_id: &'a str) -> &'a str {
    for msg in messages {
        for block in &msg.content {
            if let ContentBlock::ToolUse { id, name, .. } = block {
                if id == tool_use_id { return name.as_str(); }
            }
        }
    }
    tool_use_id
}

fn encode_body(req: &Request) -> String {
    encode_body_inner(req, true)
}

pub(crate) fn encode_count_tokens_body(req: &Request) -> String {
    encode_body_inner(req, false)
}

fn encode_body_inner(req: &Request, include_generation_config: bool) -> String {
    let mut w = JsonWriter::new();
    w.begin_object();

    if !req.system.is_empty() {
        w.key("systemInstruction").begin_object();
        w.key("parts").begin_array();
        for b in &req.system {
            w.begin_object().field_str("text", &b.text).end_object();
        }
        w.end_array();
        w.end_object();
    }

    if !req.tools.is_empty() {
        w.key("tools").begin_array();
        w.begin_object();
        w.key("functionDeclarations").begin_array();
        for tool in &req.tools {
            w.begin_object();
            w.field_str("name", &tool.name);
            if !tool.description.is_empty() {
                w.field_str("description", &tool.description);
            }
            w.key("parameters").value(&tool.input_schema);
            w.end_object();
        }
        w.end_array();
        w.end_object();
        w.end_array();
    }

    if include_generation_config {
        w.key("generationConfig").begin_object();
        w.field_uint("maxOutputTokens", req.max_tokens as u64);
        if let Some(temp) = req.temperature_milli {
            w.key("temperature").milli(temp);
        }
        if !req.stop_sequences.is_empty() {
            w.key("stopSequences").begin_array();
            for s in &req.stop_sequences { w.string(s); }
            w.end_array();
        }
        w.end_object();
    }

    w.key("contents").begin_array();
    for msg in &req.messages {
        w.begin_object();
        w.field_str("role", match msg.role { Role::User => "user", Role::Assistant => "model" });
        w.key("parts").begin_array();
        for block in &msg.content {
            match block {
                ContentBlock::Text { text, .. } => {
                    w.begin_object().field_str("text", text).end_object();
                }
                ContentBlock::Thinking { thinking, .. } => {
                    w.begin_object().field_bool("thought", true).field_str("text", thinking).end_object();
                }
                ContentBlock::ToolUse { id, name, input, .. } => {
                    w.begin_object();
                    w.key("functionCall").begin_object();
                    if !id.is_empty() { w.field_str("id", id); }
                    w.field_str("name", name);
                    w.key("args").value(input);
                    w.end_object();
                    w.end_object();
                }
                ContentBlock::ToolResult { tool_use_id, content, is_error, .. } => {
                    let fn_name = find_tool_name(&req.messages, tool_use_id);
                    w.begin_object();
                    w.key("functionResponse").begin_object();
                    if !tool_use_id.is_empty() { w.field_str("id", tool_use_id); }
                    w.field_str("name", fn_name);
                    w.key("response").begin_object();
                    w.field_str("result", content);
                    if *is_error { w.field_bool("is_error", true); }
                    w.end_object();
                    w.end_object();
                    w.end_object();
                }
            }
        }
        w.end_array();
        w.end_object();
    }
    w.end_array();
    w.end_object();
    w.finish()
}

#[derive(Default)]
pub(crate) struct GeminiState {
    started: bool,
    saw_finish: bool,
    id: String,
    model: String,
    thinking: String,
    text: String,
    tool_calls: Vec<(String, String, JsonValue)>,
    usage: Usage,
    stop_reason: Option<StopReason>,
}

impl GeminiState {
    pub(crate) fn on_event(
        &mut self,
        event: &Event,
        parser: &mut dyn JsonParser,
        secret: Option<&SecretKey>,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), Error> {
        if event.data.trim() == "[DONE]" { return Ok(()); }
        let doc = parser.parse(event.data.as_bytes())?;
        if let Some(err) = doc.get("error") {
            let status = err.get("status").and_then(JsonValue::as_str).unwrap_or("api_error");
            let msg = err.get("message").and_then(JsonValue::as_str).unwrap_or("Gemini stream error");
            return Err(Error::StreamError { kind: String::from(status), message: scrub_secret(msg, secret) });
        }
        if let Some(rid) = doc.get("responseId").and_then(JsonValue::as_str) {
            if !rid.is_empty() { self.id = String::from(rid); }
        }
        if let Some(mv) = doc.get("modelVersion").and_then(JsonValue::as_str) {
            if !mv.is_empty() { self.model = String::from(mv); }
        }
        if let Some(u) = doc.get("usageMetadata") {
            if let Some(v) = u.get("promptTokenCount").and_then(JsonValue::as_u64) { self.usage.input_tokens = v; }
            if let Some(v) = u.get("candidatesTokenCount").and_then(JsonValue::as_u64) { self.usage.output_tokens = v; }
            if let Some(v) = u.get("cachedContentTokenCount").and_then(JsonValue::as_u64) { self.usage.cache_read_input_tokens = v; }
        }
        if !self.started {
            self.started = true;
            emit(StreamEvent::MessageStart { id: self.id.clone(), model: self.model.clone(), usage: self.usage });
        }
        if doc.get("usageMetadata").is_some() {
            emit(StreamEvent::Usage(self.usage));
        }
        if let Some(pf) = doc.get("promptFeedback") {
            if pf.get("blockReason").and_then(JsonValue::as_str).is_some() {
                self.stop_reason = Some(StopReason::Refusal);
                self.saw_finish = true;
            }
        }
        if let Some(candidates) = doc.get("candidates").and_then(JsonValue::as_array) {
            if let Some(cand) = candidates.first() {
                if let Some(parts) = cand.get("content").and_then(|c| c.get("parts")).and_then(JsonValue::as_array) {
                    for part in parts {
                        let is_thought = part.get("thought").and_then(JsonValue::as_bool) == Some(true);
                        if let Some(t) = part.get("text").and_then(JsonValue::as_str) {
                            if !t.is_empty() {
                                if is_thought {
                                    self.thinking.push_str(t);
                                    emit(StreamEvent::ThinkingDelta(String::from(t)));
                                } else {
                                    self.text.push_str(t);
                                    emit(StreamEvent::TextDelta(String::from(t)));
                                }
                            }
                        }
                        if let Some(fc) = part.get("functionCall") {
                            let name = fc.get("name").and_then(JsonValue::as_str).ok_or(Error::Protocol("Gemini functionCall missing name"))?;
                            let idx = self.tool_calls.len();
                            let id = match fc.get("id").and_then(JsonValue::as_str) {
                                Some(s) if !s.is_empty() => String::from(s),
                                _ => format!("call_{}", idx),
                            };
                            let args = match fc.get("args") {
                                Some(v) if v.is_object() => v.clone(),
                                None => JsonValue::empty_object(),
                                _ => return Err(Error::Protocol("Gemini functionCall args must be a JSON object")),
                            };
                            let args_json = args.to_json_string();
                            emit(StreamEvent::ToolUseStart { index: idx, id: id.clone(), name: String::from(name) });
                            emit(StreamEvent::ToolInputDelta { index: idx, partial_json: args_json });
                            emit(StreamEvent::ToolUseDone { index: idx, id: id.clone(), name: String::from(name), input: args.clone() });
                            self.tool_calls.push((id, String::from(name), args));
                        }
                    }
                }
                if let Some(fr) = cand.get("finishReason").and_then(JsonValue::as_str) {
                    let has_tools = !self.tool_calls.is_empty();
                    self.stop_reason = Some(match fr {
                        "STOP" if has_tools => StopReason::ToolUse,
                        "STOP" => StopReason::EndTurn,
                        "TOOL_CALL" | "FUNCTION_CALL" => StopReason::ToolUse,
                        "MAX_TOKENS" => StopReason::MaxTokens,
                        "PAUSE" => StopReason::PauseTurn,
                        "SAFETY" | "RECITATION" | "PROHIBITED_CONTENT" | "BLOCKLIST" | "SPII"
                        | "IMAGE_SAFETY" | "MALFORMED_FUNCTION_CALL" | "OTHER" => StopReason::Refusal,
                        _ => return Err(Error::Protocol("unknown Gemini finishReason")),
                    });
                    self.saw_finish = true;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn finish(self, emit: &mut dyn FnMut(StreamEvent)) -> Result<TurnResponse, Error> {
        if !self.started || !self.saw_finish { return Err(Error::IncompleteStream); }
        let stop_reason = self.stop_reason.ok_or(Error::IncompleteStream)?;
        emit(StreamEvent::MessageStop { stop_reason, usage: self.usage });
        let mut content = Vec::new();
        if !self.thinking.is_empty() {
            content.push(ContentBlock::Thinking { thinking: self.thinking, signature: None });
        }
        if !self.text.is_empty() {
            content.push(ContentBlock::Text { text: self.text, cache_control: None });
        }
        for (id, name, input) in self.tool_calls {
            content.push(ContentBlock::ToolUse { id, name, input, cache_control: None });
        }
        Ok(TurnResponse { id: self.id, model: self.model, content, stop_reason, usage: self.usage })
    }
}
