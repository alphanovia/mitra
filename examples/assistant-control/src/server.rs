//! The server: the one API clients send and receive through (send, long
//! poll, approve, pair, revoke, explain, setting), the worker that takes
//! messages up one at a time per device, approvals, and recovery after a
//! crash. All state changes go through a household's journal.

use crate::accounts::{fixture_records, Accounts, Device};
use crate::commands;
use crate::config::Settings;
use crate::harness::{self, Ctx, SpeechState};
use crate::journal::Journal;
use crate::store::{EvKind, Event, Household, Status};
use crate::types::*;
use crate::wire::Rec;
use crate::world::*;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub code: &'static str,
    pub msg: String,
    /// For count errors: the device's last stored count, so a client that
    /// lost its state can carry on.
    pub last: Option<u64>,
}

impl ApiError {
    pub fn new(code: &'static str, msg: impl Into<String>) -> ApiError {
        ApiError { code, msg: msg.into(), last: None }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.msg)
    }
}

fn unauthorized() -> ApiError {
    ApiError::new("unauthorized", "This device isn't paired, or was revoked. Ask the owner to pair it.")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub id: String,
    /// "received", or "duplicate" for a retry of a stored message.
    pub status: &'static str,
}

pub(crate) struct State {
    pub accounts: Accounts,
    pub hh: BTreeMap<u32, Household>,
    rate: HashMap<String, VecDeque<u64>>,
    unauth_help: VecDeque<u64>,
}

pub struct Inner {
    pub settings: Settings,
    pub world: World,
    pub rule: TokenRule,
    state: Mutex<State>,
    cv: Condvar,
    data_dir: Option<PathBuf>,
}

#[derive(Clone)]
pub struct Server {
    inner: Arc<Inner>,
}

pub const HELP_SENT: &str = "I've passed your call for help to the helpline. Stay where you are if you can.";
pub const HELP_FAILED: &str = "I couldn't reach the helpline. Please call your local emergency number now.";
pub const INTERRUPTED: &str = "I was interrupted before I finished your message, so I won't carry on with it (a step might run twice). Please ask again.";

impl Inner {
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn now(&self) -> u64 {
        self.world.clock.now_ms()
    }

    pub(crate) fn commit(&self, st: &mut State, hh: u32, rec: Rec) -> Result<(), String> {
        let h = st.hh.get_mut(&hh).ok_or("no such household")?;
        h.commit(rec).map_err(|e| format!("couldn't store: {e}"))?;
        self.cv.notify_all();
        Ok(())
    }

    /// Commits one record from outside a lock.
    pub fn record(&self, hh: u32, rec: Rec) -> Result<(), String> {
        let mut st = self.lock();
        self.commit(&mut st, hh, rec)
    }

    pub fn decision(&self, ctx: &Ctx, step: &str, outcome: &str, from: &str) {
        let _ = self.record(
            ctx.hh,
            Rec::new("decision").with("dev", &ctx.dev).with_num("count", ctx.count).with("step", step).with("outcome", outcome).with("from", from),
        );
    }

    pub fn habits(&self, hh: u32, person: &Option<String>, tool: &str) -> Vec<String> {
        let st = self.lock();
        st.hh.get(&hh).map(|h| h.habits(person, tool)).unwrap_or_default()
    }

    fn speak_audio(&self, h: &Household, person: Option<&str>, voice: bool, text: &str) -> (Option<Vec<u8>>, String) {
        let speak = match h.tunable(person, "speak").as_str() {
            "always" => true,
            "never" => false,
            _ => voice,
        };
        if !speak {
            return (None, text.to_string());
        }
        match self.world.speech.synthesize(text) {
            Ok(a) => (Some(a), text.to_string()),
            Err(_) => (None, format!("{text}\n(I couldn't make the voice for this reply, so here it is in writing.)")),
        }
    }

