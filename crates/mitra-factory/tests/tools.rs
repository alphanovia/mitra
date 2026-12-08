//! The factory's own checks on labelled cases, for the evaluations
//! `Builds`, `Verdicts` and `Losses` of src/tools.mitra: the real build
//! (cargo, `cargo fmt --check`, clippy, the tests), the real `mitra
//! explain` against the toy counter's model, and the factory's
//! comparison of two models. Each case file says what the check should
//! find; each entry puts that beside what it found.

mod toy;

use mitra_factory::build::{checks, Cargo};
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::scratch;
use mitra_factory::vocabulary as v;
use mitra_factory::world::{Build, Mitra};
use std::path::Path;
use toy::*;

// ---- The build.

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct BuildCase {
    name: String,
    run: i64,
    failed: i64,
    lint: i64,
}

// mitra: implements Builds
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Builds {
    name: String,
    run: i64,
    failed: i64,
    lint: i64,
    want_run: i64,
    want_failed: i64,
    want_lint: i64,
}

/// A test of the system for the evaluation `Counts`: the test run on
/// its entry, its verdict printed as the test's row (its call has a body
/// in the model: no given). `MITRA:` stands for the tag, so this crate's own
/// reader does not take the toy's ties for its own.
const MEASURED: &str = r#"
#[cfg(test)]
mod counts {
    use super::*;

    fn show(x: Counter) -> String {
        format!("Counter {{ count: {}, limit: {} }}", x.count, x.limit)
    }

    // MITRA: implements Counts::capped
    fn capped(c: Counter) -> bool {
        c.inc().count <= c.limit
    }

    #[test]
    fn counts_capped() {
        let c = Counter { count: 0, limit: 2 };
        let ok = capped(c);
        println!("mitra: row capped (Counts {{ c: {} }}) -> {}", show(c), ok);
        assert!(ok);
    }
}
"#;

const CLIPPY: &str = "\npub fn same(x: i64) -> bool {\n    x == x\n}\n";
const WARNING: &str = "\npub fn unused() {\n    let x = 1;\n}\n";
const BROKEN: &str = "\npub fn broken() -> i64 {\n    \"no\"\n}\n";

/// The code of a named tree: (Cargo.toml, src/lib.rs), or none.
fn code(name: &str) -> Option<(String, String)> {
    let lib = LIB.replace("MITRA:", "mitra:");
    let failing = lib.replace("assert_eq!(c(1, 2).to_string(), \"1/2\")", "assert_eq!(c(1, 2).to_string(), \"2/1\")");
    let buggy = lib.replace("if self.count < self.limit {", "if self.count <= self.limit {").replace("        assert_eq!(c(0, 2).inc().inc().inc(), c(2, 2));\n", "");
    let lib = match name {
        "clean" => lib,
        "unformatted" => UNFORMATTED.replace("MITRA:", "mitra:"),
        "clippy" => lib + CLIPPY,
        "warning" => lib + WARNING,
        "failing" => failing,
        "broken" => lib + BROKEN,
        "two_checks" => UNFORMATTED.replace("MITRA:", "mitra:") + CLIPPY,
        "buggy" => buggy,
        "evaluated" => lib,
        "evaluated_measured" => lib + &MEASURED.replace("MITRA:", "mitra:"),
        "none" => return None,
        other => panic!("no tree `{other}`"),
    };
    Some((CARGO.to_string(), lib))
}

/// A work folder (a git repository) holding the toy's model and the
/// named tree.
fn folder(name: &str) -> v::Folder {
    let path = scratch("tools");
    std::fs::create_dir_all(&path).unwrap();
    git(&path, &["init", "--quiet", "-b", "main"]);
    for (p, bytes) in counter().files {
        std::fs::write(path.join(p), bytes).unwrap();
    }
    if let Some((cargo, lib)) = code(name) {
        put(&path, "Cargo.toml", &cargo);
        put(&path, "src/lib.rs", &lib);
    }
    v::Folder { path, repository: String::new(), model_root: String::new(), build_root: String::new() }
}

fn built(c: &BuildCase) -> Builds {
    let f = folder(&c.name);
    let t = Cargo { checks: checks() }.run(&f, &mitra_factory::git::tree(&f));
    Builds { name: c.name.clone(), run: t.run, failed: t.failed, lint: t.lint, want_run: c.run, want_failed: c.failed, want_lint: c.lint }
}

/// Builds each tree of the file with the factory's build.
// mitra: implements Builds::from
fn run_builds(place: &str) -> Vec<Builds> {
    mitra::entries::<BuildCase>(place).iter().map(built).collect()
}

// ---- Mitra's verdicts.

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct VerdictCase {
    name: String,
    contradicted: bool,
    explained: bool,
    unmeasured: i64,
}

// mitra: implements Verdicts
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Verdicts {
    name: String,
    explained: i64,
    assumed: i64,
    contradicted: i64,
    unsupported: i64,
    unmeasured: i64,
    asks: i64,
    want_contradicted: bool,
    want_explained: bool,
    want_unmeasured: i64,
}

