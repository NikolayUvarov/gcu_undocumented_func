#!/usr/bin/env python3
"""HTTPS stand-in provider server for `libmind::llm`, `ask` and `agent` (260-AGT-0002), signed by the test suite's CA.

Speaks four streaming Server-Sent Events wire protocols over HTTP/1.1 + TLS:
- Anthropic Messages API: `POST /v1/messages` (`x-api-key`, pinned `anthropic-version`)
- OpenAI Chat Completions: `POST /v1/chat/completions` (`Authorization: Bearer`)
- OpenAI Responses API: `POST /v1/responses` (`Authorization: Bearer`)
- Google Gemini API: `POST /v1beta/models/<model>:streamGenerateContent?alt=sse` (`x-goog-api-key`)

Supports multi-chunk UTF-8 text streaming, thinking deltas, `429` + `Retry-After` rate-limit simulation, `refusal` /
`max_tokens` stop reasons, and multi-turn tool-call transcripts (`tool_use` -> `tool_result`, `function_call`,
`functionCall` -> `functionResponse`). Never logs raw authentication headers.
"""
import hashlib
import http.server
import json
import socketserver
import ssl
import threading


def _key_digest(raw):
    return hashlib.sha256(raw.encode("utf-8")).hexdigest() if raw else None


def _extract_last_user_text_anthropic(body):
    for msg in reversed(body.get("messages", [])):
        if msg.get("role") == "user":
            content = msg.get("content", [])
            if isinstance(content, str):
                return content
            texts = [b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text"]
            tool_results = [b for b in content if isinstance(b, dict) and b.get("type") == "tool_result"]
            if tool_results:
                joined = "; ".join(f"{r.get('tool_use_id')}={r.get('content')}" for r in tool_results)
                return f"[TOOL_RESULTS {joined}]"
            if texts:
                return "\n".join(texts)
    return ""


def _extract_last_user_text_openai_chat(body):
    msgs = body.get("messages", [])
    tool_msgs = []
    i = len(msgs) - 1
    while i >= 0 and msgs[i].get("role") == "tool":
        tool_msgs.append(f"{msgs[i].get('tool_call_id')}={msgs[i].get('content')}")
        i -= 1
    if tool_msgs:
        tool_msgs.reverse()
        return f"[TOOL_RESULTS {'; '.join(tool_msgs)}]"
    for msg in reversed(msgs):
        if msg.get("role") == "user":
            return msg.get("content", "") or ""
    return ""


def _extract_last_user_text_openai_responses(body):
    items = body.get("input", [])
    outputs = [f"{it.get('call_id')}={it.get('output')}" for it in items if it.get("type") == "function_call_output"]
    if outputs and items and items[-1].get("type") == "function_call_output":
        return f"[TOOL_RESULTS {'; '.join(outputs)}]"
    for it in reversed(items):
        if it.get("type") == "message" and it.get("role") == "user":
            parts = it.get("content", [])
            return "\n".join(p.get("text", "") for p in parts if isinstance(p, dict))
    return ""


def _extract_last_user_text_gemini(body):
    for content in reversed(body.get("contents", [])):
        if content.get("role") == "user":
            parts = content.get("parts", [])
            fn_resps = [p["functionResponse"] for p in parts if "functionResponse" in p]
            if fn_resps:
                joined = "; ".join(f"{r.get('name')}={r.get('response', {}).get('result', '')}" for r in fn_resps)
                return f"[TOOL_RESULTS {joined}]"
            texts = [p.get("text", "") for p in parts if "text" in p]
            if texts:
                return "\n".join(texts)
    return ""


class _ThreadingTlsServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


class LlmHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def _read_body(self):
        if self.headers.get("Transfer-Encoding", "").lower() == "chunked":
            data = b""
            while True:
                size = int(self.rfile.readline().split(b";")[0], 16)
                if size == 0:
                    while self.rfile.readline() not in (b"\r\n", b"\n", b""):
                        pass
                    return data
                data += self.rfile.read(size)
                self.rfile.readline()
        length = int(self.headers.get("Content-Length", "0"))
        return self.rfile.read(length) if length > 0 else b""

    def _send_json(self, status, payload, extra_headers=()):
        raw = json.dumps(payload, separators=(",", ":")).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        for k, v in extra_headers:
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)
        self.wfile.flush()

    def _stream_sse_chunks(self, frames):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        raw = b"".join(frames)
        # Split across small prime-sized chunks so UTF-8 characters and SSE lines cross chunk boundaries.
        at, step = 0, 13
        while at < len(raw):
            piece = raw[at:at + step]
            self.wfile.write(b"%x\r\n%s\r\n" % (len(piece), piece))
            self.wfile.flush()
            at += len(piece)
            step = (step * 5 % 61) + 7
        self.wfile.write(b"0\r\n\r\n")
        self.wfile.flush()

    def _check_key(self, provided_key):
        expected = self.server.expected_keys
        if not expected:
            return True
        return provided_key in expected

    def _maybe_rate_limit(self, prompt):
        if "[RATE_LIMIT_ONCE]" in prompt:
            with self.server.lock:
                count = self.server.rate_limit_hits.get(prompt, 0)
                self.server.rate_limit_hits[prompt] = count + 1
            if count == 0:
                self._send_json(
                    429,
                    {"error": {"type": "rate_limit_error", "message": "Rate limit reached; retry shortly"}},
                    extra_headers=[("Retry-After", "1")],
                )
                return True
        return False

    def do_POST(self):
        raw = self._read_body()
        try:
            body = json.loads(raw.decode("utf-8"))
        except Exception:
            self._send_json(400, {"error": {"type": "invalid_request_error", "message": "Malformed JSON"}})
            return

        # Record request metadata with key SHA-256 digest only (never store raw secret strings).
        auth_bearer = self.headers.get("Authorization", "")
        bearer_key = auth_bearer[7:] if auth_bearer.startswith("Bearer ") else None
        key_used = self.headers.get("x-api-key") or self.headers.get("x-goog-api-key") or bearer_key
        record = {
            "path": self.path,
            "anthropic_version": self.headers.get("anthropic-version"),
            "has_x_api_key": "x-api-key" in self.headers,
            "has_bearer": bearer_key is not None,
            "has_goog_key": "x-goog-api-key" in self.headers,
            "key_sha256": _key_digest(key_used),
            "body": body,
        }
        with self.server.lock:
            self.server.requests.append(record)

        path_only, _, query = self.path.partition("?")
        if path_only == "/v1/messages":
            self._handle_anthropic(body, key_used)
        elif path_only == "/v1/chat/completions":
            self._handle_openai_chat(body, bearer_key)
        elif path_only == "/v1/responses":
            self._handle_openai_responses(body, bearer_key)
        elif ":streamGenerateContent" in path_only and "alt=sse" in query:
            self._handle_gemini(path_only, body, self.headers.get("x-goog-api-key"))
        else:
            self._send_json(404, {"error": {"type": "not_found", "message": f"Unknown endpoint {self.path}"}})

    def _handle_anthropic(self, body, api_key):
        if not self._check_key(api_key):
            self._send_json(401, {"error": {"type": "authentication_error", "message": "Invalid x-api-key"}})
            return
        if self.headers.get("anthropic-version") != "2023-06-01":
            self._send_json(400, {"error": {"type": "invalid_request_error", "message": "Unsupported anthropic-version"}})
            return
        model = body.get("model", "")
        if not model:
            self._send_json(400, {"error": {"type": "invalid_request_error", "message": "Missing model"}})
            return
        prompt = _extract_last_user_text_anthropic(body)
        if self._maybe_rate_limit(prompt):
            return

        if "[REFUSE]" in prompt:
            frames = [
                f'event: message_start\ndata: {json.dumps({"type":"message_start","message":{"id":"msg_ref","model":model,"usage":{"input_tokens":10,"output_tokens":0}}})}\n\n'.encode(),
                b'event: content_block_start\ndata: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}\n\n',
                b'event: content_block_delta\ndata: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Refused by policy."}}\n\n',
                b'event: content_block_stop\ndata: {"type":"content_block_stop","index":0}\n\n',
                b'event: message_delta\ndata: {"type":"message_delta","delta":{"stop_reason":"refusal"},"usage":{"output_tokens":4}}\n\n',
                b'event: message_stop\ndata: {"type":"message_stop"}\n\n',
            ]
            self._stream_sse_chunks(frames)
            return

        if body.get("tools") and "[CALL_TOOL]" in prompt and not prompt.startswith("[TOOL_RESULTS"):
            tool_name = body["tools"][0]["name"]
            frames = [
                f'event: message_start\ndata: {json.dumps({"type":"message_start","message":{"id":"msg_tool","model":model,"usage":{"input_tokens":20,"output_tokens":0}}})}\n\n'.encode(),
                f'event: content_block_start\ndata: {json.dumps({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_stub_1","name":tool_name,"input":{}}})}\n\n'.encode(),
                b'event: content_block_delta\ndata: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\\"path\\":\\"notes.txt\\"}"}}\n\n',
                b'event: content_block_stop\ndata: {"type":"content_block_stop","index":0}\n\n',
                b'event: message_delta\ndata: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":12}}\n\n',
                b'event: message_stop\ndata: {"type":"message_stop"}\n\n',
            ]
            self._stream_sse_chunks(frames)
            return

        reply = f"Anthropic[{model}]: ответ на «{prompt}»"
        mid = len(reply) // 2
        frames = [
            f'event: message_start\ndata: {json.dumps({"type":"message_start","message":{"id":"msg_stub_1","model":model,"usage":{"input_tokens":15,"output_tokens":0,"cache_read_input_tokens":4}}})}\n\n'.encode(),
            b'event: ping\ndata: {"type":"ping"}\n\n',
            b'event: content_block_start\ndata: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}\n\n',
            b'event: content_block_delta\ndata: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"pondering"}}\n\n',
            b'event: content_block_stop\ndata: {"type":"content_block_stop","index":0}\n\n',
            b'event: content_block_start\ndata: {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}\n\n',
            f'event: content_block_delta\ndata: {json.dumps({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":reply[:mid]}})}\n\n'.encode(),
            f'event: content_block_delta\ndata: {json.dumps({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":reply[mid:]}})}\n\n'.encode(),
            b'event: content_block_stop\ndata: {"type":"content_block_stop","index":1}\n\n',
            b'event: message_delta\ndata: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":9}}\n\n',
            b'event: message_stop\ndata: {"type":"message_stop"}\n\n',
        ]
        self._stream_sse_chunks(frames)

    def _handle_openai_chat(self, body, api_key):
        if not self._check_key(api_key):
            self._send_json(401, {"error": {"type": "invalid_api_key", "message": "Invalid Bearer token"}})
            return
        model = body.get("model", "")
        if not model:
            self._send_json(400, {"error": {"type": "invalid_request_error", "message": "Missing model"}})
            return
        prompt = _extract_last_user_text_openai_chat(body)
        if self._maybe_rate_limit(prompt):
            return

        if body.get("tools") and "[CALL_TOOL]" in prompt and not prompt.startswith("[TOOL_RESULTS"):
            tool_name = body["tools"][0]["function"]["name"]
            arg_head = '{"path":'
            arg_tail = '"notes.txt"}'
            frames = [
                f'data: {json.dumps({"id":"chat_t1","model":model,"choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_stub_1","type":"function","function":{"name":tool_name,"arguments":arg_head}}]}}]})}\n\n'.encode(),
                f'data: {json.dumps({"id":"chat_t1","model":model,"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":arg_tail}}]},"finish_reason":"tool_calls"}]})}\n\n'.encode(),
                f'data: {json.dumps({"id":"chat_t1","model":model,"choices":[],"usage":{"prompt_tokens":19,"completion_tokens":11}})}\n\n'.encode(),
                b"data: [DONE]\n\n",
            ]
            self._stream_sse_chunks(frames)
            return

        reply = f"OpenAIChat[{model}]: {prompt}"
        mid = len(reply) // 2
        frames = [
            f'data: {json.dumps({"id":"chat_1","model":model,"choices":[{"index":0,"delta":{"role":"assistant","content":reply[:mid]}}]})}\n\n'.encode(),
            f'data: {json.dumps({"id":"chat_1","model":model,"choices":[{"index":0,"delta":{"content":reply[mid:]},"finish_reason":"stop"}]})}\n\n'.encode(),
            f'data: {json.dumps({"id":"chat_1","model":model,"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":7,"prompt_tokens_details":{"cached_tokens":2}}})}\n\n'.encode(),
            b"data: [DONE]\n\n",
        ]
        self._stream_sse_chunks(frames)

    def _handle_openai_responses(self, body, api_key):
        if not self._check_key(api_key):
            self._send_json(401, {"error": {"code": "invalid_api_key", "message": "Invalid Bearer token"}})
            return
        model = body.get("model", "")
        if not model:
            self._send_json(400, {"error": {"code": "invalid_request", "message": "Missing model"}})
            return
        prompt = _extract_last_user_text_openai_responses(body)
        if self._maybe_rate_limit(prompt):
            return

        reply = f"Responses[{model}]: {prompt}"
        mid = len(reply) // 2
        frames = [
            f'event: response.created\ndata: {json.dumps({"type":"response.created","response":{"id":"resp_1","model":model}})}\n\n'.encode(),
            f'event: response.output_text.delta\ndata: {json.dumps({"type":"response.output_text.delta","delta":reply[:mid]})}\n\n'.encode(),
            f'event: response.output_text.delta\ndata: {json.dumps({"type":"response.output_text.delta","delta":reply[mid:]})}\n\n'.encode(),
            f'event: response.completed\ndata: {json.dumps({"type":"response.completed","response":{"id":"resp_1","model":model,"usage":{"input_tokens":14,"output_tokens":6}}})}\n\n'.encode(),
        ]
        self._stream_sse_chunks(frames)

    def _handle_gemini(self, path_only, body, api_key):
        if not self._check_key(api_key):
            self._send_json(403, {"error": {"status": "PERMISSION_DENIED", "message": "Invalid x-goog-api-key"}})
            return
        # Extract model name between `/models/` and `:streamGenerateContent`.
        model = path_only.split("/models/", 1)[-1].split(":streamGenerateContent", 1)[0]
        prompt = _extract_last_user_text_gemini(body)
        if self._maybe_rate_limit(prompt):
            return

        reply = f"Gemini[{model}]: {prompt}"
        mid = len(reply) // 2
        frames = [
            f'data: {json.dumps({"responseId":"gem_stub_1","modelVersion":model,"candidates":[{"content":{"role":"model","parts":[{"text":reply[:mid]}]}}]})}\r\n\r\n'.encode(),
            f'data: {json.dumps({"candidates":[{"content":{"role":"model","parts":[{"text":reply[mid:]}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":11,"candidatesTokenCount":5}})}\r\n\r\n'.encode(),
        ]
        self._stream_sse_chunks(frames)


def serve(certificate, key, expected_keys=None):
    """Starts an HTTPS stand-in LLM server on 127.0.0.1:0; returns the server object (`server.requests` holds metadata)."""
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, key)
    server = _ThreadingTlsServer(("127.0.0.1", 0), LlmHandler)
    server.expected_keys = set(expected_keys) if expected_keys else set()
    server.requests = []
    server.rate_limit_hits = {}
    server.lock = threading.Lock()
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server
