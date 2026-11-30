//! control-cli: sends one message (typed or spoken) and shows the reply.
//! Keeps its token, its message count, the last reply it has seen and its
//! retry count in a state file (C9).
//!
//! Usage:
//!   control-cli [--addr A] [--token T] [--state FILE] [--voice] "message"
//!   control-cli --token T --approve N | --deny N
//!   control-cli --token T --explain

use assistant_control::config::Settings;
use assistant_control::net::Client;
use assistant_control::wire::Rec;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

struct CliState {
    token: String,
    count: u64,
    last_seen: u64,
    retries: u32,
}

fn load(path: &str, default_retries: u32) -> CliState {
    let mut m = BTreeMap::new();
    if let Ok(s) = std::fs::read_to_string(path) {
        for l in s.lines() {
            if let Some((k, v)) = l.split_once('=') {
                m.insert(k.to_string(), v.to_string());
            }
        }
    }
    CliState {
        token: m.get("token").cloned().unwrap_or_default(),
        count: m.get("count").and_then(|v| v.parse().ok()).unwrap_or(0),
        last_seen: m.get("last_seen").and_then(|v| v.parse().ok()).unwrap_or(0),
        retries: m.get("retries").and_then(|v| v.parse().ok()).unwrap_or(default_retries),
    }
}

fn save(path: &str, s: &CliState) {
    let body = format!("token={}\ncount={}\nlast_seen={}\nretries={}\n", s.token, s.count, s.last_seen, s.retries);
    let tmp = format!("{path}.tmp");
    if std::fs::write(&tmp, body).and_then(|_| std::fs::rename(&tmp, path)).is_err() {
        eprintln!("warning: couldn't save {path}");
    }
}

fn clean(s: &str) -> String {
    assistant_control::net::display_safe(s)
}

fn call_retrying(addr: &str, req: &Rec, retries: u32, timeout_ms: u64) -> Result<Rec, String> {
    let mut last = String::new();
    for attempt in 0..=retries {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(300 * attempt as u64));
        }
        match Client::connect(addr, timeout_ms).and_then(|mut c| c.call(req)) {
            Ok(r) => return Ok(r),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("couldn't reach the server at {addr} after {} tries: {last}", retries + 1))
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

fn fail(msg: &str) -> ! {
    eprintln!("{}", clean(msg));
    std::process::exit(1);
}

