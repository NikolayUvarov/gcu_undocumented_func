//! Model Context Protocol (`MCP`) JSON-RPC 2.0 HTTPS client with stated per-server authority (`260-AGT-0006`).
//!
//! Each configured MCP server carries a user-stated authority mode (`read-only` or `mutating`) and human summary in
//! `agent.conf`. Calls run strictly over HTTPS (`BADGE_TLS_NO_DEVICE`, `MC-11.6`), parse HTTP heads and JSON-RPC
//! payloads through `SLOT_PARSE` (`MC-11.11`), check pinned MCP protocol versions (`MC-12.4`), scrub untrusted outputs
//! (`MC-11.5`), and integrate with `agent`'s permission policy, `dmesg` audit trail (`MC-10.3`), and effect journal
//! (`MC-6.10`).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::http::{Connection, Method, Parser as HttpParser, Source, Transport, Url};
use crate::http_coding;
use crate::llm::{JsonParser, JsonValue, JsonWriter, ToolDefinition};
use crate::webfetch;

/// Pinned MCP Streamable HTTP JSON-RPC protocol versions; other versions are refused explicitly (`MC-12.4`).
pub const MCP_VERSION_2025_03_26: &str = "2025-03-26";
pub const MCP_VERSION_2024_11_05: &str = "2024-11-05";
pub const MCP_SERVERS_MAX: usize = 16;
pub const MCP_TOOLS_PER_SERVER_MAX: usize = 32;
pub const MCP_BODY_MAX: u64 = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpAuthority {
    ReadOnly,
    Mutating,
}

impl McpAuthority {
    pub fn parse(word: &str) -> Option<Self> {
        if word.eq_ignore_ascii_case("read-only") || word.eq_ignore_ascii_case("readonly") {
            Some(Self::ReadOnly)
        } else if word.eq_ignore_ascii_case("mutating") || word.eq_ignore_ascii_case("read-write") {
            Some(Self::Mutating)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::Mutating => "mutating",
        }
    }

    #[allow(dead_code)]
    pub fn is_mutating(self) -> bool {
        self == Self::Mutating
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServerConfig {
    pub name: String,
    pub url: String,
    pub authority: McpAuthority,
    pub summary: String,
}

pub fn validate_mcp_server_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 24 {
        return Err("MCP SERVER NAME MUST BE 1..=24 CHARACTERS".into());
    }
    if name.contains("__") {
        return Err("MCP SERVER NAME MUST NOT CONTAIN '__'".into());
    }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err(format!("INVALID MCP SERVER NAME {:?} (USE A-Z, a-z, 0-9, _ OR -)", name));
    }
    Ok(())
}

pub fn validate_mcp_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("http://") {
        return Err(format!(
            "{}: PLAIN HTTP REFUSED FOR MCP SERVER; ONLY https:// IS PERMITTED (MC-11.6)",
            trimmed
        ));
    }
    let parsed = Url::parse(trimmed).map_err(|_| format!("{:?}: INVALID MCP https:// URL", trimmed))?;
    if !parsed.https {
        return Err(format!(
            "{}: PLAIN HTTP REFUSED FOR MCP SERVER; ONLY https:// IS PERMITTED (MC-11.6)",
            trimmed
        ));
    }
    if parsed.authority.contains('@') {
        return Err("URL USERINFO CREDENTIALS ARE REFUSED FOR MCP SERVERS".into());
    }
    if parsed.host.is_empty() || parsed.port == 0 {
        return Err(format!("{:?}: MISSING HOST OR PORT", trimmed));
    }
    Ok(trimmed.to_string())
}

impl McpServerConfig {
    pub fn new(name: &str, url: &str, authority: McpAuthority, summary: &str) -> Result<Self, String> {
        validate_mcp_server_name(name)?;
        let clean_url = validate_mcp_url(url)?;
        let clean_summary = summary.trim();
        if clean_summary.is_empty() || clean_summary.len() > 160 {
            return Err("MCP AUTHORITY SUMMARY MUST BE 1..=160 NON-EMPTY CHARACTERS".into());
        }
        if clean_summary.bytes().any(|b| b < 0x20 || b == 0x7F) {
            return Err("MCP AUTHORITY SUMMARY MUST NOT CONTAIN NEWLINES OR CONTROL BYTES".into());
        }
        Ok(Self {
            name: name.to_string(),
            url: clean_url,
            authority,
            summary: clean_summary.to_string(),
        })
    }