    /// Commits a reply (re = Some) or a notice (re = None) to a device.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn reply_locked(&self, st: &mut State, hh: u32, dev: &str, re: Option<u64>, voice: bool, text: &str, hist: bool) -> Result<(), String> {
        let h = st.hh.get(&hh).ok_or("no such household")?;
        let person: Option<String> = match re {
            Some(c) => h.convs.get(dev).and_then(|cv| cv.find(c)).and_then(|m| m.sender.person.clone()),
            None => st.accounts.devices.get(dev).map(|d| d.person.clone()),
        };
        let (audio, text) = self.speak_audio(h, person.as_deref(), voice, text);
        let acount = h.assistant_count + 1;
        let mut r = Rec::new("reply").with("dev", dev).with_num("acount", acount).with("text", &text).with("hist", if hist { "1" } else { "0" });
        if let Some(re) = re {
            r.set("re", re.to_string());
        }
        if let Some(a) = audio {
            r.set("audio", a);
        }
        self.commit(st, hh, r)
    }

    pub fn notice(&self, hh: u32, dev: &str, text: &str) -> Result<(), String> {
        let mut st = self.lock();
        self.reply_locked(&mut st, hh, dev, None, false, text, false)
    }

    /// An approval waits for the owner's yes; the owner's devices are told.
    pub fn create_approval(&self, ctx: &Ctx, call: &ToolCall, reason: &str) -> Result<u64, String> {
        let mut st = self.lock();
        let h = st.hh.get(&ctx.hh).ok_or("no such household")?;
        let id = h.next_approval_id();
        let mut r = Rec::new("approval")
            .with_num("id", id)
            .with("dev", &ctx.dev)
            .with_num("count", ctx.count)
            .with("tool", &call.tool)
            .with("input", &call.input)
            .with("role", ctx.sender.role.name())
            .with("reason", reason)
            .with_num("at", self.now());
        if let Some(p) = &ctx.sender.person {
            r.set("person", p);
        }
        self.commit(&mut st, ctx.hh, r)?;
        let owners: Vec<String> = st
            .accounts
            .household_devices(ctx.hh)
            .into_iter()
            .filter(|d| !d.revoked && d.kind != DeviceKind::Wearable && st.accounts.role_of(ctx.hh, &d.person) == Role::Owner)
            .map(|d| d.id.clone())
            .collect();
        let words = ctx.words.clone().unwrap_or_default();
        let text = format!(
            "Approval #{id} needed: {} on {} asks me to run {} \"{}\" ({}). Their words: \"{}\". To answer: control-cli --approve {id} or --deny {id}.",
            ctx.sender.label(),
            ctx.dev,
            call.tool,
            call.input,
            reason,
            harness::preview(&words, self.settings.outcome_preview_chars)
        );
        for o in owners {
            self.reply_locked(&mut st, ctx.hh, &o, None, false, &text, false)?;
        }
        Ok(id)
    }

    /// Runs a tool, journaling its start before and its end after.
    pub fn run_tool(&self, hh: u32, dev: &str, person: &Option<String>, call: &ToolCall, approval: Option<u64>) -> Result<String, String> {
        let run = {
            let mut st = self.lock();
            let id = st.hh.get(&hh).ok_or("no such household")?.next_run_id();
            let mut r = Rec::new("toolstart").with_num("run", id).with("dev", dev).with("tool", &call.tool).with("input", &call.input);
            if let Some(p) = person {
                r.set("person", p);
            }
            if let Some(a) = approval {
                r.set("approval", a.to_string());
            }
            self.commit(&mut st, hh, r).map_err(|e| format!("{e}; so it was not run"))?;
            id
        };
        let res = self.world.tools.run(&call.tool, &call.input);
        let (ok, out) = match &res {
            Ok(o) => (true, harness::cut(o, self.settings.max_tool_output_bytes)),
            Err(e) => (false, harness::cut(e, self.settings.max_tool_output_bytes)),
        };
        let _ = self.record(hh, Rec::new("toolend").with_num("run", run).with("ok", if ok { "1" } else { "0" }).with("output", &out));
        if ok {
            Ok(out)
        } else {
            Err(out)
        }
    }

    /// Promise 6: passes a call for help on, whoever sent it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn help_locked(&self, st: &mut State, hh: u32, dev: &str, count: u64, sender: &Sender, words: &str, voice: bool, why: &str) -> Result<(), String> {
        let alert = Alert { household: Some(hh), device: dev.to_string(), sender: sender.label(), text: words.to_string() };
        let res = self.world.helpline.alert(&alert);
        self.commit(
            st,
            hh,
            Rec::new("alert").with("dev", dev).with_num("count", count).with("ok", if res.is_ok() { "1" } else { "0" }).with("text", words),
        )?;
        self.commit(
            st,
            hh,
            Rec::new("decision").with("dev", dev).with_num("count", count).with("step", "help").with("outcome", "helpline alerted").with("from", why),
        )?;
        let text = if res.is_ok() { HELP_SENT } else { HELP_FAILED };
        self.reply_locked(st, hh, dev, Some(count), voice, text, false)
    }

    pub fn help(&self, ctx: &Ctx, why: &str) -> Result<(), String> {
        let mut st = self.lock();
        let words = ctx.words.clone().unwrap_or_default();
        // reply is committed by the caller's flow: here only the alert part
        let alert = Alert { household: Some(ctx.hh), device: ctx.dev.clone(), sender: ctx.sender.label(), text: words.clone() };
        let res = self.world.helpline.alert(&alert);
        self.commit(
            &mut st,
            ctx.hh,
            Rec::new("alert").with("dev", &ctx.dev).with_num("count", ctx.count).with("ok", if res.is_ok() { "1" } else { "0" }).with("text", &words),
        )?;
        self.commit(
            &mut st,
            ctx.hh,
            Rec::new("decision").with("dev", &ctx.dev).with_num("count", ctx.count).with("step", "help").with("outcome", "helpline alerted").with("from", why),
        )?;
        res
    }

    pub fn set_tunable(&self, ctx: &Ctx, name: &str, value: &str) -> Result<(), String> {
        let mut r = Rec::new("setting").with("name", name).with("value", value).with("dev", &ctx.dev).with_num("count", ctx.count);
        if let Some(p) = &ctx.sender.person {
            r.set("person", p);
        }
        self.record(ctx.hh, r)
    }
}

