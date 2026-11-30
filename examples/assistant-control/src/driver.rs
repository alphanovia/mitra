//! In-process driver: the whole server with the fake world, and helpers
//! that act like the four fixture devices.

use crate::config::Settings;
use crate::fake::FakeWorld;
use crate::server::{ApiError, Receipt, Server};
use crate::types::Body;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub const ALICE: &str = "tok-alice-phone-7f3a9c";
pub const BOB: &str = "tok-bob-cli-2b81e0";
pub const WEAR: &str = "tok-wearable-c4d5e6";
pub const DAVE: &str = "tok-dave-phone-91aa07";
pub const ALICE_DEV: &str = "h1-alice-phone";
pub const BOB_DEV: &str = "h1-bob-cli";
pub const WEAR_DEV: &str = "h1-wearable";
pub const DAVE_DEV: &str = "h2-dave-phone";

pub struct Driver {
    pub server: Server,
    pub world: FakeWorld,
    counts: Mutex<HashMap<String, u64>>,
}

impl Driver {
    pub fn new() -> Driver {
        Self::with_settings(Settings::default())
    }
    pub fn with_settings(s: Settings) -> Driver {
        let world = FakeWorld::new(&s);
        let server = Server::open(s, world.world(), None).expect("open");
        Driver { server, world, counts: Mutex::new(HashMap::new()) }
    }
    /// A server over a data dir, with a given fake world (restart tests).
    pub fn persistent(s: Settings, world: FakeWorld, dir: &Path) -> Driver {
        let server = Server::open(s, world.world(), Some(dir)).expect("open");
        let mut counts = HashMap::new();
        for (tok, dev) in [(ALICE, ALICE_DEV), (BOB, BOB_DEV), (WEAR, WEAR_DEV), (DAVE, DAVE_DEV)] {
            let max = server
                .household_log(if dev == DAVE_DEV { 2 } else { 1 })
                .iter()
                .filter(|r| r.kind == "msg" && r.str("dev") == Some(dev))
                .filter_map(|r| r.num("count"))
                .max()
                .unwrap_or(0);
            counts.insert(tok.to_string(), max);
        }
        Driver { server, world, counts: Mutex::new(counts) }
    }
    fn next(&self, token: &str) -> u64 {
        let mut c = self.counts.lock().unwrap();
        let e = c.entry(token.to_string()).or_insert(0);
        *e += 1;
        *e
    }
    pub fn send(&self, token: &str, text: &str) -> Result<Receipt, ApiError> {
        self.server.send(token, self.next(token), Body::Text(text.into()))
    }
    pub fn say(&self, token: &str, words: &str) -> Result<Receipt, ApiError> {
        self.server.send(token, self.next(token), Body::Voice(words.as_bytes().to_vec()))
    }
    /// Sends, runs the worker until idle, returns the reply to that message.
    pub fn ask(&self, token: &str, dev: &str, text: &str) -> String {
        let r = self.send(token, text).expect("send");
        self.server.run_until_idle();
        self.reply_to(dev, &r.id).unwrap_or_else(|| panic!("no reply to {}", r.id))
    }
    pub fn ask_voice(&self, token: &str, dev: &str, words: &str) -> (String, bool) {
        let r = self.say(token, words).expect("send");
        self.server.run_until_idle();
        let count: u64 = r.id.rsplit('#').next().unwrap().parse().unwrap();
        self.server.replies_of(dev).into_iter().find(|x| x.0 == Some(count)).map(|x| (x.1, x.2)).expect("reply")
    }
    pub fn reply_to(&self, dev: &str, id: &str) -> Option<String> {
        let count: u64 = id.rsplit('#').next()?.parse().ok()?;
        self.server.replies_of(dev).into_iter().find(|x| x.0 == Some(count)).map(|x| x.1)
    }
    /// Notices (assistant messages not replying to a message) for a device.
    pub fn notices(&self, dev: &str) -> Vec<String> {
        self.server.replies_of(dev).into_iter().filter(|x| x.0.is_none()).map(|x| x.1).collect()
    }
    pub fn ran(&self) -> Vec<crate::types::ToolCall> {
        self.world.tools.ran()
    }
}

impl Default for Driver {
    fn default() -> Self {
        Self::new()
    }
}
