//! The product's own code, tied to its model (model/*.mitra). Every
//! shape here is one a real product had: enums a macro declares, records
//! with methods, a trait the world implements.

/// Declares an enum with the derives the product wants (a macro, as real
/// code bases do: Mitra cannot see the enum's body).
macro_rules! enumeration {
    ($name:ident { $($v:ident),* }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($v),* }
    };
}

// mitra: implements Level
enumeration!(Level { Low, High });

/// A web hook's checking: when its signature was made, against now.
// mitra: implements Hooks
#[derive(Clone, Debug, PartialEq)]
pub struct Hooks {
    pub window: i64,
}

impl Hooks {
    // mitra: implements Hooks::fresh
    pub fn fresh(&self, now: i64, at: i64) -> bool {
        at >= 0 && now >= at && now - at <= self.window
    }
}

/// One thing asked of the product.
// mitra: implements Intent
#[derive(Clone, Debug, PartialEq)]
pub struct Intent {
    pub id: i64,
    pub effort: i64,
}

/// What is asked, in order.
// mitra: implements Backlog
#[derive(Clone, Debug, PartialEq)]
pub struct Backlog {
    pub items: Vec<Intent>,
}

impl Backlog {
    // mitra: implements Backlog::find
    pub fn find(&self, id: i64) -> Option<Intent> {
        self.items.iter().find(|i| i.id == id).cloned()
    }
    // mitra: implements Backlog::named
    pub fn named(&self, prefix: &str) -> Vec<String> {
        self.items.iter().map(|i| format!("{prefix}{}", i.id)).collect()
    }
}

/// The network, as the product reaches it.
// mitra: implements Network
pub trait Network {
    fn post(&self, url: &str, body: &str) -> Result<String, String>;
}

/// The real network.
// mitra: implements Internet
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Internet {}

impl Network for Internet {
    // mitra: implements Internet::post
    fn post(&self, url: &str, body: &str) -> Result<String, String> {
        Err(format!("no network here: {url} {body}"))
    }
}
