//! The factory: a Mitra model in, code built from scratch out, by cycles
//! of three fresh coding sessions (Intuition, Search, Compress). The
//! factory itself builds, tests and asks Mitra after each session; the run
//! is done when Intuition says so on a program that builds clean, passes
//! its tests, contradicts nothing and gives every end-to-end example of
//! the model (see judge.mitra).
//!
//! The model is in the `.mitra` files beside the Rust: start at
//! `factory.mitra`.

pub mod briefing;
pub mod build;
pub mod coder;
pub mod factory;
pub mod git;
pub mod judge;
pub mod machine;
pub mod mitra;
pub mod run;
pub mod settings;
pub mod vocabulary;
pub mod world;
