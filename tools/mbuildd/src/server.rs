//! TLS 1.3 + HTTP/1.1 listener for `tools/mbuildd` (`650-DEV-0014`):
//! - Authenticated `POST /mbuild/1/submit` and `GET /mbuild/1/jobs/<id>` (never logging secret tokens, `MC-10.3`);
//! - Explicit protocol transition refusal for any non-`1` `/mbuild/<version>/...` route (`MC-12.4`);
//! - Standard `351` HTTPS release layout (`/keys/...`, `/channels/...`, `/timestamps/...`, `/recovery/...`,
//!   `/releases/...`, `/blobs/...`, plus `/updates/...`) with HTTP `Range` support for MIND Core's unmodified `updater`.

use crate::auth::{AuthToken, AUTH_HEADER};
use crate::builder::BuildEngine;
use crate::http::{reason, Conn, ReadError, Request, Response};
use crate::protocol::{
    check_route_version, error_json, parse_submit_request, validate_job_id, JOBS_PREFIX, SUBMIT_PATH,
};
use httpd::layout::{self, Kind};
use httpd::range::{self, Asked};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

#[derive(Clone)]
pub struct ServerOptions {
    pub connections: usize,
    pub per_client: usize,
    pub timeout: Duration,
    pub requests_per_connection: usize,
    pub tls: Option<Arc<httpd::tls::Reloading>>,
    pub token: AuthToken,
    pub releases_dir: PathBuf,
    pub quiet: bool,
}

#[derive(Default)]
struct ConnCounts {
    all: usize,
    by_ip: HashMap<IpAddr, usize>,
}

pub fn serve(listener: TcpListener, engine: Arc<BuildEngine>, mut opts: ServerOptions) -> io::Result<()> {
    opts.releases_dir = std::fs::canonicalize(&opts.releases_dir)?;
    let counts = Arc::new(Mutex::new(ConnCounts::default()));
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        let Ok(peer) = stream.peer_addr() else { continue };
        let ip = peer.ip();
        let admitted = {
            let mut c = counts.lock().unwrap();
            let mine = c.by_ip.get(&ip).copied().unwrap_or(0);
            if c.all >= opts.connections || mine >= opts.per_client {
                false
            } else {
                c.all += 1;
                *c.by_ip.entry(ip).or_default() += 1;
                true
            }
        };
        if !admitted {
            let mut stream = stream;
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            if opts.tls.is_none() {
                let _ = stream.write_all(
                    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
            continue;
        }
        let (eng, cnt, opt) = (engine.clone(), counts.clone(), opts.clone());
        std::thread::spawn(move || {
            handle_connection(stream, ip, &eng, &opt);
            let mut c = cnt.lock().unwrap();
            c.all = c.all.saturating_sub(1);
            if let Some(n) = c.by_ip.get_mut(&ip) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    c.by_ip.remove(&ip);
                }
            }
        });
    }
    Ok(())
}

fn handle_connection(stream: TcpStream, ip: IpAddr, engine: &Arc<BuildEngine>, opts: &ServerOptions) {
    let _ = stream.set_read_timeout(Some(opts.timeout));
    let _ = stream.set_write_timeout(Some(opts.timeout));
    let _ = stream.set_nodelay(true);
    match &opts.tls {
        Some(tls) => {
            let Ok(session) = rustls::ServerConnection::new(tls.config()) else {
                return;
            };
            let mut tls_stream = rustls::StreamOwned::new(session, stream);
            serve_requests(&mut tls_stream, ip, engine, opts);
            tls_stream.finish();
        }
        None => {
            let mut plain = stream;
            serve_requests(&mut plain, ip, engine, opts);
            plain.finish();
        }
    }
}

trait Socket: Read + Write {
    fn finish(&mut self);
}

impl Socket for TcpStream {
    fn finish(&mut self) {
        let _ = self.shutdown(std::net::Shutdown::Write);
        let _ = self.set_read_timeout(Some(Duration::from_millis(200)));
    }
}

impl Socket for rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
    fn finish(&mut self) {
        self.conn.send_close_notify();
        let _ = self.flush();
        let _ = self.sock.shutdown(std::net::Shutdown::Write);
        let _ = self.sock.set_read_timeout(Some(Duration::from_millis(200)));
    }
}

