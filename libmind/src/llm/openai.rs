//! OpenAI Chat Completions (`/v1/chat/completions`) and OpenAI Responses (`/v1/responses`) wire adapters (260-AGT-0001).
//! Chat Completions covers OpenAI, xAI/Grok, Mistral, DeepSeek, OpenRouter, Ollama, vLLM and local `nnd`.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::sse::Event;
use super::json::{JsonParser, JsonValue, JsonWriter};
use super::{
    scrub_secret, validate_request, ContentBlock, Error, PreparedRequest, ProviderAdapter,
    Request, Role, SecretKey, StopReason, StreamEvent, TurnResponse, Usage, WireFormat,
};

pub struct OpenAiChatAdapter;
pub struct OpenAiResponsesAdapter;

fn auth_headers(key: Option<&SecretKey>) -> Vec<(String, String)> {
    let mut headers = Vec::with_capacity(3);
    if let Some(secret) = key {
        headers.push((String::from("authorization"), format!("Bearer {}", secret.as_str())));
    }
    headers.push((String::from("content-type"), String::from("application/json")));
    headers.push((String::from("accept"), String::from("text/event-stream")));
    headers
}

impl ProviderAdapter for OpenAiChatAdapter {
    fn format(&self) -> WireFormat { WireFormat::OpenAiChat }

    fn prepare_request(
        &self,
        endpoint_path: &str,
        api_version: &str,
        key: Option<&SecretKey>,
        request: &Request,
    ) -> Result<PreparedRequest, Error> {
        WireFormat::OpenAiChat.check_version(api_version)?;
        validate_request(request)?;
        let path = match endpoint_path {
            "" | "/" => String::from("/v1/chat/completions"),
            "/v1" | "/v1/" => String::from("/v1/chat/completions"),
            other => String::from(other),
        };
        Ok(PreparedRequest { path, headers: auth_headers(key), body: encode_chat_body(request) })
    }
}

impl ProviderAdapter for OpenAiResponsesAdapter {
    fn format(&self) -> WireFormat { WireFormat::OpenAiResponses }

    fn prepare_request(
        &self,
        endpoint_path: &str,
        api_version: &str,
        key: Option<&SecretKey>,
        request: &Request,
    ) -> Result<PreparedRequest, Error> {
        WireFormat::OpenAiResponses.check_version(api_version)?;
        validate_request(request)?;
        let path = match endpoint_path {
            "" | "/" => String::from("/v1/responses"),
            "/v1" | "/v1/" => String::from("/v1/responses"),
            other => String::from(other),
        };
        Ok(PreparedRequest { path, headers: auth_headers(key), body: encode_responses_body(request) })
    }
}