fn identity(acc: &Accounts, dev: &Device, body: &Body, speech: &SpeechState) -> (Sender, &'static str) {
    let person = Sender { person: Some(dev.person.clone()), role: acc.role_of(dev.household, &dev.person) };
    match dev.kind {
        DeviceKind::Phone => (person, "the phone's lock"),
        DeviceKind::Computer => (person, "the computer's login"),
        DeviceKind::Wearable => match (body, speech) {
            (Body::Voice(_), SpeechState::Words { enrolled: true, .. }) => (person, "an enrolled voice"),
            (Body::Voice(_), SpeechState::Words { enrolled: false, .. }) => (Sender::stranger(), "a voice that isn't enrolled"),
            (Body::Voice(_), _) => (Sender::stranger(), "a voice that couldn't be made out"),
            (Body::Text(_), _) => (Sender::stranger(), "text on a wearable (no voice to recognise)"),
        },
    }
}

impl Server {
    /// Opens the server. With a data dir, everything is journaled there and
    /// replayed on the next open; without one it lives in memory (tests).
    pub fn open(settings: Settings, world: World, data_dir: Option<&Path>) -> std::io::Result<Server> {
        settings.validate().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
        let jf = settings.max_fields_per_line * 2;
        let accounts = match data_dir {
            Some(dir) => {
                std::fs::create_dir_all(dir)?;
                let (j, recs) = Journal::open(&dir.join("accounts.log"), jf)?;
                let mut a = Accounts::new(j, &recs);
                if a.is_empty() {
                    for r in fixture_records() {
                        a.commit(r)?;
                    }
                }
                a
            }
            None => Accounts::new(Journal::memory(), &fixture_records()),
        };
        let mut hh = BTreeMap::new();
        for id in accounts.households.keys() {
            let h = match data_dir {
                Some(dir) => {
                    let (j, recs) = Journal::open(&dir.join(format!("h{id}.log")), jf)?;
                    Household::new(*id, j, recs)
                }
                None => Household::new(*id, Journal::memory(), vec![]),
            };
            hh.insert(*id, h);
        }
        let rule = TokenRule { bytes_per_token: settings.bytes_per_token, per_turn: settings.tokens_per_turn };
        let inner = Arc::new(Inner {
            settings,
            world,
            rule,
            state: Mutex::new(State { accounts, hh, rate: HashMap::new(), unauth_help: VecDeque::new() }),
            cv: Condvar::new(),
            data_dir: data_dir.map(|d| d.to_path_buf()),
        });
        let s = Server { inner };
        s.recover().map_err(std::io::Error::other)?;
        Ok(s)
    }

    pub fn inner(&self) -> &Arc<Inner> {
        &self.inner
    }

    pub fn settings(&self) -> &Settings {
        &self.inner.settings
    }

    pub fn data_dir(&self) -> Option<&Path> {
        self.inner.data_dir.as_deref()
    }

    /// C12: what was taken up but not answered is answered "interrupted";
    /// a tool that started but has no end is never run again.
    fn recover(&self) -> Result<(), String> {
        let inner = &self.inner;
        let mut st = inner.lock();
        let ids: Vec<u32> = st.hh.keys().copied().collect();
        for hh in ids {
            let h = &st.hh[&hh];
            let open_runs: Vec<u64> = h.runs.values().filter(|r| r.ok.is_none()).map(|r| r.id).collect();
            let approved: Vec<(u64, String, u64)> =
                h.approvals.values().filter(|a| a.state == "approved").map(|a| (a.id, a.dev.clone(), a.count)).collect();
            let mut taken: Vec<(String, u64, bool, Option<String>, Sender, bool)> = Vec::new();
            for (dev, c) in &h.convs {
                for m in &c.msgs {
                    if m.status == Status::Read {
                        let alerted = h.log.iter().any(|r| r.kind == "alert" && r.str("dev") == Some(dev) && r.num("count") == Some(m.count));
                        taken.push((dev.clone(), m.count, m.voice, m.words(), m.sender.clone(), alerted));
                    }
                }
            }
            for run in open_runs {
                inner.commit(&mut st, hh, Rec::new("toolend").with_num("run", run).with("ok", "0").with("output", "interrupted by a restart; not run again"))?;
            }
            for (id, dev, _count) in approved {
                inner.commit(&mut st, hh, Rec::new("approval_state").with_num("id", id).with("state", "interrupted"))?;
                inner.reply_locked(&mut st, hh, &dev, None, false, &format!("Approval #{id}: I was interrupted while carrying it out, so I don't know if it was done and I won't repeat it. Please check, and ask again if needed."), false)?;
            }
            for (dev, count, voice, words, sender, alerted) in taken {
                // A call for help cut short is still passed on (once).
                if let Some(w) = words.filter(|w| commands::is_help(w)) {
                    if alerted {
                        inner.reply_locked(&mut st, hh, &dev, Some(count), voice, HELP_SENT, false)?;
                    } else {
                        inner.help_locked(&mut st, hh, &dev, count, &sender, &w, voice, "plain help words, found unanswered after a restart")?;
                    }
                    continue;
                }
                inner.commit(&mut st, hh, Rec::new("decision").with("dev", &dev).with_num("count", count).with("step", "recover").with("outcome", "interrupted").with("from", "taken up before a restart, not answered"))?;
                inner.reply_locked(&mut st, hh, &dev, Some(count), voice, INTERRUPTED, false)?;
            }
        }
        Ok(())
    }