fn serve_requests<S: Socket>(
    stream: &mut S,
    ip: IpAddr,
    engine: &Arc<BuildEngine>,
    opts: &ServerOptions,
) {
    let mut conn = Conn::new(stream);
    for _ in 0..opts.requests_per_connection {
        let req = match conn.read_request() {
            Ok(r) => r,
            Err(ReadError::Bad(status, why)) => {
                let _ = conn.write_response(&Response::json(status, error_json("bad_request", &why)), true);
                conn.stream.finish();
                linger(&mut conn.stream);
                return;
            }
            Err(_) => return,
        };

        // 1. Check `/mbuild/...` routes (including explicit MC-12.4 version transition refusal).
        if req.path.starts_with("/mbuild/") || req.path == "/mbuild" {
            let resp = dispatch_mbuild_api(&req, ip, engine, opts);
            let should_close = req.close || resp.status >= 400;
            if conn.write_response(&resp, should_close).is_err() || should_close {
                conn.stream.finish();
                if resp.status >= 400 {
                    linger(&mut conn.stream);
                }
                return;
            }
            continue;
        }

        // 2. Serve standard `351` release layout (`/keys/...`, `/channels/...`, `/timestamps/...`, `/recovery/...`,
        //    `/releases/...`, `/blobs/...`, or `/updates/...`).
        match serve_update_tree(&opts.releases_dir, &mut conn.stream, &req) {
            Ok(true) if !req.close => continue,
            Ok(_) => return,
            Err(_) => return,
        }
    }
}

fn dispatch_mbuild_api(
    req: &Request,
    ip: IpAddr,
    engine: &Arc<BuildEngine>,
    opts: &ServerOptions,
) -> Response {
    if let Some((status, code, detail)) = check_route_version(&req.path) {
        if !opts.quiet {
            eprintln!("MBUILDD: REFUSED {ip} {} {}: {detail}", req.method, req.path);
        }
        return Response::json(status, error_json(code, &detail));
    }
    if req.path == "/mbuild" {
        let detail = "protocol version is required: use /mbuild/1/submit or /mbuild/1/jobs/<id> (MC-12.4)";
        return Response::json(400, error_json("unsupported_version", detail));
    }

    // Authenticate every `/mbuild/1/...` call in constant time; NEVER log the header value (`MC-10.3`).
    if let Err(why) = opts.token.verify_header(req.header(AUTH_HEADER), &req.method, &req.path, &req.body) {
        if !opts.quiet {
            eprintln!("MBUILDD: AUTH REFUSED {ip} {} {}: {why} (MC-10.3)", req.method, req.path);
        }
        return Response::json(401, error_json("unauthorized", why));
    }

    if req.path == SUBMIT_PATH {
        if req.method != "POST" {
            return Response::json(405, error_json("method_not_allowed", "POST required for /mbuild/1/submit"));
        }
        let parsed = match parse_submit_request(&req.body) {
            Ok(p) => p,
            Err((status, code, detail)) => {
                if !opts.quiet {
                    eprintln!("MBUILDD: SUBMIT REFUSED {ip}: {code}: {detail}");
                }
                return Response::json(status, error_json(code, &detail));
            }
        };
        match engine.enqueue(parsed) {
            Ok(job) => {
                if !opts.quiet {
                    eprintln!(
                        "MBUILDD: ACCEPTED {} FROM {ip}: base={} arch={} changes={} ({} bytes)",
                        job.job_id, job.base_commit, job.arch, job.patch_files, job.patch_bytes
                    );
                }
                Response::json(202, job.to_json())
            }
            Err((status, code, detail)) => Response::json(status, error_json(code, &detail)),
        }
    } else if let Some(job_id) = req.path.strip_prefix(JOBS_PREFIX) {
        if req.method != "GET" {
            return Response::json(405, error_json("method_not_allowed", "GET required for /mbuild/1/jobs/<id>"));
        }
        if !validate_job_id(job_id) {
            return Response::json(400, error_json("invalid_job_id", "malformed job id (MC-11.5)"));
        }
        match engine.get_job(job_id) {
            Some(job) => Response::json(200, job.to_json()),
            None => Response::json(404, error_json("not_found", "no such build job")),
        }
    } else {
        Response::json(404, error_json("not_found", "unknown /mbuild/1 route"))
    }
}