fn main() {
    let settings = Settings::default();
    let mut addr = "127.0.0.1:7878".to_string();
    let mut token: Option<String> = None;
    let mut state_path: Option<String> = None;
    let mut voice = false;
    let mut approve: Option<(String, &str)> = None;
    let mut explain = false;
    let mut text: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--addr" => addr = args.next().unwrap_or_else(|| fail("--addr needs a value")),
            "--token" => token = Some(args.next().unwrap_or_else(|| fail("--token needs a value"))),
            "--state" => state_path = Some(args.next().unwrap_or_else(|| fail("--state needs a value"))),
            "--voice" => voice = true,
            "--approve" => approve = Some((args.next().unwrap_or_else(|| fail("--approve needs an id")), "yes")),
            "--deny" => approve = Some((args.next().unwrap_or_else(|| fail("--deny needs an id")), "no")),
            "--explain" => explain = true,
            "--" => text.extend(args.by_ref()),
            "-h" | "--help" => {
                println!("control-cli [--addr A] [--token T] [--state FILE] [--voice] \"message\" | --approve N | --deny N | --explain");
                return;
            }
            _ => text.push(a),
        }
    }
    // One state file per token unless told otherwise, so devices don't mix counts.
    let state_path = state_path.unwrap_or_else(|| match &token {
        Some(t) => format!("control-cli-{:016x}.state", fnv(t)),
        None => "control-cli.state".to_string(),
    });
    let mut st = load(&state_path, settings.cli_default_retries);
    if let Some(t) = token {
        if t != st.token {
            st = CliState { token: t, count: 0, last_seen: 0, retries: st.retries };
        }
    }
    if st.token.is_empty() {
        fail("no token: pass --token (the owner pairs this device first)");
    }
    let to = settings.io_timeout_ms;
    // The retry count is a setting the user can change by voice.
    if let Ok(r) = call_retrying(&addr, &Rec::new("setting").with("token", &st.token).with("name", "retries"), 0, to) {
        if let Some(v) = r.num("value") {
            st.retries = (v as u32).min(settings.cli_max_retries);
        }
    }
    if let Some((id, ans)) = approve {
        let r = call_retrying(&addr, &Rec::new("approve").with("token", &st.token).with("id", id).with("answer", ans), st.retries, to).unwrap_or_else(|e| fail(&e));
        if r.kind == "ok" { println!("{}", clean(&r.s("msg"))) } else { fail(&r.s("msg")) }
        save(&state_path, &st);
        return;
    }
    if explain {
        let r = call_retrying(&addr, &Rec::new("explain").with("token", &st.token).with("limit", "200"), st.retries, to).unwrap_or_else(|e| fail(&e));
        if r.kind != "ok" {
            fail(&r.s("msg"));
        }
        for i in 0..r.num("n").unwrap_or(0) {
            println!("{}", clean(&r.s(&format!("e{i}"))));
        }
        return;
    }
    let msg = text.join(" ");
    if msg.is_empty() {
        fail("nothing to send");
    }
    st.count += 1;
    save(&state_path, &st); // the count is kept before sending, so a retry reuses it
    let mut req = Rec::new("send").with("token", &st.token).with_num("count", st.count);
    if voice { req.set("voice", msg.as_bytes()) } else { req.set("text", &msg) }
    let mut r = call_retrying(&addr, &req, st.retries, to).unwrap_or_else(|e| fail(&e));
    if r.kind == "err" && matches!(r.str("code"), Some("stale_count") | Some("conflict")) {
        // our state was lost: carry on after the server's last count
        if let Some(n) = r.num("last") {
            st.count = n + 1;
            save(&state_path, &st);
            req.set("count", st.count.to_string());
            r = call_retrying(&addr, &req, st.retries, to).unwrap_or_else(|e| fail(&e));
        }
    }
    if r.kind != "ok" {
        fail(&r.s("msg"));
    }
    let mine = st.count;
    let deadline = Instant::now() + Duration::from_millis(settings.cli_reply_wait_ms);
    let wait = settings.max_poll_ms.min(20_000);
    let mut said_working = false;
    while Instant::now() < deadline {
        let p = Rec::new("poll").with("token", &st.token).with_num("after", st.last_seen).with_num("wait", wait);
        let r = match Client::connect(&addr, to).and_then(|c| {
            c.set_read_timeout(wait + to)?;
            let mut c = c;
            c.call(&p)
        }) {
            Ok(r) => r,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        if r.kind != "ok" {
            fail(&r.s("msg"));
        }
        let mut done = false;
        for i in 0..r.num("n").unwrap_or(0) {
            let Ok(e) = Rec::parse(&r.s(&format!("e{i}")), 64) else { continue };
            let seq = e.num("seq").unwrap_or(0);
            if seq <= st.last_seen {
                continue;
            }
            st.last_seen = seq;
            match e.kind.as_str() {
                "read" if e.num("count") == Some(mine) && !said_working => {
                    println!("working…");
                    said_working = true;
                }
                "reply" => {
                    let spoken = if e.get("audio").is_some() { "(spoken) " } else { "" };
                    match e.num("re") {
                        Some(n) if n == mine => {
                            println!("{spoken}{}", clean(&e.s("text")));
                            done = true;
                        }
                        Some(n) => println!("[reply to your message #{n}] {spoken}{}", clean(&e.s("text"))),
                        None => println!("[notice] {}", clean(&e.s("text"))),
                    }
                }
                _ => {}
            }
        }
        save(&state_path, &st);
        if done {
            return;
        }
    }
    fail("no reply yet; your message is stored and will be answered: run again later to see it");
}
