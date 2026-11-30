//! The machines the server talks to, as traits: the two models, speech,
//! tools, the helpline and the clock. The fake world implements them.

use crate::types::*;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelError {
    Down,
    TooLong { tokens: usize, window: usize },
    Bad(String),
}

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
}

/// The provider's model, over the network.
pub trait Frontier: Send + Sync {
    fn window(&self) -> usize;
    fn infer(&self, req: &ModelRequest) -> Result<ModelResponse, ModelError>;
}

/// Our own smaller model: judges, screens, checks calls, answers easy asks.
pub trait Ours: Send + Sync {
    fn window(&self) -> usize;
    fn judge(&self, req: &ModelRequest) -> Result<Judgement, ModelError>;
    /// true when the tool output is safe to show a model.
    fn screen(&self, req: &ModelRequest) -> Result<bool, ModelError>;
    /// true when the tool call serves the sender's current ask.
    fn on_ask(&self, req: &ModelRequest) -> Result<bool, ModelError>;
    fn answer(&self, req: &ModelRequest) -> Result<String, ModelError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transcript {
    pub text: String,
    /// The voice is an enrolled one.
    pub enrolled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpeechError {
    Unclear,
    Down,
}

pub trait Speech: Send + Sync {
    fn transcribe(&self, audio: &[u8]) -> Result<Transcript, SpeechError>;
    fn synthesize(&self, text: &str) -> Result<Vec<u8>, SpeechError>;
}

pub trait Tools: Send + Sync {
    fn run(&self, tool: &str, input: &str) -> Result<String, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub household: Option<u32>,
    pub device: String,
    pub sender: String,
    pub text: String,
}

pub trait Helpline: Send + Sync {
    fn alert(&self, a: &Alert) -> Result<(), String>;
}

#[derive(Clone)]
pub struct World {
    pub frontier: Arc<dyn Frontier>,
    pub ours: Arc<dyn Ours>,
    pub speech: Arc<dyn Speech>,
    pub tools: Arc<dyn Tools>,
    pub helpline: Arc<dyn Helpline>,
    pub clock: Arc<dyn Clock>,
}