    /// Formats `mcp <name> <url> <read-only|mutating> "<summary>"` for `agent.conf`.
    pub fn encode_directive(&self) -> String {
        let mut quoted = String::with_capacity(self.summary.len() + 2);
        quoted.push('"');
        for ch in self.summary.chars() {
            if ch == '"' || ch == '\\' {
                quoted.push('\\');
            }
            quoted.push(ch);
        }
        quoted.push('"');
        format!("mcp {} {} {} {}", self.name, self.url, self.authority.as_str(), quoted)
    }
}

pub fn qualify_mcp_tool(server: &str, tool: &str) -> String {
    format!("mcp__{}__{}", server, tool)
}

#[allow(dead_code)]
pub fn parse_qualified_mcp_tool(qualified: &str) -> Option<(&str, &str)> {
    let rest = qualified.strip_prefix("mcp__")?;
    let (server, tool) = rest.split_once("__")?;
    if server.is_empty() || tool.is_empty() {
        return None;
    }
    Some((server, tool))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpDiscoveredTool {
    pub server_name: String,
    pub server_url: String,
    pub authority: McpAuthority,
    pub authority_summary: String,
    pub raw_tool_name: String,
    pub definition: ToolDefinition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpCallOutcome {
    pub content: String,
    pub is_error: bool,
}

fn check_mcp_version(ver: &str) -> Result<(), String> {
    if ver == MCP_VERSION_2025_03_26 || ver == MCP_VERSION_2024_11_05 {
        Ok(())
    } else {
        Err(format!(
            "MCP SERVER PROTOCOL VERSION {:?} REFUSED: EXPECTED {:?} OR {:?} (MC-12.4)",
            ver, MCP_VERSION_2025_03_26, MCP_VERSION_2024_11_05
        ))
    }
}

fn extract_sse_or_json_payload(raw: &[u8]) -> Result<&[u8], String> {
    let trimmed = {
        let mut s = raw;
        while let Some((&b, rest)) = s.split_first() {
            if b.is_ascii_whitespace() {
                s = rest;
            } else {
                break;
            }
        }
        s
    };
    if trimmed.starts_with(b"{") {
        return Ok(trimmed);
    }
    let text = core::str::from_utf8(trimmed).map_err(|_| String::from("MCP response is not valid UTF-8"))?;
    for line in text.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("data:") {
            let payload = rest.trim();
            if payload.starts_with('{') {
                return Ok(payload.as_bytes());
            }
        }
    }
    Err("MCP response contained neither JSON object nor SSE data frame".into())
}

fn post_jsonrpc<T: Transport>(
    connection: &mut Connection<T>,
    url: &Url<'_>,
    payload: &str,
    expect_reply: bool,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
) -> Result<Option<JsonValue>, String> {
    let headers = [
        ("content-type", "application/json"),
        ("accept", "application/json, text/event-stream"),
        ("accept-encoding", "gzip, deflate"),
        ("user-agent", "mind-agent/0.1"),
    ];
    let mut body_slice: &[u8] = payload.as_bytes();
    let len = body_slice.len() as u64;
    let mut resp = connection
        .request(
            Method::Post,
            url,
            &headers,
            Some((len, &mut body_slice as &mut dyn Source)),
            http_parser,
            true,
        )
        .map_err(|e| format!("MCP HTTP {:?} failed", e))?;
    let status = resp.head.status;
    let mut raw = Vec::new();
    http_coding::decode(&mut resp, MCP_BODY_MAX, &mut |piece| {
        raw.extend_from_slice(piece);
        true
    })
    .map_err(|e| format!("MCP HTTP body decode failed: {:?}", e))?;

    if !(200..300).contains(&status) {
        return Err(format!("MCP server returned HTTP {}", status));
    }
    if !expect_reply && raw.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(None);
    }
    if !expect_reply && matches!(status, 202 | 204) {
        return Ok(None);
    }
    let json_bytes = extract_sse_or_json_payload(&raw)?;
    let doc = json_parser
        .parse(json_bytes)
        .map_err(|e| format!("MCP JSON-RPC malformed: {:?}", e))?;
    if doc.get("jsonrpc").and_then(JsonValue::as_str) != Some("2.0") {
        return Err("MCP response missing \"jsonrpc\": \"2.0\"".into());
    }
    if let Some(err_obj) = doc.get("error") {
        let code = err_obj.get("code").and_then(JsonValue::as_i64).unwrap_or(-1);
        let msg = err_obj
            .get("message")
            .and_then(JsonValue::as_str)
            .unwrap_or("JSON-RPC error");
        return Err(format!("MCP JSON-RPC error ({}): {}", code, webfetch::scrub_untrusted_text(msg)));
    }
    Ok(Some(doc))
}

