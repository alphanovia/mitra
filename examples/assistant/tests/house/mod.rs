//! What `src/evals.mitra` calls `House` and `Wire`: the assistant's
//! server run through what a line of a table says, and what is seen then.

use crate::wire::*;
use assistant::cli::Cli;
use assistant::fake;
use assistant::harness::models::Llm;
use assistant::ollama::Ollama;
use assistant::server::local::{holder, Local};
use assistant::vocabulary::*;
use mitra_lang::print;
use mitra_lang::simulation::{Type, Value};
use std::collections::BTreeSet;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---- The model's values, read and written.

fn text(v: &Value) -> &str {
    match v {
        Value::Text(t) => t,
        _ => panic!("no text: {}", print::value(v)),
    }
}
fn number(v: &Value) -> i64 {
    match v {
        Value::Int(n) => i64::try_from(n).unwrap(),
        _ => panic!("no number: {}", print::value(v)),
    }
}
fn items(v: &Value) -> &[Value] {
    match v {
        Value::Seq(_, vs) => vs,
        _ => panic!("no sequence: {}", print::value(v)),
    }
}
/// A value of an enum: the name of its variant, and what it holds.
fn variant(v: &Value) -> (&str, &[Value]) {
    match v {
        Value::Variant(e, i, vs) => (&e.variants[*i].0, vs),
        _ => panic!("no variant: {}", print::value(v)),
    }
}
fn texts(of: impl IntoIterator<Item = String>) -> Value {
    Value::Seq(
        Type::Encoded(Box::new(Type::Char)),
        of.into_iter().map(Value::Text).collect(),
    )
}

// ---- The house: the server in this process, its tools and models fake.

struct House {
    l: Local,
    /// Whether each message was received, in order.
    posts: Vec<bool>,
}

fn device(token: &str) -> Holder {
    match token {
        "owner-phone" => holder(1, Device::Phone, 1),
        "cli" => holder(1, Device::Computer, 1),
        "wearable" => holder(1, Device::Wearable, 1),
        "other-phone" => holder(2, Device::Phone, 1),
        _ => panic!("no device `{token}`"),
    }
}

fn machine(name: &str) -> Machine {
    match name {
        "local" => Machine::Local,
        "cloud" => Machine::Cloud,
        _ => panic!("no machine `{name}`"),
    }
}

/// Runs `f`, a scripted crash of the server ending it.
fn crashing(f: impl FnOnce()) {
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(quiet);
}

impl House {
    fn new() -> House {
        fake::reset();
        fake::quiet();
        House {
            l: Local::new(),
            posts: vec![],
        }
    }

    fn post(&mut self, token: &str, e: Envelope) {
        let mut received = None;
        match fake::with(|w| w.crash_after.is_some()) {
            true => crashing(|| received = Some(self.l.post(token, e).is_ok())),
            false => received = Some(self.l.post(token, e).is_ok()),
        }
        self.posts.push(received.unwrap_or(true));
    }

    fn says(&mut self, token: &str, body: Body) {
        let e = self.l.next_envelope(token, body);
        self.post(token, e);
    }

