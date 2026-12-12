//! Anthropic Messages API wire adapter (`POST /v1/messages`, SSE streaming, tool use and prompt caching; 260-AGT-0001).
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::sse::Event;
use super::json::{JsonParser, JsonValue, JsonWriter};
use super::{
    scrub_secret, validate_request, write_cache_control, CacheControl, ContentBlock, Error,
    PreparedRequest, ProviderAdapter, Request, Role, SecretKey, StopReason, StreamEvent,
    TurnResponse, Usage, WireFormat,
};

pub struct AnthropicAdapter;

impl ProviderAdapter for AnthropicAdapter {
    fn format(&self) -> WireFormat { WireFormat::AnthropicMessages }

    fn prepare_request(
        &self,
        endpoint_path: &str,
        api_version: &str,
        key: Option<&SecretKey>,
        request: &Request,
    ) -> Result<PreparedRequest, Error> {
        WireFormat::AnthropicMessages.check_version(api_version)?;
        validate_request(request)?;
        let secret = key.ok_or(Error::MissingKey)?;
        let path = if endpoint_path.is_empty() || endpoint_path == "/" {
            String::from("/v1/messages")
        } else {
            String::from(endpoint_path)
        };
        let headers = alloc::vec![
            (String::from("x-api-key"), String::from(secret.as_str())),
            (String::from("anthropic-version"), String::from(api_version)),
            (String::from("content-type"), String::from("application/json")),
            (String::from("accept"), String::from("text/event-stream")),
        ];
        let body = encode_body(request);
        Ok(PreparedRequest { path, headers, body })
    }
}

fn encode_body(req: &Request) -> String {
    encode_body_inner(req, true)
}

pub(crate) fn encode_count_tokens_body(req: &Request) -> String {
    encode_body_inner(req, false)
}

fn encode_body_inner(req: &Request, streaming_turn: bool) -> String {
    let mut w = JsonWriter::new();
    w.begin_object();
    w.field_str("model", &req.model);
    if streaming_turn {
        w.field_uint("max_tokens", req.max_tokens as u64);
        w.field_bool("stream", true);

        if let Some(temp) = req.temperature_milli {
            w.key("temperature").milli(temp);
        }
        if !req.stop_sequences.is_empty() {
            w.key("stop_sequences").begin_array();
            for s in &req.stop_sequences { w.string(s); }
            w.end_array();
        }
    }
    if !req.system.is_empty() {
        w.key("system").begin_array();
        for block in &req.system {
            w.begin_object();
            w.field_str("type", "text");
            w.field_str("text", &block.text);
            write_cache_control(&mut w, block.cache_control);
            w.end_object();
        }
        w.end_array();
    }
    if !req.tools.is_empty() {
        w.key("tools").begin_array();
        for tool in &req.tools {
            w.begin_object();
            w.field_str("name", &tool.name);
            if !tool.description.is_empty() {
                w.field_str("description", &tool.description);
            }
            w.key("input_schema").value(&tool.input_schema);
            if tool.strict {
                w.field_bool("strict", true);
            }
            write_cache_control(&mut w, tool.cache_control);
            w.end_object();
        }
        w.end_array();
    }

    w.key("messages").begin_array();
    for msg in &req.messages {
        w.begin_object();
        w.field_str("role", match msg.role { Role::User => "user", Role::Assistant => "assistant" });
        w.key("content").begin_array();
        for block in &msg.content {
            encode_content_block(&mut w, block);
        }
        w.end_array();
        w.end_object();
    }
    w.end_array();
    w.end_object();
    w.finish()
}

fn encode_content_block(w: &mut JsonWriter, block: &ContentBlock) {
    match block {
        ContentBlock::Text { text, cache_control } => {
            w.begin_object();
            w.field_str("type", "text");
            w.field_str("text", text);
            write_cache_control(w, *cache_control);
            w.end_object();
        }
        ContentBlock::Thinking { thinking, signature } => {
            w.begin_object();
            w.field_str("type", "thinking");
            w.field_str("thinking", thinking);
            if let Some(sig) = signature {
                w.field_str("signature", sig);
            }
            w.end_object();
        }
        ContentBlock::ToolUse { id, name, input, cache_control } => {
            w.begin_object();
            w.field_str("type", "tool_use");
            w.field_str("id", id);
            w.field_str("name", name);
            w.key("input").value(input);
            write_cache_control(w, *cache_control);
            w.end_object();
        }
        ContentBlock::ToolResult { tool_use_id, content, is_error, cache_control } => {
            w.begin_object();
            w.field_str("type", "tool_result");
            w.field_str("tool_use_id", tool_use_id);
            w.field_str("content", content);
            if *is_error {
                w.field_bool("is_error", true);
            }
            write_cache_control(w, *cache_control);
            w.end_object();
        }
    }
}

enum OpenBlock {
    Text { text: String },
    Thinking { thinking: String, signature: String },
    ToolUse { id: String, name: String, initial_input: JsonValue, partial_json: String },
    Closed(ContentBlock),
    Empty,
}