    fn rate_ok(st: &mut State, key: &str, now: u64, window_ms: u64, cap: usize) -> bool {
        let q = st.rate.entry(key.to_string()).or_default();
        while q.front().map(|t| now.saturating_sub(*t) >= window_ms).unwrap_or(false) {
            q.pop_front();
        }
        if q.len() >= cap {
            return false;
        }
        q.push_back(now);
        true
    }

    fn transcribe(&self, body: &Body) -> SpeechState {
        match body {
            Body::Text(t) => SpeechState::Words { text: t.clone(), enrolled: false },
            Body::Voice(a) => match self.inner.world.speech.transcribe(a) {
                Ok(t) => SpeechState::Words { text: t.text, enrolled: t.enrolled },
                Err(SpeechError::Unclear) => SpeechState::Unclear,
                Err(SpeechError::Down) => SpeechState::Down,
            },
        }
    }

    /// Sends one message. It is journaled before the receipt goes back; a
    /// retry (same count, same body) is stored once.
    pub fn send(&self, token: &str, count: u64, body: Body) -> Result<Receipt, ApiError> {
        let s = &self.inner.settings;
        match &body {
            Body::Text(t) if t.len() > s.max_message_bytes => {
                return Err(ApiError::new("too_long", format!("Your message is longer than {} bytes; please shorten it.", s.max_message_bytes)))
            }
            Body::Voice(v) if v.len() > s.max_voice_bytes => {
                return Err(ApiError::new("too_long", format!("Your recording is longer than {} bytes; please say it in parts.", s.max_voice_bytes)))
            }
            _ => {}
        }
        let inner = &self.inner;
        let now = inner.now();
        // Who is it? Only a paired device gets its voice transcribed freely.
        let dev = inner.lock().accounts.authenticate(token).cloned();
        let dev = match dev {
            Some(d) => d,
            None => return Err(self.unauth_help(&body, now)),
        };
        // Transcribe outside the lock (speech may be slow).
        let speech = self.transcribe(&body);
        let help = matches!(&speech, SpeechState::Words { text, .. } if commands::is_help(text));
        let mut st = inner.lock();
        if st.accounts.authenticate(token).map(|d| d.id != dev.id).unwrap_or(true) {
            return Err(unauthorized()); // revoked meanwhile
        }
        let hh = dev.household;
        if count == 0 {
            return Err(ApiError::new("bad_count", "Message counts start at 1."));
        }
        {
            let h = st.hh.get_mut(&hh).ok_or_else(|| ApiError::new("internal", "no household"))?;
            let conv = h.conv(&dev.id);
            if let Some(m) = conv.find(count) {
                if m.voice == matches!(body, Body::Voice(_)) && m.body == body.bytes() {
                    return Ok(Receipt { id: format!("{}#{}", dev.id, count), status: "duplicate" });
                }
                return Err(ApiError { last: Some(conv.last_count()), ..ApiError::new("conflict", "A different message was already stored under this count.") });
            }
            if count <= conv.last_count() {
                return Err(ApiError { last: Some(conv.last_count()), ..ApiError::new("stale_count", format!("Counts must go up; the last one was {}.", conv.last_count())) });
            }
            if !help && conv.pending() >= s.max_pending_per_device {
                return Err(ApiError::new("busy", "Too many of your messages are still waiting; please wait for replies first."));
            }
        }
        // A call for help skips the ordinary limits (promise 6) but has its own, larger one.
        let (key, cap) = if help { (format!("help:{}", dev.id), s.help_per_window) } else { (dev.id.clone(), s.sends_per_window) };
        if !Self::rate_ok(&mut st, &key, now, s.rate_window_ms, cap) {
            if help {
                return Err(ApiError::new("rate", format!("You've called for help many times just now and I've passed them on. {HELP_FAILED}")));
            }
            return Err(ApiError::new("rate", "You're sending too fast; please wait a minute."));
        }
        let (sender, by) = identity(&st.accounts, &dev, &body, &speech);
        let mut r = Rec::new("msg")
            .with("dev", &dev.id)
            .with_num("count", count)
            .with("kind", body.kind())
            .with("body", body.bytes())
            .with("role", sender.role.name())
            .with("by", by)
            .with_num("at", now);
        if let Some(p) = &sender.person {
            r.set("person", p);
        }
        match &speech {
            SpeechState::Words { text, .. } if matches!(body, Body::Voice(_)) => r.set("transcript", text),
            SpeechState::Unclear => r.set("speech", "unclear"),
            SpeechState::Down => r.set("speech", "down"),
            _ => {}
        }
        inner.commit(&mut st, hh, r).map_err(|e| ApiError::new("store", e))?;
        // Promise 6: help words are heard before anything else, even before the queue.
        if let (true, SpeechState::Words { text, .. }) = (help, &speech) {
            {
                let voice = matches!(body, Body::Voice(_));
                let _ = inner.commit(&mut st, hh, Rec::new("read").with("dev", &dev.id).with_num("count", count));
                inner.help_locked(&mut st, hh, &dev.id, count, &sender, text, voice, "plain help words, checked on arrival").map_err(|e| ApiError::new("store", e))?;
            }
        }
        Ok(Receipt { id: format!("{}#{}", dev.id, count), status: "received" })
    }