fn encode_chat_body(req: &Request) -> String {
    let mut w = JsonWriter::new();
    w.begin_object();
    w.field_str("model", &req.model);
    w.field_uint("max_tokens", req.max_tokens as u64);
    w.field_bool("stream", true);
    w.key("stream_options").begin_object().field_bool("include_usage", true).end_object();
    if let Some(temp) = req.temperature_milli {
        w.key("temperature").milli(temp);
    }
    if !req.stop_sequences.is_empty() {
        w.key("stop").begin_array();
        for s in &req.stop_sequences { w.string(s); }
        w.end_array();
    }
    if !req.tools.is_empty() {
        w.key("tools").begin_array();
        for tool in &req.tools {
            w.begin_object();
            w.field_str("type", "function");
            w.key("function").begin_object();
            w.field_str("name", &tool.name);
            if !tool.description.is_empty() {
                w.field_str("description", &tool.description);
            }
            w.key("parameters").value(&tool.input_schema);
            if tool.strict {
                w.field_bool("strict", true);
            }
            w.end_object();
            w.end_object();
        }
        w.end_array();
    }

    w.key("messages").begin_array();
    if !req.system.is_empty() {
        let mut combined = String::new();
        for (i, b) in req.system.iter().enumerate() {
            if i > 0 { combined.push('\n'); }
            combined.push_str(&b.text);
        }
        w.begin_object().field_str("role", "system").field_str("content", &combined).end_object();
    }
    for msg in &req.messages {
        match msg.role {
            Role::User => {
                // Parallel tool results become individual `role: "tool"` messages; any user text goes in `role: "user"`.
                let mut user_text = String::new();
                for block in &msg.content {
                    match block {
                        ContentBlock::ToolResult { tool_use_id, content, is_error, .. } => {
                            w.begin_object();
                            w.field_str("role", "tool");
                            w.field_str("tool_call_id", tool_use_id);
                            if *is_error {
                                w.field_str("content", &format!("ERROR: {}", content));
                            } else {
                                w.field_str("content", content);
                            }
                            w.end_object();
                        }
                        ContentBlock::Text { text, .. } => {
                            if !user_text.is_empty() { user_text.push('\n'); }
                            user_text.push_str(text);
                        }
                        _ => {}
                    }
                }
                if !user_text.is_empty() || msg.content.is_empty() {
                    w.begin_object().field_str("role", "user").field_str("content", &user_text).end_object();
                }
            }
            Role::Assistant => {
                let mut text_out = String::new();
                let mut calls = Vec::new();
                for block in &msg.content {
                    match block {
                        ContentBlock::Text { text, .. } => {
                            if !text_out.is_empty() { text_out.push('\n'); }
                            text_out.push_str(text);
                        }
                        ContentBlock::ToolUse { id, name, input, .. } => {
                            calls.push((id, name, input.to_json_string()));
                        }
                        _ => {}
                    }
                }
                w.begin_object();
                w.field_str("role", "assistant");
                if text_out.is_empty() && !calls.is_empty() {
                    w.key("content").null();
                } else {
                    w.field_str("content", &text_out);
                }
                if !calls.is_empty() {
                    w.key("tool_calls").begin_array();
                    for (id, name, args_json) in calls {
                        w.begin_object();
                        w.field_str("id", id);
                        w.field_str("type", "function");
                        w.key("function").begin_object();
                        w.field_str("name", name);
                        w.field_str("arguments", &args_json);
                        w.end_object();
                        w.end_object();
                    }
                    w.end_array();
                }
                w.end_object();
            }
        }
    }
    w.end_array();
    w.end_object();
    w.finish()
}

fn encode_responses_body(req: &Request) -> String {
    let mut w = JsonWriter::new();
    w.begin_object();
    w.field_str("model", &req.model);
    w.field_uint("max_output_tokens", req.max_tokens as u64);
    w.field_bool("stream", true);
    if let Some(temp) = req.temperature_milli {
        w.key("temperature").milli(temp);
    }
    if !req.system.is_empty() {
        let mut instructions = String::new();
        for (i, b) in req.system.iter().enumerate() {
            if i > 0 { instructions.push('\n'); }
            instructions.push_str(&b.text);
        }
        w.field_str("instructions", &instructions);
    }
    if !req.tools.is_empty() {
        w.key("tools").begin_array();
        for tool in &req.tools {
            w.begin_object();
            w.field_str("type", "function");
            w.field_str("name", &tool.name);
            if !tool.description.is_empty() {
                w.field_str("description", &tool.description);
            }
            w.key("parameters").value(&tool.input_schema);
            if tool.strict {
                w.field_bool("strict", true);
            }
            w.end_object();
        }
        w.end_array();
    }
    w.key("input").begin_array();
    for msg in &req.messages {
        let role_name = match msg.role { Role::User => "user", Role::Assistant => "assistant" };
        let part_kind = match msg.role { Role::User => "input_text", Role::Assistant => "output_text" };
        let mut texts = Vec::new();
        for block in &msg.content {
            match block {
                ContentBlock::Text { text, .. } => texts.push(text.as_str()),
                ContentBlock::ToolUse { id, name, input, .. } => {
                    if !texts.is_empty() {
                        write_responses_message(&mut w, role_name, part_kind, &texts);
                        texts.clear();
                    }
                    w.begin_object();
                    w.field_str("type", "function_call");
                    w.field_str("call_id", id);
                    w.field_str("name", name);
                    w.field_str("arguments", &input.to_json_string());
                    w.end_object();
                }
                ContentBlock::ToolResult { tool_use_id, content, is_error, .. } => {
                    if !texts.is_empty() {
                        write_responses_message(&mut w, role_name, part_kind, &texts);
                        texts.clear();
                    }
                    w.begin_object();
                    w.field_str("type", "function_call_output");
                    w.field_str("call_id", tool_use_id);
                    if *is_error {
                        w.field_str("output", &format!("ERROR: {}", content));
                    } else {
                        w.field_str("output", content);
                    }
                    w.end_object();
                }
                ContentBlock::Thinking { .. } => {}
            }
        }
        if !texts.is_empty() {
            write_responses_message(&mut w, role_name, part_kind, &texts);
        }
    }
    w.end_array();
    w.end_object();
    w.finish()
}

