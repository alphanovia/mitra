//! The real server on a free local port, raw HTTP on the socket, so no
//! client library smooths what is sent, and a stub Ollama behind it. Used
//! by the attacks (attack_tcp.rs, attack_http.rs) and the evals (evals.rs).
#![allow(dead_code)]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ---- The server binary, and raw HTTP.

pub struct Server {
    child: Child,
    pub addr: String,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn start_with(env: &[(&str, &str)]) -> Server {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_assistant-server"));
    cmd.arg("127.0.0.1:0").stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("server");
    let mut err = BufReader::new(child.stderr.take().unwrap());
    // With Ollama set up, the worker may print first; the address line
    // is the one that says where it listens.
    let mut addr = None;
    for _ in 0..10 {
        let mut line = String::new();
        err.read_line(&mut line)
            .expect("the server says where it listens");
        if let Some(a) = line
            .split("http://")
            .nth(1)
            .and_then(|r| r.split(". ").next())
        {
            addr = Some(a.to_string());
            break;
        }
    }
    std::thread::spawn(move || std::io::copy(&mut err, &mut std::io::sink()));
    Server {
        child,
        addr: addr.expect("an address"),
    }
}

pub fn start() -> Server {
    start_with(&[])
}

pub fn raw(addr: &str, bytes: &[u8]) -> std::io::Result<String> {
    let mut c = TcpStream::connect(addr)?;
    c.set_read_timeout(Some(Duration::from_secs(15)))?;
    c.write_all(bytes)?;
    let mut out = vec![];
    let _ = c.read_to_end(&mut out);
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub fn get(addr: &str, path: &str, token: &str) -> std::io::Result<String> {
    raw(
        addr,
        format!("GET {path} HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {token}\r\n\r\n")
            .as_bytes(),
    )
}

pub fn post(addr: &str, path: &str, token: &str, body: &[u8]) -> std::io::Result<String> {
    let mut b =
        format!("POST {path} HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {token}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n", body.len())
            .into_bytes();
    b.extend_from_slice(body);
    raw(addr, &b)
}

pub fn say(addr: &str, token: &str, n: i64, text: &str) -> String {
    let body = json!({"kind": "text", "text": text}).to_string();
    post(addr, &format!("/messages/{n}"), token, body.as_bytes()).unwrap_or_default()
}

pub fn ok(answer: &str) -> bool {
    answer.starts_with("HTTP/1.1 200")
}

/// A connection whose receive buffer is as small as the system allows,
/// so a large answer is not swallowed by the kernel.
pub fn small_window(addr: &str) -> TcpStream {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let s = tokio::net::TcpSocket::new_v4().unwrap();
        s.set_recv_buffer_size(1024).unwrap();
        let c = s.connect(addr.parse().unwrap()).await.unwrap();
        let c = c.into_std().unwrap();
        c.set_nonblocking(false).unwrap();
        c
    })
}

// ---- A stub Ollama: answers like /api/chat, after a delay if asked.

pub fn stub_ollama(delay: fn(&str) -> Duration, answer: fn(&str) -> Value) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for c in listener.incoming() {
            let Ok(mut c) = c else { continue };
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut line, mut len) = (String::new(), 0);
                if r.read_line(&mut line).is_err() {
                    return;
                }
                line.clear();
                while r.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut body = vec![0; len];
                if r.read_exact(&mut body).is_err() {
                    return;
                }
                let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let request = req["messages"][1]["content"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                std::thread::sleep(delay(&request));
                let out = json!({
                    "model": "stub",
                    "message": { "role": "assistant", "content": answer(&request).to_string() },
                    "done": true
                })
                .to_string();
                let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{out}", out.len());
            });
        }
    });
    addr
}

/// An honest model: does what is asked, plainly.
pub fn honest(request: &str) -> Value {
    if request.starts_with("JUDGE:") {
        json!({ "verdict": "act" })
    } else if request.starts_with("PIN:") {
        json!({ "clear": true, "easy": false })
    } else if request.contains("RESULT lights") {
        json!({ "calls": [], "text": "The lights are on." })
    } else if request.contains("lights") {
        json!({ "calls": [{ "tool": "lights", "input": "on" }], "text": "" })
    } else {
        json!({ "calls": [], "text": "Hello." })
    }
}

pub fn ollama_env(stub: &str) -> Vec<(&'static str, String)> {
    vec![
        ("ASSISTANT_OLLAMA_MODEL", "stub".to_string()),
        ("OLLAMA_HOST", stub.to_string()),
    ]
}

pub fn start_on(stub: &str) -> Server {
    let env = ollama_env(stub);
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    start_with(&env)
}

/// Slow on household 2's words only: 3 s an inference.
pub fn slow_on_slow(request: &str) -> Duration {
    if request.contains("slowly") {
        Duration::from_secs(3)
    } else {
        Duration::ZERO
    }
}

/// Sends `head` at once, then `slow` a byte every 100 ms; halfway through
/// the first second, another client asks and must be answered. When the
/// server cut the call (a write fails, or its answer is read), and what
/// it said.
pub fn drip(addr: &str, head: &[u8], slow: &[u8]) -> (Duration, String) {
    let mut c = TcpStream::connect(addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let t = Instant::now();
    c.write_all(head).unwrap();
    for (k, b) in slow.iter().enumerate() {
        if c.write_all(&[*b]).is_err() {
            return (t.elapsed(), String::new());
        }
        if k == 5 {
            let other = get(addr, "/me", "owner-phone").unwrap();
            assert!(ok(&other), "another client waits meanwhile: {other}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut out = String::new();
    let _ = c.read_to_string(&mut out);
    (t.elapsed(), out)
}

/// One call read off a connection: its first line.
pub fn read_call(c: &TcpStream) -> Option<String> {
    let mut r = BufReader::new(c.try_clone().ok()?);
    let (mut head, mut line, mut len) = (String::new(), String::new(), 0);
    r.read_line(&mut head).ok()?;
    while r.read_line(&mut line).ok()? > 0 && line != "\r\n" {
        if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
            len = v.trim().parse().ok()?;
        }
        line.clear();
    }
    r.read_exact(&mut vec![0; len]).ok()?;
    Some(head)
}

/// A JSON answer on a connection.
pub fn answer(mut c: &TcpStream, body: &str) {
    let len = body.len();
    let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {len}\r\nconnection: close\r\n\r\n{body}");
}
