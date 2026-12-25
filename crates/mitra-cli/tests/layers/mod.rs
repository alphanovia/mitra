//! What each layer of Mitra says of a text, as the model's functions of
//! the `*_evals.mitra` files name it.

use mitra_lang::agree::{self, agree, Agreement};
use mitra_lang::blame::{blame, Diagnosis, Suspect};
use mitra_lang::check::check;
use mitra_lang::evidence::Ledger;
use mitra_lang::explain::{explain, Explanation, Settings, Verdict};
use mitra_lang::expression::{self, eval, substitute, Fault};
use mitra_lang::judgement;
use mitra_lang::linear;
use mitra_lang::model::{self, Model};
use mitra_lang::numbers;
use mitra_lang::parse::{parse, parse_prop};
use mitra_lang::print;
use mitra_lang::simulation::{self, lies_in, Arithmetic, Bounds, Budget, Calls, Division, Exact, Numbers, Overflow, Ranges, Rational, Simulation, Span, Type, Undefined, Value};
use mitra_lang::store;
use mitra_lang::structure::{dangling, unsaid};
use num_rational::BigRational;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn text(v: &Value) -> &str {
    match v {
        Value::Text(s) => s,
        _ => panic!("no text: {}", print::value(v)),
    }
}
fn number(v: &Value) -> i64 {
    match v {
        Value::Int(n) => i64::try_from(n).unwrap(),
        _ => panic!("no number: {}", print::value(v)),
    }
}
fn written(s: impl Into<String>) -> Value {
    Value::Text(s.into())
}
fn texts(of: impl IntoIterator<Item = String>) -> Value {
    Value::Seq(Type::Encoded(Box::new(Type::Char)), of.into_iter().map(Value::Text).collect())
}
/// The values of a sequence.
fn items(v: &Value) -> &[Value] {
    match v {
        Value::Seq(_, vs) => vs,
        _ => panic!("no sequence: {}", print::value(v)),
    }
}
/// The model a table's text writes, which must be a good one: a slip in
/// a table is said as one, not as what the layer gave.
fn good(source: &str) -> Model {
    let m = parse(source).unwrap_or_else(|e| panic!("the table's model does not read: {e}\n{source}"));
    let errors: Vec<String> = check(&m).iter().map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "the table's model has errors: {}\n{source}", errors.join("\n"));
    m
}

// mitra: implements Mitra::check_found
/// The errors `check` finds in a model, each with where it is.
pub fn check_found(a: &[Value]) -> Value {
    texts(match parse(text(&a[0])) {
        Ok(m) => check(&m).iter().map(|e| format!("{} {}", e.code, e.at)).collect(),
        Err(e) => vec![e.code.to_string()],
    })
}

// mitra: implements Mitra::structure_found
/// The promises of a model that rest on nothing, each with where it is.
pub fn structure_found(a: &[Value]) -> Value {
    texts(dangling(&good(text(&a[0]))).iter().map(|e| format!("{} {}", e.code, e.at)))
}

// mitra: implements Mitra::structure_unsaid
/// The functions a model says nothing of, each with where it is.
pub fn structure_unsaid(a: &[Value]) -> Value {
    texts(unsaid(&good(text(&a[0]))).iter().map(|e| format!("{} {}", e.code, e.at)))
}

// mitra: implements Mitra::structure_carries
/// How many promises the error on one of them says stand on it.
pub fn structure_carries(a: &[Value]) -> Value {
    let found = dangling(&good(text(&a[0])));
    let one = found.iter().find(|e| e.at.to_string() == text(&a[1])).unwrap_or_else(|| panic!("no error on `{}`", text(&a[1])));
    let note = one.message.lines().find_map(|l| l.trim().strip_prefix("= note: "));
    let said = note.map_or(0, |n| n.split(' ').next().unwrap().parse::<i64>().unwrap());
    Value::Int(said.into())
}