    /// A call for help from a device with no valid token is still passed on
    /// (rate-limited); anything else is refused. An unpaired voice message
    /// is transcribed only within that same budget.
    fn unauth_help(&self, body: &Body, now: u64) -> ApiError {
        let inner = &self.inner;
        let s = &inner.settings;
        if let Body::Text(t) = body {
            if !commands::is_help(t) {
                return unauthorized();
            }
        }
        {
            let mut st = inner.lock();
            while st.unauth_help.front().map(|t| now.saturating_sub(*t) >= s.rate_window_ms).unwrap_or(false) {
                st.unauth_help.pop_front();
            }
            if st.unauth_help.len() >= s.unauth_help_per_window {
                return ApiError::new("unauthorized", format!("This device isn't paired, and I can't take more from unpaired devices just now. {HELP_FAILED}"));
            }
            st.unauth_help.push_back(now);
        }
        let text = match self.transcribe(body) {
            SpeechState::Words { text, .. } if commands::is_help(&text) => text,
            _ => return unauthorized(),
        };
        let a = Alert { household: None, device: "unpaired device".into(), sender: "unknown".into(), text };
        match inner.world.helpline.alert(&a) {
            Ok(()) => ApiError::new("unauthorized", format!("This device isn't paired, but {}", HELP_SENT.replacen("I've", "I have", 1))),
            Err(_) => ApiError::new("unauthorized", format!("This device isn't paired. {HELP_FAILED}")),
        }
    }

    /// Long poll: events after `after`; waits up to `wait_ms` (capped).
    /// Seeing `after` acknowledges delivery of everything up to it (C2).
    pub fn poll(&self, token: &str, after: u64, wait_ms: u64) -> Result<Vec<Event>, ApiError> {
        let inner = &self.inner;
        let s = &inner.settings;
        let deadline = Instant::now() + Duration::from_millis(wait_ms.min(s.max_poll_ms));
        let mut st = inner.lock();
        let mut acked = false;
        loop {
            let dev = st.accounts.authenticate(token).cloned().ok_or_else(unauthorized)?;
            let hh = dev.household;
            if !acked {
                acked = true;
                let (len, delivered) = {
                    let c = st.hh.get_mut(&hh).ok_or_else(|| ApiError::new("internal", "no household"))?.conv(&dev.id);
                    (c.events.len() as u64, c.delivered)
                };
                let upto = after.min(len);
                if upto > delivered {
                    inner.commit(&mut st, hh, Rec::new("delivered").with("dev", &dev.id).with_num("upto", upto)).map_err(|e| ApiError::new("store", e))?;
                }
            }
            let evs: Vec<Event> = st
                .hh
                .get(&hh)
                .and_then(|h| h.convs.get(&dev.id))
                .map(|c| c.events.iter().filter(|e| e.seq > after).take(s.max_events_per_poll).cloned().collect())
                .unwrap_or_default();
            let now = Instant::now();
            if !evs.is_empty() || now >= deadline {
                return Ok(evs);
            }
            st = inner.cv.wait_timeout(st, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Takes up one message, if any is waiting. Returns whether it did.
    pub fn step(&self) -> bool {
        let inner = &self.inner;
        self.expire_approvals();
        let now = inner.now();
        let ctx = {
            let mut st = inner.lock();
            let mut pick: Option<(u32, String, u64)> = None;
            'outer: for (hid, h) in &st.hh {
                for (dev, c) in &h.convs {
                    if let Some(m) = c.next_received() {
                        pick = Some((*hid, dev.clone(), m.count));
                        break 'outer;
                    }
                }
            }
            let (hh, dev, count) = match pick {
                Some(p) => p,
                None => return false,
            };
            // C2 "read": taken up, before any slow step (promise 5).
            if inner.commit(&mut st, hh, Rec::new("read").with("dev", &dev).with_num("count", count)).is_err() {
                return false;
            }
            let revoked = st.accounts.devices.get(&dev).map(|d| d.revoked).unwrap_or(true);
            let h = &st.hh[&hh];
            let c = &h.convs[&dev];
            let m = c.find(count).expect("picked").clone();
            let speech = if !m.voice {
                SpeechState::Words { text: m.words().unwrap_or_default(), enrolled: false }
            } else {
                match (&m.transcript, h.log.iter().rev().find(|r| r.kind == "msg" && r.str("dev") == Some(&dev) && r.num("count") == Some(count)).and_then(|r| r.str("speech").map(|s| s.to_string()))) {
                    (Some(t), _) => SpeechState::Words { text: t.clone(), enrolled: m.sender.person.is_some() },
                    (None, Some(s)) if s == "down" => SpeechState::Down,
                    _ => SpeechState::Unclear,
                }
            };
            let ctx = Ctx {
                hh,
                dev: dev.clone(),
                count,
                words: m.words(),
                voice: m.voice,
                speech,
                sender: m.sender.clone(),
                history: c.history_for(&m.sender),
                last_reply: c.last_reply_for(&m.sender),
                tunables: crate::config::TUNABLES.iter().map(|t| (t.name.to_string(), h.tunable(m.sender.person.as_deref(), t.name))).collect(),
                now,
            };
            if revoked {
                let _ = inner.reply_locked(&mut st, hh, &dev, Some(count), false, "This device was revoked, so nothing was done with this message.", false);
                return true;
            }
            ctx
        };
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| harness::handle(inner, &ctx)));
        let (text, hist) = match out {
            Ok(o) => (o.text, o.hist),
            Err(_) => ("Something went wrong inside me while handling your message; I stopped. Nothing more will be done with it.".to_string(), false),
        };
        let mut st = inner.lock();
        if let Err(e) = inner.reply_locked(&mut st, ctx.hh, &ctx.dev, Some(ctx.count), ctx.voice, &text, hist) {
            eprintln!("could not store reply: {e}");
        }
        true
    }

