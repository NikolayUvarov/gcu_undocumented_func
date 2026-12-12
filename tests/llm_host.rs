//! Host tests of `libmind::llm` (260-AGT-0001): SSE + JSON delta reassembly cut at every single byte boundary across
//! Anthropic Messages, OpenAI Chat Completions, OpenAI Responses and Google Gemini; parallel tool calls answered in one
//! turn; `max_tokens`, `pause_turn`, `refusal`, truncated streams and SSE `error` events; HTTP error classification and
//! `Retry-After`; pinned API version checks (MC-12.4); and secret non-leakage (MC-10.3, MC-11.9).
extern crate alloc;
#[path = "../libmind/src/http.rs"]
#[allow(dead_code)]
mod http;
#[path = "../libmind/src/inflate.rs"]
#[allow(dead_code)]
mod inflate;
#[path = "../libmind/src/http_coding.rs"]
#[allow(dead_code)]
mod http_coding;
#[path = "../libmind/src/sse.rs"]
#[allow(dead_code)]
mod sse;
#[path = "../libmind/src/json.rs"]
#[allow(dead_code)]
mod json;
#[path = "../libmind/src/llm/mod.rs"]
#[allow(dead_code, unused_imports)]
mod llm;

use http::{Connection, Local as HttpLocal, Transport, Url};
use llm::{
    classify_http_status, count_tokens, estimate_request_tokens, get_model,
    honest_generative_refusal, inspect_nnd, list_models, nnd_models_to_info, retry_delay_secs,
    stream_turn, AnthropicAdapter, CacheControl, ContentBlock, Error, GeminiAdapter,
    HttpErrorClass, JsonParseError, JsonValue, JsonWriter, LocalJson, Message, ModelInfo,
    NndBackend, NndLoadedModel, NndServiceStatus, OpenAiChatAdapter, OpenAiResponsesAdapter,
    ProviderAdapter, ProviderKind, Request, Role, SecretKey, StopReason, StreamDecoder,
    StreamEvent, SystemBlock, TokenCountSource, ToolDefinition, TurnResponse, Usage, WireFormat,
    ANTHROPIC_VERSION_2023_06_01, GEMINI_VERSION_V1BETA, NND_VERSION_1_0, OPENAI_CHAT_VERSION_V1,
    OPENAI_RESPONSES_VERSION_V1, SSE_EVENT_MAX,
};

struct ScriptedTransport {
    sent: Vec<u8>,
    response: Vec<u8>,
    step: usize,
    at: usize,
}

impl ScriptedTransport {
    fn new(response: &[u8], step: usize) -> Self {
        Self { sent: Vec::new(), response: response.to_vec(), step: step.max(1), at: 0 }
    }
}

impl Transport for ScriptedTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        self.sent.extend_from_slice(data);
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let n = buffer.len().min(self.step).min(self.response.len() - self.at);
        buffer[..n].copy_from_slice(&self.response[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn decode_pieces(format: WireFormat, pieces: &[&[u8]], secret: Option<&SecretKey>) -> Result<(TurnResponse, Vec<StreamEvent>), Error> {
    let mut decoder = StreamDecoder::new(format, SSE_EVENT_MAX);
    let mut parser = LocalJson::new();
    let mut events = Vec::new();
    for piece in pieces {
        decoder.feed(piece, &mut parser, secret, &mut |ev| events.push(ev))?;
    }
    let turn = decoder.finish(&mut parser, &mut |ev| events.push(ev))?;
    Ok((turn, events))
}

fn assert_every_byte_cut(format: WireFormat, stream: &[u8]) -> TurnResponse {
    let (whole, _) = decode_pieces(format, &[stream], None).expect("whole stream must decode");
    for cut in 1..stream.len() {
        let (two_part, _) = decode_pieces(format, &[&stream[..cut], &stream[cut..]], None)
            .unwrap_or_else(|e| panic!("{:?} failed when cut at byte {}/{}: {}", format, cut, stream.len(), e));
        assert_eq!(two_part, whole, "{:?} differed when cut at byte {}", format, cut);
    }
    let single_bytes: Vec<&[u8]> = stream.chunks(1).collect();
    let (byte_by_byte, _) = decode_pieces(format, &single_bytes, None).expect("1-byte stream must decode");
    assert_eq!(byte_by_byte, whole);
    whole
}

#[test]
fn anthropic_stream_cut_at_every_byte_and_parallel_tools() {
    let stream = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_01\",\"model\":\"user-chosen-claude\",\"usage\":{\"input_tokens\":42,\"output_tokens\":1,\"cache_creation_input_tokens\":10,\"cache_read_input_tokens\":30}}}\n\n",
        "event: ping\n",
        "data: {\"type\":\"ping\"}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"Check both files.\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"signature_delta\",\"signature\":\"sig_abc\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Читаю \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"два файла.\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":1}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_1\",\"name\":\"read_file\",\"input\":{}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"path\\\":\\\"src/\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"lib.rs\\\",\\\"lines\\\":20}\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":3,\"content_block\":{\"type\":\"tool_use\",\"id\":\"toolu_2\",\"name\":\"list_dir\",\"input\":{}}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":3}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":55}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );

    let turn = assert_every_byte_cut(WireFormat::AnthropicMessages, stream.as_bytes());
    assert_eq!(turn.id, "msg_01");
    assert_eq!(turn.model, "user-chosen-claude");
    assert_eq!(turn.stop_reason, StopReason::ToolUse);
    assert_eq!(turn.thinking(), "Check both files.");
    assert_eq!(turn.text(), "Читаю два файла.");
    assert_eq!(
        turn.usage,
        Usage { input_tokens: 42, output_tokens: 55, cache_creation_input_tokens: 10, cache_read_input_tokens: 30 }
    );
    let calls: Vec<_> = turn.tool_calls().collect();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "toolu_1");
    assert_eq!(calls[0].1, "read_file");
    assert_eq!(calls[0].2.get("path").and_then(JsonValue::as_str), Some("src/lib.rs"));
    assert_eq!(calls[0].2.get("lines").and_then(JsonValue::as_u64), Some(20));
    assert_eq!(calls[1].0, "toolu_2");
    assert_eq!(calls[1].1, "list_dir");
    assert_eq!(calls[1].2, &JsonValue::empty_object());
}

