//! Host tests of the SSH client (351-NET-0026; in steps, its terminals, 265-NET-0111; keys exchanged again,
//! 265-NET-0112) against OpenSSH's server: sshd is started on 127.0.0.1 for the test,
//! with its own host key, configuration and authorized key in a temporary directory, on a port it is seen to serve
//! (another try on another port if it cannot), and stopped after it; its log goes into failures' messages. Needs
//! OpenSSH's server (`MIND_SSHD`, default /usr/sbin/sshd) and ssh-keygen.
mod common;
use common::{random, Driven};
use ssh::{Answer, Client, Error, Keys, Phase, Purpose, Terminal};
use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::Duration;

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 { out.push(if i <= chunk.len() { B64[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); }
    }
    out
}

fn unbase64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut n, mut bits) = (0u32, 0);
    for c in text.bytes().take_while(|&c| c != b'=') {
        n = n << 6 | B64.iter().position(|&b| b == c).expect("base64") as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((n >> bits) as u8); }
    }
    out
}

fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(data).into()
}

/// sshd's log, for a failure's message.
fn why(s: &Server) -> String { format!("sshd: {}", s.log()) }

struct Key(ed25519_dalek::SigningKey, usize);
impl Keys for Key {
    fn public(&self) -> [u8; 32] { self.0.verifying_key().to_bytes() }
    fn sign(&mut self, data: &[u8]) -> Option<[u8; 64]> {
        use ed25519_dalek::Signer;
        // The data OpenSSH's server takes is what the key service checks before it signs (351-NET-0027).
        assert!(ssh::login::fits(data, &self.public()), "a login's data that the key service would refuse");
        self.1 += 1;
        Some(self.0.sign(data).to_bytes())
    }
}

fn blob(public: &[u8; 32]) -> Vec<u8> {
    let mut b = Vec::new();
    for part in [&b"ssh-ed25519"[..], &public[..]] { b.extend_from_slice(&(part.len() as u32).to_be_bytes()); b.extend_from_slice(part); }
    b
}

/// sshd for one test: its directory, port and host key pin; stopped when dropped. Its log is in the directory.
struct Server { child: Child, dir: PathBuf, port: u16, pin: [u8; 32] }

impl Server {
    /// What sshd logged, for a failure's message.
    fn log(&self) -> String { std::fs::read_to_string(self.dir.join("sshd.log")).unwrap_or_default() }
}

impl Drop for Server {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let _ = std::fs::remove_dir_all(&self.dir); }
}