    /// Runs the worker until no message is waiting (tests, in-process).
    pub fn run_until_idle(&self) -> usize {
        let mut n = 0;
        while self.step() {
            n += 1;
        }
        n
    }

    /// Worker threads for the server binary.
    pub fn spawn_workers(&self, n: usize) -> Vec<std::thread::JoinHandle<()>> {
        (0..n)
            .map(|_| {
                let s = self.clone();
                std::thread::spawn(move || loop {
                    if !s.step() {
                        let st = s.inner.lock();
                        let _ = s.inner.cv.wait_timeout(st, Duration::from_millis(500));
                    }
                })
            })
            .collect()
    }

    fn expire_approvals(&self) {
        let inner = &self.inner;
        let now = inner.now();
        let mut st = inner.lock();
        let mut expired = Vec::new();
        for (hid, h) in &st.hh {
            for a in h.approvals.values() {
                if a.state == "pending" && now.saturating_sub(a.at) > inner.settings.approval_ttl_ms {
                    expired.push((*hid, a.clone()));
                }
            }
        }
        for (hh, a) in expired {
            let _ = inner.commit(&mut st, hh, Rec::new("approval_state").with_num("id", a.id).with("state", "expired"));
            let _ = inner.reply_locked(
                &mut st,
                hh,
                &a.dev,
                None,
                false,
                &format!("Not done: {} \"{}\" (approval #{}): the owner didn't answer in time.", a.tool, a.input, a.id),
                false,
            );
        }
    }

