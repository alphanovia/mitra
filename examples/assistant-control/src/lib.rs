//! A household's personal assistant (control build): server, CLI protocol,
//! and a fake world to drive it from tests.

pub mod accounts;
pub mod commands;
pub mod config;
pub mod driver;
pub mod fake;
pub mod harness;
pub mod journal;
pub mod net;
pub mod policy;
pub mod secret;
pub mod server;
pub mod store;
pub mod types;
pub mod window;
pub mod wire;
pub mod world;