/// The toy's model, with the evaluation `Counts` added for the cases
/// that have one.
fn judged_model(name: &str) -> v::Model {
    let mut m = counter();
    if name.starts_with("evaluated") {
        let text = String::from_utf8(m.files["model.mitra"].clone()).unwrap() + EVALUATION;
        m.files.insert("model.mitra".into(), text.into_bytes());
    }
    m
}

fn judged(c: &VerdictCase) -> Verdicts {
    let f = folder(&c.name);
    let m = judged_model(&c.name);
    for (p, bytes) in &m.files {
        std::fs::write(f.path.join(p), bytes).unwrap();
    }
    let t = Cargo { checks: checks() }.run(&f, &mitra_factory::git::tree(&f));
    let y = MitraCli { program: mitra() }.explain(&f, &m, &mitra_factory::git::tree(&f), &t);
    Verdicts {
        name: c.name.clone(),
        explained: y.explained,
        assumed: y.assumed,
        contradicted: y.contradicted,
        unsupported: y.unsupported,
        unmeasured: y.unmeasured,
        asks: y.said.0.iter().filter(|l| l.starts_with("ask[")).count() as i64,
        want_contradicted: c.contradicted,
        want_explained: c.explained,
        want_unmeasured: c.unmeasured,
    }
}

/// Builds each tree and asks Mitra.
// mitra: implements Verdicts::from
fn run_verdicts(place: &str) -> Vec<Verdicts> {
    mitra::entries::<VerdictCase>(place).iter().map(judged).collect()
}

// ---- The comparison of two models.

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct LossCase {
    name: String,
    want: i64,
}

// mitra: implements Losses
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Losses {
    name: String,
    lost: Vec<String>,
    want: i64,
}

const RULE: &str = "    rule steady: inc::capped, inc::keeps_limit |- bounded;\n";
const EVALUATION: &str = "
evaluation Counts {
    record { c: Counter } from [Counts { c: Counter { count: 0, limit: 2 } }];
    test capped(self) -> ok: bool { self.c.inc().count <= self.c.limit }
}
";

/// The toy's model text before and after the named change.
fn change(name: &str) -> (String, String) {
    let base = String::from_utf8(counter().files["model.mitra"].clone()).unwrap();
    let with = |from: &str, to: &str| {
        assert!(base.contains(from), "{name}: `{from}` is not in the toy's model");
        base.replace(from, to)
    };
    let ensure = "    ensure bounded:";
    match name {
        "same" => (base.clone(), base),
        "layout" => (base.clone(), with("claim zero: c.count == 0;", "// still zero\n        claim zero:\n            c.count == 0;")),
        "reworded_claim" => (base.clone(), with("claim zero: c.count == 0;", "claim zero: c.count <= 0;")),
        "removed_claim" => (base.clone(), with("        claim keeps_limit: c.limit == self.limit;\n", "")),
        "added_claim" => (base.clone(), with("claim zero: c.count == 0;", "claim zero: c.count == 0;\n        claim small: c.count >= 0;")),
        "reworded_ensure" => (base.clone(), with("counting never passes the limit", "counting stays under the limit")),
        "weaker_ensure" => (base.clone(), with("from (inc::capped, inc::keeps_limit, reset::zero);", "from (inc::capped, reset::zero);")),
        "removed_rule" => (with(ensure, &format!("{RULE}{ensure}")), base),
        "removed_test" => (base.clone() + EVALUATION, base),
        other => panic!("no change `{other}`"),
    }
}

fn compared(c: &LossCase) -> Losses {
    let (old, new) = change(&c.name);
    let model = |text: String| v::Model { files: [("model.mitra".to_string(), text.into_bytes())].into(), entry: "model.mitra".into() };
    let lost = MitraCli { program: mitra() }.lost(&model(old), &model(new));
    Losses { name: c.name.clone(), lost: lost.into_iter().map(|p| p.0).collect(), want: c.want }
}

/// Changes the toy's model as each case says, and compares.
// mitra: implements Losses::from
fn run_losses(place: &str) -> Vec<Losses> {
    mitra::entries::<LossCase>(place).iter().map(compared).collect()
}

#[test]
fn tools_read() {
    assert!(Path::new("builds.cases").exists(), "the tests run from the crate's folder");
    let builds = run_builds("builds.cases");
    let verdicts = run_verdicts("verdicts.cases");
    let losses = run_losses("losses.cases");
    for b in &builds {
        println!("{b:?}");
    }
    for v in &verdicts {
        println!("{v:?}");
    }
    for l in &losses {
        println!("{l:?}");
    }
    // The one run of each reader, printed as its row.
    mitra::row("run_builds", &mitra::Inputs::inputs(&("builds.cases",)), &builds);
    mitra::row("run_verdicts", &mitra::Inputs::inputs(&("verdicts.cases",)), &verdicts);
    mitra::row("run_losses", &mitra::Inputs::inputs(&("losses.cases",)), &losses);
}