#[derive(Default)]
pub(crate) struct AnthropicState {
    started: bool,
    finished: bool,
    id: String,
    model: String,
    usage: Usage,
    stop_reason: Option<StopReason>,
    blocks: Vec<OpenBlock>,
}

impl AnthropicState {
    fn ensure_slot(&mut self, index: usize) -> Result<(), Error> {
        if index > 256 { return Err(Error::Protocol("content block index exceeds bound")); }
        while self.blocks.len() <= index {
            self.blocks.push(OpenBlock::Empty);
        }
        Ok(())
    }

    fn read_usage(&mut self, obj: &JsonValue) {
        if let Some(v) = obj.get("input_tokens").and_then(JsonValue::as_u64) { self.usage.input_tokens = v; }
        if let Some(v) = obj.get("output_tokens").and_then(JsonValue::as_u64) { self.usage.output_tokens = v; }
        if let Some(v) = obj.get("cache_creation_input_tokens").and_then(JsonValue::as_u64) { self.usage.cache_creation_input_tokens = v; }
        if let Some(v) = obj.get("cache_read_input_tokens").and_then(JsonValue::as_u64) { self.usage.cache_read_input_tokens = v; }
    }

    pub(crate) fn on_event(
        &mut self,
        event: &Event,
        parser: &mut dyn JsonParser,
        secret: Option<&SecretKey>,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), Error> {
        if event.kind == "ping" {
            emit(StreamEvent::Ping);
            return Ok(());
        }
        let doc = parser.parse(event.data.as_bytes())?;
        let kind = doc.get("type").and_then(JsonValue::as_str).unwrap_or(event.kind.as_str());
        match kind {
            "ping" => emit(StreamEvent::Ping),
            "error" => {
                let err = doc.get("error").unwrap_or(&doc);
                let err_kind = err.get("type").and_then(JsonValue::as_str).unwrap_or("api_error");
                let msg = err.get("message").and_then(JsonValue::as_str).unwrap_or("stream error");
                return Err(Error::StreamError {
                    kind: String::from(err_kind),
                    message: scrub_secret(msg, secret),
                });
            }
            "message_start" => {
                let msg = doc.get("message").ok_or(Error::Protocol("message_start missing message"))?;
                if let Some(id) = msg.get("id").and_then(JsonValue::as_str) { self.id = String::from(id); }
                if let Some(m) = msg.get("model").and_then(JsonValue::as_str) { self.model = String::from(m); }
                if let Some(u) = msg.get("usage") { self.read_usage(u); }
                self.started = true;
                emit(StreamEvent::MessageStart { id: self.id.clone(), model: self.model.clone(), usage: self.usage });
            }
            "content_block_start" => {
                let index = doc.get("index").and_then(JsonValue::as_u64).ok_or(Error::Protocol("content_block_start missing index"))? as usize;
                let cb = doc.get("content_block").ok_or(Error::Protocol("content_block_start missing content_block"))?;
                let cb_type = cb.get("type").and_then(JsonValue::as_str).ok_or(Error::Protocol("content_block missing type"))?;
                self.ensure_slot(index)?;
                match cb_type {
                    "text" => {
                        let initial = cb.get("text").and_then(JsonValue::as_str).unwrap_or("");
                        self.blocks[index] = OpenBlock::Text { text: String::from(initial) };
                        if !initial.is_empty() { emit(StreamEvent::TextDelta(String::from(initial))); }
                    }
                    "thinking" => {
                        let initial = cb.get("thinking").and_then(JsonValue::as_str).unwrap_or("");
                        let sig = cb.get("signature").and_then(JsonValue::as_str).unwrap_or("");
                        self.blocks[index] = OpenBlock::Thinking { thinking: String::from(initial), signature: String::from(sig) };
                        if !initial.is_empty() { emit(StreamEvent::ThinkingDelta(String::from(initial))); }
                    }
                    "tool_use" => {
                        let id = cb.get("id").and_then(JsonValue::as_str).ok_or(Error::Protocol("tool_use missing id"))?;
                        let name = cb.get("name").and_then(JsonValue::as_str).ok_or(Error::Protocol("tool_use missing name"))?;
                        let initial_input = match cb.get("input") {
                            Some(v) if v.is_object() => v.clone(),
                            _ => JsonValue::empty_object(),
                        };
                        self.blocks[index] = OpenBlock::ToolUse {
                            id: String::from(id),
                            name: String::from(name),
                            initial_input,
                            partial_json: String::new(),
                        };
                        emit(StreamEvent::ToolUseStart { index, id: String::from(id), name: String::from(name) });
                    }
                    _ => {}
                }
            }
            "content_block_delta" => {
                let index = doc.get("index").and_then(JsonValue::as_u64).ok_or(Error::Protocol("content_block_delta missing index"))? as usize;
                let delta = doc.get("delta").ok_or(Error::Protocol("content_block_delta missing delta"))?;
                let d_type = delta.get("type").and_then(JsonValue::as_str).ok_or(Error::Protocol("delta missing type"))?;
                let slot = self.blocks.get_mut(index).ok_or(Error::Protocol("delta for unopened block"))?;
                match (slot, d_type) {
                    (OpenBlock::Text { text }, "text_delta") => {
                        let piece = delta.get("text").and_then(JsonValue::as_str).ok_or(Error::Protocol("text_delta missing text"))?;
                        if !piece.is_empty() {
                            text.push_str(piece);
                            emit(StreamEvent::TextDelta(String::from(piece)));
                        }
                    }
                    (OpenBlock::Thinking { thinking, .. }, "thinking_delta") => {
                        let piece = delta.get("thinking").and_then(JsonValue::as_str).ok_or(Error::Protocol("thinking_delta missing thinking"))?;
                        if !piece.is_empty() {
                            thinking.push_str(piece);
                            emit(StreamEvent::ThinkingDelta(String::from(piece)));
                        }
                    }
                    (OpenBlock::Thinking { signature, .. }, "signature_delta") => {
                        if let Some(sig) = delta.get("signature").and_then(JsonValue::as_str) {
                            signature.push_str(sig);
                        }
                    }
                    (OpenBlock::ToolUse { partial_json, .. }, "input_json_delta") => {
                        let piece = delta.get("partial_json").and_then(JsonValue::as_str).ok_or(Error::Protocol("input_json_delta missing partial_json"))?;
                        if !piece.is_empty() {
                            partial_json.push_str(piece);
                            emit(StreamEvent::ToolInputDelta { index, partial_json: String::from(piece) });
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let index = doc.get("index").and_then(JsonValue::as_u64).ok_or(Error::Protocol("content_block_stop missing index"))? as usize;
                let slot = self.blocks.get_mut(index).ok_or(Error::Protocol("stop for unopened block"))?;
                let closed = match core::mem::replace(slot, OpenBlock::Empty) {
                    OpenBlock::Text { text } => ContentBlock::Text { text, cache_control: None },
                    OpenBlock::Thinking { thinking, signature } => ContentBlock::Thinking {
                        thinking,
                        signature: (!signature.is_empty()).then_some(signature),
                    },
                    OpenBlock::ToolUse { id, name, initial_input, partial_json } => {
                        let input = if partial_json.trim().is_empty() {
                            initial_input
                        } else {
                            let parsed = parser.parse(partial_json.as_bytes())?;
                            if !parsed.is_object() { return Err(Error::Protocol("tool_use input JSON is not an object")); }
                            parsed
                        };
                        emit(StreamEvent::ToolUseDone { index, id: id.clone(), name: name.clone(), input: input.clone() });
                        ContentBlock::ToolUse { id, name, input, cache_control: None }
                    }
                    OpenBlock::Closed(b) => b,
                    OpenBlock::Empty => return Ok(()),
                };
                self.blocks[index] = OpenBlock::Closed(closed);
            }
            "message_delta" => {
                if let Some(delta) = doc.get("delta") {
                    if let Some(sr) = delta.get("stop_reason").and_then(JsonValue::as_str) {
                        self.stop_reason = Some(parse_stop_reason(sr)?);
                    }
                }
                if let Some(u) = doc.get("usage") {
                    self.read_usage(u);
                    emit(StreamEvent::Usage(self.usage));
                }
            }
            "message_stop" => {
                if !self.started { return Err(Error::Protocol("message_stop before message_start")); }
                let stop_reason = self.stop_reason.ok_or(Error::Protocol("message_stop without stop_reason"))?;
                self.finished = true;
                emit(StreamEvent::MessageStop { stop_reason, usage: self.usage });
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<TurnResponse, Error> {
        if !self.started || !self.finished { return Err(Error::IncompleteStream); }
        let stop_reason = self.stop_reason.ok_or(Error::IncompleteStream)?;
        let mut content = Vec::new();
        for slot in self.blocks {
            match slot {
                OpenBlock::Closed(b) => content.push(b),
                OpenBlock::Empty => {}
                // An unclosed block means the stream ended mid-block despite message_stop.
                _ => return Err(Error::IncompleteStream),
            }
        }
        let _ = format!(""); // keep alloc::format used if needed
        let _ = CacheControl::Ephemeral;
        Ok(TurnResponse { id: self.id, model: self.model, content, stop_reason, usage: self.usage })
    }
}

fn parse_stop_reason(reason: &str) -> Result<StopReason, Error> {
    Ok(match reason {
        "end_turn" => StopReason::EndTurn,
        "tool_use" => StopReason::ToolUse,
        "max_tokens" | "model_context_window_exceeded" => StopReason::MaxTokens,
        "pause_turn" => StopReason::PauseTurn,
        "refusal" => StopReason::Refusal,
        "stop_sequence" => StopReason::StopSequence,
        _ => return Err(Error::Protocol("unknown Anthropic stop_reason")),
    })
}
