//! The stepped client (265-NET-0111) driven over a blocking TCP connection, for the host tests: what it queued sent,
//! the server's bytes given, and a step after each, until a test's condition holds.
#![allow(dead_code)]
use ssh::{Answer, Client, Error, Keys, Phase, Purpose};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

pub fn random(out: &mut [u8]) -> bool { std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).is_ok() }

pub struct Driven { pub client: Client, pub tcp: TcpStream, pub io: String }

impl Driven {
    /// A connection for `purpose` to 127.0.0.1:`port`, taken until the channel is ready (or the host key is known).
    pub fn connect(purpose: Purpose, port: u16, user: &str, pin: [u8; 32], keys: &mut dyn Keys) -> Result<Self, Error> {
        let tcp = TcpStream::connect(("127.0.0.1", port)).map_err(|_| Error::Io)?;
        tcp.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        let mut d = Driven { client: Client::new(purpose, user.as_bytes(), pin, random)?, tcp, io: String::new() };
        d.until(keys, |c| matches!(c.phase(), Phase::Ready | Phase::HostKey(_)))?;
        Ok(d)
    }

    /// Steps the client on the server's bytes, its own sent after each step, until `done` holds.
    pub fn until(&mut self, keys: &mut dyn Keys, mut done: impl FnMut(&mut Client) -> bool) -> Result<Phase, Error> {
        let mut buffer = vec![0u8; 4096];
        loop {
            let phase = self.client.step(keys)?;
            let finished = done(&mut self.client);
            // What the step and `done` queued (a window given back as bytes are taken) goes before the next read.
            let out = self.client.output().to_vec();
            if !out.is_empty() {
                self.tcp.write_all(&out).map_err(|e| { self.io = e.to_string(); Error::Io })?;
                self.client.sent(out.len());
            }
            if finished { return Ok(phase); }
            let room = self.client.room().min(buffer.len());
            assert!(room > 0, "the client's input is full after a step");
            let n = loop {
                match self.tcp.read(&mut buffer[..room]) {
                    // A read a signal interrupts (another test's sshd ending) is read again.
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => { self.io = e.to_string(); return Err(Error::Io); }
                    Ok(n) => break n,
                }
            };
            if n == 0 { self.client.input_ended(); } else { self.client.input(&buffer[..n])?; }
        }
    }

    /// One SFTP request and its answer.
    pub fn ask(&mut self, keys: &mut dyn Keys, ask: impl FnOnce(&mut Client) -> Result<(), Error>) -> Result<Answer, Error> {
        ask(&mut self.client)?;
        let mut got = None;
        self.until(keys, |c| { got = c.answer(); got.is_some() })?;
        got.unwrap()
    }

    /// A terminal's bytes until `text` came (or the channel closed): all of them.
    pub fn read_until(&mut self, keys: &mut dyn Keys, text: &str) -> Result<String, Error> {
        let mut seen = Vec::new();
        self.until(keys, |c| {
            let mut chunk = vec![0u8; c.available()];
            let n = c.take(&mut chunk).unwrap();
            seen.extend_from_slice(&chunk[..n]);
            String::from_utf8_lossy(&seen).contains(text) || (c.closed() && c.available() == 0)
        })?;
        Ok(String::from_utf8_lossy(&seen).into_owned())
    }

    /// Writes all of `data` to the terminal, stepping while the server's window is shut.
    pub fn write(&mut self, keys: &mut dyn Keys, data: &[u8]) -> Result<(), Error> {
        let mut at = 0;
        while at < data.len() {
            let n = self.client.write(&data[at..])?;
            at += n;
            // Nothing taken: one read of the server's bytes, for its window.
            let mut wait = n == 0;
            self.until(keys, |_| { let go = !wait; wait = false; go })?;
        }
        Ok(())
    }
}
