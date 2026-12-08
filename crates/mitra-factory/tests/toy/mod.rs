//! The toy counter in a repository of its own, for the evaluations'
//! readers: real git, the toy's model, and the counter's code a scripted
//! session can write.
#![allow(dead_code)]

use mitra_factory::run::{run, scratch};
use mitra_factory::vocabulary as v;
use std::path::{Path, PathBuf};

pub fn mitra() -> String {
    let p = std::env::var("FACTORY_MITRA").map(PathBuf::from).unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/mitra"));
    assert!(p.exists(), "no mitra at {}: build it with `cargo build --release -p mitra-cli` at the repository's root", p.display());
    p.to_string_lossy().into_owned()
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=test", "-c", "user.email=test@localhost"];
    all.extend(args);
    let r = run(dir, "git", &all);
    assert!(r.ok, "git {args:?}: {}", r.err);
    r.out.trim().to_string()
}

pub fn put(dir: &Path, p: &str, text: &str) {
    let path = dir.join(p);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A repository with a README and nothing built: where the factory starts.
pub fn origin() -> (PathBuf, v::Revision) {
    let dir = scratch("origin");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "--quiet", "-b", "main"]);
    put(&dir, "README.md", "A counter.\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "start"]);
    let at = git(&dir, &["rev-parse", "HEAD"]);
    (dir, v::Revision(at))
}

pub fn counter() -> v::Model {
    let toy = Path::new(env!("CARGO_MANIFEST_DIR")).join("toys/counter");
    let read = |f: &str| std::fs::read(toy.join(f)).unwrap();
    v::Model { files: [("model.mitra".to_string(), read("model.mitra")), ("mitra.toml".to_string(), read("mitra.toml"))].into(), entry: "model.mitra".into() }
}

/// `cycle N Role: T tokens, S s; …`: the cycle and the cost.
pub fn cost(l: &str) -> Option<(i64, i64, i64)> {
    let rest = l.strip_prefix("cycle ")?;
    let (cycle, rest) = rest.split_once(' ')?;
    let (_, rest) = rest.split_once(": ")?;
    let (tokens, rest) = rest.split_once(" tokens, ")?;
    let (seconds, _) = rest.split_once(" s")?;
    Some((cycle.parse().ok()?, tokens.trim().parse().ok()?, seconds.trim().parse().ok()?))
}

pub const CARGO: &str = "[package]\nname = \"counter\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n";

/// The same counter, not formatted: a static check fails on it.
pub const UNFORMATTED: &str = r#"// MITRA: implements Counter
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub count: i64,
    pub limit: i64,
}

impl Counter {
    // MITRA: implements Counter::inc
    pub fn inc(self) -> Counter {
        if self.count < self.limit { Counter { count: self.count + 1, ..self } } else { self }
    }

    // MITRA: implements Counter::reset
    pub fn reset(self) -> Counter {
        Counter { count: 0, ..self }
    }
}

impl std::fmt::Display for Counter {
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

    // MITRA: supports Counter::bounded
    #[test]
    fn counting_stops_at_the_limit() {
        for (n, l) in [(0, 2), (1, 2), (2, 2), (0, 0)] {
            println!("MITRA: row Counter::inc ({}) -> {}", show(c(n, l)), show(c(n, l).inc()));
            println!("MITRA: row Counter::reset ({}) -> {}", show(c(n, l)), show(c(n, l).reset()));
        }
        assert_eq!(c(0, 2).inc().inc().inc(), c(2, 2));
    }

    // MITRA: supports Counter::printable
    #[test]
    fn prints_count_over_limit() {
        assert_eq!(c(1, 2).to_string(), "1/2");
    }
}
"#;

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

    // MITRA: supports Counter::bounded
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

    // MITRA: supports Counter::printable
    #[test]
    fn prints_count_over_limit() {
        assert_eq!(c(1, 2).to_string(), "1/2");
    }
}
"#;

