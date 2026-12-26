//! The pin of a review: a short hash of what its voice read, written at
//! its end, `review a::e from holds by "human:ana" at "3f9c1a";` (the
//! user's choice, 2026-12-22). The review counts only while what it read
//! is written so.
//!
//! It is taken of the model's text as Mitra writes it back: a comment, a
//! new line or an edit elsewhere in the file changes no pin. What is
//! read of a piece:
//!
//! - of an ensure, its sentence, its `from` list (each, when the review
//!   names none), and each piece listed, as below;
//! - of a claim, a rule or a require, itself; of a require of an ensure,
//!   that ensure's sentence too;
//! - of a test of an `evals` block, or an item tied to the code, all it
//!   says in the model.

use crate::evidence::{links, Review};
use crate::model::{Index, Item, Model, Path, Source};
use crate::print::Statements;

/// FNV-1a, 64 bits: the same on every machine and every Rust.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// What the proof of a claim reads of the model, hashed: the claim, its
/// function, and every function, record and enum either names, then what
/// those name (`mitra generate` writes them all for Verus). A name is
/// read as every piece so called, and more read only drops a proof that
/// still held.
pub struct Proofs {
    says: std::collections::BTreeMap<String, String>,
}

impl Proofs {
    pub fn of(model: &Model) -> Proofs {
        Proofs { says: crate::print::statements(model) }
    }

    /// The pin of the claim at `at`, `None` when the model has none there.
    pub fn pin(&self, at: &Path) -> Option<String> {
        let claim = self.says.get(&at.to_string())?;
        let owner = Path { names: at.names[..at.names.len() - 1].to_vec() }.to_string();
        let said = self.read(&owner, vec![claim.as_str(), self.says.get(&owner)?]);
        Some(format!("{:016x}", hash(&format!("{at}: {claim}\n{said}"))))
    }

    /// The pin of the function at `path`, for what Mitra compiled of it:
    /// what it says and all it names, claims aside.
    pub fn function(&self, path: &str) -> Option<String> {
        let said = self.read(path, vec![self.says.get(path)?.as_str()]);
        Some(format!("{:016x}", hash(&said)))
    }

    /// What `owner` and `texts` name, and what that names.
    fn read<'s>(&'s self, owner: &'s str, mut texts: Vec<&'s str>) -> String {
        let mut read: std::collections::BTreeSet<&str> = [owner].into();
        while let Some(text) = texts.pop() {
            let words: std::collections::BTreeSet<&str> = text.split(|c: char| !(c.is_alphanumeric() || c == '_')).collect();
            for (path, says) in &self.says {
                // A claim of another function, a promise: no code calls it.
                let piece = !["claim ", "rule ", "ensure ", "require "].iter().any(|k| says.starts_with(k));
                if piece && words.contains(path.rsplit("::").next().unwrap_or(path)) && read.insert(path) {
                    texts.push(says);
                }
            }
        }
        let said: Vec<String> = read.iter().map(|p| format!("{p}: {}", self.says.get(*p).map_or("", String::as_str))).collect();
        said.join("\n")
    }
}

/// The pins of a model: what each piece says, read once.
pub struct Pins<'m> {
    index: Index<'m>,
    says: Statements,
}

impl<'m> Pins<'m> {
    pub fn of(model: &'m Model) -> Pins<'m> {
        Pins { index: Index::of(model), says: Statements::of(model) }
    }

    /// The pin of what `review` is of, as the model is now.
    pub fn pin(&self, review: &Review) -> String {
        self.pin_of(&review.prop, review.from.as_deref())
    }

    /// The pin of the piece at `at`, or of its link `from` a list.
    pub fn pin_of(&self, at: &Path, from: Option<&[Path]>) -> String {
        let mut read = vec![self.said(at)];
        let lists = match from {
            Some(list) => vec![list.to_vec()],
            None => links(&self.index, at),
        };
        for list in &lists {
            read.push("from".to_string());
            read.extend(list.iter().map(|p| self.said(p)));
        }
        let h = hash(&read.join("\n"));
        format!("{:06x}", (h ^ (h >> 24) ^ (h >> 48)) & 0xff_ffff)
    }

    /// What the piece at `at` says, after its path.
    fn said(&self, at: &Path) -> String {
        let text = match self.index.items.get(at) {
            Some(Item::Ensure(e)) => e.prose.clone(),
            Some(Item::Require(r)) => match &r.from {
                Source::Prose(s) => s.clone(),
                Source::Ensure(e) => match self.index.items.get(e) {
                    Some(Item::Ensure(of)) => format!("{e}: {}", of.prose),
                    _ => e.to_string(),
                },
            },
            _ => self.says.at(at).to_string(),
        };
        format!("{at}: {text}")
    }
}