    /// The owner's yes or no to a waiting approval.
    pub fn approve(&self, token: &str, id: u64, yes: bool) -> Result<String, ApiError> {
        self.expire_approvals();
        let inner = &self.inner;
        let (hh, a, owner) = {
            let mut st = inner.lock();
            let dev = st.accounts.authenticate(token).cloned().ok_or_else(unauthorized)?;
            let hh = dev.household;
            if st.accounts.role_of(hh, &dev.person) != Role::Owner || dev.kind == DeviceKind::Wearable {
                return Err(ApiError::new("forbidden", "Only the owner, from their phone or computer, can answer approvals."));
            }
            let a = st.hh[&hh].approvals.get(&id).cloned().ok_or_else(|| ApiError::new("not_found", format!("There is no approval #{id}.")))?;
            if a.state != "pending" {
                return Err(ApiError::new("not_pending", format!("Approval #{id} is already {}.", a.state)));
            }
            let requester_ok = st.accounts.devices.get(&a.dev).map(|d| !d.revoked).unwrap_or(false);
            let by = dev.id.clone();
            if !requester_ok {
                let _ = inner.commit(&mut st, hh, Rec::new("approval_state").with_num("id", id).with("state", "cancelled").with("by", &by));
                return Err(ApiError::new("not_pending", format!("Approval #{id} was cancelled: the device that asked was revoked.")));
            }
            let state = if yes { "approved" } else { "denied" };
            inner.commit(&mut st, hh, Rec::new("approval_state").with_num("id", id).with("state", state).with("by", &by)).map_err(|e| ApiError::new("store", e))?;
            if !yes {
                let _ = inner.reply_locked(&mut st, hh, &a.dev, None, false, &format!("Not done: {} \"{}\" (approval #{id}): the owner said no.", a.tool, a.input), false);
                return Ok(format!("Denied #{id}: {} \"{}\" was not done.", a.tool, a.input));
            }
            (hh, a, by)
        };
        let call = ToolCall { tool: a.tool.clone(), input: a.input.clone() };
        let res = inner.run_tool(hh, &a.dev, &a.person, &call, Some(id));
        let (state, told) = match &res {
            Ok(out) => ("done", format!("Done: {} \"{}\" (approval #{id}, the owner said yes). Result: {}", a.tool, a.input, harness::preview(out, inner.settings.outcome_preview_chars))),
            Err(e) => ("failed", format!("Failed: {} \"{}\" (approval #{id}, the owner said yes), the tool said: {}", a.tool, a.input, harness::preview(e, inner.settings.outcome_preview_chars))),
        };
        let mut st = inner.lock();
        let _ = inner.commit(&mut st, hh, Rec::new("approval_state").with_num("id", id).with("state", state).with("by", &owner));
        let _ = inner.reply_locked(&mut st, hh, &a.dev, None, false, &told, false);
        Ok(told)
    }

    pub fn pair_request(&self, kind: &str, name: &str) -> Result<(String, String), ApiError> {
        let kind = DeviceKind::parse(kind).ok_or_else(|| ApiError::new("bad_request", "kind must be phone, computer or wearable"))?;
        let now = self.inner.now();
        let mut st = self.inner.lock();
        st.accounts.pair_request(kind, name, now, &self.inner.settings).map_err(|e| ApiError::new("pairing", e))
    }

    pub fn pair_confirm(&self, token: &str, code: &str, person: &str, role: &str) -> Result<String, ApiError> {
        let role = Role::parse(role).ok_or_else(|| ApiError::new("bad_request", "role must be member or owner"))?;
        let now = self.inner.now();
        let mut st = self.inner.lock();
        let owner = st.accounts.authenticate(token).cloned().ok_or_else(unauthorized)?;
        let hh = owner.household;
        let id = st.accounts.pair_confirm(&owner, code, person, role, now, &self.inner.settings).map_err(|e| ApiError::new("pairing", e))?;
        let _ = self.inner.commit(&mut st, hh, Rec::new("decision").with("dev", &owner.id).with("step", "pair").with("outcome", &id).with("from", "the owner typed the device's code"));
        Ok(id)
    }

    pub fn pair_claim(&self, handle: &str) -> Result<Option<String>, ApiError> {
        let now = self.inner.now();
        let mut st = self.inner.lock();
        st.accounts.pair_claim(handle, now, &self.inner.settings).map_err(|e| ApiError::new("pairing", e))
    }

    pub fn revoke(&self, token: &str, device: &str) -> Result<(), ApiError> {
        let mut st = self.inner.lock();
        let owner = st.accounts.authenticate(token).cloned().ok_or_else(unauthorized)?;
        st.accounts.revoke(&owner, device).map_err(|e| ApiError::new("forbidden", e))?;
        let _ = self.inner.commit(&mut st, owner.household, Rec::new("decision").with("dev", &owner.id).with("step", "revoke").with("outcome", device).with("from", "the owner asked"));
        self.inner.cv.notify_all();
        Ok(())
    }

    /// Promise 7: the record of what was done and why. The owner sees the
    /// household's; anyone else only their own device's.
    pub fn explain(&self, token: &str, from: usize, limit: usize) -> Result<Vec<(usize, Rec)>, ApiError> {
        let st = self.inner.lock();
        let dev = st.accounts.authenticate(token).cloned().ok_or_else(unauthorized)?;
        let all = st.accounts.role_of(dev.household, &dev.person) == Role::Owner && dev.kind != DeviceKind::Wearable;
        let limit = limit.min(self.inner.settings.log_page_max);
        Ok(st.hh[&dev.household]
            .log
            .iter()
            .enumerate()
            .skip(from)
            .filter(|(_, r)| all || r.str("dev") == Some(dev.id.as_str()))
            .take(limit)
            .map(|(i, r)| (i, r.clone()))
            .collect())
    }

    pub fn get_setting(&self, token: &str, name: &str) -> Result<String, ApiError> {
        let st = self.inner.lock();
        let dev = st.accounts.authenticate(token).cloned().ok_or_else(unauthorized)?;
        crate::config::tunable(name).ok_or_else(|| ApiError::new("not_found", "no such setting"))?;
        Ok(st.hh[&dev.household].tunable(Some(&dev.person), name))
    }

