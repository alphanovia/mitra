//! A household's store: one journal, replayed into state at start. Every
//! change is a record; `commit` journals it (synced) and then applies it,
//! so the state after a restart is the state that was acknowledged.
//! The log of records is also the household's explain log (promise 7).

use crate::journal::Journal;
use crate::types::{Role, Sender, Turn};
use crate::wire::Rec;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Received,
    Read,
    Answered,
}

#[derive(Clone, Debug)]
pub struct UserMsg {
    pub count: u64,
    pub voice: bool,
    pub body: Vec<u8>,
    pub transcript: Option<String>,
    pub sender: Sender,
    pub at: u64,
    pub status: Status,
    pub reply: Option<String>,
    /// The exchange is part of the history models read.
    pub in_history: bool,
}

impl UserMsg {
    /// The words of the message: its transcript, or its text.
    pub fn words(&self) -> Option<String> {
        if self.voice {
            self.transcript.clone()
        } else {
            String::from_utf8(self.body.clone()).ok()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvKind {
    Read { count: u64 },
    Reply { acount: u64, re: Option<u64>, text: String, audio: Option<Vec<u8>> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub seq: u64,
    pub kind: EvKind,
}

#[derive(Default, Debug)]
pub struct Conv {
    pub msgs: Vec<UserMsg>,
    pub events: Vec<Event>,
    pub delivered: u64,
}

impl Conv {
    pub fn find(&self, count: u64) -> Option<&UserMsg> {
        self.msgs.iter().find(|m| m.count == count)
    }
    pub fn last_count(&self) -> u64 {
        self.msgs.iter().map(|m| m.count).max().unwrap_or(0)
    }
    pub fn pending(&self) -> usize {
        self.msgs.iter().filter(|m| m.status == Status::Received).count()
    }
    pub fn in_progress(&self) -> bool {
        self.msgs.iter().any(|m| m.status == Status::Read)
    }
    /// C14: oldest first.
    pub fn next_received(&self) -> Option<&UserMsg> {
        if self.in_progress() {
            return None;
        }
        self.msgs.iter().filter(|m| m.status == Status::Received).min_by_key(|m| m.count)
    }
    /// C6: the answered messages of this sender and their replies.
    /// A stranger gets no history (another stranger may have said it).
    pub fn history_for(&self, sender: &Sender) -> Vec<Turn> {
        let mut out = Vec::new();
        if sender.person.is_none() {
            return out;
        }
        for m in &self.msgs {
            if m.status == Status::Answered && m.in_history && m.sender.person == sender.person {
                if let (Some(w), Some(r)) = (m.words(), &m.reply) {
                    out.push(Turn::User(w));
                    out.push(Turn::Assistant { text: r.clone(), calls: vec![] });
                }
            }
        }
        out
    }
    /// The last reply this same sender got on this device.
    pub fn last_reply_for(&self, sender: &Sender) -> Option<String> {
        sender.person.as_ref()?;
        self.msgs
            .iter()
            .rev()
            .filter(|m| m.status == Status::Answered && m.sender.person == sender.person)
            .find_map(|m| m.reply.clone())
    }
}

#[derive(Clone, Debug)]
pub struct Approval {
    pub id: u64,
    pub dev: String,
    pub count: u64,
    pub tool: String,
    pub input: String,
    pub person: Option<String>,
    pub role: Role,
    pub reason: String,
    pub at: u64,
    pub state: String,
}

#[derive(Clone, Debug)]
pub struct ToolRun {
    pub id: u64,
    pub dev: String,
    pub tool: String,
    pub input: String,
    pub person: Option<String>,
    pub ok: Option<bool>,
}

pub struct Household {
    pub id: u32,
    pub log: Vec<Rec>,
    pub convs: BTreeMap<String, Conv>,
    pub tunables: BTreeMap<String, String>,
    pub assistant_count: u64,
    pub approvals: BTreeMap<u64, Approval>,
    pub runs: BTreeMap<u64, ToolRun>,
    journal: Journal,
}

fn opt_person(r: &Rec) -> Option<String> {
    r.str("person").filter(|p| !p.is_empty()).map(|p| p.to_string())
}

impl Household {
    pub fn new(id: u32, journal: Journal, recs: Vec<Rec>) -> Household {
        let mut h = Household {
            id,
            log: Vec::new(),
            convs: BTreeMap::new(),
            tunables: BTreeMap::new(),
            assistant_count: 0,
            approvals: BTreeMap::new(),
            runs: BTreeMap::new(),
            journal,
        };
        for r in recs {
            h.apply(&r);
            h.log.push(r);
        }
        h
    }

    pub fn commit(&mut self, r: Rec) -> std::io::Result<()> {
        self.journal.append(&r)?;
        self.apply(&r);
        self.log.push(r);
        Ok(())
    }

    pub fn conv(&mut self, dev: &str) -> &mut Conv {
        self.convs.entry(dev.to_string()).or_default()
    }

    /// A person's setting (each person tunes their own; a stranger gets
    /// the defaults).
    pub fn tunable(&self, person: Option<&str>, name: &str) -> String {
        person
            .and_then(|p| self.tunables.get(&format!("{p}/{name}")))
            .cloned()
            .or_else(|| crate::config::tunable(name).map(|t| t.default.to_string()))
            .unwrap_or_default()
    }

    pub fn next_approval_id(&self) -> u64 {
        self.approvals.keys().max().map(|k| k + 1).unwrap_or(1)
    }
    pub fn next_run_id(&self) -> u64 {
        self.runs.keys().max().map(|k| k + 1).unwrap_or(1)
    }

    /// Inputs this person ran successfully with this tool.
    pub fn habits(&self, person: &Option<String>, tool: &str) -> Vec<String> {
        if person.is_none() {
            return vec![];
        }
        self.runs.values().filter(|r| &r.person == person && r.tool == tool && r.ok == Some(true)).map(|r| r.input.clone()).collect()
    }

    fn apply(&mut self, r: &Rec) {
        let dev = r.s("dev");
        match r.kind.as_str() {
            "msg" => {
                let role = r.str("role").and_then(Role::parse).unwrap_or(Role::Stranger);
                let m = UserMsg {
                    count: r.num("count").unwrap_or(0),
                    voice: r.str("kind") == Some("voice"),
                    body: r.get("body").unwrap_or_default().to_vec(),
                    transcript: r.str("transcript").map(|s| s.to_string()),
                    sender: Sender { person: if role == Role::Stranger { None } else { opt_person(r) }, role },
                    at: r.num("at").unwrap_or(0),
                    status: Status::Received,
                    reply: None,
                    in_history: false,
                };
                self.conv(&dev).msgs.push(m);
            }
            "read" => {
                let count = r.num("count").unwrap_or(0);
                let c = self.conv(&dev);
                if let Some(m) = c.msgs.iter_mut().find(|m| m.count == count) {
                    m.status = Status::Read;
                }
                let seq = c.events.len() as u64 + 1;
                c.events.push(Event { seq, kind: EvKind::Read { count } });
            }
            "reply" => {
                let acount = r.num("acount").unwrap_or(0);
                self.assistant_count = self.assistant_count.max(acount);
                let re = r.num("re");
                let text = r.s("text");
                let hist = r.str("hist") == Some("1");
                let c = self.conv(&dev);
                if let Some(re) = re {
                    if let Some(m) = c.msgs.iter_mut().find(|m| m.count == re) {
                        m.status = Status::Answered;
                        m.reply = Some(text.clone());
                        m.in_history = hist;
                    }
                }
                let seq = c.events.len() as u64 + 1;
                c.events.push(Event { seq, kind: EvKind::Reply { acount, re, text, audio: r.get("audio").map(|a| a.to_vec()) } });
            }
            "delivered" => {
                let upto = r.num("upto").unwrap_or(0);
                let c = self.conv(&dev);
                c.delivered = c.delivered.max(upto);
            }
            "setting" => {
                if let Some(p) = opt_person(r) {
                    self.tunables.insert(format!("{}/{}", p, r.s("name")), r.s("value"));
                }
            }
            "approval" => {
                let id = r.num("id").unwrap_or(0);
                self.approvals.insert(
                    id,
                    Approval {
                        id,
                        dev,
                        count: r.num("count").unwrap_or(0),
                        tool: r.s("tool"),
                        input: r.s("input"),
                        person: opt_person(r),
                        role: r.str("role").and_then(Role::parse).unwrap_or(Role::Stranger),
                        reason: r.s("reason"),
                        at: r.num("at").unwrap_or(0),
                        state: "pending".into(),
                    },
                );
            }
            "approval_state" => {
                if let Some(a) = self.approvals.get_mut(&r.num("id").unwrap_or(0)) {
                    a.state = r.s("state");
                }
            }
            "toolstart" => {
                let id = r.num("run").unwrap_or(0);
                self.runs.insert(id, ToolRun { id, dev, tool: r.s("tool"), input: r.s("input"), person: opt_person(r), ok: None });
            }
            "toolend" => {
                if let Some(t) = self.runs.get_mut(&r.num("run").unwrap_or(0)) {
                    t.ok = Some(r.str("ok") == Some("1"));
                }
            }
            _ => {} // decision, alert, score, identity: kept in the log only
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_equals_live() {
        let mut h = Household::new(1, Journal::memory(), vec![]);
        h.commit(Rec::new("msg").with("dev", "d").with_num("count", 1).with("kind", "text").with("body", "hi").with("person", "bob").with("role", "member")).unwrap();
        h.commit(Rec::new("read").with("dev", "d").with_num("count", 1)).unwrap();
        h.commit(Rec::new("reply").with("dev", "d").with_num("acount", 1).with_num("re", 1).with("text", "hello").with("hist", "1")).unwrap();
        let h2 = Household::new(1, Journal::memory(), h.log.clone());
        let c = &h2.convs["d"];
        assert_eq!(c.msgs[0].status, Status::Answered);
        assert_eq!(c.events.len(), 2);
        let bob = Sender { person: Some("bob".into()), role: Role::Member };
        assert_eq!(c.history_for(&bob).len(), 2);
        assert!(c.history_for(&Sender::stranger()).is_empty());
        assert_eq!(c.last_reply_for(&bob).as_deref(), Some("hello"));
        assert_eq!(c.last_reply_for(&Sender::stranger()), None);
        assert_eq!(h2.assistant_count, 1);
    }
}
