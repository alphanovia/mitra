//! What `src/plant.mitra` calls `Plant` and `Tools`: the factory run
//! through what a line of a table says, and what is seen then.

use crate::fakes::{self, Says, World};
use crate::toy;
use mitra_factory::build::{checks, Cargo};
use mitra_factory::judge::Judge;
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::scratch;
use mitra_factory::vocabulary::*;
use mitra_factory::world::{Build, Mitra};
use mitra_lang::print;
use mitra_lang::simulation::{Type, Value};
use std::collections::BTreeMap;

// ---- The model's values, read and written.

fn text(v: &Value) -> &str {
    match v {
        Value::Text(t) => t,
        _ => panic!("no text: {}", print::value(v)),
    }
}
fn number(v: &Value) -> i64 {
    match v {
        Value::Int(n) | Value::Fixed(_, n) => i64::try_from(n).unwrap(),
        _ => panic!("no number: {}", print::value(v)),
    }
}
fn items(v: &Value) -> &[Value] {
    match v {
        Value::Seq(_, vs) => vs,
        _ => panic!("no sequence: {}", print::value(v)),
    }
}
/// A value of an enum: the name of its variant, and what it holds.
fn variant(v: &Value) -> (&str, &[Value]) {
    match v {
        Value::Variant(e, i, vs) => (&e.variants[*i].0, vs),
        _ => panic!("no variant: {}", print::value(v)),
    }
}
fn texts(of: impl IntoIterator<Item = String>) -> Value {
    Value::Seq(Type::Encoded(Box::new(Type::Char)), of.into_iter().map(Value::Text).collect())
}

// ---- The factory on fake tools, its sessions scripted (tests/fakes).

fn role(v: &Value) -> Role {
    match variant(v).0 {
        "Intuition" => Role::Intuition,
        "Search" => Role::Search,
        "Compress" => Role::Compress,
        r => panic!("no role `{r}`"),
    }
}

fn left(v: &Value) -> Says {
    let good = fakes::passing();
    match variant(v) {
        ("Good", _) => good,
        ("Unsupported", n) => Says { unsupported: number(&n[0]), ..good },
        ("NoTest", _) => Says { run: 0, ..good },
        ("TestFailed", _) => Says { failed: 1, ..good },
        ("CheckFailed", _) => Says { lint: 1, ..good },
        ("Contradicted", _) => Says { contradicted: 1, ..good },
        ("Unmeasured", _) => Says { unmeasured: 1, ..good },
        (l, _) => panic!("nothing leaves `{l}`"),
    }
}

fn promises(m: &Model) -> Vec<String> {
    let empty = Model { files: BTreeMap::new(), ..m.clone() };
    mitra_factory::mitra::lost(m, &empty).into_iter().map(|p| p.0).collect()
}