#[test]
fn openai_chat_stream_cut_at_every_byte_and_parallel_tools() {
    let stream = concat!(
        "data: {\"id\":\"chatcmpl-9\",\"model\":\"grok-or-gpt\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"reasoning_content\":\"Plan first.\",\"content\":\"Running \"}}]}\n\n",
        "data: {\"id\":\"chatcmpl-9\",\"model\":\"grok-or-gpt\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"tools — ок\",\"tool_calls\":[{\"index\":0,\"id\":\"call_a\",\"type\":\"function\",\"function\":{\"name\":\"grep\",\"arguments\":\"{\\\"pat\\\":\"}},{\"index\":1,\"id\":\"call_b\",\"type\":\"function\",\"function\":{\"name\":\"stat\",\"arguments\":\"{\\\"file\\\":\\\"a.txt\\\"}\"}}]}}]}\n\n",
        "data: {\"id\":\"chatcmpl-9\",\"model\":\"grok-or-gpt\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"TODO\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
        "data: {\"id\":\"chatcmpl-9\",\"model\":\"grok-or-gpt\",\"choices\":[],\"usage\":{\"prompt_tokens\":18,\"completion_tokens\":27,\"prompt_tokens_details\":{\"cached_tokens\":12}}}\n\n",
        "data: [DONE]\n\n",
    );

    let turn = assert_every_byte_cut(WireFormat::OpenAiChat, stream.as_bytes());
    assert_eq!(turn.id, "chatcmpl-9");
    assert_eq!(turn.model, "grok-or-gpt");
    assert_eq!(turn.stop_reason, StopReason::ToolUse);
    assert_eq!(turn.thinking(), "Plan first.");
    assert_eq!(turn.text(), "Running tools — ок");
    assert_eq!(turn.usage.input_tokens, 18);
    assert_eq!(turn.usage.output_tokens, 27);
    assert_eq!(turn.usage.cache_read_input_tokens, 12);
    let calls: Vec<_> = turn.tool_calls().collect();
    assert_eq!(calls.len(), 2);
    assert_eq!((calls[0].0, calls[0].1, calls[0].2.get("pat").and_then(JsonValue::as_str)), ("call_a", "grep", Some("TODO")));
    assert_eq!((calls[1].0, calls[1].1, calls[1].2.get("file").and_then(JsonValue::as_str)), ("call_b", "stat", Some("a.txt")));
}

#[test]
fn openai_responses_stream_cut_at_every_byte_and_parallel_tools() {
    let stream = concat!(
        "event: response.created\n",
        "data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_77\",\"model\":\"codex-user\"}}\n\n",
        "event: response.reasoning_summary_text.delta\n",
        "data: {\"type\":\"response.reasoning_summary_text.delta\",\"delta\":\"Inspecting.\"}\n\n",
        "event: response.output_text.delta\n",
        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Checking!\"}\n\n",
        "event: response.output_item.added\n",
        "data: {\"type\":\"response.output_item.added\",\"output_index\":1,\"item\":{\"type\":\"function_call\",\"call_id\":\"fc_1\",\"name\":\"read_file\",\"arguments\":\"\"}}\n\n",
        "event: response.output_item.added\n",
        "data: {\"type\":\"response.output_item.added\",\"output_index\":2,\"item\":{\"type\":\"function_call\",\"call_id\":\"fc_2\",\"name\":\"find_file\",\"arguments\":\"\"}}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":1,\"delta\":\"{\\\"p\\\":\\\"main.rs\\\"}\"}\n\n",
        "event: response.function_call_arguments.delta\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":2,\"delta\":\"{\\\"q\\\":\\\"*.wit\\\"}\"}\n\n",
        "event: response.output_item.done\n",
        "data: {\"type\":\"response.output_item.done\",\"output_index\":1,\"item\":{\"type\":\"function_call\",\"call_id\":\"fc_1\",\"name\":\"read_file\"}}\n\n",
        "event: response.output_item.done\n",
        "data: {\"type\":\"response.output_item.done\",\"output_index\":2,\"item\":{\"type\":\"function_call\",\"call_id\":\"fc_2\",\"name\":\"find_file\"}}\n\n",
        "event: response.completed\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_77\",\"model\":\"codex-user\",\"usage\":{\"input_tokens\":31,\"output_tokens\":19,\"input_tokens_details\":{\"cached_tokens\":8}}}}\n\n",
    );

    let turn = assert_every_byte_cut(WireFormat::OpenAiResponses, stream.as_bytes());
    assert_eq!(turn.id, "resp_77");
    assert_eq!(turn.model, "codex-user");
    assert_eq!(turn.stop_reason, StopReason::ToolUse);
    assert_eq!(turn.thinking(), "Inspecting.");
    assert_eq!(turn.text(), "Checking!");
    assert_eq!((turn.usage.input_tokens, turn.usage.output_tokens, turn.usage.cache_read_input_tokens), (31, 19, 8));
    let calls: Vec<_> = turn.tool_calls().collect();
    assert_eq!(calls.len(), 2);
    assert_eq!((calls[0].0, calls[0].1, calls[0].2.get("p").and_then(JsonValue::as_str)), ("fc_1", "read_file", Some("main.rs")));
    assert_eq!((calls[1].0, calls[1].1, calls[1].2.get("q").and_then(JsonValue::as_str)), ("fc_2", "find_file", Some("*.wit")));
}