/// Runs MCP `initialize` + `notifications/initialized` handshake on `connection`, verifying `protocolVersion` (`MC-12.4`).
pub fn mcp_handshake<T: Transport>(
    connection: &mut Connection<T>,
    url: &Url<'_>,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
) -> Result<String, String> {
    let mut w = JsonWriter::new();
    w.begin_object()
        .field_str("jsonrpc", "2.0")
        .field_uint("id", 1)
        .field_str("method", "initialize")
        .key("params")
        .begin_object()
        .field_str("protocolVersion", MCP_VERSION_2025_03_26)
        .key("capabilities")
        .begin_object()
        .end_object()
        .key("clientInfo")
        .begin_object()
        .field_str("name", "mind-agent")
        .field_str("version", "0.1.0")
        .end_object()
        .end_object()
        .end_object();
    let init_body = w.finish();

    let doc = post_jsonrpc(connection, url, &init_body, true, http_parser, json_parser)?
        .ok_or_else(|| String::from("MCP initialize returned empty response"))?;
    let result = doc
        .get("result")
        .ok_or_else(|| String::from("MCP initialize response missing 'result'"))?;
    let negotiated = result
        .get("protocolVersion")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| String::from("MCP initialize result missing 'protocolVersion' (MC-12.4)"))?;
    check_mcp_version(negotiated)?;

    let mut nw = JsonWriter::new();
    nw.begin_object()
        .field_str("jsonrpc", "2.0")
        .field_str("method", "notifications/initialized")
        .end_object();
    let notif_body = nw.finish();
    let _ = post_jsonrpc(connection, url, &notif_body, false, http_parser, json_parser)?;
    Ok(negotiated.to_string())
}

/// Runs `initialize` + `notifications/initialized` + `tools/list` on an MCP server and returns qualified `mcp__<srv>__<tool>` definitions.
pub fn mcp_discover_tools<T: Transport>(
    connection: &mut Connection<T>,
    url: &Url<'_>,
    server: &McpServerConfig,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
) -> Result<Vec<McpDiscoveredTool>, String> {
    mcp_handshake(connection, url, http_parser, json_parser)?;

    let mut lw = JsonWriter::new();
    lw.begin_object()
        .field_str("jsonrpc", "2.0")
        .field_uint("id", 2)
        .field_str("method", "tools/list")
        .key("params")
        .begin_object()
        .end_object()
        .end_object();
    let list_body = lw.finish();
    let doc = post_jsonrpc(connection, url, &list_body, true, http_parser, json_parser)?
        .ok_or_else(|| String::from("MCP tools/list returned empty response"))?;
    let tools_arr = doc
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(JsonValue::as_array)
        .ok_or_else(|| String::from("MCP tools/list missing 'result.tools' array"))?;

    let default_schema = json_parser
        .parse(b"{\"type\":\"object\",\"properties\":{}}")
        .unwrap_or_else(|_| JsonValue::empty_object());

    let mut discovered = Vec::new();
    for item in tools_arr.iter().take(MCP_TOOLS_PER_SERVER_MAX) {
        let Some(raw_name) = item.get("name").and_then(JsonValue::as_str).map(str::trim) else {
            continue;
        };
        if raw_name.is_empty()
            || raw_name.len() > 48
            || !raw_name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            continue;
        }
        let raw_desc = item
            .get("description")
            .and_then(JsonValue::as_str)
            .map(webfetch::scrub_untrusted_text)
            .unwrap_or_default();
        let schema = item
            .get("inputSchema")
            .or_else(|| item.get("input_schema"))
            .cloned()
            .unwrap_or_else(|| default_schema.clone());
        let qualified = qualify_mcp_tool(&server.name, raw_name);
        let desc = if raw_desc.trim().is_empty() {
            format!(
                "[MCP {} ({}: {})] Remote MCP tool '{}'.",
                server.name,
                server.authority.as_str(),
                server.summary,
                raw_name
            )
        } else {
            format!(
                "[MCP {} ({}: {})] {}",
                server.name,
                server.authority.as_str(),
                server.summary,
                raw_desc.trim()
            )
        };
        discovered.push(McpDiscoveredTool {
            server_name: server.name.clone(),
            server_url: server.url.clone(),
            authority: server.authority,
            authority_summary: server.summary.clone(),
            raw_tool_name: raw_name.to_string(),
            definition: ToolDefinition {
                name: qualified,
                description: desc,
                input_schema: schema,
                strict: false,
                cache_control: None,
            },
        });
    }
    Ok(discovered)
}

