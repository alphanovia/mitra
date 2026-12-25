//! The command line (`crates/mitra-cli/src/main.rs`), on the example project
//! `examples/div`: main's div, its tie and tests in Rust, a `cargo test`
//! report, and a store with one measurement taken wrong and one review.

use std::process::Command;

fn mitra(args: &[&str]) -> (i32, String) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let out = Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
    (out.status.code().unwrap_or(-1), text)
}

const EVIDENCE: [&str; 6] = [
    "--code",
    "examples/div/src",
    "--report",
    "examples/div/report.txt",
    "--store",
    "examples/div/evidence.mitra",
];

#[test]
fn check_says_the_model_agrees() {
    let (code, out) = mitra(&["check", "examples/div/model.mitra"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("check: well formed; agree: 9 comparisons, 9 hold, 0 findings"),
        "{out}"
    );
}

#[test]
fn explain_gives_a_verdict_on_each_proposition() {
    let mut args = vec!["explain", "examples/div/model.mitra"];
    args.extend(EVIDENCE);
    let (code, out) = mitra(&args);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("evidence: 4 measurements, 1 reviews, 1 ties"),
        "{out}"
    );
    assert!(out.contains("explained    correct(calc::div, (6, 2)) 0.67 (b 0.33, d 0.00, u 0.67: 1 for, 0 against, test:tests::div_by_two)"), "{out}");
    assert!(out.contains("contradicted calc::div::spec "), "{out}");
    // What rests on a link no one reviewed, and on a require said in
    // words, is assumed: the line says which, and what a review lifts.
    assert!(out.contains("assumed      {calc::div::spec, calc::inputs} calc::divides {calc::divides} 0.60 (b 0.20, d 0.00, u 0.80: 0 for, 0 against, assuming 1 link to review)"), "{out}");
    // A promise falls with the claim it rests on, and the line says which.
    assert!(out.contains("contradicted calc::divides 0.42 (b 0.09, d 0.24, u 0.68: 1 for, 2 against, 2 only the model says, human:bo, it rests on `calc::div::spec`, contradicted)"), "{out}");
    assert!(out.contains("assumed      calc::inputs 0.50 (b 0.00, d 0.00, u 1.00: 0 for, 0 against, assuming 1 require the world gives)"), "{out}");
    assert!(out.contains("explain: 20 propositions, 10 explained, 2 assumed (1 waiting on a review), 7 contradicted, 1 unsupported; 0 findings, 0 hints, 1 reviews asked"), "{out}");
}

#[test]
fn asks_lists_every_ask_by_kind() {
    let mut args = vec!["asks", "examples/div/model.mitra"];
    args.extend(EVIDENCE);
    let (code, out) = mitra(&args);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("== X012: a link, or what a checker says, no voice reviewed (1)"), "{out}");
    assert!(out.contains("ask[X012]: Mitra takes that (calc::div::spec, calc::inputs) together give `calc::divides`"), "{out}");
    // A promise that is not strong: what would make it stronger, a first
    // scenario written from the facts it rests on.
    assert!(out.contains("ask[X023]: the promise `calc::divides` is contradicted: no evals of its own measured on the system"), "{out}");
    assert!(out.contains("        evals divides_scenarios {\n            test div_runs {\n                when let r = calc::div(6, 2);\n                then r == 3;\n            }\n        }\n        ensure divides: \"div gives a / b rounded down, and 0 when b is 0\" from (div::spec, inputs, divides_scenarios);"), "{out}");
    assert!(out.contains("asks: 2 (1 X012, 1 X023); not shown here: 0 findings of explain"), "{out}");
    // No verdict: only the asks.
    assert!(!out.contains("explained    "), "{out}");
}

#[test]
fn explain_and_asks_end_with_the_ladder() {
    let mut args = vec!["explain", "examples/div/model.mitra"];
    args.extend(EVIDENCE);
    let (_, out) = mitra(&args);
    let last = out.trim_end().lines().last().unwrap_or_default();
    assert_eq!(last, "ladder: clean, tested, consistent: 7 contradicted in the system and 0 in the model, cases 0/0, reviewed 0/1, strong 0/1 (stands on tested; next: consistent)", "{out}");
}