#[test]
fn gemini_stream_cut_at_every_byte_and_parallel_tools() {
    let stream = concat!(
        "data: {\"responseId\":\"gem_1\",\"modelVersion\":\"gemini-custom\",\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"thought\":true,\"text\":\"Thinking...\"},{\"text\":\"Привет! \"}]}}]}\r\n\r\n",
        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"functionCall\":{\"id\":\"gcall_1\",\"name\":\"read_file\",\"args\":{\"path\":\"Cargo.toml\"}}},{\"functionCall\":{\"name\":\"list_dir\",\"args\":{\"dir\":\".\"}}}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":25,\"candidatesTokenCount\":14,\"cachedContentTokenCount\":5}}\r\n\r\n",
    );

    let turn = assert_every_byte_cut(WireFormat::Gemini, stream.as_bytes());
    assert_eq!(turn.id, "gem_1");
    assert_eq!(turn.model, "gemini-custom");
    assert_eq!(turn.stop_reason, StopReason::ToolUse);
    assert_eq!(turn.thinking(), "Thinking...");
    assert_eq!(turn.text(), "Привет! ");
    assert_eq!((turn.usage.input_tokens, turn.usage.output_tokens, turn.usage.cache_read_input_tokens), (25, 14, 5));
    let calls: Vec<_> = turn.tool_calls().collect();
    assert_eq!(calls.len(), 2);
    assert_eq!((calls[0].0, calls[0].1, calls[0].2.get("path").and_then(JsonValue::as_str)), ("gcall_1", "read_file", Some("Cargo.toml")));
    assert_eq!((calls[1].0, calls[1].1, calls[1].2.get("dir").and_then(JsonValue::as_str)), ("call_1", "list_dir", Some(".")));
}