/// Calls one MCP tool (`tools/call`), performing the `initialize` handshake first if `needs_handshake` is true, and
/// scrubbing the returned content strictly as untrusted tool data (`MC-11.5`).
pub fn mcp_call_tool<T: Transport>(
    connection: &mut Connection<T>,
    url: &Url<'_>,
    raw_tool_name: &str,
    arguments: &JsonValue,
    request_id: u64,
    needs_handshake: bool,
    max_output_bytes: usize,
    http_parser: &mut impl HttpParser,
    json_parser: &mut dyn JsonParser,
) -> Result<McpCallOutcome, String> {
    if needs_handshake {
        mcp_handshake(connection, url, http_parser, json_parser)?;
    }

    let mut cw = JsonWriter::new();
    cw.begin_object()
        .field_str("jsonrpc", "2.0")
        .field_uint("id", request_id.max(3))
        .field_str("method", "tools/call")
        .key("params")
        .begin_object()
        .field_str("name", raw_tool_name)
        .key("arguments")
        .value(arguments)
        .end_object()
        .end_object();
    let call_body = cw.finish();
    let doc = post_jsonrpc(connection, url, &call_body, true, http_parser, json_parser)?
        .ok_or_else(|| String::from("MCP tools/call returned empty response"))?;
    let result = doc
        .get("result")
        .ok_or_else(|| String::from("MCP tools/call response missing 'result'"))?;
    let is_error = result
        .get("isError")
        .or_else(|| result.get("is_error"))
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);

    let mut text_out = String::new();
    if let Some(arr) = result.get("content").and_then(JsonValue::as_array) {
        for part in arr {
            if let Some(t) = part.get("text").and_then(JsonValue::as_str) {
                if !text_out.is_empty() {
                    text_out.push('\n');
                }
                text_out.push_str(&webfetch::scrub_untrusted_text(t));
            } else {
                let raw = part.to_json_string();
                if !text_out.is_empty() {
                    text_out.push('\n');
                }
                text_out.push_str(&webfetch::scrub_untrusted_text(&raw));
            }
        }
    } else {
        text_out = webfetch::scrub_untrusted_text(&result.to_json_string());
    }

    if text_out.len() > max_output_bytes {
        let mut cut = max_output_bytes;
        while !text_out.is_char_boundary(cut) {
            cut -= 1;
        }
        text_out = format!(
            "{}\n...[truncated to {} of {} bytes]",
            &text_out[..cut],
            cut,
            text_out.len()
        );
    }
    if text_out.trim().is_empty() {
        text_out = String::from("(MCP tool returned empty output)");
    }

    Ok(McpCallOutcome {
        content: text_out,
        is_error,
    })
}