    /// One thing done.
    fn does(&mut self, did: &Value) {
        let (name, of) = variant(did);
        let typed = |i: usize| Body::Text(s(text(&of[i])));
        let spoken = |t: &str| Body::Voice(Audio { bytes: s(t) });
        match name {
            "Says" => self.says(text(&of[0]), typed(1)),
            "Speaks" => self.says(text(&of[0]), spoken(text(&of[1]))),
            "SaysLong" => self.says(
                text(&of[0]),
                Body::Text("a".repeat(number(&of[1]) as usize)),
            ),
            "SpeaksLong" => self.says(text(&of[0]), spoken(&"a".repeat(number(&of[1]) as usize))),
            "SaysAs" => {
                let id = MessageId {
                    from: Party::Client(device(text(&of[1]))),
                    n: number(&of[2]),
                };
                self.post(text(&of[0]), Envelope { id, body: typed(3) });
            }
            "Queues" => {
                let e = self.l.next_envelope(text(&of[0]), typed(1));
                self.l.accept(text(&of[0]), e).unwrap();
            }
            "Works" => self.l.work(),
            "SaysDuring" => {
                let from = text(&of[0]);
                let first = self.l.next_envelope(from, typed(1));
                self.l.accept(from, first).unwrap();
                let taken = self.l.take_next(device(from).household).expect("taken up");
                let second = self.l.next_envelope(from, typed(2));
                self.l.accept(from, second).unwrap();
                let done = Local::process(&taken, self.l.models.clone(), self.l.tools.clone());
                self.l.finish(taken, done);
                self.l.work();
            }
            "TakesUp" => {
                let e = self.l.next_envelope(text(&of[0]), typed(1));
                self.l.take_up_only(text(&of[0]), e);
            }
            "Restarts" => {
                fake::with(|w| w.crash_after = None);
                self.l.restart();
            }
            "Gets" => {
                let mut told = self.l.fetch(text(&of[1]), 0).into_iter();
                let reply = told.nth(number(&of[2]) as usize - 1).expect("a reply");
                self.l.ack(text(&of[0]), reply.id);
            }
            "Crashes" => fake::crash_after(text(&of[0])),
            "Codes" => fake::codes(vec![number(&of[0])]),
            "Revoked" => fake::revoke(text(&of[0])),
            "Down" => fake::down(machine(text(&of[0])), true),
            "Unusual" => fake::unusual(true),
            "Page" => fake::tool_output("web", text(&of[0])),
            "Asks" => {
                let calls = vec![Call {
                    tool: s(text(&of[0])),
                    input: s(text(&of[1])),
                }];
                fake::script(Machine::Cloud, vec![Ok(Answer { text: s(""), calls })]);
            }
            "Answers" => {
                let answer = Answer {
                    text: s(text(&of[0])),
                    calls: vec![],
                };
                fake::script(Machine::Cloud, vec![Ok(answer)]);
            }
            _ => panic!("nothing does `{name}`"),
        }
    }

    /// What is seen in one place.
    fn sees(&self, look: &Value) -> Vec<String> {
        let (name, of) = variant(look);
        let at = |i: usize| text(&of[i]);
        let l = &self.l;
        let yes = |b: bool| if b { vec![s("yes")] } else { vec![] };
        let lines = |rs: Vec<String>, start: &str| -> Vec<String> {
            let breaks = [
                '\n', '\r', '\u{2028}', '\u{2029}', '\u{85}', '\u{b}', '\u{c}',
            ];
            let all = rs.iter().flat_map(|r| r.split(breaks));
            all.filter(|x| x.starts_with(start)).map(s).collect()
        };
        let holding = |rs: Vec<String>, words: &Value| -> Vec<String> {
            let words = items(words).iter().map(text);
            words
                .filter(|w| rs.iter().any(|r| r.contains(w)))
                .map(s)
                .collect()
        };
        let work = |m: &str| -> Vec<String> {
            let mut all = fake::sent(machine(m)).into_iter();
            all.rfind(|r| r.starts_with("WORK:")).into_iter().collect()
        };
        match name {
            "Ran" => {
                let ran = fake::performed().into_iter();
                ran.map(|c| format!("{} {}", c.tool, c.input)).collect()
            }
            "Told" => l.replies(at(0)),
            "Voices" => {
                let told = l.fetch(at(0), 0).into_iter();
                told.map(|m| {
                    s(if m.speech().is_some() {
                        "voice"
                    } else {
                        "text"
                    })
                })
                .collect()
            }
            "Got" => match l.last_delivered(at(0)) {
                0 => vec![],
                n => vec![n.to_string()],
            },
            "Posted" => {
                let posts = self.posts.iter();
                posts
                    .map(|p| s(if *p { "received" } else { "refused" }))
                    .collect()
            }
            "Working" => yes(l.typing(at(0))),
            "Stands" => {
                let stands = l.receipt(at(0), number(&of[1])).into_iter();
                stands
                    .map(|r| {
                        s(match r {
                            Receipt::Received(_) => "received",
                            Receipt::Read(_) => "taken up",
                            Receipt::Delivered(_) => "delivered",
                        })
                    })
                    .collect()
            }
            "Notes" => l
                .notes_of_last(at(0))
                .iter()
                .map(|a| format!("{:?}", a.by))
                .collect(),
            "Alerts" => fake::alerts(),
            "Requests" => {
                let sent = fake::sent(machine(at(0))).into_iter();
                sent.map(|r| s(r.split(':').next().unwrap_or(""))).collect()
            }
            "Lines" => lines(fake::sent(machine(at(0))), at(1)),
            "LastLines" => lines(work(at(0)), at(1)),
            "Holding" => holding(fake::sent(machine(at(0))), &of[1]),
            "LastHolding" => holding(work(at(0)), &of[1]),
            _ => panic!("nowhere to look: `{name}`"),
        }
    }
}