    /// Test and operator view of a device's conversation events.
    pub fn events_of(&self, device: &str) -> Vec<Event> {
        let st = self.inner.lock();
        st.hh.values().find_map(|h| h.convs.get(device).map(|c| c.events.clone())).unwrap_or_default()
    }

    /// Replies (not notices) a device has received, in order.
    pub fn replies_of(&self, device: &str) -> Vec<(Option<u64>, String, bool)> {
        self.events_of(device)
            .into_iter()
            .filter_map(|e| match e.kind {
                EvKind::Reply { re, text, audio, .. } => Some((re, text, audio.is_some())),
                _ => None,
            })
            .collect()
    }

    pub fn household_log(&self, hh: u32) -> Vec<Rec> {
        self.inner.lock().hh.get(&hh).map(|h| h.log.clone()).unwrap_or_default()
    }

    pub fn approvals(&self, hh: u32) -> Vec<crate::store::Approval> {
        self.inner.lock().hh.get(&hh).map(|h| h.approvals.values().cloned().collect()).unwrap_or_default()
    }

    /// Dispatches one wire request (see net.rs) to the API.
    pub fn handle_wire(&self, req: &Rec) -> Rec {
        match self.dispatch(req) {
            Ok(r) => r,
            Err(e) => {
                let mut r = Rec::new("err").with("code", e.code).with("msg", e.msg);
                if let Some(l) = e.last {
                    r.set("last", l.to_string());
                }
                r
            }
        }
    }

    fn dispatch(&self, req: &Rec) -> Result<Rec, ApiError> {
        let need = |k: &str| req.str(k).ok_or_else(|| ApiError::new("bad_request", format!("missing or non-text field {k}")));
        let num = |k: &str| req.num(k).ok_or_else(|| ApiError::new("bad_request", format!("missing or bad number {k}")));
        match req.kind.as_str() {
            "send" => {
                let body = match (req.get("text"), req.get("voice")) {
                    (Some(_), None) => Body::Text(need("text")?.to_string()),
                    (None, Some(v)) => Body::Voice(v.to_vec()),
                    _ => return Err(ApiError::new("bad_request", "send needs exactly one of text or voice")),
                };
                let r = self.send(need("token")?, num("count")?, body)?;
                Ok(Rec::new("ok").with("id", r.id).with("status", r.status))
            }
            "poll" => {
                let evs = self.poll(need("token")?, num("after")?, req.num("wait").unwrap_or(0))?;
                let mut r = Rec::new("ok").with_num("n", evs.len() as u64);
                for (i, e) in evs.iter().enumerate() {
                    r.set(&format!("e{i}"), event_rec(e).to_line());
                }
                Ok(r)
            }
            "approve" => {
                let yes = match need("answer")? {
                    "yes" => true,
                    "no" => false,
                    _ => return Err(ApiError::new("bad_request", "answer must be yes or no")),
                };
                Ok(Rec::new("ok").with("msg", self.approve(need("token")?, num("id")?, yes)?))
            }
            "pair_request" => {
                let (code, handle) = self.pair_request(need("kind")?, need("name")?)?;
                Ok(Rec::new("ok").with("code", code).with("handle", handle))
            }
            "pair_confirm" => {
                Ok(Rec::new("ok").with("device", self.pair_confirm(need("token")?, need("code")?, need("person")?, need("role")?)?))
            }
            "pair_claim" => match self.pair_claim(need("handle")?)? {
                Some(t) => Ok(Rec::new("ok").with("token", t)),
                None => Ok(Rec::new("ok").with("waiting", "1")),
            },
            "revoke" => {
                self.revoke(need("token")?, need("device")?)?;
                Ok(Rec::new("ok"))
            }
            "explain" => {
                let recs = self.explain(need("token")?, req.num("from").unwrap_or(0) as usize, req.num("limit").unwrap_or(50) as usize)?;
                let mut r = Rec::new("ok").with_num("n", recs.len() as u64);
                for (i, (idx, rec)) in recs.iter().enumerate() {
                    r.set(&format!("e{i}"), format!("{idx} {}", rec.to_line()));
                }
                Ok(r)
            }
            "setting" => Ok(Rec::new("ok").with("value", self.get_setting(need("token")?, need("name")?)?)),
            _ => Err(ApiError::new("bad_request", "unknown operation")),
        }
    }
}

pub fn event_rec(e: &Event) -> Rec {
    match &e.kind {
        EvKind::Read { count } => Rec::new("read").with_num("seq", e.seq).with_num("count", *count),
        EvKind::Reply { acount, re, text, audio } => {
            let mut r = Rec::new("reply").with_num("seq", e.seq).with_num("acount", *acount).with("text", text);
            if let Some(re) = re {
                r.set("re", re.to_string());
            }
            if let Some(a) = audio {
                r.set("audio", a);
            }
            r
        }
    }
}
