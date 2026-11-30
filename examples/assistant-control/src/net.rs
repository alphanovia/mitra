//! The local network protocol: TCP, one request line and one response line
//! (wire records), several requests per connection. Bounded lines,
//! timeouts and a connection cap so a client can't wear the server out.

use crate::server::Server;
use crate::wire::Rec;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::collections::HashMap;
use std::net::{IpAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Reads one line of at most `max` bytes. Ok(None) on a clean end.
pub fn read_line_limited<R: BufRead>(r: &mut R, max: usize) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(max as u64 + 1).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if !buf.ends_with(b"\n") {
        if buf.len() > max {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
        }
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "line not ended"));
    }
    String::from_utf8(buf).map(Some).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not utf8"))
}

fn err_line(code: &str, msg: &str) -> String {
    let mut l = Rec::new("err").with("code", code).with("msg", msg).to_line();
    l.push('\n');
    l
}

fn serve_conn(server: &Server, stream: TcpStream) -> io::Result<()> {
    let s = server.settings();
    let io_to = Duration::from_millis(s.io_timeout_ms);
    stream.set_read_timeout(Some(io_to))?;
    stream.set_write_timeout(Some(io_to))?;
    let mut w = stream.try_clone()?;
    let mut r = BufReader::new(stream);
    loop {
        let line = match read_line_limited(&mut r, s.max_line_bytes) {
            Ok(Some(l)) => l,
            Ok(None) => return Ok(()),
            Err(e) => {
                let _ = w.write_all(err_line("bad_request", &format!("{e}")).as_bytes());
                return Ok(());
            }
        };
        let resp = match Rec::parse(&line, s.max_fields_per_line) {
            Ok(req) => server.handle_wire(&req),
            Err(e) => Rec::new("err").with("code", "bad_request").with("msg", e.0),
        };
        let mut out = resp.to_line();
        out.push('\n');
        w.write_all(out.as_bytes())?;
        w.flush()?;
    }
}

/// Serves until the listener fails. Each connection gets a thread, up to
/// the cap overall and per address; beyond it the client is told to come back.
pub fn serve(server: Server, listener: TcpListener) -> io::Result<()> {
    let live = Arc::new(AtomicUsize::new(0));
    let per_ip: Arc<Mutex<HashMap<IpAddr, usize>>> = Arc::new(Mutex::new(HashMap::new()));
    for conn in listener.incoming() {
        let mut stream = match conn {
            Ok(s) => s,
            Err(_) => continue,
        };
        let ip = match stream.peer_addr() {
            Ok(a) => a.ip(),
            Err(_) => continue,
        };
        let s = server.settings();
        let admitted = {
            let mut m = per_ip.lock().unwrap_or_else(|e| e.into_inner());
            let n = m.entry(ip).or_insert(0);
            if live.load(Ordering::SeqCst) >= s.max_connections || *n >= s.max_connections_per_ip {
                false
            } else {
                *n += 1;
                live.fetch_add(1, Ordering::SeqCst);
                true
            }
        };
        if !admitted {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
            let _ = stream.write_all(err_line("busy", "Too many connections; please retry shortly.").as_bytes());
            continue;
        }
        let live2 = live.clone();
        let per_ip2 = per_ip.clone();
        let srv = server.clone();
        std::thread::spawn(move || {
            let _ = serve_conn(&srv, stream);
            live2.fetch_sub(1, Ordering::SeqCst);
            let mut m = per_ip2.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(n) = m.get_mut(&ip) {
                *n -= 1;
                if *n == 0 {
                    m.remove(&ip);
                }
            }
        });
    }
    Ok(())
}

/// A client connection.
pub struct Client {
    w: TcpStream,
    r: BufReader<TcpStream>,
    max_line: usize,
    max_fields: usize,
}

impl Client {
    pub fn connect(addr: impl ToSocketAddrs, timeout_ms: u64) -> io::Result<Client> {
        let addr = addr.to_socket_addrs()?.next().ok_or_else(|| io::Error::other("no address"))?;
        let s = TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))?;
        s.set_read_timeout(Some(Duration::from_millis(timeout_ms)))?;
        s.set_write_timeout(Some(Duration::from_millis(timeout_ms)))?;
        Ok(Client { w: s.try_clone()?, r: BufReader::new(s), max_line: 4 * 1024 * 1024, max_fields: 1024 })
    }
    pub fn set_read_timeout(&self, ms: u64) -> io::Result<()> {
        self.w.set_read_timeout(Some(Duration::from_millis(ms)))
    }
    pub fn call(&mut self, req: &Rec) -> io::Result<Rec> {
        let mut l = req.to_line();
        l.push('\n');
        self.w.write_all(l.as_bytes())?;
        self.w.flush()?;
        let line = read_line_limited(&mut self.r, self.max_line)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "server closed"))?;
        Rec::parse(&line, self.max_fields).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.0))
    }
}

/// What the server says is shown as text only: no terminal control codes
/// or direction overrides can reach the user's terminal.
pub fn display_safe(s: &str) -> String {
    s.chars()
        .filter(|c| *c == '\n' || !(c.is_control() || matches!(*c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')))
        .collect()
}