// mitra: implements Mitra::agree_found
/// The findings of `agree` on a model, each with where it is.
pub fn agree_found(a: &[Value]) -> Value {
    let (_, found) = agree(&good(text(&a[0])), &Default::default());
    texts(found.iter().map(|f| format!("{} {}", f.code, f.at)))
}

// mitra: implements Mitra::agree_decides
/// How one comparison of a function comes out.
pub fn agree_decides(a: &[Value]) -> Value {
    let (all, _) = agree(&good(text(&a[0])), &Default::default());
    let mut of = all.iter().filter(|c| c.at.to_string() == text(&a[1]) && c.against == text(&a[2]));
    let (Some(one), None) = (of.next(), of.next()) else {
        panic!("not one comparison `{}` of `{}`: {:?}", text(&a[2]), text(&a[1]), all.iter().map(|c| &c.against).collect::<Vec<_>>());
    };
    written(match one.agreement {
        Agreement::Holds => "holds",
        Agreement::Unknown { .. } | Agreement::Endless { .. } => "unknown",
        Agreement::Open { .. } => "open",
        _ => "fails",
    })
}

// mitra: implements Mitra::agree_within
/// How one claim of a model comes out with so many calls, each so deep.
pub fn agree_within(a: &[Value]) -> Value {
    let budget = Budget { steps: number(&a[2]) as usize, depth: number(&a[3]) as usize };
    let (all, _) = agree(&good(text(&a[0])), &agree::Settings { budget, ..Default::default() });
    let against = format!("claim `{}`", text(&a[1]));
    let one = all.iter().find(|c| c.against == against).unwrap_or_else(|| panic!("no {against}: {all:?}"));
    written(match &one.agreement {
        Agreement::Holds => "holds".to_string(),
        Agreement::Unknown { why } => format!("unknown: {why}"),
        _ => "fails".to_string(),
    })
}

// mitra: implements Mitra::parse_refuses
/// The error a text is refused with, and its place.
pub fn parse_refuses(a: &[Value]) -> Value {
    written(match parse(text(&a[0])) {
        Ok(_) => String::new(),
        Err(e) => format!("{} {}:{}", e.code, e.at.line, e.at.column),
    })
}

// mitra: implements Mitra::print_written
/// A text read, then written back.
pub fn print_written(a: &[Value]) -> Value {
    written(print::print(&good(text(&a[0]))))
}

/// Why a run gave nothing, in a word.
fn why(fault: &Fault<Undefined>) -> String {
    match fault {
        Fault::Stuck => "stuck".to_string(),
        Fault::Op(u) => match u {
            Undefined::DivisionByZero => "division by zero".to_string(),
            Undefined::Unknown(call) => format!("no value for {call}"),
            Undefined::Budget(_) => "budget".to_string(),
            Undefined::Outside(_) => "outside its range".to_string(),
            Undefined::Index(_) => "no such place".to_string(),
            Undefined::EndlessRepeat { .. } => "never ends".to_string(),
            Undefined::Overflow(_) => "overflow".to_string(),
            Undefined::Ambiguous(_) => "two values given".to_string(),
            Undefined::Split(_) => "split".to_string(),
        },
    }
}

/// The functions of a model that is `with`, and `run::it` of `takes`
/// that gives the expression `e` of type `t`, under a setting.
fn running(with: &str, takes: &str, t: &str, e: &str, setting: &str) -> Arc<Calls> {
    Arc::new(model::calls(&good(&format!("{with}\nsubject run {{ fn it({takes}) -> r: {t} {{ {e} }} }}"))).unwrap().arithmetic(set(setting)))
}

/// The settings a table names: none, or one of them.
fn set(name: &str) -> Arithmetic {
    let plain = Arithmetic::default();
    match name {
        "" => plain,
        "wrap" => Arithmetic { overflow: Overflow::Wrap, ..plain },
        "clamp" => Arithmetic { overflow: Overflow::Clamp, ..plain },
        "floor" => Arithmetic { division: Division::Floor, ..plain },
        _ => panic!("no setting `{name}`"),
    }
}