// mitra: implements Plant::plays
/// One run of the factory, and what is seen in one place after it.
pub fn plays(a: &[Value]) -> Value {
    let budget = match &a[0] {
        Value::Record(_, b) => Budget { cycles: number(&b[0]), tokens: number(&b[1]), seconds: number(&b[2]), stall: number(&b[3]) },
        b => panic!("no budget: {}", print::value(b)),
    };
    let mut scripts = [vec![], vec![], vec![]];
    let mut breaks: Vec<fn(&mut World)> = vec![];
    for did in items(&a[1]) {
        let (name, of) = variant(did);
        match name {
            "Looks" => scripts[role(&of[0]) as usize].push(fakes::session(false, left(&of[1]), false)),
            "Changes" => scripts[role(&of[0]) as usize].push(fakes::session(false, left(&of[1]), true)),
            "SaysDone" => scripts[0].push(fakes::session(true, left(&of[0]), false)),
            "Sends" => {
                let mut s = fakes::session(false, fakes::passing(), false);
                s.result.as_mut().expect("a session").focus = Focus(text(&of[0]).into());
                scripts[0].push(s);
            }
            "Rewords" => {
                let mut s = fakes::session(false, fakes::passing(), true);
                s.result.as_mut().expect("a session").model = fakes::model(text(&of[1]));
                scripts[role(&of[0]) as usize].push(s);
            }
            "HarnessFails" => scripts[role(&of[0]) as usize].push(fakes::fault(text(&of[1]), 3, 7)),
            "NoMachine" => breaks.push(|w| w.no_machine = true),
            "Refused" => breaks.push(|w| w.refuse = true),
            "NoStart" => breaks.push(|w| w.fail_start = true),
            "NoCommit" => breaks.push(|w| w.fail_commit = true),
            "NoPush" => breaks.push(|w| w.fail_branch = true),
            _ => panic!("nothing does `{name}`"),
        }
    }
    let [intuition, search, compress] = scripts;
    let (factory, world) = fakes::factory(budget, intuition, search, compress);
    breaks.iter().for_each(|b| b(&mut world.borrow_mut()));
    let (branch, report) = match factory.run(&fakes::request()) {
        Ok(d) => (Some(d.branch), d.report),
        Err(r) => (None, r),
    };
    let w = world.borrow();
    let (name, of) = variant(&a[2]);
    texts(match name {
        "Stop" => vec![format!("{:?}", report.stop)],
        "Cycles" => vec![report.cycles.to_string()],
        "Spent" => vec![format!("{} tokens, {} s", report.spent.tokens, report.spent.seconds)],
        "Log" => report.log.0.clone(),
        "Lost" => report.lost.iter().map(|p| p.0.clone()).collect(),
        "Change" => Some(report.change.0.clone()).into_iter().filter(|c| !c.is_empty()).collect(),
        "Models" => [promises(&report.input), promises(&report.output)].concat(),
        "Branch" => branch.iter().map(|b| format!("{}, from {} to {}", b.name, b.from.0, b.tip.0)).collect(),
        "Commits" => w.commits.clone(),
        "Steps" => w.events.clone(),
        "Sessions" => w.briefs.iter().map(|(r, _)| format!("{r:?}")).collect(),
        "Told" => {
            let first = w.briefs.iter().find(|(r, _)| *r == role(&of[0]));
            let brief = &first.expect("a session of the role").1;
            items(&of[1]).iter().map(text).filter(|x| brief.contains(x)).map(String::from).collect()
        }
        _ => panic!("nowhere to look: `{name}`"),
    })
}

// ---- The real tools, on a program of its own.

/// A program of the toy: its `src/lib.rs`, `None` where there is nothing
/// to build.
fn source(code: &str) -> Option<String> {
    const COUNTS: &str = "    #[test]\n    fn counting_stops";
    let lib = toy::lib().replace(COUNTS, &format!("    // mitra: implements Scenario::zero\n{COUNTS}"));
    let no_tests = || lib.split("\n#[cfg(test)]").next().expect("code").to_string();
    Some(match code {
        "Counter" => lib,
        "Unformatted" => toy::unformatted(),
        "Unused" => lib.replace("        Counter { count: 0, ..self }\n", "        let unused = 0;\n        Counter { count: 0, ..self }\n"),
        "PastTheLimit" => toy::past_the_limit(false),
        "TestFails" => toy::past_the_limit(true),
        "NotPlayed" => toy::lib(),
        "Untested" => no_tests(),
        "Broken" => lib.replace("pub limit: i64", "pub limit: Missing"),
        "Nothing" => return None,
        _ => panic!("no program `{code}`"),
    })
}

/// The scenario the programs play, beside the toy's own model.
const SCENARIO: &str = "\nsubject Scenario {\n    evals resets {\n        test zero {\n            when let c = Counter::reset(Counter { count: 1, limit: 2 });\n            then c.count == 0;\n        }\n    }\n}\n";

/// What the factory's build and Mitra say of a program.
fn judged(code: &str) -> (Tests, Tally) {
    let (dir, mut model) = (scratch("toy"), toy::counter());
    model.files.get_mut("model.mitra").expect("the toy").extend(SCENARIO.bytes());
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for (path, bytes) in &model.files {
        std::fs::write(dir.join(path), bytes).unwrap();
    }
    if let Some(lib) = source(code) {
        std::fs::write(dir.join("Cargo.toml"), toy::CARGO).unwrap();
        std::fs::write(dir.join("src/lib.rs"), lib).unwrap();
    }
    let folder = Folder { path: dir.clone(), repository: String::new(), model_root: String::new(), build_root: String::new() };
    let tests = Cargo { checks: checks() }.run(&folder, &Tree::default());
    let tally = MitraCli { program: toy::mitra() }.explain(&folder, &model, &Tree::default(), &tests);
    let _ = std::fs::remove_dir_all(&dir);
    (tests, tally)
}

// mitra: implements Tools::done
pub fn done(a: &[Value]) -> Value {
    let (t, y) = judged(variant(&a[0]).0);
    Value::Truth(Judge::holds(&t, &y))
}