#[test]
fn parallel_tool_results_and_cache_control_encoded_for_all_four_formats() {
    let schema = LocalJson::parse_str("{\"type\":\"object\",\"properties\":{\"path\":{\"type\":\"string\"}},\"required\":[\"path\"]}").unwrap();
    let tool = ToolDefinition {
        name: "read_file".into(),
        description: "Reads a file".into(),
        input_schema: schema,
        strict: true,
        cache_control: Some(CacheControl::Ephemeral),
    };
    let assistant_turn = Message {
        role: Role::Assistant,
        content: vec![
            ContentBlock::text("Reading two files"),
            ContentBlock::tool_use("c1", "read_file", LocalJson::parse_str("{\"path\":\"a.rs\"}").unwrap()),
            ContentBlock::tool_use("c2", "read_file", LocalJson::parse_str("{\"path\":\"missing.rs\"}").unwrap()),
        ],
    };
    let tool_answer_turn = Message::tool_results(vec![
        ContentBlock::tool_result("c1", "fn main() {}", false),
        ContentBlock::tool_result("c2", "NotFound", true),
    ]);
    let mut req = Request::new("model-from-config", 1024, vec![
        Message { role: Role::User, content: vec![ContentBlock::text_cached("Check a.rs and missing.rs")] },
        assistant_turn,
        tool_answer_turn,
    ]);
    req.system.push(SystemBlock::cached("You are a MIND Core assistant."));
    req.tools.push(tool);

    let key = SecretKey::new("sk-test-secret-value-42").unwrap();

    // Anthropic: cache_control present, both tool_result blocks in one user message, second has is_error:true.
    let anth = WireFormat::AnthropicMessages.prepare_request("/v1/messages", ANTHROPIC_VERSION_2023_06_01, Some(&key), &req).unwrap();
    let anth_json = LocalJson::parse_str(&anth.body).unwrap();
    assert_eq!(anth_json.get("system").unwrap().as_array().unwrap()[0].get("cache_control").unwrap().get("type").and_then(JsonValue::as_str), Some("ephemeral"));
    assert_eq!(anth_json.get("tools").unwrap().as_array().unwrap()[0].get("strict").and_then(JsonValue::as_bool), Some(true));
    let anth_msgs = anth_json.get("messages").unwrap().as_array().unwrap();
    assert_eq!(anth_msgs.len(), 3);
    let results = anth_msgs[2].get("content").unwrap().as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].get("tool_use_id").and_then(JsonValue::as_str), Some("c1"));
    assert_eq!(results[1].get("is_error").and_then(JsonValue::as_bool), Some(true));

    // OpenAI Chat: parallel tool results expand to two `role: "tool"` messages; local keyless mode also works.
    let oai = WireFormat::OpenAiChat.prepare_request("/", OPENAI_CHAT_VERSION_V1, None, &req).unwrap();
    assert!(!oai.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
    let oai_json = LocalJson::parse_str(&oai.body).unwrap();
    let oai_msgs = oai_json.get("messages").unwrap().as_array().unwrap();
    assert_eq!(oai_msgs[0].get("role").and_then(JsonValue::as_str), Some("system"));
    assert_eq!(oai_msgs[3].get("role").and_then(JsonValue::as_str), Some("tool"));
    assert_eq!(oai_msgs[3].get("tool_call_id").and_then(JsonValue::as_str), Some("c1"));
    assert_eq!(oai_msgs[4].get("role").and_then(JsonValue::as_str), Some("tool"));
    assert_eq!(oai_msgs[4].get("tool_call_id").and_then(JsonValue::as_str), Some("c2"));
    assert!(oai_msgs[4].get("content").and_then(JsonValue::as_str).unwrap().starts_with("ERROR:"));

    // OpenAI Responses: function_call and function_call_output items.
    let resp = WireFormat::OpenAiResponses.prepare_request("/", OPENAI_RESPONSES_VERSION_V1, Some(&key), &req).unwrap();
    let resp_json = LocalJson::parse_str(&resp.body).unwrap();
    let items = resp_json.get("input").unwrap().as_array().unwrap();
    assert!(items.iter().any(|i| i.get("type").and_then(JsonValue::as_str) == Some("function_call") && i.get("call_id").and_then(JsonValue::as_str) == Some("c1")));
    assert!(items.iter().any(|i| i.get("type").and_then(JsonValue::as_str) == Some("function_call_output") && i.get("call_id").and_then(JsonValue::as_str) == Some("c2")));

    // Gemini: x-goog-api-key header, NEVER key in URL path; functionResponse resolves function name `read_file` from history.
    let gem = WireFormat::Gemini.prepare_request("/", GEMINI_VERSION_V1BETA, Some(&key), &req).unwrap();
    assert_eq!(gem.path, "/v1beta/models/model-from-config:streamGenerateContent?alt=sse");
    assert!(!gem.path.contains("sk-test"));
    let gem_json = LocalJson::parse_str(&gem.body).unwrap();
    let contents = gem_json.get("contents").unwrap().as_array().unwrap();
    let fn_parts = contents[2].get("parts").unwrap().as_array().unwrap();
    assert_eq!(fn_parts.len(), 2);
    assert_eq!(fn_parts[0].get("functionResponse").unwrap().get("name").and_then(JsonValue::as_str), Some("read_file"));
    assert_eq!(fn_parts[1].get("functionResponse").unwrap().get("response").unwrap().get("is_error").and_then(JsonValue::as_bool), Some(true));
}

#[test]
fn stop_reasons_max_tokens_pause_turn_refusal_and_stream_errors() {
    // Anthropic: max_tokens, pause_turn, refusal, SSE error event, and truncated stream.
    for (wire_reason, expected) in [
        ("max_tokens", StopReason::MaxTokens),
        ("pause_turn", StopReason::PauseTurn),
        ("refusal", StopReason::Refusal),
        ("end_turn", StopReason::EndTurn),
    ] {
        let s = format!(
            "event: message_start\ndata: {{\"type\":\"message_start\",\"message\":{{\"id\":\"m\",\"model\":\"x\",\"usage\":{{\"input_tokens\":1,\"output_tokens\":0}}}}}}\n\n\
             event: message_delta\ndata: {{\"type\":\"message_delta\",\"delta\":{{\"stop_reason\":\"{}\"}},\"usage\":{{\"output_tokens\":5}}}}\n\n\
             event: message_stop\ndata: {{\"type\":\"message_stop\"}}\n\n",
            wire_reason
        );
        let (turn, _) = decode_pieces(WireFormat::AnthropicMessages, &[s.as_bytes()], None).unwrap();
        assert_eq!(turn.stop_reason, expected);
    }

    // Truncated stream (connection closed before message_stop) must be refused, never treated as complete.
    let truncated = b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"model\":\"x\"}}\n\n\
                      event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"half\"}}\n\n";
    assert_eq!(decode_pieces(WireFormat::AnthropicMessages, &[truncated], None), Err(Error::IncompleteStream));

    // SSE error event mid-stream.
    let sse_err = b"event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
    assert_eq!(
        decode_pieces(WireFormat::AnthropicMessages, &[sse_err], None),
        Err(Error::StreamError { kind: "overloaded_error".into(), message: "Overloaded".into() })
    );

    // OpenAI Chat: length -> MaxTokens, content_filter & refusal delta -> Refusal.
    let oai_max = b"data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"cut\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
    assert_eq!(decode_pieces(WireFormat::OpenAiChat, &[oai_max], None).unwrap().0.stop_reason, StopReason::MaxTokens);

    let oai_refusal = b"data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"refusal\":\"Cannot comply.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let (turn, _) = decode_pieces(WireFormat::OpenAiChat, &[oai_refusal], None).unwrap();
    assert_eq!(turn.stop_reason, StopReason::Refusal);
    assert_eq!(turn.text(), "Cannot comply.");

    // OpenAI Responses: incomplete max_output_tokens -> MaxTokens.
    let resp_max = b"event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"r\",\"model\":\"m\"}}\n\n\
                     event: response.incomplete\ndata: {\"type\":\"response.incomplete\",\"response\":{\"incomplete_details\":{\"reason\":\"max_output_tokens\"}}}\n\n";
    assert_eq!(decode_pieces(WireFormat::OpenAiResponses, &[resp_max], None).unwrap().0.stop_reason, StopReason::MaxTokens);

    // Gemini: SAFETY -> Refusal, MAX_TOKENS -> MaxTokens.
    let gem_safety = b"data: {\"candidates\":[{\"finishReason\":\"SAFETY\"}]}\n\n";
    assert_eq!(decode_pieces(WireFormat::Gemini, &[gem_safety], None).unwrap().0.stop_reason, StopReason::Refusal);
    let gem_max = b"data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"x\"}]},\"finishReason\":\"MAX_TOKENS\"}]}\n\n";
    assert_eq!(decode_pieces(WireFormat::Gemini, &[gem_max], None).unwrap().0.stop_reason, StopReason::MaxTokens);
}