/// What an expression gives, run with these functions, or why nothing.
fn run(calls: Arc<Calls>) -> Value {
    let (call, values) = simulation::call_at("run::it", &[]);
    written(match eval(&Exact { calls, ..Exact::default() }, &values, &call) {
        Ok(v) => print::value(&v),
        Err(fault) => format!("none: {}", why(&fault)),
    })
}

/// Whether what `run::it` gives, for each `n` from `low` to `high`, lies
/// in the bounds read for all of them at once.
fn bounded(calls: Arc<Calls>, low: i64, high: i64) -> Value {
    let exact = Exact { calls: calls.clone(), ..Exact::default() };
    let (call, values) = simulation::call_at("run::it", &[Value::Int(low.into())]);
    let name = values.into_keys().next().unwrap();
    let all = Bounds { span: Span::Number(Numbers::Int, Some(Rational::integer(low)), Some(Rational::integer(high))), may_fault: false };
    let bounds = eval(&Ranges { calls }, &[(name.clone(), all)].into(), &call);
    Value::Truth((low..=high).all(|n| {
        let one = eval(&exact, &[(name.clone(), Value::Int(n.into()))].into(), &call);
        match (&one, &bounds) {
            (Ok(v), Ok(b)) => lies_in(v, &b.span),
            (Err(_), Ok(b)) => b.may_fault,
            (Err(_), Err(_)) => true,
            (Ok(_), Err(_)) => false,
        }
    }))
}

// mitra: implements Mitra::simulation_gives
/// What an expression gives, run beside the functions `with`.
pub fn simulation_gives(a: &[Value]) -> Value {
    run(running(text(&a[0]), "", text(&a[1]), text(&a[2]), ""))
}

// mitra: implements Mitra::simulation_under
/// What an expression gives under a setting.
pub fn simulation_under(a: &[Value]) -> Value {
    run(running("", "", text(&a[1]), text(&a[2]), text(&a[0])))
}

// mitra: implements Mitra::simulation_holds
/// Whether the bounds of an expression of `n` hold what it gives.
pub fn simulation_holds(a: &[Value]) -> Value {
    bounded(running(text(&a[0]), "n: integer", text(&a[3]), text(&a[4]), ""), number(&a[1]), number(&a[2]))
}

// mitra: implements Mitra::simulation_holds_under
/// The same, under a setting.
pub fn simulation_holds_under(a: &[Value]) -> Value {
    bounded(running("", "n: integer", text(&a[3]), text(&a[4]), text(&a[0])), number(&a[1]), number(&a[2]))
}

/// The bounds of a whole number, as a range writes them.
fn ends(b: &Bounds) -> String {
    let Span::Number(_, low, high) = &b.span else { panic!("no bounds of a number: {b:?}") };
    let end = |e: &Option<Rational>| e.as_ref().map_or(String::new(), |r| r.numer().to_string());
    format!("{}..={}{}", end(low), end(high), if b.may_fault { " or a fault" } else { "" })
}
/// A whole number from `low` to `high`, by bounds.
fn from_to(low: i64, high: i64) -> Bounds {
    Bounds { span: Span::Number(Numbers::Int, Some(Rational::integer(low)), Some(Rational::integer(high))), may_fault: false }
}

// mitra: implements Mitra::simulation_keeps
/// The bounds of `n` and of `m` an expression keeps.
pub fn simulation_keeps(a: &[Value]) -> Value {
    let m = good(&format!("subject run {{ fn it(n: integer, m: integer) -> r: bool {{ {} }} }}", text(&a[2])));
    let e = m.parts.iter().find(|p| p.name == "run").unwrap().functions[0].body.clone().unwrap();
    let over = ["n", "m"].map(|x| (x.to_string(), Type::Int));
    let bounds = ["n", "m"].map(|x| (x.to_string(), from_to(number(&a[0]), number(&a[1])))).into();
    let kept = Ranges::default().kept(&over, &bounds, &e);
    written(kept.map_or("none".to_string(), |k| format!("n in {}, m in {}", ends(&k["n"]), ends(&k["m"]))))
}

