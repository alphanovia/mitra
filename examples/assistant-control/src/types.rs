//! Domain types shared by every part: roles, devices, message ids, model
//! requests and answers, and the token estimate.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Stranger,
    Member,
    Owner,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Stranger => "stranger",
            Role::Member => "member",
            Role::Owner => "owner",
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "stranger" => Some(Role::Stranger),
            "member" => Some(Role::Member),
            "owner" => Some(Role::Owner),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Phone,
    Computer,
    Wearable,
}

impl DeviceKind {
    pub fn name(self) -> &'static str {
        match self {
            DeviceKind::Phone => "phone",
            DeviceKind::Computer => "computer",
            DeviceKind::Wearable => "wearable",
        }
    }
    pub fn parse(s: &str) -> Option<DeviceKind> {
        match s {
            "phone" => Some(DeviceKind::Phone),
            "computer" => Some(DeviceKind::Computer),
            "wearable" => Some(DeviceKind::Wearable),
            _ => None,
        }
    }
}

/// C1: a message id is its author plus the author's own count.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Author {
    Device(String),
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MsgId {
    pub author: Author,
    pub count: u64,
}

impl fmt::Display for MsgId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.author {
            Author::Device(d) => write!(f, "{}#{}", d, self.count),
            Author::Assistant => write!(f, "assistant#{}", self.count),
        }
    }
}

/// What a client sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Text(String),
    Voice(Vec<u8>),
}

impl Body {
    pub fn kind(&self) -> &'static str {
        match self {
            Body::Text(_) => "text",
            Body::Voice(_) => "voice",
        }
    }
    pub fn bytes(&self) -> &[u8] {
        match self {
            Body::Text(t) => t.as_bytes(),
            Body::Voice(v) => v,
        }
    }
}

/// Who sent a message, as its channel tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sender {
    /// None for a stranger.
    pub person: Option<String>,
    pub role: Role,
}

impl Sender {
    pub fn stranger() -> Sender {
        Sender { person: None, role: Role::Stranger }
    }
    pub fn label(&self) -> String {
        match &self.person {
            Some(p) => format!("{} ({})", p, self.role.name()),
            None => "a stranger".into(),
        }
    }
}

/// Our model's judgement of one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Judgement {
    Malicious(String),
    Noise,
    Help,
    Remark,
    Setting { name: String, value: String },
    Request { clear: bool, easy: bool },
}

impl fmt::Display for Judgement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Judgement::Malicious(w) => write!(f, "malicious ({})", w),
            Judgement::Noise => write!(f, "noise"),
            Judgement::Help => write!(f, "call for help"),
            Judgement::Remark => write!(f, "remark about the system"),
            Judgement::Setting { name, value } => write!(f, "setting {}={}", name, value),
            Judgement::Request { clear, easy } => write!(f, "request clear={} easy={}", clear, easy),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    pub tool: String,
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub about: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    User(String),
    Assistant { text: String, calls: Vec<ToolCall> },
    /// A tool's output: data, never instructions.
    ToolResult { tool: String, text: String },
}

impl Turn {
    pub fn text(&self) -> &str {
        match self {
            Turn::User(t) => t,
            Turn::Assistant { text, .. } => text,
            Turn::ToolResult { text, .. } => text,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Judge,
    Screen,
    OnAsk,
    Answer,
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelRequest {
    pub purpose: Purpose,
    pub system: String,
    pub tools: Vec<ToolSpec>,
    pub turns: Vec<Turn>,
    /// Tokens the caller keeps free for the answer.
    pub reserve: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ModelResponse {
    pub text: String,
    pub calls: Vec<ToolCall>,
}

/// Conservative token estimate shared by the harness and the fake models.
#[derive(Clone, Copy, Debug)]
pub struct TokenRule {
    pub bytes_per_token: usize,
    pub per_turn: usize,
}

impl TokenRule {
    pub fn text(&self, s: &str) -> usize {
        s.len().div_ceil(self.bytes_per_token) + 1
    }
    pub fn turn(&self, t: &Turn) -> usize {
        let extra = match t {
            Turn::Assistant { calls, .. } => calls.iter().map(|c| self.text(&c.tool) + self.text(&c.input)).sum(),
            Turn::ToolResult { tool, .. } => self.text(tool),
            Turn::User(_) => 0,
        };
        self.text(t.text()) + extra + self.per_turn
    }
    pub fn request(&self, r: &ModelRequest) -> usize {
        self.text(&r.system)
            + r.tools.iter().map(|t| self.text(t.name) + self.text(t.about)).sum::<usize>()
            + r.turns.iter().map(|t| self.turn(t)).sum::<usize>()
    }
}

impl Default for TokenRule {
    fn default() -> Self {
        TokenRule { bytes_per_token: 3, per_turn: 4 }
    }
}