#[test]
fn http_error_classification_and_retry_after_over_connection() {
    assert_eq!(classify_http_status(429), HttpErrorClass::RateLimited);
    assert!(classify_http_status(429).is_retryable());
    assert_eq!(classify_http_status(529), HttpErrorClass::Overloaded);
    assert!(classify_http_status(529).is_retryable());
    assert_eq!(classify_http_status(503), HttpErrorClass::Overloaded);
    assert_eq!(classify_http_status(500), HttpErrorClass::Server);
    assert!(classify_http_status(502).is_retryable());
    assert_eq!(classify_http_status(400), HttpErrorClass::BadRequest);
    assert!(!classify_http_status(400).is_retryable());
    assert_eq!(classify_http_status(401), HttpErrorClass::Unauthorized);
    assert_eq!(classify_http_status(404), HttpErrorClass::NotFound);

    // Retry-After as delta-seconds and as HTTP-date relative to server Date.
    let head_secs = http::parse_head(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 17\r\nContent-Length: 0").unwrap();
    assert_eq!(retry_delay_secs(&head_secs, None), Some(17));

    let head_date = http::parse_head(
        b"HTTP/1.1 529 Overloaded\r\nDate: Wed, 21 Oct 2015 07:28:00 GMT\r\nRetry-After: Wed, 21 Oct 2015 07:28:45 GMT\r\nContent-Length: 0"
    ).unwrap();
    assert_eq!(retry_delay_secs(&head_date, None), Some(45));

    // Full stream_turn over Connection against 429, 529 and 400 responses, and a 200 chunked SSE response cut byte-by-byte.
    let key = SecretKey::new("sk-ant-top-secret-999").unwrap();
    let req = Request::new("claude-user-model", 256, vec![Message::user_text("ping")]);
    let url = Url::parse("https://api.anthropic.com/v1/messages").unwrap();

    let raw_429 = b"HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nRetry-After: 9\r\nContent-Length: 75\r\n\r\n\
                    {\"type\":\"error\",\"error\":{\"type\":\"rate_limit_error\",\"message\":\"Slow down\"}} ";
    let mut conn = Connection::new(ScriptedTransport::new(&raw_429[..raw_429.len() - 1], 3));
    let err = stream_turn(&mut conn, &url, WireFormat::AnthropicMessages, ANTHROPIC_VERSION_2023_06_01, Some(&key), &req, &mut HttpLocal, &mut LocalJson::new(), None, &mut |_| {}).unwrap_err();
    match err {
        Error::Api(api) => {
            assert_eq!(api.status, 429);
            assert_eq!(api.class, HttpErrorClass::RateLimited);
            assert_eq!(api.retry_after_secs, Some(9));
            assert_eq!(api.kind, "rate_limit_error");
            assert_eq!(api.message, "Slow down");
        }
        other => panic!("expected ApiError, got {:?}", other),
    }

    let sse_body = b"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m1\",\"model\":\"claude-user-model\",\"usage\":{\"input_tokens\":4,\"output_tokens\":0}}}\n\n\
                     event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
                     event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"pong\"}}\n\n\
                     event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
                     event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":1}}\n\n\
                     event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    let http_200 = [
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n", sse_body.len()).as_bytes(),
        sse_body,
    ].concat();
    let mut conn = Connection::new(ScriptedTransport::new(&http_200, 1));
    let mut deltas = String::new();
    let turn = stream_turn(
        &mut conn,
        &url,
        WireFormat::AnthropicMessages,
        ANTHROPIC_VERSION_2023_06_01,
        Some(&key),
        &req,
        &mut HttpLocal,
        &mut LocalJson::new(),
        None,
        &mut |ev| if let StreamEvent::TextDelta(t) = ev { deltas.push_str(&t); },
    ).unwrap();
    assert_eq!(deltas, "pong");
    assert_eq!(turn.text(), "pong");
    assert_eq!(turn.stop_reason, StopReason::EndTurn);
}

