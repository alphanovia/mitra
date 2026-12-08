//! Evaluations (the user's form, 2026-12-08): a part kind whose record
//! is one entry of a dataset and whose `test`s must be true, of each
//! entry, of all of them, or once. They judge the model and the system
//! together: `check` runs each test on the model (A029 when false, naming
//! the entry); `explain` runs the model's test in the world each measured
//! run of the system's test gave (X024 when the system's test said
//! otherwise), asks for what no run measured (X022, X023), and reads the
//! entries the system's reader gave (`fn from`). An ensure may rest on a
//! test.

use mitra_lang::agree::{agree, Agreement, Settings as AgreeSettings};
use mitra_lang::catalogue::{Code, A029, M008, M040, M041, M042, M043, M044, P027, P028, X022, X023, X024};
use mitra_lang::check::check;
use mitra_lang::evidence::{Ledger, Measurement};
use mitra_lang::explain::{explain, Settings, Verdict};
use mitra_lang::judgement::Prop;
use mitra_lang::model::{Entries, Model, Path};
use mitra_lang::parse::{load, parse, Project};
use mitra_lang::print::print;
use mitra_lang::simulation::Value;

const GATE: &str = "subject enum Verdict { Noise, Real, Malicious }
subject record Message { text: [~char] }
subject Gate {
    fn screen(m: Message) -> v: Verdict where {
        examples {
            (Message { text: \"\" }) -> Verdict::Noise,
            (Message { text: \"hi\" }) -> Verdict::Real,
            (Message { text: \"rm\" }) -> Verdict::Malicious
        }
    }
    ensure quiet: \"an empty message is never shown as a real one\" from (Spotting::noise);
}
";

const SPOTTING: &str = "evaluation Spotting {
    record { m: Message, truth: Verdict } from [
        Spotting { m: Message { text: \"\" }, truth: Verdict::Noise },
        Spotting { m: Message { text: \"hi\" }, truth: Verdict::Real },
        Spotting { m: Message { text: \"rm\" }, truth: Verdict::Malicious }
    ];
    test noise(self) -> ok: bool { self.m.text != \"\" || Gate::screen(self.m) == Verdict::Noise }
    test labelled(self) -> ok: bool { Gate::screen(self.m) == self.truth }
    test caught(runs: [Spotting]) -> ok: bool {
        let hits = runs.fold(n: 0) { r -> if Gate::screen(r.m) == r.truth { n + 1 } else { n } };
        hits == runs.len()
    }
    test once() -> ok: bool { Gate::screen(Message { text: \"\" }) == Verdict::Noise }
}
";

fn model(text: &str) -> Model {
    parse(text).unwrap_or_else(|e| panic!("{e}"))
}
fn codes(m: &Model) -> Vec<Code> {
    check(m).iter().map(|e| e.code).collect()
}
fn path(p: &str) -> Path {
    Path::to(&p.split("::").collect::<Vec<_>>())
}

#[test]
fn an_evaluation_is_read_and_written_back() {
    let m = model(&format!("{GATE}{SPOTTING}"));
    assert_eq!(check(&m), vec![]);
    let e = m.parts.iter().find(|p| p.name == "Spotting").unwrap();
    assert_eq!(e.kind, mitra_lang::model::Kind::Evaluation);
    assert_eq!(e.tests, vec!["noise", "labelled", "caught", "once"]);
    assert_eq!(e.values().map(<[Value]>::len), Some(3));
    let printed = print(&m);
    assert!(printed.contains("evaluation Spotting {"), "{printed}");
    assert!(printed.contains("    test noise(self) -> ok: bool"), "{printed}");
    assert!(printed.contains("} from [Spotting { m: Message { text: \"\" }, truth: Noise }"), "{printed}");
    assert_eq!(print(&model(&printed)), printed);
}

#[test]
fn check_runs_each_test_on_the_model() {
    let m = model(&format!("{GATE}{SPOTTING}"));
    let (agreed, findings) = agree(&m, &AgreeSettings::default());
    let tests: Vec<_> = agreed.iter().filter(|a| a.at.names[0] == "Spotting").collect();
    // Three entries for each of two tests, one run on all, one once.
    assert_eq!(tests.len(), 8);
    assert!(tests.iter().all(|a| a.agreement == Agreement::Holds), "{tests:?}");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn a_test_the_model_fails_names_the_entry() {
    let wrong = GATE.replace("(Message { text: \\\"rm\\\" }) -> Verdict::Malicious", "(Message { text: \\\"rm\\\" }) -> Verdict::Real");
    let wrong = wrong.replace("(Message { text: \"rm\" }) -> Verdict::Malicious", "(Message { text: \"rm\" }) -> Verdict::Real");
    let m = model(&format!("{wrong}{SPOTTING}"));
    let (_, findings) = agree(&m, &AgreeSettings::default());
    let failed: Vec<String> = findings.iter().filter(|f| f.code == A029).map(|f| f.to_string()).collect();
    assert_eq!(failed.len(), 2, "{failed:?}");
    assert!(failed.iter().any(|f| f.contains("test `labelled` on entry 2") && f.contains("Spotting { m: Message { text: \"rm\" }, truth: Malicious }")), "{failed:?}");
    assert!(failed.iter().any(|f| f.contains("test `caught` on all 3 entries")), "{failed:?}");
}

#[test]
fn a_call_with_no_value_leaves_the_run_unknown_said_aloud() {
    let unknown = GATE.replace(",\n            (Message { text: \"rm\" }) -> Verdict::Malicious", "");
    let m = model(&format!("{unknown}{SPOTTING}"));
    let (agreed, _) = agree(&m, &AgreeSettings::default());
    let entry = agreed.iter().find(|a| a.against == "test `labelled` on entry 2").unwrap();
    assert!(matches!(&entry.agreement, Agreement::Unknown { why } if why.contains("`Gate::screen` has no value there")), "{entry:?}");
}

#[test]
fn a_test_has_the_shape_of_one() {
    let bad = "subject Calc { fn f(x: integer) -> y: integer { x } }
evaluation E {
    record { x: integer } from [E { x: 1 }];
    test two(a: integer, b: integer) -> ok: bool { a == b }
    test number(self) -> n: integer { self.x }
    test none(self) -> ok: bool;
}";
    let m = model(bad);
    let errors = check(&m);
    assert_eq!(errors.iter().filter(|e| e.code == M040).count(), 2, "{errors:?}");
    assert_eq!(errors.iter().filter(|e| e.code == M041).count(), 1, "{errors:?}");
}

#[test]
fn a_test_or_entries_outside_an_evaluation_are_refused() {
    let e = parse("subject S { test t() -> ok: bool { true } }").unwrap_err();
    assert_eq!(e.code, P027);
    let e = parse("subject S { record { x: integer } from [S { x: 1 }]; }").unwrap_err();
    assert_eq!(e.code, P027);
}

#[test]
fn entries_fit_the_tests_and_the_record() {
    // Tests of entries, and no entries.
    let none = model("evaluation E { record { x: integer } test t(self) -> ok: bool { self.x > 0 } }");
    assert!(codes(&none).contains(&M043));
    // No entry at all: a test over none passes on nothing.
    let empty = model("evaluation E { record { x: integer } from []; test t(self) -> ok: bool { self.x > 0 } }");
    assert!(codes(&empty).contains(&M043));
    // An entry known in part.
    let part = model("evaluation E { record { x: integer, y: integer } from [E { x: 1, y: _ }]; test t(self) -> ok: bool { self.x > 0 } }");
    assert!(codes(&part).contains(&M043), "{:?}", check(&part));
    // A test of the whole set is `[Self]`.
    let all = model("evaluation E { record { x: integer } from [E { x: 1 }]; test t(runs: [E]) -> ok: bool { runs.len() > 0 } }");
    assert_eq!(check(&all), vec![]);
}

#[test]
fn a_reader_takes_a_place_and_gives_entries() {
    let wrong = model("evaluation E { record { x: integer } from \"e.jsonl\"; fn from(n: integer) -> e: [E]; test t(self) -> ok: bool { self.x > 0 } }");
    assert!(codes(&wrong).contains(&M044), "{:?}", check(&wrong));
    let bodied = model("evaluation E { record { x: integer } from \"e.jsonl\"; fn from(place: [~char]) -> entries: [E] { [] } test t(self) -> ok: bool { self.x > 0 } }");
    assert!(codes(&bodied).contains(&M044));
}

#[test]
fn the_system_never_calls_into_an_evaluation() {
    let m = model("subject S { fn f() -> b: bool { E::least() > 0 } }
evaluation E { fn least() -> n: integer { 90 } test t() -> ok: bool { least() > 0 } }");
    assert!(codes(&m).contains(&M042), "{:?}", check(&m));
}

#[test]
fn an_ensure_of_another_part_may_rest_on_a_test() {
    let m = model(&format!("{GATE}{SPOTTING}"));
    assert!(!codes(&m).contains(&M008));
    // Not on a plain function of it.
    let other = model(&format!("{}{SPOTTING}", GATE.replace("from (Spotting::noise)", "from (Spotting::nothing)")));
    assert!(codes(&other).contains(&mitra_lang::catalogue::M007));
}

#[test]
fn entries_are_read_from_a_file_of_values() {
    let model_text = "subject record Pair { a: integer, b: integer }
evaluation Sums {
    record { p: Pair, sum: integer } from \"sums.values\";
    test adds(self) -> ok: bool { self.p.a + self.p.b == self.sum }
}";
    let files = vec![(
        "evals/sums.values".to_string(),
        "// a + b\nSums { p: Pair { a: 1, b: 2 }, sum: 3 }\n\nSums { p: Pair { a: 2, b: 2 }, sum: 5 }\n".to_string(),
    )];
    let project = Project { files, model: Some("evals/model.mitra".to_string()) };
    let m = load(model_text, &project, &Default::default()).unwrap_or_else(|e| panic!("{}", e.error));
    let e = m.parts.iter().find(|p| p.name == "Sums").unwrap();
    assert_eq!(e.values().map(<[Value]>::len), Some(2));
    let (_, findings) = agree(&m, &AgreeSettings::default());
    assert!(findings.iter().any(|f| f.code == A029 && f.message.contains("entry 1")), "{findings:?}");
    // A line that is no entry: said with its file and line.
    let bad = Project {
        files: vec![("evals/sums.values".to_string(), "Sums { p: Pair { a: 1, b: 2 }, sum: 3 }\nSums { p: 3 }\n".to_string())],
        model: Some("evals/model.mitra".to_string()),
    };
    let e = load(model_text, &bad, &Default::default()).unwrap_err();
    assert_eq!(e.error.code, P028);
    assert_eq!(e.file, "evals/sums.values");
    assert_eq!(e.error.at.line, 2);
    // No file there.
    let none = Project { files: vec![], model: Some("evals/model.mitra".to_string()) };
    assert_eq!(load(model_text, &none, &Default::default()).unwrap_err().error.code, P028);
}

const READ: &str = "subject record Run { tokens: integer, limit: integer }
evaluation Runs {
    record { run: Run } from \"runs.jsonl\";
    fn from(place: [~char]) -> entries: [Runs];
    test within(self) -> ok: bool { self.run.tokens <= self.run.limit }
}";

fn read(entries: Vec<Value>, model: &Model) -> Measurement {
    let runs = model.parts.iter().find(|p| p.name == "Runs").unwrap();
    let t = runs.records[0].type_();
    Measurement {
        inputs: vec![(path("Runs::from::place"), Value::Text("runs.jsonl".to_string()))],
        outputs: vec![(path("Runs::from::entries"), Value::Seq(t, entries))],
        seen: true,
        count: 1,
        by: "test:runs_read".to_string(),
        effects: Default::default(),
        world: Default::default(),
    }
}

fn run(m: &Model, tokens: i64, limit: i64) -> Value {
    let row = mitra_lang::parse::parse_row(&format!("(Runs {{ run: Run {{ tokens: {tokens}, limit: {limit} }} }}) -> true"), m).unwrap();
    row.0[0].clone()
}

#[test]
fn entries_a_reader_gave_are_judged_by_explain_only() {
    let project = Project { files: vec![], model: None };
    let m = load(READ, &project, &Default::default()).unwrap_or_else(|e| panic!("{}", e.error));
    assert!(matches!(m.parts.iter().find(|p| p.name == "Runs").unwrap().entries, Entries::Reader { .. }));
    assert_eq!(check(&m), vec![]);
    let m = mitra_lang::store::tied(&m, "tie Runs::from at \"src/lib.rs/read\";").unwrap().0;
    // check alone: the entries are not known.
    let (agreed, _) = agree(&m, &AgreeSettings::default());
    assert!(agreed.iter().any(|a| matches!(&a.agreement, Agreement::Unknown { why } if why.contains("`Runs::from` reads"))));
    // Nothing measured: explain asks for the reader's run.
    let e = explain(&m, &Ledger::default(), &Settings::default());
    assert!(e.model.asks.iter().any(|a| a.code == X023), "{:?}", e.model.asks);
    // The reader measured: the test runs on what the system read.
    let good = Ledger { measurements: vec![read(vec![run(&m, 10, 20), run(&m, 5, 5)], &m)], ..Default::default() };
    let e = explain(&m, &good, &Settings::default());
    let within = e.verdicts.iter().find(|v| v.prop == Prop::Named("Runs::within".to_string())).unwrap();
    assert_eq!(within.verdict, Verdict::Explained, "{:?}", within);
    // One run past its limit: the test is contradicted, on the system.
    let bad = Ledger { measurements: vec![read(vec![run(&m, 10, 20), run(&m, 30, 5)], &m)], ..Default::default() };
    let e = explain(&m, &bad, &Settings::default());
    let within = e.verdicts.iter().find(|v| v.prop == Prop::Named("Runs::within".to_string())).unwrap();
    assert!(matches!(within.verdict, Verdict::Contradicted { .. }), "{:?}", within);
}

#[test]
fn a_system_test_is_judged_by_the_model_test_in_its_world() {
    let m = model(&format!("{GATE}{SPOTTING}"));
    let m = mitra_lang::store::tied(
        &m,
        "tie Gate::screen at \"src/lib.rs/screen\"; tie Spotting::noise at \"src/lib.rs/tests/noise\"; tie Spotting::labelled at \"src/lib.rs/tests/labelled\";",
    )
    .unwrap()
    .0;
    let e = explain(&m, &Ledger::default(), &Settings::default());
    let asked: Vec<Code> = e.model.asks.iter().map(|a| a.code).collect();
    assert_eq!(asked.iter().filter(|c| **c == X022).count(), 4, "{:?}", e.model.asks);
    // The system's test of `labelled` on entry 2, in the world it gave:
    // the real gate said Real; the test said true, which is not what the
    // model's test says there.
    let entries = m.parts.iter().find(|p| p.name == "Spotting").unwrap().values().unwrap().to_vec();
    let message = |text: &str| mitra_lang::parse::parse_row(&format!("(Message {{ text: \"{text}\" }}) -> Verdict::Real"), &m).unwrap();
    let (rm, real) = message("rm");
    let lying = Measurement {
        inputs: vec![(path("Spotting::labelled::self"), entries[2].clone()), (path("Gate::screen::m"), rm[0].clone()), (path("Gate::screen::v"), real)],
        outputs: vec![(path("Spotting::labelled::ok"), Value::Truth(true))],
        seen: true,
        count: 1,
        by: "test:labelled".to_string(),
        effects: Default::default(),
        world: Default::default(),
    };
    let e = explain(&m, &Ledger { measurements: vec![lying], ..Default::default() }, &Settings::default());
    assert!(e.findings.iter().any(|f| f.code == X024), "{:?}", e.findings);
    let labelled = e.verdicts.iter().find(|v| v.prop == Prop::Named("Spotting::labelled".to_string())).unwrap();
    assert!(matches!(labelled.verdict, Verdict::Contradicted { .. }), "{labelled:?}");
    // The other entries no run measured: asked, counted.
    assert!(e.model.asks.iter().any(|a| a.code == X023 && a.message.starts_with("2 of the 3 entries of `Spotting::labelled`")), "{:?}", e.model.asks);
}
