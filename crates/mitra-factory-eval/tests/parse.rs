//! What the evaluation reads: acceptance lines, verdicts, log costs, case
//! files, settings.

use mitra_factory_eval::case::Case;
use mitra_factory_eval::check::{changed_lines, foreign_reviews, passed_failed, tally_of, tests_of};
use mitra_factory_eval::compare::verdict;
use mitra_factory_eval::glob;
use mitra_factory_eval::report::{session, Session};
use mitra_factory_eval::runner::{budget_of, settings};
use std::path::Path;

#[test]
fn the_acceptance_line_is_read() {
    assert_eq!(passed_failed("FAIL  semver bump\n12 passed, 3 failed\n"), Some((12, 3)));
    assert_eq!(passed_failed("21 passed, 0 failed\n\n"), Some((21, 0)));
    assert_eq!(passed_failed("build failed"), None);
}

#[test]
fn the_comparison_verdict_is_read() {
    assert_eq!(verdict("Version::bump: same.\n**VERDICT: improved**"), Some("improved".into()));
    assert_eq!(verdict("VERDICT: worse\nthen\nVERDICT: `mixed`."), Some("mixed".into()));
    assert_eq!(verdict("VERDICT: fine"), None);
    assert_eq!(verdict("no verdict"), None);
}

#[test]
fn a_sessions_cost_is_read_from_its_log_line() {
    assert_eq!(
        session("cycle 2 Search: 1200 tokens, 31 s; tests 3 run, 0 failed; 4 explained, 0 assumed, 0 contradicted, 1 unsupported; size 80; did it"),
        Some(Session { cycle: 2, role: "Search".into(), tokens: 1200, seconds: 31 })
    );
    assert_eq!(session("claude failed: Not logged in"), None);
}

#[test]
fn tests_tally_and_diffs_are_read_as_the_factory_reads_them() {
    let t = tests_of(false, "test result: FAILED. 1 passed; 1 failed; 0 ignored\ntest result: ok. 2 passed; 0 failed\n");
    assert_eq!((t.run, t.failed), (4, 1));
    assert_eq!(tests_of(false, "").failed, 1);
    let y =
        tally_of("explained x\nexplain: 8 propositions, 1 explained, 2 assumed (1 waiting on a review), 3 contradicted, 2 unsupported; 0 findings\n").unwrap();
    assert_eq!((y.explained, y.assumed, y.contradicted, y.unsupported), (1, 2, 3, 2));
    let a = "--- a/model/m.mitra\n+++ b/model/m.mitra\n@@ -1 +1 @@\n-claim x: a;\n+claim x: b;\n";
    let b = "diff --git old/m.mitra new/m.mitra\n--- old/m.mitra\n+++ new/m.mitra\n@@ -3 +3 @@\n+claim x: b;\n-claim x: a;\n";
    assert_eq!(changed_lines(a), changed_lines(b));
}

#[test]
fn reviews_not_in_intuitions_voice_are_found() {
    let store = "review A holds by \"agent:factory/intuition\";\nreview B holds by \"agent:search\" seeing \"test:t\";\n// review C holds by \"x\";\ntie A at \"src/a.rs\";\n";
    assert_eq!(foreign_reviews(store), vec!["review B holds by \"agent:search\" seeing \"test:t\";".to_string()]);
}

#[test]
fn a_case_file_is_read_and_a_wrong_one_refused() {
    let c = Case::parse(
        "x",
        Path::new("/cases/x"),
        "about = \"a\"\nentry = \"m.mitra\"\ntier = \"paid\"\nhidden = \"semver\"\n[budget]\ncycles = 3\ntokens = 10\nseconds = 5\nstall = 2\n[expect]\nstop = [\"Done\"]\nabsent = [\"*.ts\"]\nhidden_min = 0.8\n",
    )
    .unwrap();
    assert_eq!((c.tier.as_str(), c.hidden.as_deref(), c.budget.unwrap().cycles), ("paid", Some("semver"), 3));
    assert_eq!(c.expect.stop, Some(vec!["Done".to_string()]));
    assert_eq!(c.model(), Path::new("/cases/x/model"));
    assert_eq!(Case::parse("y", Path::new("."), "entry = \"m.mitra\"\n").unwrap().tier, "free");
    assert!(Case::parse("z", Path::new("."), "entry = \"m\"\nsurprise = 1\n").is_err());
    assert!(Case::parse("z", Path::new("."), "entry = \"m\"\ntier = \"cheap\"\n").is_err());
}

#[test]
fn every_case_in_the_crate_reads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("cases");
    if !dir.exists() {
        eprintln!("no cases/ yet: nothing to read");
        return;
    }
    let all = Case::all(&dir).unwrap();
    assert!(!all.is_empty());
    for c in &all {
        assert!(c.model().is_dir(), "case {} has no model/", c.name);
        if let Some(h) = &c.hidden {
            assert!(dir.parent().unwrap().join("hidden").join(h).join("acceptance.sh").exists(), "case {}: no hidden/{h}/acceptance.sh", c.name);
        }
    }
}

#[test]
fn the_settings_take_the_runs_places_and_the_cases_budget() {
    let template = "repository = \"/x\"\nfolder = \"/y\"\nmodel_root = \"m\"\n[budget]\ncycles = 10\ntokens = 1\nseconds = 1\nstall = 2\n[intuition]\nharness = \"claude\"\nprompt = \"p\"\n";
    let b = mitra_factory_eval::case::Budget { cycles: 3, tokens: 9, seconds: 8, stall: 1 };
    let s = settings(template, Path::new("/repo"), Path::new("/work"), Some("/bin/mitra"), Some(b)).unwrap();
    let v: toml::Table = toml::from_str(&s).unwrap();
    assert_eq!(v["repository"].as_str(), Some("/repo"));
    assert_eq!(v["folder"].as_str(), Some("/work"));
    assert_eq!(v["model_root"].as_str(), Some("model"));
    assert_eq!(v["build_root"].as_str(), Some(""));
    assert_eq!(v["mitra"].as_str(), Some("/bin/mitra"));
    assert_eq!(v["intuition"]["harness"].as_str(), Some("claude"));
    assert_eq!(budget_of(&s), Some(b));
    assert_eq!(budget_of(template).unwrap().cycles, 10);
}

#[test]
fn globs_match_names() {
    assert!(glob("*.ts", "index.ts") && !glob("*.ts", "index.rs") && !glob("*.ts", "ts"));
    assert!(glob("package.json", "package.json") && glob("a*b*c", "axxbyyc") && !glob("a*b*c", "acb"));
}