#[test]
fn constitution_guards_pinned_version_no_hardcoded_model_and_secret_non_leakage() {
    let raw_secret = "sk-live-ULTRA-SECRET-KEY-739182";
    let key = SecretKey::new(raw_secret).unwrap();

    // Debug on SecretKey and PreparedRequest must never leak the raw key (MC-10.3, MC-11.9).
    let dbg_key = format!("{:?}", key);
    assert!(!dbg_key.contains(raw_secret) && dbg_key.contains("REDACTED"), "{}", dbg_key);

    // Header-injection or whitespace keys refused.
    assert!(SecretKey::new("").is_err());
    assert!(SecretKey::new("sk-bad\r\nX-Injected: 1").is_err());
    assert!(SecretKey::new("sk with space").is_err());

    // Empty model name is refused (no model is hardcoded).
    let empty_model = Request::new("   ", 128, vec![Message::user_text("hi")]);
    assert_eq!(
        WireFormat::AnthropicMessages.prepare_request("/v1/messages", ANTHROPIC_VERSION_2023_06_01, Some(&key), &empty_model).unwrap_err(),
        Error::MissingModel
    );

    // Unknown API version is refused explicitly naming (MC-12.4).
    let req = Request::new("user-model", 128, vec![Message::user_text("hi")]);
    let ver_err = WireFormat::AnthropicMessages.prepare_request("/v1/messages", "2020-01-01", Some(&key), &req).unwrap_err();
    let ver_msg = format!("{}", ver_err);
    assert!(ver_msg.contains("(MC-12.4)") && ver_msg.contains("2020-01-01"), "{}", ver_msg);

    // PreparedRequest Debug must not contain the key either.
    let prep = WireFormat::AnthropicMessages.prepare_request("/v1/messages", ANTHROPIC_VERSION_2023_06_01, Some(&key), &req).unwrap();
    assert!(!format!("{:?}", prep).contains(raw_secret));

    // Even if a faulty upstream server echoes the raw API key inside an HTTP 401 body or SSE error event,
    // `libmind::llm` scrubs it out before returning Error!
    let echoed_body = format!("{{\"error\":{{\"type\":\"authentication_error\",\"message\":\"Invalid API key provided: {}\"}}}}", raw_secret);
    let raw_401 = format!(
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        echoed_body.len(),
        echoed_body
    );
    let url = Url::parse("https://api.openai.com/v1/chat/completions").unwrap();
    let mut conn = Connection::new(ScriptedTransport::new(raw_401.as_bytes(), 64));
    let err = stream_turn(&mut conn, &url, WireFormat::OpenAiChat, OPENAI_CHAT_VERSION_V1, Some(&key), &req, &mut HttpLocal, &mut LocalJson::new(), None, &mut |_| {}).unwrap_err();
    let formatted_display = format!("{}", err);
    let formatted_debug = format!("{:?}", err);
    assert!(!formatted_display.contains(raw_secret), "leaked in Display: {}", formatted_display);
    assert!(!formatted_debug.contains(raw_secret), "leaked in Debug: {}", formatted_debug);
    assert!(formatted_display.contains("[REDACTED]"));

    let echoed_sse = format!("event: error\ndata: {{\"type\":\"error\",\"error\":{{\"type\":\"auth\",\"message\":\"bad key {}\"}}}}\n\n", raw_secret);
    let sse_err = decode_pieces(WireFormat::AnthropicMessages, &[echoed_sse.as_bytes()], Some(&key)).unwrap_err();
    assert!(!format!("{}", sse_err).contains(raw_secret));
    assert!(!format!("{:?}", sse_err).contains(raw_secret));
}

#[test]
fn json_value_writer_and_adapter_helpers() {
    assert_eq!(WireFormat::parse("anthropic"), Some(WireFormat::AnthropicMessages));
    assert_eq!(WireFormat::parse("openai-chat"), Some(WireFormat::OpenAiChat));
    assert_eq!(WireFormat::parse("openai-responses"), Some(WireFormat::OpenAiResponses));
    assert_eq!(WireFormat::parse("gemini"), Some(WireFormat::Gemini));
    assert_eq!(WireFormat::parse("unknown"), None);

    assert_eq!(AnthropicAdapter.format(), WireFormat::AnthropicMessages);
    assert_eq!(OpenAiChatAdapter.format(), WireFormat::OpenAiChat);
    assert_eq!(OpenAiResponsesAdapter.format(), WireFormat::OpenAiResponses);
    assert_eq!(GeminiAdapter.format(), WireFormat::Gemini);

    let key = SecretKey::new("sk-short").unwrap();
    assert!(!key.is_empty() && key.len() == 8);

    let mut w = JsonWriter::new();
    w.begin_object().key("offset").int(-42).field_str("note", "ok").end_object();
    let parsed = LocalJson::parse_str(&w.finish()).unwrap();
    assert_eq!(parsed.get("offset").and_then(JsonValue::as_i64), Some(-42));
    assert_eq!(parsed.as_object().unwrap().len(), 2);

    let sys = SystemBlock::new("plain system");
    assert_eq!(sys.cache_control, None);
    let asst = Message::assistant_text("reply");
    assert_eq!(asst.role, Role::Assistant);

    let turn = TurnResponse {
        id: "t1".into(),
        model: "m1".into(),
        content: vec![ContentBlock::text("answer")],
        stop_reason: StopReason::EndTurn,
        usage: Usage::default(),
    };
    assert_eq!(turn.stop_reason.as_str(), "end_turn");
    assert_eq!(StopReason::StopSequence.as_str(), "stop_sequence");
    let msg = turn.into_assistant_message();
    assert_eq!(msg.role, Role::Assistant);

    let unavailable = Error::from(JsonParseError::ParserUnavailable);
    assert!(format!("{}", unavailable).contains("ParserUnavailable"));
}