fn serve_update_tree<W: Write>(releases_root: &Path, out: &mut W, req: &Request) -> io::Result<bool> {
    if req.method != "GET" && req.method != "HEAD" {
        write_plain_refusal(out, 405, "the release tree is read with GET or HEAD")?;
        return Ok(false);
    }
    let stripped = req.path.strip_prefix("/updates").unwrap_or(req.path.as_str());
    let target = if req.query.is_empty() {
        stripped.to_string()
    } else {
        format!("{stripped}?{}", req.query)
    };
    let (relative, kind) = match layout::resolve(&target) {
        Ok(found) => found,
        Err(why) => {
            write_plain_refusal(out, why.status(), why.text())?;
            return Ok(false);
        }
    };
    let (file, meta) = match layout::open(releases_root, &relative) {
        Ok(opened) => opened,
        Err(why) => {
            write_plain_refusal(out, why.status(), why.text())?;
            return Ok(false);
        }
    };
    let len = meta.len();
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let names: Vec<&str> = relative.split('/').collect();
    let tag = match kind {
        Kind::Blob => format!("\"{}\"", names.last().unwrap_or(&"")),
        _ => format!("\"{:x}-{:x}{:08x}\"", len, meta.mtime(), meta.mtime_nsec()),
    };
    let cache = if kind == Kind::Channel {
        "no-cache"
    } else {
        "public, max-age=31536000, immutable"
    };
    let keep = if req.close { "close" } else { "keep-alive" };
    let mut head = format!(
        "Date: {}\r\nServer: mbuildd\r\nAccept-Ranges: bytes\r\nETag: {tag}\r\nLast-Modified: {}\r\nCache-Control: {cache}\r\nConnection: {keep}\r\n",
        httpd::date::http(SystemTime::now()),
        httpd::date::http(modified)
    );
    let (status, start, count) = match range::asked(req.header("range"), len) {
        Asked::Whole => (200, 0, len),
        Asked::Part(first, last) => {
            head.push_str(&format!("Content-Range: bytes {first}-{last}/{len}\r\n"));
            (206, first, last - first + 1)
        }
        Asked::Unsatisfiable => {
            let msg = "the range is outside the file\n";
            let hdr = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nServer: mbuildd\r\nContent-Range: bytes */{len}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                msg.len()
            );
            out.write_all(hdr.as_bytes())?;
            out.write_all(msg.as_bytes())?;
            out.flush()?;
            return Ok(false);
        }
    };
    out.write_all(
        format!(
            "HTTP/1.1 {status} {}\r\n{head}Content-Type: application/octet-stream\r\nContent-Length: {count}\r\n\r\n",
            reason(status)
        )
        .as_bytes(),
    )?;
    if req.method == "HEAD" {
        out.flush()?;
        return Ok(true);
    }
    Ok(stream_file_range(file, start, count, out)? == count)
}

fn write_plain_refusal<W: Write>(out: &mut W, status: u16, why: &str) -> io::Result<()> {
    let body = format!("{why}\n");
    let head = format!(
        "HTTP/1.1 {status} {}\r\nDate: {}\r\nServer: mbuildd\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reason(status),
        httpd::date::http(SystemTime::now()),
        body.len(),
    );
    out.write_all(head.as_bytes())?;
    out.write_all(body.as_bytes())?;
    out.flush()
}

fn stream_file_range<W: Write>(mut file: File, start: u64, count: u64, out: &mut W) -> io::Result<u64> {
    file.seek(SeekFrom::Start(start))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut sent = 0u64;
    while sent < count {
        let want = (count - sent).min(buf.len() as u64) as usize;
        let n = file.read(&mut buf[..want])?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        sent += n as u64;
    }
    out.flush()?;
    Ok(sent)
}

fn linger<S: Read>(stream: &mut S) {
    let start = std::time::Instant::now();
    let mut buf = [0u8; 8192];
    let mut total = 0usize;
    while total < (2 << 20) && start.elapsed() < Duration::from_millis(500) {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => total += n,
        }
    }
}