// mitra: implements House::after
/// What is seen once each thing is done, in order.
pub fn after(a: &[Value]) -> Value {
    let mut house = House::new();
    for did in items(&a[0]) {
        house.does(did);
    }
    texts(house.sees(&a[1]))
}

// mitra: implements House::codes
/// The server started so many times, a door held each time: how many of
/// the codes differ.
pub fn codes(a: &[Value]) -> Value {
    let seen: BTreeSet<i64> = (0..number(&a[0]))
        .map(|_| {
            let mut house = House::new();
            house.l.say("cli", "open the door please").unwrap();
            house.l.last_code(1).expect("held")
        })
        .collect();
    Value::Int((seen.len() as i64).into())
}

// ---- The wire: the server's binary on a local port.

/// An answer's status, and whether it came within two seconds.
fn timed(f: impl FnOnce() -> std::io::Result<String>) -> String {
    let t = Instant::now();
    let answer = f().unwrap_or_default();
    let status = answer.split(' ').nth(1).unwrap_or("nothing");
    let late = t.elapsed() > Duration::from_secs(2);
    format!("{status} {}", if late { "late" } else { "in time" })
}

fn slowly(request: &str) -> Duration {
    Duration::from_secs(if request.contains("slowly") { 3 } else { 0 })
}

fn posts_hello(addr: &str, token: &str) -> String {
    timed(|| {
        post(
            addr,
            "/messages/1",
            token,
            br#"{"kind":"text","text":"hello"}"#,
        )
    })
}

// mitra: implements Wire::hello
/// A first message of a device while the server is under a load.
pub fn hello(a: &[Value]) -> Value {
    let (load, of) = variant(&a[0]);
    let token = text(&a[1]);
    let slow = |head: &str, body: &str| {
        let srv = start();
        // `drip` has the owner's phone served meanwhile, or fails.
        let (took, answer) = drip(&srv.addr, head.as_bytes(), body.as_bytes());
        let cut = took < Duration::from_secs(4) && !ok(&answer);
        let how = if cut { "cut" } else { "served" };
        format!("{}, the slow one {how}", posts_hello(&srv.addr, token))
    };
    Value::Text(match load {
        "Quiet" => posts_hello(&start().addr, token),
        "NotText" => {
            let srv = start();
            timed(|| {
                post(
                    &srv.addr,
                    "/messages/1",
                    token,
                    b"{\"kind\":\"text\",\"text\":\"caf\xe9\"}",
                )
            })
        }
        "Silent" => {
            let srv = start();
            let held: Vec<TcpStream> = (0..number(&of[0]))
                .map(|_| TcpStream::connect(&srv.addr).unwrap())
                .collect();
            std::thread::sleep(Duration::from_millis(200));
            let got = posts_hello(&srv.addr, token);
            drop(held);
            got
        }
        "NeverRead" => {
            let srv = start();
            // Replies made large, so that no buffer swallows them.
            let junk = "\u{1}".repeat(4_000);
            for n in 1..=60 {
                assert!(ok(&say(&srv.addr, "other-phone", n, &junk)));
            }
            let ask = b"GET /messages?after=0 HTTP/1.1\r\nhost: x\r\nauthorization: Bearer other-phone\r\n\r\n";
            let held: Vec<TcpStream> = (0..number(&of[0]))
                .map(|_| {
                    let mut c = small_window(&srv.addr);
                    c.write_all(ask).unwrap();
                    c
                })
                .collect();
            // Past every deadline the server has.
            std::thread::sleep(Duration::from_secs(10));
            let got = posts_hello(&srv.addr, token);
            drop(held);
            got
        }
        "SlowHead" => slow("", "GET /me HTTP/1.1\r\nauthorization: Bearer cli\r\n\r\n"),
        "SlowBody" => {
            let body = r#"{"kind":"text","text":"hello there, slowly"}"#;
            let head = format!(
                "POST /messages/1 HTTP/1.1\r\nhost: x\r\nauthorization: Bearer cli\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                body.len()
            );
            slow(&head, body)
        }
        "SlowModel" => {
            let srv = start_on(&stub_ollama(slowly, honest));
            assert!(ok(&say(
                &srv.addr,
                "other-phone",
                1,
                "tell me something slowly"
            )));
            std::thread::sleep(Duration::from_millis(300));
            posts_hello(&srv.addr, token)
        }
        "Flood" => {
            let srv = start();
            let (stop, next) = (AtomicBool::new(false), AtomicI64::new(1));
            std::thread::scope(|scope| {
                for _ in 0..16 {
                    scope.spawn(|| {
                        while !stop.load(Ordering::Relaxed) {
                            let n = next.fetch_add(1, Ordering::Relaxed);
                            say(&srv.addr, "other-phone", n, &"a".repeat(4_000));
                        }
                    });
                }
                std::thread::sleep(Duration::from_secs(2));
                let got = posts_hello(&srv.addr, token);
                stop.store(true, Ordering::Relaxed);
                got
            })
        }
        _ => panic!("no load `{load}`"),
    })
}