// Whether the sshd just started serves `port`: alive, and sending its banner there (a free port picked first can be
// taken by another socket before sshd binds it, and sshd then ends; a busy machine starts it slowly).
fn ready(child: &mut Child, port: u16) -> bool {
    for _ in 0..600 {
        if child.try_wait().ok().flatten().is_some() { return false; }
        if let Ok(mut probe) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = probe.set_read_timeout(Some(Duration::from_secs(5)));
            // The whole banner line, so the probe closes with nothing unread (no reset for sshd to log).
            let mut banner = Vec::new();
            let mut byte = [0u8; 1];
            while banner.len() < 255 && probe.read_exact(&mut byte).is_ok() && byte[0] != b'\n' { banner.push(byte[0]); }
            if banner.starts_with(b"SSH-2.0-") { return true; }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn server(name: &str, client: &[u8; 32]) -> Server { server_with(name, client, "") }

/// As `server`, with more lines in sshd's configuration.
fn server_with(name: &str, client: &[u8; 32], more: &str) -> Server {
    let sshd = PathBuf::from(std::env::var_os("MIND_SSHD").filter(|path| !path.is_empty()).unwrap_or_else(|| "/usr/sbin/sshd".into()));
    assert!(sshd.is_absolute() && sshd.is_file(), "OpenSSH's server is needed: install openssh-server or set MIND_SSHD to its absolute executable path (invalid: {})", sshd.display());
    let dir = std::env::temp_dir().join(format!("mind-ssh-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let host = dir.join("host_key");
    let made = Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&host).status().expect("ssh-keygen");
    assert!(made.success());
    let public = std::fs::read_to_string(dir.join("host_key.pub")).unwrap();
    let pin = sha256(&unbase64(public.split_whitespace().nth(1).unwrap()));
    std::fs::write(dir.join("authorized_keys"), format!("ssh-ed25519 {} mind-test\n", base64(&blob(client)))).unwrap();
    let mut pattern: Vec<u8> = (0..100_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
    pattern.extend_from_slice(b"the end\n");
    std::fs::write(dir.join("release.bin"), &pattern).unwrap();
    // Run as root, sshd wants its privilege separation directory.
    if std::env::var("USER").as_deref() == Ok("root") || unsafe_is_root() { let _ = std::fs::create_dir_all("/run/sshd"); }
    let config = dir.join("sshd_config");
    for _ in 0..5 {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        std::fs::write(&config, format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {}\nPidFile {}\nAuthorizedKeysFile {}\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nUsePAM no\nStrictModes no\nSubsystem sftp internal-sftp\nLogLevel ERROR\n{more}",
            host.display(), dir.join("sshd.pid").display(), dir.join("authorized_keys").display())).unwrap();
        let mut child = Command::new(&sshd).args(["-D", "-E"]).arg(dir.join("sshd.log")).arg("-f").arg(&config).spawn().expect("sshd");
        if ready(&mut child, port) { return Server { child, dir, port, pin }; }
        let _ = child.kill();
        let _ = child.wait();
    }
    panic!("sshd did not start: {}", std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default());
}

fn unsafe_is_root() -> bool { std::fs::metadata("/proc/self").map(|m| { use std::os::unix::fs::MetadataExt; m.uid() == 0 }).unwrap_or(false) }

fn user() -> String {
    let out = Command::new("id").arg("-un").output().expect("id");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn sftp(s: &Server, key: &mut dyn Keys) -> Result<Driven, Error> { Driven::connect(Purpose::Sftp, s.port, &user(), s.pin, key) }

fn terminal(s: &Server, key: &mut dyn Keys, term: &str, command: &str) -> Driven {
    let t = Terminal { term: term.as_bytes().to_vec(), cols: 80, rows: 24, command: command.as_bytes().to_vec() };
    Driven::connect(Purpose::Terminal(t), s.port, &user(), s.pin, key).unwrap_or_else(|e| panic!("terminal: {:?}; {}", e, why(s)))
}

fn handle(answer: Result<Answer, Error>) -> ssh::Handle { match answer { Ok(Answer::Handle(h)) => h, _ => panic!("no handle") } }

fn data(answer: Result<Answer, Error>) -> Vec<u8> { match answer { Ok(Answer::Data(d)) => d, other => panic!("no data: {:?}", other.err()) } }

#[test]
fn reads_a_file_over_sftp() {
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("read", &key.public());
    let mut session = sftp(&s, &mut key).unwrap_or_else(|e| panic!("login: {:?}; {}", e, why(&s)));
    assert_eq!(session.client.host_key(), s.pin);
    assert_eq!(key.1, 1, "one signature for one login");
    let path = s.dir.join("release.bin");
    let expected = std::fs::read(&path).unwrap();
    let file = handle(session.ask(&mut key, |c| c.open(path.to_str().unwrap().as_bytes())));
    assert!(matches!(session.ask(&mut key, |c| c.size(&file)), Ok(Answer::Size(Some(n))) if n == expected.len() as u64));
    let mut got = Vec::new();
    loop {
        let at = got.len() as u64;
        let chunk = data(session.ask(&mut key, |c| c.read(&file, at, 32 * 1024)));
        if chunk.is_empty() { break; }
        got.extend_from_slice(&chunk);
    }
    assert_eq!(got, expected);
    // A read from the middle, and one past the end.
    assert_eq!(data(session.ask(&mut key, |c| c.read(&file, 99_990, 100))), &expected[99_990..]);
    assert!(data(session.ask(&mut key, |c| c.read(&file, expected.len() as u64 + 10, 100))).is_empty());
    assert!(matches!(session.ask(&mut key, |c| c.close(file)), Ok(Answer::Done)));
    // A missing file: SFTP's "no such file".
    assert_eq!(session.ask(&mut key, |c| c.open(s.dir.join("missing").to_str().unwrap().as_bytes())).err(), Some(Error::Status(2)));
}

#[test]
fn refuses_another_host_key_and_another_login_key() {
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("refuse", &key.public());
    let mut wrong = s.pin;
    wrong[0] ^= 1;
    assert_eq!(Driven::connect(Purpose::Sftp, s.port, &user(), wrong, &mut key).err(), Some(Error::HostKey), "{}", why(&s));
    assert_eq!(key.1, 0, "nothing signed for a server that is not the pinned one");
    let mut stranger = Key(ed25519_dalek::SigningKey::from_bytes(&[9; 32]), 0);
    assert_eq!(sftp(&s, &mut stranger).err(), Some(Error::Refused), "{}", why(&s));
}

struct Silent;
impl Keys for Silent {
    fn public(&self) -> [u8; 32] { [0; 32] }
    fn sign(&mut self, _: &[u8]) -> Option<[u8; 64]> { None }
}

#[test]
fn a_signer_that_gives_nothing_ends_the_login() {
    let key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("nokey", &key.public());
    assert_eq!(sftp(&s, &mut Silent).err(), Some(Error::NoKey), "{}", why(&s));
}

#[test]
fn the_host_key_alone_signs_nothing() {
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("hostkey", &key.public());
    // Any pin: it is not checked when the host key is what is asked.
    let d = Driven::connect(Purpose::HostKey, s.port, &user(), [0; 32], &mut key).unwrap_or_else(|e| panic!("{:?}; {}", e, why(&s)));
    assert_eq!(d.client.phase(), Phase::HostKey(s.pin));
    assert_eq!(key.1, 0, "nothing signed for the host key alone");
}

#[test]
fn a_console_with_a_pty() {
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("console", &key.public());
    let mut d = terminal(&s, &mut key, "xterm", "");
    d.write(&mut key, b"echo hello-$((6*7))\n").unwrap();
    let seen = d.read_until(&mut key, "hello-42").unwrap();
    assert!(seen.contains("hello-42"), "{seen:?}; {}", why(&s));
    // The size the pty was asked with, then the new one `window-change` gives.
    d.write(&mut key, b"echo size-$(stty size | tr ' ' x)\n").unwrap();
    let seen = d.read_until(&mut key, "size-24x80").unwrap();
    assert!(seen.contains("size-24x80"), "{seen:?}");
    d.client.resize(100, 40).unwrap();
    d.write(&mut key, b"echo size-$(stty size | tr ' ' x)\n").unwrap();
    let seen = d.read_until(&mut key, "size-40x100").unwrap();
    assert!(seen.contains("size-40x100"), "{seen:?}");
    d.write(&mut key, b"exit 3\n").unwrap();
    d.read_until(&mut key, "\u{0}never").unwrap();
    assert!(d.client.closed());
    assert_eq!(d.client.exit_status(), Some(3));
}

#[test]
fn a_command_and_its_exit_status() {
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("exec", &key.public());
    let mut d = terminal(&s, &mut key, "", "echo ok; echo err >&2; exit 7");
    let seen = d.read_until(&mut key, "\u{0}never").unwrap();
    assert_eq!(seen, "ok\nerr\n");
    assert!(d.client.closed());
    assert_eq!(d.client.exit_status(), Some(7));
    // A signal's end, as a shell tells it.
    let mut d = terminal(&s, &mut key, "", "kill -TERM $$");
    d.read_until(&mut key, "\u{0}never").unwrap();
    assert_eq!(d.client.exit_status(), Some(128 + 15));
}

#[test]
fn a_mebibyte_through_the_window() {
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("mebibyte", &key.public());
    let mut d = terminal(&s, &mut key, "", "head -c 1048576 /dev/zero | tr '\\0' x");
    let (mut got, mut most) = (0usize, 0usize);
    let mut chunk = vec![0u8; 1000];
    d.until(&mut key, |c| {
        most = most.max(c.available());
        loop {
            let n = c.take(&mut chunk).unwrap();
            assert!(chunk[..n].iter().all(|&b| b == b'x'));
            got += n;
            if n == 0 { break; }
        }
        c.closed()
    }).unwrap_or_else(|e| panic!("{:?}; {}", e, why(&s)));
    assert_eq!(got, 1 << 20);
    assert!(most <= ssh::client::BUFFER, "{most} bytes held, past the window");
    assert_eq!(d.client.exit_status(), Some(0));
    assert_eq!(d.client.counts().0, 1 << 20);
}

#[test]
fn a_stalled_server_holds_no_other_connection() {
    // A server that takes the connection and says nothing: its client waits for nothing, and another goes on.
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("stalled", &key.public());
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let stalled_tcp = TcpStream::connect(silent.local_addr().unwrap()).unwrap();
    let (_held, _) = silent.accept().unwrap();
    let mut stalled = Client::new(Purpose::Sftp, user().as_bytes(), s.pin, random).unwrap();
    assert_eq!(stalled.step(&mut key).unwrap(), Phase::Exchange);
    let mut d = terminal(&s, &mut key, "", "echo still-here");
    // The stalled one stepped between the other's steps, with nothing from its server: it never blocks.
    // The command may have ended within the connect: its output is then taken from the buffer.
    let seen = { let mut seen = String::new(); while !seen.contains("still-here") && !(d.client.closed() && d.client.available() == 0) {
        assert_eq!(stalled.step(&mut key).unwrap(), Phase::Exchange);
        seen += &d.read_until(&mut key, "still-here").unwrap();
    } seen };
    assert!(seen.contains("still-here"), "{seen:?}, closed {}, exit {:?}", d.client.closed(), d.client.exit_status());
    assert!(!stalled.output().is_empty(), "its version and KEXINIT queued at once");
    drop(stalled_tcp);
}

// `size` bytes through `cat` and back, written and taken in turn: the SHA-256 of what went and of what came.
fn echoed(d: &mut Driven, key: &mut dyn Keys, size: usize) -> ([u8; 32], [u8; 32]) {
    use sha2::Digest;
    let data: Vec<u8> = (0..size).map(|i| (i * 31 + i / 4093) as u8).collect();
    let (mut at, mut got, mut back) = (0usize, 0usize, sha2::Sha256::new());
    let mut chunk = vec![0u8; 16384];
    d.until(key, |c| {
        if at < data.len() { at += c.write(&data[at..]).unwrap(); }
        loop {
            let n = c.take(&mut chunk).unwrap();
            if n == 0 { break; }
            back.update(&chunk[..n]);
            got += n;
        }
        got >= size || c.closed()
    }).unwrap();
    assert_eq!(got, size);
    (sha256(&data), back.finalize().into())
}

#[test]
fn keys_exchanged_again_when_the_server_asks() {
    // sshd starts an exchange past each MiB (265-NET-0112): 16 MiB each way, the client answering each.
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server_with("rekey-theirs", &key.public(), "RekeyLimit 1M\n");
    let mut d = terminal(&s, &mut key, "", "cat");
    let (went, came) = echoed(&mut d, &mut key, 16 << 20);
    assert_eq!(went, came, "{}", why(&s));
    assert!(d.client.exchanges() >= 16, "{} exchanges after the first; {}", d.client.exchanges(), why(&s));
}

#[test]
fn keys_exchanged_again_past_this_clients_bound() {
    // sshd's own bound is OpenSSH's 1 GiB: each exchange is the client's, past its MiB.
    let mut key = Key(ed25519_dalek::SigningKey::from_bytes(&[7; 32]), 0);
    let s = server("rekey-ours", &key.public());
    let mut d = terminal(&s, &mut key, "", "cat");
    d.client.rekey_limit(1 << 20);
    let (went, came) = echoed(&mut d, &mut key, 16 << 20);
    assert_eq!(went, came, "{}", why(&s));
    assert!(d.client.exchanges() >= 16, "{} exchanges after the first; {}", d.client.exchanges(), why(&s));
}
