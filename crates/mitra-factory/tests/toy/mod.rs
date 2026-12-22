//! The program of toys/counter: its model, and code for it, right or with
//! one thing wrong. `mitra` is the one built at the repository's root
//! (`cargo build --release -p mitra-cli`), or the one FACTORY_MITRA names.
#![allow(dead_code)]

use mitra_factory::vocabulary::Model;
use std::path::{Path, PathBuf};

pub fn toy(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("toys").join(name)
}

pub fn mitra() -> String {
    let p = std::env::var("FACTORY_MITRA").map(PathBuf::from).unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/mitra"));
    assert!(p.exists(), "no mitra at {}: build it with `cargo build --release -p mitra-cli` at the repository's root", p.display());
    p.to_string_lossy().into_owned()
}

pub fn counter() -> Model {
    let read = |f: &str| std::fs::read(toy("counter").join(f)).unwrap();
    Model { files: [("model.mitra".to_string(), read("model.mitra")), ("mitra.toml".to_string(), read("mitra.toml"))].into(), entry: "model.mitra".into() }
}

pub const CARGO: &str = "[package]\nname = \"counter\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n";

/// The counter, tied to the model, with tests that print their rows.
/// `MITRA:` stands for the tag, so this crate's own reader does not
/// take the toy's ties for its own.
pub const LIB: &str = r#"// MITRA: implements Counter
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub count: i64,
    pub limit: i64,
}

impl Counter {
    // MITRA: implements Counter::inc
    pub fn inc(self) -> Counter {
        if self.count < self.limit {
            Counter {
                count: self.count + 1,
                ..self
            }
        } else {
            self
        }
    }

    // MITRA: implements Counter::reset
    pub fn reset(self) -> Counter {
        Counter { count: 0, ..self }
    }
}

impl std::fmt::Display for Counter {
    // MITRA: implements Counter::text
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}/{}", self.count, self.limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(count: i64, limit: i64) -> Counter {
        Counter { count, limit }
    }
    fn show(x: Counter) -> String {
        format!("Counter {{ count: {}, limit: {} }}", x.count, x.limit)
    }

    #[test]
    fn counting_stops_at_the_limit() {
        for (n, l) in [(0, 2), (1, 2), (2, 2), (0, 0)] {
            println!(
                "MITRA: row Counter::inc ({}) -> {}",
                show(c(n, l)),
                show(c(n, l).inc())
            );
            println!(
                "MITRA: row Counter::reset ({}) -> {}",
                show(c(n, l)),
                show(c(n, l).reset())
            );
        }
        assert_eq!(c(0, 2).inc().inc().inc(), c(2, 2));
    }

    #[test]
    fn prints_count_over_limit() {
        for (x, want) in [(c(1, 2), "1/2"), (c(0, 10), "0/10")] {
            println!("MITRA: row Counter::fmt ({}) -> \"{x}\"", show(x));
            assert_eq!(x.to_string(), want);
        }
    }
}
"#;

/// The code as the reader takes it.
pub fn lib() -> String {
    LIB.replace("MITRA:", "mitra:")
}

/// The same, on lines `cargo fmt` would break.
pub fn unformatted() -> String {
    lib().replace("Counter { count: 0, ..self }", "Counter {count: 0, ..self}")
}

/// `inc` past the limit; `asserted`, whether its test says so itself, or
/// only by the row it prints.
pub fn past_the_limit(asserted: bool) -> String {
    let wrong = lib().replace("self.count < self.limit", "self.count <= self.limit");
    match asserted {
        true => wrong,
        false => wrong.replace("        assert_eq!(c(0, 2).inc().inc().inc(), c(2, 2));\n", ""),
    }
}