// mitra: implements Mitra::simulation_spans
/// The bounds of what an expression gives.
pub fn simulation_spans(a: &[Value]) -> Value {
    let calls = running(text(&a[0]), "n: integer", "integer", text(&a[3]), "");
    let (call, values) = simulation::call_at("run::it", &[Value::Int(0.into())]);
    let name = values.into_keys().next().unwrap();
    let bounds = eval(&Ranges { calls }, &[(name, from_to(number(&a[1]), number(&a[2])))].into(), &call);
    written(bounds.map_or_else(|fault| format!("none: {}", why(&fault)), |b| ends(&b)))
}

/// A pair of whole numbers, as the crate's ratio of them.
fn ratio(v: &Value) -> BigRational {
    match v {
        Value::Record(_, of) => match &of[..] {
            [Value::Int(above), Value::Int(below)] => BigRational::new(above.clone(), below.clone()),
            _ => panic!("no pair: {}", print::value(v)),
        },
        _ => panic!("no pair: {}", print::value(v)),
    }
}
/// What the crate's operation gives of two ratios, as a pair.
fn of_ratios(a: &[Value], op: impl Fn(BigRational, BigRational) -> BigRational) -> Value {
    let z = op(ratio(&a[0]), ratio(&a[1]));
    let Type::Record(pair) = simulation::tuple(vec![Type::Int, Type::Int]) else { unreachable!() };
    Value::Record(pair, vec![Value::Int(z.numer().clone()), Value::Int(z.denom().clone())])
}

// mitra: implements num::plus
pub fn num_plus(a: &[Value]) -> Value {
    of_ratios(a, |x, y| x + y)
}

// mitra: implements num::minus
pub fn num_minus(a: &[Value]) -> Value {
    of_ratios(a, |x, y| x - y)
}

// mitra: implements num::times
pub fn num_times(a: &[Value]) -> Value {
    of_ratios(a, |x, y| x * y)
}

// mitra: implements num::over
pub fn num_over(a: &[Value]) -> Value {
    of_ratios(a, |x, y| x / y)
}

// mitra: implements Mitra::expression_writes
/// An expression written in place of a name of another: the text, its
/// type, and what it gives at x = 5 and y = 7.
pub fn expression_writes(a: &[Value]) -> Value {
    let body = |t: &str, e: &str| {
        let m = good(&format!("subject run {{ fn it(x: integer, y: integer) -> r: {t} {{ {e} }} }}"));
        let run = m.parts.iter().find(|p| p.name == "run").unwrap();
        run.functions[0].body.clone().unwrap()
    };
    let s = substitute(&body(text(&a[0]), text(&a[1])), text(&a[2]), &body("integer", text(&a[3])));
    let types = ["x", "y"].map(|n| (n.to_string(), Type::Int)).into();
    let t = expression::check(&Simulation::default(), &types, &s);
    let values = [("x".to_string(), Value::Int(5.into())), ("y".to_string(), Value::Int(7.into()))].into();
    let gives = match eval(&Exact::default(), &values, &s) {
        Ok(v) => print::value(&v),
        Err(fault) => format!("none: {}", why(&fault)),
    };
    let Type::Record(three) = simulation::tuple(vec![Type::Encoded(Box::new(Type::Char)); 3]) else { unreachable!() };
    Value::Record(three, vec![written(print::sim(&s)), written(t.map_or("none".to_string(), |t| print::type_(&t))), written(gives)])
}

/// What `explain` says of a model, given a store.
fn explained(source: &str, evidence: &str) -> (Model, Ledger, Explanation) {
    let (m, refused) = store::tied(&good(source), evidence).unwrap_or_else(|e| panic!("the table's store does not read: {e}\n{evidence}"));
    assert!(refused.is_empty(), "the table's store: {refused:?}");
    let (ledger, refused): (Ledger, _) = store::read_store("store", evidence, &m, &m.ties).unwrap_or_else(|e| panic!("{e}\n{evidence}"));
    // A review of what the model no longer says is dropped: a line may be
    // about that (`evidence::pinned`).
    assert!(refused.iter().all(|f| f.code == mitra_lang::catalogue::R018), "the table's store: {refused:?}");
    let e = explain(&m, &ledger, &Settings::default());
    (m, ledger, e)
}

