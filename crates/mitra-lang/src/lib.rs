//! Mitra's language, reading no file and knowing no language of code
//! (mitra-store reads the disk, mitra-rust-reader the code). Each module is one
//! item of `docs/design/frozen.md`.
//!
//! On the experiment branch `core2`: `expression` (to freeze), and the
//! two standards on it, `simulation` and `judgement` (`docs/design/core2.md`),
//! `model`, what is written about a system (`docs/design/model.md`), `check`,
//! whether it is well formed, `catalogue`, the codes of what Mitra
//! reports (`docs/reference/codes`), and `tactic`, what writes proofs for
//! judgement to check. `parse` and `print` read and write the text of a
//! model (`docs/design/syntax.md`), and `store` the text of evidence: a
//! store of what people saw and said, the ledger, which `evidence` holds
//! and checks against a model. `agree` compares what
//! the model says twice, with no evidence, `explain` reads the model
//! with the evidence, `blame` says which evidence to doubt, and `numbers`
//! how much each says.

pub mod agree;
pub mod blame;
pub mod catalogue;
pub mod columns;
pub mod check;
pub mod emit;
pub mod evidence;
mod evals;
pub mod explain;
pub mod expression;
pub mod generic;
pub mod higher;
pub mod holes;
mod graph;
pub mod judgement;
pub mod linear;
pub mod location;
pub mod model;
pub mod numbers;
pub mod parse;
mod pattern;
pub mod plan;
pub mod pin;
pub mod print;
pub mod simulation;
pub mod search;
pub mod symbolic;
pub mod store;
pub mod strength;
pub mod structure;
pub mod tactic;
pub mod together;
pub mod trust;