fn write_responses_message(w: &mut JsonWriter, role: &str, part_kind: &str, texts: &[&str]) {
    w.begin_object();
    w.field_str("type", "message");
    w.field_str("role", role);
    w.key("content").begin_array();
    for t in texts {
        w.begin_object().field_str("type", part_kind).field_str("text", t).end_object();
    }
    w.end_array();
    w.end_object();
}

#[derive(Default)]
struct ToolSlot {
    id: String,
    name: String,
    arguments: String,
    started: bool,
    finalized: Option<JsonValue>,
}

#[derive(Default)]
pub(crate) struct OpenAiChatState {
    started: bool,
    done_marker: bool,
    stop_emitted: bool,
    saw_refusal: bool,
    id: String,
    model: String,
    thinking: String,
    text: String,
    tools: Vec<ToolSlot>,
    usage: Usage,
    stop_reason: Option<StopReason>,
}

impl OpenAiChatState {
    fn ensure_tool(&mut self, index: usize) -> Result<&mut ToolSlot, Error> {
        if index > 128 { return Err(Error::Protocol("tool_calls index exceeds bound")); }
        while self.tools.len() <= index {
            self.tools.push(ToolSlot::default());
        }
        Ok(&mut self.tools[index])
    }

    fn finalize_tools(&mut self, parser: &mut dyn JsonParser, emit: &mut dyn FnMut(StreamEvent)) -> Result<(), Error> {
        for (index, slot) in self.tools.iter_mut().enumerate() {
            if slot.finalized.is_some() || (slot.id.is_empty() && slot.name.is_empty()) {
                continue;
            }
            if slot.name.is_empty() {
                return Err(Error::Protocol("OpenAI tool_call missing function name"));
            }
            if slot.id.is_empty() {
                slot.id = format!("call_{}", index);
            }
            let input = if slot.arguments.trim().is_empty() {
                JsonValue::empty_object()
            } else {
                let parsed = parser.parse(slot.arguments.as_bytes())?;
                if !parsed.is_object() { return Err(Error::Protocol("OpenAI tool_call arguments must be a JSON object")); }
                parsed
            };
            emit(StreamEvent::ToolUseDone { index, id: slot.id.clone(), name: slot.name.clone(), input: input.clone() });
            slot.finalized = Some(input);
        }
        Ok(())
    }