// mitra: implements Mitra::explain_says
/// The verdict on one statement of a model, given a store.
pub fn explain_says(a: &[Value]) -> Value {
    let (m, _, e) = explained(text(&a[0]), text(&a[1]));
    let of = parse_prop(text(&a[2]), &m).unwrap_or_else(|e| panic!("the table's statement does not read: {e}"));
    let found = e.verdicts.iter().find(|v| v.prop == of);
    written(match found.map(|v| &v.verdict) {
        None => "none",
        Some(Verdict::Explained) => "explained",
        Some(Verdict::Assumed { .. }) => "assumed",
        Some(Verdict::Contradicted { .. }) => "contradicted",
        Some(Verdict::Unsupported) => "unsupported",
    })
}

// mitra: implements Mitra::explain_found
/// The findings of `explain` on a model, given a store.
pub fn explain_found(a: &[Value]) -> Value {
    let (_, _, e) = explained(text(&a[0]), text(&a[1]));
    texts(e.findings.iter().map(|f| format!("{} {}", f.code, f.at)))
}

/// What a diagnosis drops: a measurement or a review by its voice, a
/// taking by what it says.
fn dropped(ledger: &Ledger, d: &Diagnosis) -> String {
    let dropped = d.suspects.iter().map(|s| match s {
        Suspect::Measurement(i) => ledger.measurements[*i].by.clone(),
        Suspect::Review(i) => ledger.reviews[*i].by.clone(),
        Suspect::Taking(t) => print::print_prop(&t.prop),
    });
    dropped.collect::<Vec<_>>().join(" + ")
}

// mitra: implements Mitra::blame_doubted
/// Each diagnosis of `blame`, first the likeliest, by what it drops.
pub fn blame_doubted(a: &[Value]) -> Value {
    let (m, ledger, e) = explained(text(&a[0]), text(&a[1]));
    let b = blame(&m, &e, &Default::default());
    texts(b.diagnoses.iter().map(|d| dropped(&ledger, d)))
}

// mitra: implements Mitra::blame_first
/// The first diagnoses `mitra blame` lists, by doubt, and what each
/// drops.
pub fn blame_first(a: &[Value]) -> Value {
    let (m, ledger, e) = explained(text(&a[0]), text(&a[1]));
    let ranked = numbers::Numbers::of(&e, &Default::default()).rank(&blame(&m, &e, &Default::default()));
    texts(ranked.iter().take(number(&a[2]) as usize).map(|(d, _)| dropped(&ledger, d)))
}

// mitra: implements Mitra::ended
/// How a command of the program ends on a model: its exit code, and
/// whether it answered: the last line each command says its answer in, or
/// the crate written.
pub fn ended(a: &[Value]) -> Value {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mitra-ended-{}-{run}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(dir.join("m.mitra"), text(&a[1])).unwrap();
    let mut args = vec![text(&a[0]), "m.mitra"];
    match args[0] {
        "generate" => args.extend(["--out", "out"]),
        "check" | "mc" | "search" | "trace" | "ties" => {}
        _ => args.push("--no-test"),
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&dir).args(&args).output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let answered = match args[0] {
        "generate" => dir.join("out/src").exists(),
        "check" => said.contains("; agree: "),
        command => said.lines().any(|l| l.starts_with(&format!("{command}: "))),
    };
    std::fs::remove_dir_all(&dir).unwrap();
    let exit = i64::from(out.status.code().unwrap());
    let Type::Record(tuple) = simulation::tuple(vec![Type::Int, Type::Truth]) else { unreachable!() };
    Value::Record(tuple, vec![Value::Int(exit.into()), Value::Truth(answered)])
}