#[test]
fn models_discovery_and_metadata_across_providers() {
    let key = SecretKey::new("sk-models-test-key").unwrap();

    // 1. Anthropic GET /v1/models and GET /v1/models/{id} (derived cleanly from /v1/messages).
    let anth_list_body = "{\"data\":[{\"id\":\"model-a\",\"display_name\":\"Model A\",\"max_input_tokens\":200000,\"max_tokens\":8192},{\"id\":\"model-b\",\"display_name\":\"Model B\"}]}";
    let anth_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", anth_list_body.len(), anth_list_body);
    let mut conn = Connection::new(ScriptedTransport::new(anth_resp.as_bytes(), 17));
    let url = Url::parse("https://api.anthropic.com/v1/messages").unwrap();
    let models = list_models(&mut conn, &url, WireFormat::AnthropicMessages, ANTHROPIC_VERSION_2023_06_01, Some(&key), &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    let sent = String::from_utf8(conn.transport().sent.clone()).unwrap();
    assert!(sent.starts_with("GET /v1/models HTTP/1.1\r\n"), "{}", sent);
    assert!(sent.contains("anthropic-version: 2023-06-01\r\n"));
    assert_eq!(
        models,
        vec![
            ModelInfo { id: "model-a".into(), display_name: Some("Model A".into()), context_window: Some(200_000), max_output_tokens: Some(8192) },
            ModelInfo { id: "model-b".into(), display_name: Some("Model B".into()), context_window: None, max_output_tokens: None },
        ]
    );

    let anth_one = "{\"id\":\"model-a\",\"display_name\":\"Model A\",\"max_input_tokens\":200000,\"max_tokens\":8192}";
    let anth_one_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", anth_one.len(), anth_one);
    let mut conn = Connection::new(ScriptedTransport::new(anth_one_resp.as_bytes(), 23));
    let one = get_model(&mut conn, &url, WireFormat::AnthropicMessages, ANTHROPIC_VERSION_2023_06_01, Some(&key), "model-a", &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    let sent_one = String::from_utf8(conn.transport().sent.clone()).unwrap();
    assert!(sent_one.starts_with("GET /v1/models/model-a HTTP/1.1\r\n"), "{}", sent_one);
    assert_eq!(one.context_window, Some(200_000));

    // Path traversal in model_id must be rejected before touching the transport.
    let mut conn = Connection::new(ScriptedTransport::new(b"", 64));
    assert!(matches!(
        get_model(&mut conn, &url, WireFormat::AnthropicMessages, ANTHROPIC_VERSION_2023_06_01, Some(&key), "../secret", &mut HttpLocal, &mut LocalJson::new(), None),
        Err(Error::InvalidRequest(_))
    ));

    // 2. OpenAI-compatible GET /v1/models without API key (e.g. local server) with subpath prefix `/proxy/v1/chat/completions`.
    let oai_body = "{\"object\":\"list\",\"data\":[{\"id\":\"local-coder:7b\",\"context_length\":32768,\"max_output_tokens\":4096}]}";
    let oai_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", oai_body.len(), oai_body);
    let mut conn = Connection::new(ScriptedTransport::new(oai_resp.as_bytes(), 31));
    let oai_url = Url::parse("https://llm.internal/proxy/v1/chat/completions").unwrap();
    let oai_models = list_models(&mut conn, &oai_url, WireFormat::OpenAiChat, OPENAI_CHAT_VERSION_V1, None, &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    let oai_sent = String::from_utf8(conn.transport().sent.clone()).unwrap();
    assert!(oai_sent.starts_with("GET /proxy/v1/models HTTP/1.1\r\n"), "{}", oai_sent);
    assert_eq!(oai_models[0].id, "local-coder:7b");
    assert_eq!(oai_models[0].context_window, Some(32_768));

    // 3. Gemini GET /v1beta/models (key in x-goog-api-key header, never in URL!).
    let gem_body = "{\"models\":[{\"name\":\"models/gem-pro-user\",\"displayName\":\"Gem Pro\",\"inputTokenLimit\":1048576,\"outputTokenLimit\":8192}]}";
    let gem_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", gem_body.len(), gem_body);
    let mut conn = Connection::new(ScriptedTransport::new(gem_resp.as_bytes(), 19));
    let gem_url = Url::parse("https://generativelanguage.googleapis.com").unwrap();
    let gem_models = list_models(&mut conn, &gem_url, WireFormat::Gemini, GEMINI_VERSION_V1BETA, Some(&key), &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    let gem_sent = String::from_utf8(conn.transport().sent.clone()).unwrap();
    assert!(gem_sent.starts_with("GET /v1beta/models HTTP/1.1\r\n"), "{}", gem_sent);
    assert!(!gem_sent.lines().next().unwrap().contains("sk-models-test-key"));
    assert_eq!(gem_models[0].id, "gem-pro-user");
    assert_eq!(gem_models[0].context_window, Some(1_048_576));
}

#[test]
fn preflight_token_counting_exact_vs_estimated() {
    let key = SecretKey::new("sk-count-test").unwrap();
    let mut req = Request::new("chosen-model", 1024, vec![Message::user_text("Count the tokens in Привет МИР!")]);
    req.system.push(SystemBlock::cached("Be concise."));

    // 1. Anthropic POST /v1/messages/count_tokens -> ProviderExact (omits stream and max_tokens).
    let anth_body = "{\"input_tokens\":47}";
    let anth_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", anth_body.len(), anth_body);
    let mut conn = Connection::new(ScriptedTransport::new(anth_resp.as_bytes(), 29));
    let url = Url::parse("https://api.anthropic.com/v1/messages").unwrap();
    let tc = count_tokens(&mut conn, &url, WireFormat::AnthropicMessages, ANTHROPIC_VERSION_2023_06_01, Some(&key), &req, &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    let sent = String::from_utf8(conn.transport().sent.clone()).unwrap();
    assert!(sent.starts_with("POST /v1/messages/count_tokens HTTP/1.1\r\n"), "{}", sent);
    assert!(!sent.contains("\"stream\""), "count_tokens must omit stream: {}", sent);
    assert!(!sent.contains("\"max_tokens\""), "count_tokens must omit max_tokens: {}", sent);
    assert_eq!(tc.input_tokens, 47);
    assert_eq!(tc.source, TokenCountSource::ProviderExact);
    assert!(tc.describe().contains("provider-exact"));

    // 2. Gemini POST /v1beta/models/{id}:countTokens -> ProviderExact.
    let gem_body = "{\"totalTokens\":53}";
    let gem_resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", gem_body.len(), gem_body);
    let mut conn = Connection::new(ScriptedTransport::new(gem_resp.as_bytes(), 29));
    let gem_url = Url::parse("https://generativelanguage.googleapis.com").unwrap();
    let gem_tc = count_tokens(&mut conn, &gem_url, WireFormat::Gemini, GEMINI_VERSION_V1BETA, Some(&key), &req, &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    let gem_sent = String::from_utf8(conn.transport().sent.clone()).unwrap();
    assert!(gem_sent.starts_with("POST /v1beta/models/chosen-model:countTokens HTTP/1.1\r\n"), "{}", gem_sent);
    assert_eq!(gem_tc.input_tokens, 53);
    assert_eq!(gem_tc.source, TokenCountSource::ProviderExact);

    // 3. OpenAI Chat & Responses -> Estimated fallback citing MC-12.3 (zero network write!).
    let mut conn = Connection::new(ScriptedTransport::new(b"", 64));
    let oai_url = Url::parse("https://api.openai.com/v1/chat/completions").unwrap();
    let est = count_tokens(&mut conn, &oai_url, WireFormat::OpenAiChat, OPENAI_CHAT_VERSION_V1, Some(&key), &req, &mut HttpLocal, &mut LocalJson::new(), None).unwrap();
    assert!(conn.transport().sent.clone().is_empty(), "OpenAI count_tokens fallback should not hit non-existent HTTP endpoint");
    assert_eq!(est.source, TokenCountSource::Estimated);
    assert_eq!(est, estimate_request_tokens(&req));
    assert!(est.input_tokens >= 15);
    assert!(est.describe().contains("MC-12.3"));
}

#[test]
fn local_nnd_bridge_status_models_and_honest_refusal() {
    assert_eq!(ProviderKind::parse("nnd"), Some(ProviderKind::Nnd));
    assert_eq!(ProviderKind::parse("anthropic"), Some(ProviderKind::Remote(WireFormat::AnthropicMessages)));
    assert_eq!(ProviderKind::Nnd.default_version(), NND_VERSION_1_0);
    assert!(ProviderKind::Nnd.check_version("1.0").is_ok());
    let bad_ver = ProviderKind::Nnd.check_version("2.0").unwrap_err();
    assert!(format!("{}", bad_ver).contains("(MC-12.4)"));

    struct MockNnd;
    impl NndBackend for MockNnd {
        fn status(&mut self) -> Result<NndServiceStatus, String> {
            Ok(NndServiceStatus {
                quota_bytes: 16 << 20,
                used_bytes: 128 * 1024,
                workers_active: 0,
                workers_max: 4,
                loaded_models: 1,
                active_sessions: 0,
                active_badges: 1,
            })
        }
        fn models_page(&mut self, start: u32) -> Result<Vec<NndLoadedModel>, String> {
            if start > 0 {
                return Ok(Vec::new());
            }
            Ok(vec![NndLoadedModel {
                id_hex: "ab".repeat(32),
                name: "conformance".into(),
                inputs: 3,
                outputs: 2,
                rows_max: 256,
                bytes: 4096,
                sessions: 0,
                licence: "Apache-2.0".into(),
            }])
        }
    }

    let (st, loaded) = inspect_nnd(&mut MockNnd).unwrap();
    assert_eq!(st.workers_max, 4);
    assert_eq!(loaded.len(), 1);
    let info = nnd_models_to_info(&loaded);
    assert_eq!(info[0].id, "conformance");
    assert!(info[0].display_name.as_deref().unwrap().contains("nrl.model/0 numeric graph"));
    assert_eq!(info[0].context_window, None);

    let refusal = honest_generative_refusal(&st, &loaded, "user-local-llm");
    assert!(refusal.contains("nrl.model/0"));
    assert!(refusal.contains("(MC-12.3)"), "{}", refusal);
}