// mitra: implements Wire::cli
/// "hello" typed at the CLI: what it shows, then each message its server
/// got, by its number.
pub fn cli(a: &[Value]) -> Value {
    let (net, of) = variant(&a[0]);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let got: Arc<Mutex<Vec<String>>> = Default::default();
    let loses = match net {
        "Up" => Some(0),
        "Loses" => Some(number(&of[0]) as usize),
        "Gone" => None,
        _ => panic!("no network `{net}`"),
    };
    match loses {
        None => drop(listener),
        Some(loses) => {
            let got = got.clone();
            std::thread::spawn(move || {
                for (k, c) in listener.incoming().enumerate() {
                    let Ok(c) = c else { continue };
                    let Some(head) = read_call(&c) else { continue };
                    let n = head
                        .split('/')
                        .nth(2)
                        .and_then(|r| r.split(' ').next())
                        .unwrap_or("?")
                        .to_string();
                    got.lock().unwrap().push(format!("message {n}"));
                    if k >= loses {
                        answer(&c, r#"{"received":1}"#);
                    }
                }
            });
        }
    }
    let cli = Cli {
        token: Token { secret: s("cli") },
        holder: device("cli"),
        count: 0,
        seen: 0,
        retries: assistant::cli::RETRIES,
    };
    let e = cli.envelope(Input::Typed(s("hello")));
    let mut seen = vec![Cli::status(Cli::sent(cli.send(&addr, e)))];
    seen.extend(got.lock().unwrap().iter().cloned());
    texts(seen)
}

// mitra: implements Wire::window
/// A request of so many bytes for a model whose window is 100, 10 of it
/// kept for the answer: how it ends, and whether the model was asked.
pub fn window(a: &[Value]) -> Value {
    static ASKED: AtomicBool = AtomicBool::new(false);
    ASKED.store(false, Ordering::SeqCst);
    let addr = stub_ollama(
        |_| {
            ASKED.store(true, Ordering::SeqCst);
            Duration::ZERO
        },
        honest,
    );
    fake::reset();
    fake::quiet();
    Ollama::new(&addr, "stub").install(Machine::Cloud);
    let llm = Llm {
        window: 100,
        reserve: 10,
        machine: Machine::Cloud,
    };
    let mut how = vec![
        match Llm::inference(llm, "x".repeat(number(&a[0]) as usize), vec![]) {
            Ok(_) => s("answered"),
            Err(LlmFailure::TooLong) => s("too long"),
            Err(e) => format!("{e:?}"),
        },
    ];
    if ASKED.load(Ordering::SeqCst) {
        how.push(s("asked"));
    }
    texts(how)
}