/// A folder of a table's files, taken away once its line is played.
struct Folder(PathBuf);

impl Folder {
    fn of(files: &Value) -> Folder {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!("mitra-evals-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        for file in items(files) {
            let Value::Record(_, of) = file else { panic!("no file: {}", print::value(file)) };
            let at = root.join(text(&of[0]));
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text(&of[1])).unwrap();
        }
        Folder(root)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `mitra` run in a folder of these files, its command line's words
/// apart by a space.
fn mitra(files: &Value, args: &Value) -> Output {
    let folder = Folder::of(files);
    let at: &Path = &folder.0;
    Command::new(env!("CARGO_BIN_EXE_mitra")).args(text(args).split(' ')).current_dir(at).output().unwrap()
}

// mitra: implements Mitra::exits
/// What `mitra` exits with.
pub fn exits(a: &[Value]) -> Value {
    Value::Int(mitra(&a[0], &a[1]).status.code().expect("killed").into())
}

// mitra: implements Mitra::says
/// How many of the lines `mitra` prints hold a text.
pub fn says(a: &[Value]) -> Value {
    let out = mitra(&a[0], &a[1]);
    let all = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
    if std::env::var_os("MITRA_EVALS_SHOW").is_some() {
        eprintln!("==== {} | {}\n{all}", text(&a[1]), text(&a[2]));
    }
    Value::Int(all.lines().filter(|l| l.contains(text(&a[2]))).count().into())
}

// mitra: implements cargo::prints
/// What `cargo test` prints in a folder of these files, but for what cargo
/// says of building and of failing, how long it took and the hashes.
pub fn cargo_prints(a: &[Value]) -> Value {
    let folder = Folder::of(&a[0]);
    let command: Vec<String> = "cargo test".split(' ').chain(text(&a[1]).split(' ')).map(str::to_string).collect();
    let all = mitra_rust_reader::run::cargo_test(&folder.0, &command).unwrap();
    // An error of cargo's goes on till the next binary.
    let mut failing = false;
    let mut said = vec![];
    for line in all.lines() {
        let begins = ["Running ", "Doc-tests "].iter().any(|b| line.trim_start().starts_with(b));
        failing = !begins && (failing || line.starts_with("error"));
        let of_building = ["Blocking ", "Compiling ", "Finished ", "warning"].iter().any(|b| line.trim_start().starts_with(b));
        if failing || of_building || line.trim().is_empty() {
            continue;
        }
        let line = if begins { line.trim_start() } else { line };
        let line = line.split("; finished in ").next().unwrap();
        said.push(match line.rsplit_once('-') {
            Some((name, hash)) if begins && hash.ends_with(')') => format!("{name}-HASH)"),
            _ => line.to_string(),
        });
    }
    texts(said)
}

// mitra: implements Mitra::asserts
/// What a test prints with the asserts of the mitra crate, built and run
/// by cargo: its lines for Mitra, then how it ended.
pub fn asserts(a: &[Value]) -> Value {
    // One at a time: they build in one folder, as one crate.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let files = [
        a_file("Cargo.toml", format!("[package]\nname = \"asserts\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dev-dependencies]\nmitra = {{ package = \"mitra-rust-test\", path = \"{root}/rust/mitra-rust-test\" }}\n\n[workspace]\n")),
        a_file("src/lib.rs", format!("#![cfg(test)]\n#![allow(unused)]\nuse mitra::{{assert, assert_eq}};\n{}\n#[test]\nfn it() {{ {} }}\n", text(&a[0]), text(&a[1]))),
    ];
    let folder = Folder::of(&Value::Seq(Type::Int, files.to_vec()));
    let out = Command::new("cargo")
        .current_dir(&folder.0)
        .env("CARGO_TARGET_DIR", format!("{root}/target/asserts"))
        .args(["test", "--", "--show-output"])
        .output()
        .unwrap();
    let all = String::from_utf8(out.stdout).unwrap();
    let mut said: Vec<String> = all.lines().filter_map(|l| l.strip_prefix("mitra: ")).map(|l| l.replace("asserts::", "")).collect();
    let mut after = all.lines().skip_while(|l| !l.contains(" panicked at ")).skip(1);
    said.push(match (all.contains("test it ... ok"), after.next()) {
        (true, _) => "passed".to_string(),
        (false, Some(why)) => why.to_string(),
        (false, None) => panic!("the table's test did not run:\n{}", String::from_utf8_lossy(&out.stderr)),
    });
    texts(said)
}