    pub(crate) fn on_event(
        &mut self,
        event: &Event,
        parser: &mut dyn JsonParser,
        secret: Option<&SecretKey>,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), Error> {
        let trimmed = event.data.trim();
        if trimmed == "[DONE]" {
            self.finalize_tools(parser, emit)?;
            let stop_reason = self.stop_reason.ok_or(Error::IncompleteStream)?;
            self.done_marker = true;
            if !self.stop_emitted {
                self.stop_emitted = true;
                emit(StreamEvent::MessageStop { stop_reason, usage: self.usage });
            }
            return Ok(());
        }
        let doc = parser.parse(event.data.as_bytes())?;
        if let Some(err) = doc.get("error") {
            let kind = err.get("type").or_else(|| err.get("code")).and_then(JsonValue::as_str).unwrap_or("api_error");
            let msg = err.get("message").and_then(JsonValue::as_str).unwrap_or("OpenAI stream error");
            return Err(Error::StreamError { kind: String::from(kind), message: scrub_secret(msg, secret) });
        }
        if let Some(id) = doc.get("id").and_then(JsonValue::as_str) {
            if !id.is_empty() { self.id = String::from(id); }
        }
        if let Some(m) = doc.get("model").and_then(JsonValue::as_str) {
            if !m.is_empty() { self.model = String::from(m); }
        }
        if !self.started {
            self.started = true;
            emit(StreamEvent::MessageStart { id: self.id.clone(), model: self.model.clone(), usage: self.usage });
        }
        if let Some(u) = doc.get("usage") {
            if u.is_object() {
                if let Some(v) = u.get("prompt_tokens").and_then(JsonValue::as_u64) { self.usage.input_tokens = v; }
                if let Some(v) = u.get("completion_tokens").and_then(JsonValue::as_u64) { self.usage.output_tokens = v; }
                if let Some(cached) = u.get("prompt_tokens_details").and_then(|d| d.get("cached_tokens")).and_then(JsonValue::as_u64) {
                    self.usage.cache_read_input_tokens = cached;
                }
                emit(StreamEvent::Usage(self.usage));
            }
        }
        if let Some(choices) = doc.get("choices").and_then(JsonValue::as_array) {
            if let Some(choice) = choices.first() {
                if let Some(delta) = choice.get("delta") {
                    if let Some(reasoning) = delta.get("reasoning_content").or_else(|| delta.get("reasoning")).and_then(JsonValue::as_str) {
                        if !reasoning.is_empty() {
                            self.thinking.push_str(reasoning);
                            emit(StreamEvent::ThinkingDelta(String::from(reasoning)));
                        }
                    }
                    if let Some(refusal) = delta.get("refusal").and_then(JsonValue::as_str) {
                        if !refusal.is_empty() {
                            self.saw_refusal = true;
                            self.text.push_str(refusal);
                            emit(StreamEvent::TextDelta(String::from(refusal)));
                        }
                    }
                    if let Some(content) = delta.get("content").and_then(JsonValue::as_str) {
                        if !content.is_empty() {
                            self.text.push_str(content);
                            emit(StreamEvent::TextDelta(String::from(content)));
                        }
                    }
                    if let Some(tool_calls) = delta.get("tool_calls").and_then(JsonValue::as_array) {
                        for tc in tool_calls {
                            let idx = tc.get("index").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
                            let slot = self.ensure_tool(idx)?;
                            if let Some(id) = tc.get("id").and_then(JsonValue::as_str) {
                                if !id.is_empty() { slot.id = String::from(id); }
                            }
                            if let Some(func) = tc.get("function") {
                                if let Some(name) = func.get("name").and_then(JsonValue::as_str) {
                                    if !name.is_empty() { slot.name.push_str(name); }
                                }
                                if !slot.started && !slot.name.is_empty() {
                                    slot.started = true;
                                    let id = if slot.id.is_empty() { format!("call_{}", idx) } else { slot.id.clone() };
                                    emit(StreamEvent::ToolUseStart { index: idx, id, name: slot.name.clone() });
                                }
                                if let Some(args_piece) = func.get("arguments").and_then(JsonValue::as_str) {
                                    if !args_piece.is_empty() {
                                        slot.arguments.push_str(args_piece);
                                        emit(StreamEvent::ToolInputDelta { index: idx, partial_json: String::from(args_piece) });
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(fr) = choice.get("finish_reason").and_then(JsonValue::as_str) {
                    let has_tools = self.tools.iter().any(|t| !t.name.is_empty());
                    self.stop_reason = Some(match fr {
                        "stop" if self.saw_refusal => StopReason::Refusal,
                        "stop" if has_tools => StopReason::ToolUse,
                        "stop" => StopReason::EndTurn,
                        "tool_calls" | "function_call" => StopReason::ToolUse,
                        "length" => StopReason::MaxTokens,
                        "content_filter" => StopReason::Refusal,
                        "pause" | "pause_turn" => StopReason::PauseTurn,
                        _ => return Err(Error::Protocol("unknown OpenAI finish_reason")),
                    });
                    self.finalize_tools(parser, emit)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn finish(mut self, parser: &mut dyn JsonParser, emit: &mut dyn FnMut(StreamEvent)) -> Result<TurnResponse, Error> {
        if !self.started { return Err(Error::IncompleteStream); }
        let stop_reason = self.stop_reason.ok_or(Error::IncompleteStream)?;
        self.finalize_tools(parser, emit)?;
        if !self.stop_emitted {
            self.stop_emitted = true;
            emit(StreamEvent::MessageStop { stop_reason, usage: self.usage });
        }
        let mut content = Vec::new();
        if !self.thinking.is_empty() {
            content.push(ContentBlock::Thinking { thinking: self.thinking, signature: None });
        }
        if !self.text.is_empty() {
            content.push(ContentBlock::Text { text: self.text, cache_control: None });
        }
        for slot in self.tools {
            if let Some(input) = slot.finalized {
                content.push(ContentBlock::ToolUse { id: slot.id, name: slot.name, input, cache_control: None });
            }
        }
        Ok(TurnResponse { id: self.id, model: self.model, content, stop_reason, usage: self.usage })
    }
}

#[derive(Default)]
pub(crate) struct OpenAiResponsesState {
    started: bool,
    finished: bool,
    saw_refusal: bool,
    id: String,
    model: String,
    thinking: String,
    text: String,
    tools: Vec<(usize, ToolSlot)>,
    usage: Usage,
    stop_reason: Option<StopReason>,
}

impl OpenAiResponsesState {
    fn slot_mut(&mut self, output_index: usize) -> Result<&mut ToolSlot, Error> {
        if output_index > 256 { return Err(Error::Protocol("Responses output_index exceeds bound")); }
        if let Some(pos) = self.tools.iter().position(|(idx, _)| *idx == output_index) {
            return Ok(&mut self.tools[pos].1);
        }
        self.tools.push((output_index, ToolSlot::default()));
        let last = self.tools.len() - 1;
        Ok(&mut self.tools[last].1)
    }

    fn finalize_slot(output_index: usize, slot: &mut ToolSlot, parser: &mut dyn JsonParser, emit: &mut dyn FnMut(StreamEvent)) -> Result<(), Error> {
        if slot.finalized.is_some() || slot.name.is_empty() { return Ok(()); }
        if slot.id.is_empty() { slot.id = format!("call_{}", output_index); }
        let input = if slot.arguments.trim().is_empty() {
            JsonValue::empty_object()
        } else {
            let parsed = parser.parse(slot.arguments.as_bytes())?;
            if !parsed.is_object() { return Err(Error::Protocol("Responses function_call arguments must be a JSON object")); }
            parsed
        };
        emit(StreamEvent::ToolUseDone { index: output_index, id: slot.id.clone(), name: slot.name.clone(), input: input.clone() });
        slot.finalized = Some(input);
        Ok(())
    }

    pub(crate) fn on_event(
        &mut self,
        event: &Event,
        parser: &mut dyn JsonParser,
        secret: Option<&SecretKey>,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), Error> {
        if event.data.trim() == "[DONE]" { return Ok(()); }
        let doc = parser.parse(event.data.as_bytes())?;
        let kind = doc.get("type").and_then(JsonValue::as_str).unwrap_or(event.kind.as_str());
        match kind {
            "error" | "response.failed" => {
                let err = doc.get("error").or_else(|| doc.get("response").and_then(|r| r.get("error"))).unwrap_or(&doc);
                let code = err.get("code").or_else(|| err.get("type")).and_then(JsonValue::as_str).unwrap_or("api_error");
                let msg = err.get("message").and_then(JsonValue::as_str).unwrap_or("Responses stream failed");
                return Err(Error::StreamError { kind: String::from(code), message: scrub_secret(msg, secret) });
            }
            "response.created" | "response.in_progress" => {
                if let Some(resp) = doc.get("response") {
                    if let Some(id) = resp.get("id").and_then(JsonValue::as_str) { self.id = String::from(id); }
                    if let Some(m) = resp.get("model").and_then(JsonValue::as_str) { self.model = String::from(m); }
                }
                if !self.started {
                    self.started = true;
                    emit(StreamEvent::MessageStart { id: self.id.clone(), model: self.model.clone(), usage: self.usage });
                }
            }
            "response.output_text.delta" => {
                if let Some(piece) = doc.get("delta").and_then(JsonValue::as_str) {
                    if !piece.is_empty() {
                        self.text.push_str(piece);
                        emit(StreamEvent::TextDelta(String::from(piece)));
                    }
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(piece) = doc.get("delta").and_then(JsonValue::as_str) {
                    if !piece.is_empty() {
                        self.thinking.push_str(piece);
                        emit(StreamEvent::ThinkingDelta(String::from(piece)));
                    }
                }
            }
            "response.refusal.delta" => {
                if let Some(piece) = doc.get("delta").and_then(JsonValue::as_str) {
                    self.saw_refusal = true;
                    if !piece.is_empty() {
                        self.text.push_str(piece);
                        emit(StreamEvent::TextDelta(String::from(piece)));
                    }
                }
            }
            "response.output_item.added" => {
                let output_index = doc.get("output_index").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
                if let Some(item) = doc.get("item") {
                    if item.get("type").and_then(JsonValue::as_str) == Some("function_call") {
                        let id = item.get("call_id").or_else(|| item.get("id")).and_then(JsonValue::as_str).unwrap_or("");
                        let name = item.get("name").and_then(JsonValue::as_str).unwrap_or("");
                        let slot = self.slot_mut(output_index)?;
                        if !id.is_empty() { slot.id = String::from(id); }
                        if !name.is_empty() { slot.name = String::from(name); }
                        if let Some(args) = item.get("arguments").and_then(JsonValue::as_str) {
                            if !args.is_empty() { slot.arguments.push_str(args); }
                        }
                        slot.started = true;
                        let shown_id = if slot.id.is_empty() { format!("call_{}", output_index) } else { slot.id.clone() };
                        emit(StreamEvent::ToolUseStart { index: output_index, id: shown_id, name: slot.name.clone() });
                    }
                }
            }
            "response.function_call_arguments.delta" => {
                let output_index = doc.get("output_index").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
                if let Some(piece) = doc.get("delta").and_then(JsonValue::as_str) {
                    if !piece.is_empty() {
                        let slot = self.slot_mut(output_index)?;
                        slot.arguments.push_str(piece);
                        emit(StreamEvent::ToolInputDelta { index: output_index, partial_json: String::from(piece) });
                    }
                }
            }
            "response.output_item.done" => {
                let output_index = doc.get("output_index").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
                if let Some(item) = doc.get("item") {
                    if item.get("type").and_then(JsonValue::as_str) == Some("function_call") {
                        let slot = self.slot_mut(output_index)?;
                        if slot.id.is_empty() {
                            if let Some(id) = item.get("call_id").or_else(|| item.get("id")).and_then(JsonValue::as_str) {
                                slot.id = String::from(id);
                            }
                        }
                        if slot.name.is_empty() {
                            if let Some(name) = item.get("name").and_then(JsonValue::as_str) {
                                slot.name = String::from(name);
                            }
                        }
                        if slot.arguments.is_empty() {
                            if let Some(args) = item.get("arguments").and_then(JsonValue::as_str) {
                                slot.arguments = String::from(args);
                            }
                        }
                        Self::finalize_slot(output_index, slot, parser, emit)?;
                    }
                }
            }
            "response.completed" | "response.incomplete" => {
                if let Some(resp) = doc.get("response") {
                    if let Some(id) = resp.get("id").and_then(JsonValue::as_str) { if !id.is_empty() { self.id = String::from(id); } }
                    if let Some(m) = resp.get("model").and_then(JsonValue::as_str) { if !m.is_empty() { self.model = String::from(m); } }
                    if let Some(u) = resp.get("usage") {
                        if let Some(v) = u.get("input_tokens").and_then(JsonValue::as_u64) { self.usage.input_tokens = v; }
                        if let Some(v) = u.get("output_tokens").and_then(JsonValue::as_u64) { self.usage.output_tokens = v; }
                        if let Some(c) = u.get("input_tokens_details").and_then(|d| d.get("cached_tokens")).and_then(JsonValue::as_u64) {
                            self.usage.cache_read_input_tokens = c;
                        }
                        emit(StreamEvent::Usage(self.usage));
                    }
                }
                for (idx, slot) in &mut self.tools {
                    Self::finalize_slot(*idx, slot, parser, emit)?;
                }
                let has_tools = self.tools.iter().any(|(_, s)| s.finalized.is_some());
                let stop_reason = if kind == "response.incomplete" {
                    let reason = doc.get("response")
                        .and_then(|r| r.get("incomplete_details"))
                        .and_then(|d| d.get("reason"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("max_output_tokens");
                    match reason {
                        "content_filter" => StopReason::Refusal,
                        "pause_turn" => StopReason::PauseTurn,
                        _ => StopReason::MaxTokens,
                    }
                } else if self.saw_refusal {
                    StopReason::Refusal
                } else if has_tools {
                    StopReason::ToolUse
                } else {
                    StopReason::EndTurn
                };
                self.stop_reason = Some(stop_reason);
                self.finished = true;
                emit(StreamEvent::MessageStop { stop_reason, usage: self.usage });
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<TurnResponse, Error> {
        if !self.started || !self.finished { return Err(Error::IncompleteStream); }
        let stop_reason = self.stop_reason.ok_or(Error::IncompleteStream)?;
        self.tools.sort_by_key(|(idx, _)| *idx);
        let mut content = Vec::new();
        if !self.thinking.is_empty() {
            content.push(ContentBlock::Thinking { thinking: self.thinking, signature: None });
        }
        if !self.text.is_empty() {
            content.push(ContentBlock::Text { text: self.text, cache_control: None });
        }
        for (_, slot) in self.tools {
            if let Some(input) = slot.finalized {
                content.push(ContentBlock::ToolUse { id: slot.id, name: slot.name, input, cache_control: None });
            }
        }
        Ok(TurnResponse { id: self.id, model: self.model, content, stop_reason, usage: self.usage })
    }
}
