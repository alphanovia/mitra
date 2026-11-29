//! The software factory: a Mitra model in, a branch of commits out.
//!
//! The model is in the `.mitra` files beside each Rust file; start at
//! `factory.mitra`. The code gives the same results as the model's bodies,
//! not the same writing: the model's `Model` and `Tree` are opaque, here
//! they are the files of a git work folder.
//!
//! Every outside program is behind an environment module of `tools`: git,
//! cargo, the `mitra` binary, and the coding harnesses (opencode, or the
//! `Fake` that tests script, so the factory's tests need no inference).

pub mod briefing;
pub mod factory;
pub mod judge;
pub mod registry;
pub mod report;
pub mod settings;
pub mod tools;
pub mod vocabulary;
pub mod workspace;