#[test]
fn a_blocking_ask_exits_with_3() {
    let dir = std::env::temp_dir().join(format!("mitra-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("model.mitra"), "subject Sign {\n    fn sign(n: integer) -> s: integer { if n < 0 { -1 } else { 1 } }\n    evals signs {\n        test five { when let s = Sign::sign(5); then s == 1; }\n    }\n}\n").unwrap();
    let model = dir.join("model.mitra");
    let model = model.to_str().unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    let (code, out) = mitra(&["asks", model, "--no-test"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ask[X021]: the test `five` was never run on the system"), "{out}");
    std::fs::write(dir.join("mitra.toml"), "[explain]\ne2e = \"blocking\"\n").unwrap();
    let (code, out) = mitra(&["asks", model, "--no-test"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("ask[X021, blocking]: the test `five`"), "{out}");
    assert!(out.contains("  = help: a test of the system: tied `// mitra: implements Sign::five`, measuring each call its `when`s make"), "{out}");
    let (code, _) = mitra(&["explain", model, "--no-test"]);
    assert_eq!(code, 3);
}

#[test]
fn blame_doubts_the_measurement_taken_wrong_first() {
    let mut args = vec!["blame", "examples/div/model.mitra"];
    args.extend(EVIDENCE);
    let (code, out) = mitra(&args);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(
            "diagnosis 1 (doubt 0.33): drop measurements::3 (human:ana, saw calc::div::q = 4)"
        ),
        "{out}"
    );
    assert!(out.contains("blame: 5 conflicts, 5 diagnoses"), "{out}");
}

#[test]
fn a_model_not_well_formed_stops_with_its_errors() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.mitra");
    std::fs::write(
        &bad,
        "subject s { fn f(a: integer) -> b: integer { true } }",
    )
    .unwrap();
    let (code, out) = mitra(&["check", bad.to_str().unwrap()]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[M005]"), "{out}");
    std::fs::write(&bad, "subject s { fn f(a: integer) -> b: integer }").unwrap();
    let (code, out) = mitra(&["check", bad.to_str().unwrap()]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[P003]"), "{out}");
    let (code, out) = mitra(&["judge", "x"]);
    assert_eq!(code, 2, "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn points_decide_main_s_div_on_every_pair() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-points-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let div = dir.join("div.mitra");
    std::fs::write(
        &div,
        "subject calc {
    fn div(a: 0..=9, b: 0..=9) -> q: 0..=9 { if b == 0 { 0 } else { a / b } } where {
        claim spec: if b == 0 { q == 0 } else { q * b <= a && a < (q + 1) * b };
    }
}",
    )
    .unwrap();
    let d = div.to_str().unwrap();
    // 10 x 10 = 100 pairs: more than the 64 points agree tries by default.
    let (code, out) = mitra(&["check", d]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("finding[A007]: claim `spec`: unknown"),
        "{out}"
    );
    let (code, out) = mitra(&["check", d, "--points", "100"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("3 comparisons, 3 hold, 0 findings"), "{out}");
    let (code, out) = mitra(&["check", d, "--points", "99"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("finding[A007]"), "{out}");
    for (args, says) in [
        (
            vec!["check", d, "--points", "0"],
            "takes a whole number above 0",
        ),
        (
            vec!["check", d, "--points", "x"],
            "takes a whole number above 0",
        ),
        (vec!["check", d, "--points"], "needs a value"),
        (
            vec!["check", d, "--points", "9", "--points", "9"],
            "given twice",
        ),
        (vec!["explain", d, "--points", "9"], "is for `check`"),
    ] {
        let (code, out) = mitra(&args);
        assert_eq!(code, 2, "{args:?}: {out}");
        assert!(out.contains(says), "{args:?}: {out}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `mitra` run in `dir`.
fn mitra_in(dir: &std::path::Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
    (out.status.code().unwrap_or(-1), text)
}

/// The project is the folder of `mitra.toml`, up from where `mitra` runs:
/// a part is read from any file of it, here in another folder.
#[test]
fn a_part_is_read_from_the_project() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-files-{}", std::process::id()));
    let src = dir.join("src");
    let shapes = dir.join("shapes");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&shapes).unwrap();
    std::fs::create_dir_all(dir.join("target")).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    std::fs::write(
        src.join("calc.mitra"),
        "subject Calc {\n    use Point from \"shapes\";\n    use Option from \"std\";\n    fn mid(p: Point) -> m: Option<rational> { Some((p.x + p.y) / 2.0) }\n}\n",
    )
    .unwrap();
    let (code, out) = mitra_in(&src, &["check", "calc.mitra"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("error[P010]: no part `Point` from \"shapes\""),
        "{out}"
    );
    assert!(out.contains("calc.mitra:2:9"), "{out}");
    std::fs::write(
        shapes.join("point.mitra"),
        "subject record Point { x: rational, y: }\n",
    )
    .unwrap();
    let (code, out) = mitra_in(&src, &["check", "calc.mitra"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("shapes/point.mitra:1:"), "{out}");
    std::fs::write(
        shapes.join("point.mitra"),
        "subject record Point { x: rational, y: rational }\n",
    )
    .unwrap();
    let (code, out) = mitra_in(&src, &["check", "calc.mitra"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("check: well formed"), "{out}");
    // The root is found up from the model, wherever `mitra` runs.
    let calc = src.join("calc.mitra");
    let (code, out) = mitra_in(&std::env::temp_dir(), &["check", calc.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");
    // A folder `.gitignore` leaves out is no part of the project: with
    // no `from`, `Point` is still of one folder.
    std::fs::write(
        dir.join("target/point.mitra"),
        "subject record Point { z: rational }\n",
    )
    .unwrap();
    let calc = std::fs::read_to_string(src.join("calc.mitra")).unwrap();
    let calc = calc.replace("use Point from \"shapes\";", "use Point;");
    std::fs::write(src.join("calc.mitra"), calc).unwrap();
    let (code, out) = mitra_in(&src, &["check", "calc.mitra"]);
    assert_eq!(code, 0, "{out}");
    // A copy for an experiment declares `Point` again: two folders, P014,
    // until `exclude` in `[project]` leaves it out as `.gitignore` would.
    std::fs::create_dir_all(dir.join("experiments")).unwrap();
    std::fs::write(
        dir.join("experiments/point.mitra"),
        "subject record Point { x: rational, y: rational }\n",
    )
    .unwrap();
    let (code, out) = mitra_in(&src, &["check", "calc.mitra"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error[P014]"), "{out}");
    std::fs::write(dir.join("mitra.toml"), "[project]\nexclude = [\"experiments\"]\n").unwrap();
    let (code, out) = mitra_in(&src, &["check", "calc.mitra"]);
    assert_eq!(code, 0, "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `mitra.toml` at the root gives each layer its settings: here agree's
/// points, which `--points` still overrides; what it cannot take stops
/// with P015, in the file, exit 1.
#[test]
fn mitra_toml_sets_the_settings() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-toml-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("div.mitra"),
        "subject calc {
    fn div(a: 0..=9, b: 0..=9) -> q: 0..=9 { if b == 0 { 0 } else { a / b } } where {
        claim spec: if b == 0 { q == 0 } else { q * b <= a && a < (q + 1) * b };
    }
}",
    )
    .unwrap();
    std::fs::write(dir.join("mitra.toml"), "[agree]\npoints = 100\n").unwrap();
    let (code, out) = mitra_in(&dir, &["check", "div.mitra"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("3 comparisons, 3 hold, 0 findings"), "{out}");
    let (code, out) = mitra_in(&dir, &["check", "div.mitra", "--points", "99"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("finding[A007]"), "{out}");
    // What a statement is expected to be with no evidence: explain's numbers.
    let (_, out) = mitra_in(&dir, &["explain", "div.mitra"]);
    assert!(out.contains("unsupported  calc::div::spec 0.50 "), "{out}");
    std::fs::write(dir.join("mitra.toml"), "[numbers]\nbase_rate = 0.25\n").unwrap();
    let (_, out) = mitra_in(&dir, &["explain", "div.mitra"]);
    assert!(out.contains("unsupported  calc::div::spec 0.25 "), "{out}");
    std::fs::write(dir.join("mitra.toml"), "[agree]\npionts = 100\n").unwrap();
    let (code, out) = mitra_in(&dir, &["check", "div.mitra"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("error[P015]: no setting `pionts` in `[agree]`"),
        "{out}"
    );
    assert!(out.contains("mitra.toml:2:1"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The dogfood model, beside the code it models, from the root's
/// `mitra.toml`: every module's file is read through `use … from`.
#[test]
fn the_dogfood_model_is_whole_and_checks() {
    let (code, out) = mitra(&["check", "crates/mitra-cli/src/main.mitra"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("check: not well formed, 6 promises rest on nothing (M043), the model says nothing of 8 functions (M044); agree: 265 comparisons, 227 hold, 38 findings"),
        "{out}"
    );
    // Its ties (`src/simulation.rs/…`) are read from the root, not from
    // `crates/mitra-cli/src/`: each once, none twice by two spellings.
    // Mitra's own crates only: crates/mitra-factory has a model of its own.
    let (code, out) = mitra(&[
        "explain",
        "crates/mitra-cli/src/main.mitra",
        "--code",
        "crates/mitra-cli",
        "--code",
        "crates/mitra-lang",
        "--code",
        "crates/mitra-store",
        "--code",
        "rust",
        "--store",
        "evidence.mitra",
        "--no-test",
    ]);
    // Some of its promises rest on nothing (M043), and of some of its
    // functions it says nothing (M044).
    assert_eq!(code, 1, "{out}");
    assert!(
        out.lines().any(|l| l.starts_with("evidence: 0 measurements,") && l.ends_with(" reviews, 330 ties")),
        "{out}"
    );
}

/// With no `--report`, explain runs `cargo test` at the project's root,
/// says so, and reads what it printed: `examples/div`'s three tests.
/// `--no-test` runs none; with `--report`, it is a mistake.
#[test]
fn explain_runs_cargo_test_when_no_report_is_given() {
    let (code, out) = mitra(&[
        "explain",
        "examples/div/model.mitra",
        "--code",
        "examples/div/src",
        "--store",
        "examples/div/evidence.mitra",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("ran `cargo test --no-fail-fast -- --show-output` in ")
            && out.contains("examples/div: 3 tests, 3 passed, 0 failed, 0 ignored"),
        "{out}"
    );
    assert!(
        out.contains("evidence: 4 measurements, 1 reviews, 1 ties"),
        "{out}"
    );
    let (_, out) = mitra(&[
        "explain",
        "examples/div/model.mitra",
        "--code",
        "examples/div/src",
        "--no-test",
    ]);
    assert!(
        out.starts_with("`--no-test`: the tests in the code that measure ran in no report"),
        "{out}"
    );
    let (code, out) = mitra(&[
        "explain",
        "examples/div/model.mitra",
        "--no-test",
        "--report",
        "examples/div/report.txt",
    ]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("`--no-test` and `--report` together"), "{out}");
    // A report whose binary stopped says so.
    let report = std::env::temp_dir().join(format!("mitra-stopped-{}.txt", std::process::id()));
    std::fs::write(&report, "     Running unittests src/lib.rs (target/debug/deps/div-1)\n\nrunning 3 tests\ntest tests::div_by_two ... ok\n").unwrap();
    let (_, out) = mitra(&[
        "explain",
        "examples/div/model.mitra",
        "--code",
        "examples/div/src",
        "--report",
        report.to_str().unwrap(),
    ]);
    assert!(
        out.contains("finding[R009]: the test binary `div/src/lib.rs` stopped before its result"),
        "{out}"
    );
    std::fs::remove_file(&report).unwrap();
}

/// `examples/heater`: tests that print rows with `mitra::check_eq!`,
/// read through the tie, and reviews of a link and of words a test
/// shows. Its test failing, the review that sees it is dropped (R008)
/// and asked for again; the row still measures what the system gave.
#[test]
fn rows_and_reviews_seeing_a_test() {
    let (code, out) = mitra(&[
        "explain",
        "examples/heater/model.mitra",
        "--code",
        "examples/heater/src",
        "--store",
        "examples/heater/evidence.mitra",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("examples/heater: 4 tests, 4 passed"), "{out}");
    assert!(!out.contains("finding[R"), "{out}");
    assert!(
        out.contains("evidence: 4 measurements, 4 reviews, 4 ties"),
        "{out}"
    );
    assert!(out.contains("explained    correct(Heater::decide, (Heater { target: 20, on: false }, 18)) 0.67 (b 0.33, d 0.00, u 0.67: 1 for, 0 against, test:tests::heats_below_the_target)"), "{out}");
    assert!(out.contains(", 0 reviews asked\nladder: "), "{out}");
    // What the fake room gave its test, `mitra::given!`: the world of the
    // row (finding 16).
    assert!(out.contains("explained    correct(Heater::tick, (Heater { target: 20, on: false }) given Room::temperature() -> 18) 0.67"), "{out}");
    // A copy whose test of `steady` fails.
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("mitra-heater-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for f in ["model.mitra", "evidence.mitra", "mitra.toml", "src/lib.rs"] {
        std::fs::copy(format!("{root}/examples/heater/{f}"), dir.join(f)).unwrap();
    }
    let cargo = std::fs::read_to_string(format!("{root}/examples/heater/Cargo.toml"))
        .unwrap()
        .replace("../../rust/mitra-rust-test", &format!("{root}/rust/mitra-rust-test"));
    std::fs::write(dir.join("Cargo.toml"), cargo).unwrap();
    let lib = std::fs::read_to_string(dir.join("src/lib.rs"))
        .unwrap()
        .replace("18), once);", "18), Heater { target: 21, ..once });");
    std::fs::write(dir.join("src/lib.rs"), lib).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_mitra"))
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", format!("{root}/target/heater-copy"))
        .args([
            "explain",
            "model.mitra",
            "--code",
            "src",
            "--store",
            "evidence.mitra",
        ])
        .output()
        .unwrap();
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.contains(": 4 tests, 3 passed, 1 failed, 0 ignored"),
        "{out}"
    );
    assert!(out.contains("finding[R008]: the test `tests::decides_the_same_twice` failed: the review of `Heater::steady` by `human:ana` counts only while it passes"), "{out}");
    assert!(
        out.contains("evidence: 4 measurements, 3 reviews, 4 ties"),
        "{out}"
    );
    // The test the review saw failed: it counts against the ensure,
    // loud (finding 1), and the review of that test is asked again.
    assert!(out.contains("contradicted Heater::steady "), "{out}");
    assert!(
        out.contains("finding[X015]: the test `tests::decides_the_same_twice`"),
        "{out}"
    );
    assert!(
        out.contains("ask[X012]: Mitra assumes the test `tests::decides_the_same_twice` shows `Heater::steady`"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The budget of `mitra.toml` reads a set's condition too (finding 12b):
/// one step is too few to call `f` at any point.
#[test]
fn the_budget_reaches_a_set_condition() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-sets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("sets.mitra"),
        "subject s {
    fn k(a: integer) -> b: integer { a * a }
    fn f(a: integer) -> b: integer { k(a) + 1 }
    fn g(a: integer) -> b: integer { a } where {
        claim c: 0 <= b;
        rule r: g::c |- all p in (a: 0..10) where f(a) < 5: correct(g, p);
    }
}
",
    )
    .unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    let (_, out) = mitra_in(&dir, &["explain", "sets.mitra", "--no-test"]);
    assert!(!out.contains("X009"), "{out}");
    std::fs::write(dir.join("mitra.toml"), "[budget]\nsteps = 1\n").unwrap();
    let (_, out) = mitra_in(&dir, &["explain", "sets.mitra", "--no-test"]);
    assert!(
        out.contains("finding[X009]") && out.contains("not read to its end at (0)"),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The personal assistant's end-to-end rows (finding 30): `given` what the
/// environment gives with `_` arguments and `Ok(..)` of a `Result` from
/// std, `when Harness::serve(..)`, `then` what the user gets. The model is
/// split in files (examples/assistant/src/), read from `system.mitra`. Each row
/// is compared: a wrong `then` is a finding.
#[test]
fn the_assistant_rows_end_to_end() {
    let path = "examples/assistant/src/system.mitra";
    let (code, out) = mitra(&["check", path]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("check: not well formed, 23 promises rest on nothing (M043), the model says nothing of 23 functions (M044); agree: 147 comparisons, 126 hold, 21 findings"),
        "{out}"
    );
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let dir = std::env::temp_dir().join(format!("mitra-assistant-{}", std::process::id()));
    copy_dir(&std::path::Path::new(root).join("examples/assistant"), &dir);
    let system = dir.join("src/system.mitra");
    let text = std::fs::read_to_string(&system).unwrap();
    let wrong = text.replacen(
        "let want_reply: Reply = Reply { text: \"hi\" };",
        "let want_reply: Reply = Reply { text: \"ho\" };",
        1,
    );
    assert_ne!(wrong, text);
    std::fs::write(&system, wrong).unwrap();
    let (_, out) = mitra(&["check", system.to_str().unwrap()]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        out.contains("finding[A002]: the scenario of test `frontier`"),
        "{out}"
    );
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_name() == "target" {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A built-in named by a function of another file, read through `use`
/// (finding 12c): the model's function wins on the first reading too.
#[test]
fn a_used_function_comes_before_a_built_in() {
    let dir = std::env::temp_dir().join(format!("mitra-within-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(
        dir.join("location.mitra"),
        "subject location {\n    fn within(a: integer, b: integer) -> yes: bool { a <= b }\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("s.mitra"),
        "subject s {\n    use location::within;\n    fn g(a: integer) -> y: bool { within(a, a - 1) } where {\n        fact (3) -> false;\n    }\n}\n",
    )
    .unwrap();
    let (code, out) = mitra_in(&dir, &["check", "s.mitra"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("1 hold"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `mitra trace`: each example run, a call a line, as a tree, with where
/// each function is written (the user's S5, 2026-11-28).
#[test]
fn trace_prints_each_example_run_as_a_tree() {
    let (code, out) = mitra(&["trace", "examples/semver/semver.mitra", "--fn", "Semver::Version::bump"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("examples/semver/semver.mitra:25:9  #0 Semver::Version::bump(self: Semver::Version { major: 1, minor: 4, patch: 2, pre: None }, l: Semver::Level::Minor) -> w: Semver::Version { major: 1, minor: 5, patch: 0, pre: None }"), "{out}");
    assert!(out.trim_end().ends_with("runs"), "{out}");
    let (code, out) = mitra(&["trace", "examples/semver/semver.mitra", "--fn", "Nope::x"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("`Nope::x` is no function of the model"), "{out}");
}

/// `mitra ties`: the div example is tied both ways, by its comment; it
/// runs no test, and `--all` is its option only.
#[test]
fn ties_counts_both_ways() {
    let (code, out) = mitra(&[
        "ties",
        "examples/div/model.mitra",
        "--code",
        "examples/div/src",
        "--store",
        "examples/div/evidence.mitra",
    ]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.starts_with("ties: 1 (1 from code comments, 0 from the store)\nmodel to code: 1 of 1 items tied (100%)\ncode to model: 1 of 1 items tied (100%)"),
        "{out}"
    );
    let (code, out) = mitra(&["ties", "examples/div/model.mitra", "--no-test"]);
    assert_eq!(code, 2, "{out}");
    let (code, out) = mitra(&["explain", "examples/div/model.mitra", "--all"]);
    assert_eq!(code, 2, "{out}");
}

/// `mitra ties --missing`: the ties to write, each above the code of its
/// name, with the line; a part whose code is a type of its name is tied
/// whole; what has no code of its name is said.
#[test]
fn ties_missing_says_what_to_write_and_where() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-missing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(
        dir.join("calc.mitra"),
        "subject Calc {\n    fn half(a: integer) -> h: integer;\n    fn twice(a: integer) -> t: integer;\n}\n\nsubject Money {\n    record { cents: integer }\n    fn shown(self) -> s: [~char];\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "pub fn half(a: i64) -> i64 { a / 2 }\n\npub struct Money {\n    pub cents: i64,\n}\n\nimpl Money {\n    pub fn shown(&self) -> String { format!(\"{}\", self.cents) }\n}\n",
    )
    .unwrap();
    let (code, out) = mitra_in(&dir, &["ties", "calc.mitra", "--code", "src", "--missing"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("src/lib.rs:1  fn half\n    // mitra: implements Calc::half\n"), "{out}");
    assert!(out.contains("src/lib.rs:3  struct Money (the part whole: its 2 untied items)\n    // mitra: implements Money\n"), "{out}");
    assert!(out.contains("Calc::twice: no fn `twice` in the code read"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Code outside the root, `--code ../code`, is named from the root with
/// `..`: a store tie reaches it, and a finding points at it, as written.
#[test]
fn code_outside_the_root_is_named_with_dot_dot() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let model = dir.join("model");
    let src = dir.join("code/src");
    std::fs::create_dir_all(&model).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(model.join("mitra.toml"), "").unwrap();
    std::fs::write(
        model.join("calc.mitra"),
        "subject calc {\n    fn div(a: integer, b: integer) -> q: integer;\n}\n",
    )
    .unwrap();
    std::fs::write(src.join("lib.rs"), "pub fn div(a: i64, b: i64) -> i64 { a / b }\n").unwrap();
    std::fs::write(model.join("ties.mitra"), "tie calc::div at \"../code/src/lib.rs/div\";\n").unwrap();
    let args = ["ties", "calc.mitra", "--code", "../code", "--store", "ties.mitra"];
    let (code, out) = mitra_in(&model, &args);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ties: 1 (0 from code comments, 1 from the store)"), "{out}");
    // A tie to nothing names the file as the store wrote it.
    std::fs::write(model.join("ties.mitra"), "tie calc::div at \"../code/src/lib.rs/mul\";\n").unwrap();
    let (_, out) = mitra_in(&model, &args);
    assert!(out.contains("`../code/src/lib.rs` has no item there"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// With no `--report`, the toolchain's `system` command runs in the crate of each
/// `--code` folder outside the root as well, and the outputs are read
/// as one report.
#[test]
fn the_test_command_runs_in_each_code_crate() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-crates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let model = dir.join("model");
    let src = dir.join("code/src");
    std::fs::create_dir_all(&model).unwrap();
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        model.join("mitra.toml"),
        "[toolchain.rust]\nsystem = [\"sh\", \"-c\", \"echo 'test calc_divides ... ok'\"]\n",
    )
    .unwrap();
    std::fs::write(
        model.join("calc.mitra"),
        "subject calc {\n    fn div(a: integer, b: integer) -> q: integer;\n}\n",
    )
    .unwrap();
    std::fs::write(dir.join("code/Cargo.toml"), "[package]\nname = \"code\"\n").unwrap();
    std::fs::write(src.join("lib.rs"), "pub fn div(a: i64, b: i64) -> i64 { a / b }\n").unwrap();
    let (_, out) = mitra_in(&model, &["explain", "calc.mitra", "--code", "../code/src"]);
    assert!(out.contains("ran `sh -c echo 'test calc_divides ... ok'` in ../code: 1 tests, 1 passed"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An `as` no bound shows fits (A029) is an ask of explain (X022): a
/// bound to write, or a test of the code past the range. It never blocks.
#[test]
fn an_unbounded_cast_is_asked_of_explain() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-cast-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(dir.join("m.mitra"), "subject Count {\n    fn count(xs: [integer]) -> n: i32 { xs.len() as i32 }\n}\n").unwrap();
    let (code, out) = mitra_in(&dir, &["explain", "m.mitra", "--no-test"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("ask[X022]: `xs.len() as i32` fits only while"), "{out}");
    assert!(out.contains("a test of the system: `Count::count` where `xs.len() as i32` does not fit"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// M008 says what to write: the require that gives another part's
/// ensure, or the one to write when none does.
#[test]
fn m008_says_which_require_to_write() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-m008-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    let text = |require: &str| {
        format!(
            "environment sun {{\n    ensure shines: \"bright at noon\";\n}}\n\nsubject stone {{\n    {require}\n    ensure warm: \"warm by noon\" from (sun::shines);\n}}\n"
        )
    };
    std::fs::write(dir.join("m.mitra"), text("")).unwrap();
    let (code, out) = mitra_in(&dir, &["check", "m.mitra"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("help: require it in `stone`: `require shines: sun::shines;`, then write `shines`"), "{out}");
    std::fs::write(dir.join("m.mitra"), text("require light: sun::shines;")).unwrap();
    let (_, out) = mitra_in(&dir, &["check", "m.mitra"]);
    assert!(out.contains("help: `stone` requires it as `light`: write `light`"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A store tie to a file that is no Rust is judged by the checker whose
/// `files` match it (gap 35): its rows are measurements and its verdicts
/// count for or against the ensure, by `checker:<name>`; a place it
/// does not find, or a checker that says nothing, is loud.
#[test]
fn a_checker_judges_a_tied_file() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-checker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("deploy")).unwrap();
    std::fs::write(
        dir.join("mitra.toml"),
        "[checkers.compose]\ncommand = [\"sh\", \"check.sh\", \"{file}\", \"{place}\", \"{item}\"]\nfiles = [\"*.yaml\"]\n",
    )
    .unwrap();
    std::fs::write(dir.join("deploy/compose.yaml"), "services:\n  webapp:\n    ports: [\"80:80\"]\n").unwrap();
    // It finds `services/webapp` only, and judges the port too low.
    std::fs::write(
        dir.join("check.sh"),
        "if [ \"$2\" != services/webapp ]; then echo \"mitra: missing no key $2\"; exit 0; fi\n\
         echo \"mitra: row $3::port () -> 80\"\n\
         echo \"mitra: fails $3::restarts no restart key\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("m.mitra"),
        "subject Deploy {\n    subject Webapp {\n        fn port() -> p: integer where {\n            claim user_port: p >= 1024;\n        }\n        ensure restarts: \"the app comes back on its own\";\n    }\n    subject Worker {\n        fn up() -> b: bool;\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("evidence.mitra"),
        "tie Deploy::Webapp at \"deploy/compose.yaml/services/webapp\";\ntie Deploy::Worker at \"deploy/compose.yaml/services/worker\";\n",
    )
    .unwrap();
    let (_, out) = mitra_in(&dir, &["explain", "m.mitra", "--store", "evidence.mitra"]);
    assert!(out.contains("ran checker `compose` on deploy/compose.yaml/services/webapp: 1 rows, 0 hold, 1 fail"), "{out}");
    assert!(out.contains("  fails Deploy::Webapp::restarts: no restart key"), "{out}");
    assert!(out.contains("contradicted Deploy::Webapp::port::user_port at ()"), "{out}");
    assert!(out.contains("finding[X015]: the checker `compose` says `Deploy::Webapp::restarts` fails"), "{out}");
    assert!(out.contains("finding[R015]: `Deploy::Worker` is tied to `deploy/compose.yaml/services/worker`, and the checker `compose` finds nothing there: no key services/worker"), "{out}");
    // A checker that says nothing of its tie.
    std::fs::write(dir.join("check.sh"), "echo checking\n").unwrap();
    let (_, out) = mitra_in(&dir, &["explain", "m.mitra", "--store", "evidence.mitra"]);
    assert!(out.contains("finding[R017]: the checker `compose` on `deploy/compose.yaml/services/webapp` said nothing of `Deploy::Webapp`"), "{out}");
    // `--no-test` runs no checker.
    let (_, out) = mitra_in(&dir, &["explain", "m.mitra", "--store", "evidence.mitra", "--no-test"]);
    assert!(!out.contains("checker"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each verdict of a checker counts for the ensure it names, and for no
/// other (ouivibe's 39); the evidence is in the stores mitra.toml names,
/// or in each `--store`, a finding placed in its own file (40); and
/// `--json` writes what is said for another program (13).
#[test]
fn each_verdict_is_of_its_own_ensure_and_each_store_is_read() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-stores-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    write(
        "mitra.toml",
        "[explain]\nstores = [\"ties.mitra\", \"reviews.mitra\"]\n[checkers.yaml]\ncommand = [\"sh\", \"check.sh\"]\nfiles = [\"*.yaml\"]\n",
    );
    write("web.yaml", "web:\n");
    write("check.sh", "echo 'mitra: fails Web::local open to the world'\necho 'mitra: holds Web::named'\n");
    let ensure = |name: &str, says: &str| format!("    ensure {name}: \"{says}\" from (port::some);\n");
    write(
        "m.mitra",
        &format!("subject Web {{\n    fn port() -> p: integer where {{ claim some: p > 0; }}\n{}{}}}\n", ensure("local", "the app answers this machine only"), ensure("named", "the image has a pinned version")),
    );
    // No newline at its end: the next store starts on its own line.
    write("ties.mitra", "tie Web at \"web.yaml/web\";");
    write("reviews.mitra", "// Read by hand.\nreview Web::named holds by \"human:ana\" seeing \"checker:yaml\";\nreview Web::local holds by \"human:ana\" seeing \"checker:yaml\";\n");
    let (_, named) = mitra_in(&dir, &["explain", "m.mitra", "--json", "said.json"]);
    let (_, given) = mitra_in(&dir, &["explain", "m.mitra", "--store", "ties.mitra", "--store", "reviews.mitra"]);
    assert_eq!(named, given);
    assert!(named.contains("\nexplained fragile Web::named "), "{named}");
    assert!(named.contains("\ncontradicted Web::local "), "{named}");
    // A review that saw the checker counts only while the checker says so.
    assert!(named.contains("finding[R008]: the checker `yaml` says it fails: the review of `Web::local` by `human:ana` counts only while it says that it holds\n --> reviews.mitra:3"), "{named}");
    let said = std::fs::read_to_string(dir.join("said.json")).unwrap();
    assert!(said.starts_with("{\"command\":\"explain\",\"model\":\"m.mitra\",\"ladder\":{\"stands_on\":\"clean\",\"next\":\"tested\","), "{said}");
    assert!(said.contains("{\"at\":\"Web::local\",\"says\":\"Web::local\",\"verdict\":\"contradicted\","), "{said}");
    assert!(said.contains("\"file\":\"reviews.mitra\",\"line\":3,"), "{said}");
    // One store alone: what the other says is not read.
    let (_, one) = mitra_in(&dir, &["explain", "m.mitra", "--store", "ties.mitra"]);
    assert!(one.contains("\nassumed fragile Web::named "), "{one}");
    // A file that does not read is said where it is, and leaves no JSON
    // of a run before.
    write("reviews.mitra", "// Read by hand.\nreview nonsense;\n");
    let (code, out) = mitra_in(&dir, &["explain", "m.mitra", "--json", "said.json"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("--> reviews.mitra:2:16"), "{out}");
    assert!(!dir.join("said.json").exists());
    let (code, out) = mitra_in(&dir, &["asks", "m.mitra", "--json", "said.json"]);
    assert_eq!(code, 2, "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

// Finding 33 (2026-12-21): options before the model, as after it; help.
#[test]
fn options_may_come_before_the_model() {
    let (code, out) = mitra(&["check", "--points", "9", "examples/div/model.mitra"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = mitra(&["check", "examples/div/model.mitra", "examples/div/model.mitra"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("a second model"), "{out}");
    let (code, out) = mitra(&["--help"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("usage:") && out.contains("--step "), "{out}");
}

// Finding 53: a capture bug planted in `substitute` (a binding kept, not
// renamed) is refuted, at an example made one step smaller.
#[test]
fn a_capture_bug_in_substitute_is_refuted() {
    let dir = std::env::temp_dir().join(format!("mitra-cli-capture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The file alone: without the evals tests its sibling holds.
    let mut source = include_str!("../../mitra-lang/src/expression.mitra")
        .replace("\n        from (determinism_runs);", ";")
        .replace("\n        from (sharing_runs);", ";");
    for test in ["scoping_runs", "binding_runs", "bound_once_runs", "substitution_runs"] {
        source = source.replace(&format!(", {test}"), "");
    }
    assert!(source.contains("let zs = renames(l, a);"));
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    let model = dir.join("expression.mitra");
    std::fs::write(&model, source.replace("let zs = renames(l, a);", "let zs = a.binds;")).unwrap();
    let (_, out) = mitra(&["check", model.to_str().unwrap()]);
    assert!(out.contains("finding[A001]: the body breaks claim `free_names`"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// One measured row of `expression::eval` on Counting makes a copy of it
/// at those types; agree then wrote the bodies its claims call into each
/// other, each argument at each read, until memory ran out (the dogfood
/// explain, 2026-12-22). Bound once and under a budget, it ends.
#[test]
fn a_claim_never_outgrows_memory_as_its_calls_are_written_in() {
    let row = r#"mitra: row expression::eval (Counting { }, Expression::Apply(Op::Pair, [Arg { binds: [], body: Expression::Apply(Op::Zero, []) }, Arg { binds: [], body: Expression::Name("n") }, Arg { binds: ["n", "x'"], body: Expression::Apply(Op::Pair, [Arg { binds: [], body: Expression::Apply(Op::IfZero, [Arg { binds: [], body: Expression::Apply(Op::Zero, []) }, Arg { binds: [], body: Expression::Name("x") }, Arg { binds: [], body: Expression::Name("x'") }]) }, Arg { binds: [], body: Expression::Apply(Op::Zero, []) }, Arg { binds: ["x'", "n"], body: Expression::Apply(Op::IfZero, [Arg { binds: [], body: Expression::Apply(Op::Zero, []) }, Arg { binds: [], body: Expression::Name("n") }, Arg { binds: [], body: Expression::Apply(Op::Zero, []) }]) }]) }]), [("n", Result::Ok(0))]) -> Result::Ok(0)"#;
    let report = format!(
        "running 1 test\ntest rows_of_check_and_eval ... ok\n\nsuccesses:\n\n---- rows_of_check_and_eval stdout ----\n{row}\n\nsuccesses:\n    rows_of_check_and_eval\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n"
    );
    let file = std::env::temp_dir().join(format!("mitra-inlining-{}.txt", std::process::id()));
    std::fs::write(&file, report).unwrap();
    let report = file.to_str().unwrap();
    let (_, out) = mitra(&["explain", "crates/mitra-cli/src/main.mitra", "--code", "crates/mitra-lang", "--store", "evidence.mitra", "--report", report]);
    let _ = std::fs::remove_file(&file);
    assert!(out.contains("\nexplain: "), "{out}");
}

/// What the error on a promise that rests on nothing says: what stands on
/// it, and what could give it, by the kind of part that promises. Neither a
/// review of the promise nor a test that passes lifts it, and a command
/// it does not concern says only how many there are.
#[test]
fn a_promise_resting_on_nothing_says_what_could_give_it() {
    let dir = std::env::temp_dir().join(format!("mitra-nothing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mitra.toml"), "").unwrap();
    std::fs::write(
        dir.join("m.mitra"),
        "environment World { ensure turns: \"the world turns\"; }\n\
         subject Clock { require turns: World::turns; ensure ticks: \"the clock ticks\" from (turns); ensure rings: \"it rings\"; }\n\
         subject House { ensure warm: \"it is warm\"; subject Stove { fn heat() -> n: integer { 1 } } }\n",
    )
    .unwrap();
    std::fs::write(dir.join("e.mitra"), "review Clock::rings holds by \"human:ana\";\n").unwrap();
    std::fs::write(dir.join("t.rs"), "#[test]\nfn turns() {}\n").unwrap();
    std::fs::write(dir.join("r.txt"), "test turns ... ok\n").unwrap();
    let want = [
        "error[M043]: the promise `World::turns` rests on nothing\n --> World::turns\n  = note: 1 promise stands on it\n  = help: say what gives it, `from (…)`: claims on this environment's functions",
        "error[M043]: the promise `Clock::rings` rests on nothing\n --> Clock::rings\n  = help: say what gives it, `from (…)`: a claim, a test",
        "error[M043]: the promise `House::warm` rests on nothing\n --> House::warm\n  = help: say what gives it, `from (…)`: promises of its inner parts",
    ];
    for args in [&["check", "m.mitra"][..], &["explain", "m.mitra", "--code", ".", "--store", "e.mitra", "--report", "r.txt"]] {
        let (code, out) = mitra_in(&dir, args);
        assert_eq!(code, 1, "{out}");
        for w in want {
            assert!(out.contains(w), "no {w}\nin {out}");
        }
        assert_eq!(out.matches("error[M043]").count(), 3, "{out}");
        assert!(out.contains("not well formed"), "{out}");
    }
    let (code, out) = mitra_in(&dir, &["mc", "m.mitra"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("note: 3 promises rest on nothing (M043): `mitra check` lists them"), "{out}");
    assert!(!out.contains("error[M043]"), "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}