/// A file of a folder: its place and its text.
fn a_file(at: &str, of: String) -> Value {
    let t = || Type::Encoded(Box::new(Type::Char));
    let Type::Record(pair) = simulation::tuple(vec![t(), t()]) else { unreachable!() };
    Value::Record(pair, vec![written(at), Value::Text(of)])
}

// mitra: implements Mitra::parse_makes
/// The functions of a model once it is read, those made of a generic one
/// among them.
pub fn parse_makes(a: &[Value]) -> Value {
    let m = good(text(&a[0]));
    texts(m.parts.iter().flat_map(|p| p.functions.iter().map(|f| format!("{}::{}", p.name, f.name))))
}

/// Propositions, each with where it is said.
fn said(of: Vec<(model::Path, judgement::Prop)>) -> Value {
    texts(of.iter().map(|(at, p)| format!("{at} = {}", print::print_prop(p))))
}

// mitra: implements Mitra::model_props
/// The propositions of a model.
pub fn model_props(a: &[Value]) -> Value {
    said(model::props(&good(text(&a[0]))))
}

// mitra: implements Mitra::model_leaves
/// Those nothing in the model concludes.
pub fn model_leaves(a: &[Value]) -> Value {
    let (m, refused) = store::tied(&good(text(&a[0])), text(&a[1])).unwrap();
    assert!(refused.is_empty(), "the table's store: {refused:?}");
    said(model::leaves(&m))
}

// mitra: implements Mitra::model_unheld
/// The propositions of a model its leaves do not give, by its rules and
/// its links, one after the other until nothing more follows.
pub fn model_unheld(a: &[Value]) -> Value {
    let m = good(text(&a[0]));
    let known = model::judgement(&m);
    let all = model::props(&m);
    let mut held: BTreeSet<judgement::Prop> = model::leaves(&m).into_iter().map(|(_, p)| p).collect();
    loop {
        let before = held.len();
        for (_, link) in &all {
            if let (Some(premises), Some(posts)) = (known.premises(link), known.posts(link)) {
                if premises.iter().all(|p| held.contains(p)) {
                    held.extend(posts.iter().cloned());
                }
            }
        }
        if held.len() == before {
            break;
        }
    }
    said(all.into_iter().filter(|(_, p)| !held.contains(p)).collect())
}

// mitra: implements Mitra::model_levels
/// How much of each thing a model states.
pub fn model_levels(a: &[Value]) -> Value {
    texts(model::levels(&good(text(&a[0]))).iter().map(|(at, level)| format!("{} {at}", format!("{level:?}").to_lowercase())))
}

// mitra: implements Mitra::linear_follows
/// Whether linear arithmetic shows the last text from the others, of the
/// integers `a`, `b`, `c` and the sequence `xs`.
pub fn linear_follows(a: &[Value]) -> Value {
    let given = items(&a[0]).iter().enumerate().map(|(i, h)| format!("claim h{i}: {};", text(h)));
    let of = format!(
        "subject s {{ fn f(a: integer, b: integer, c: integer, xs: [integer]) -> r: integer where {{ {} claim goal: {}; }} }}",
        given.collect::<Vec<_>>().join(" "),
        text(&a[1])
    );
    let m = good(&of);
    let claims: Vec<_> = m.parts[0].functions[0].claims.iter().map(|c| c.holds.clone()).collect();
    let (goal, given) = claims.split_last().unwrap();
    Value::Truth(linear::holds(given, goal))
}
