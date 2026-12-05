//! The Mitra factory: a request in, a branch and a report out, by cycles
//! of Intuition, Search and Compress (`src/factory.mitra`).

pub mod cli;
pub mod factory;
pub mod judge;
pub mod model;
pub mod tools;
pub mod world;

pub use factory::{Agent, Agents, Factory};
pub use judge::Judge;
pub use model::*;
pub use world::{AnyCoder, Briefing, Build, Coder, Git, Machine, Mitra};
