//! What a run says of a whole ensure, by its voice: a checker outside
//! Mitra, `mitra: holds a::e` (gap 35), or a test a review of the ensure
//! saw, that failed (finding 1). The ensure is said in words, so the run
//! measures nothing the model can evaluate: that it shows the sentence
//! is assumed, and Mitra asks for a review; a review of the ensure
//! seeing the run lifts it. One that fails is loud: a finding, and it
//! counts against the ensure.

use mitra_lang::catalogue::{R001, V009, X012, X015};
use mitra_lang::evidence::{self, Ledger, Review, Ruling};
use mitra_lang::explain::{explain, Explanation, Settings, Verdict, SHOWS};
use mitra_lang::judgement::Prop;
use mitra_lang::model::{Model, Path};
use mitra_lang::parse::parse;
use mitra_rust_reader::reader::ledger;

const MODEL: &str = "subject codes {
    ensure documented: \"every code has a page that explains it\";
}";

const CODE: &str = "pub const CODES: &[&str] = &[\"R001\"];

#[cfg(test)]
mod tests {
    #[test]
    fn every_code_has_a_page() {}

    #[test]
    fn something_else() {}
}
";

fn model() -> Model {
    parse(MODEL).unwrap()
}

fn verdict(e: &Explanation, p: &str) -> Option<Verdict> {
    let p = Prop::Named(p.to_string());
    e.verdicts.iter().find(|v| v.prop == p).map(|v| v.verdict.clone())
}

/// What the checker `pages` says of the ensure `at`.
fn said(at: &str, by: &str, passed: bool) -> Ruling {
    Ruling { prop: Path::to(&["codes", at]), by: by.to_string(), passed }
}

/// A review of the ensure, seeing these.
fn review(by: &str, seeing: &[&str]) -> Review {
    Review {
        prop: Path::to(&["codes", "documented"]),
        from: None,
        holds: true,
        by: by.to_string(),
        seeing: seeing.iter().map(|s| s.to_string()).collect(),
        pin: None,
    }
}

fn judged(passed: bool, reviews: Vec<Review>) -> Explanation {
    let l = Ledger { rulings: vec![said("documented", "checker:pages", passed)], reviews, ..Default::default() };
    assert_eq!(evidence::check(&model(), &l), vec![]);
    explain(&model(), &l, &Settings::default())
}

/// A checker that says it holds takes the ensure to assumed, and Mitra
/// asks for the review that would lift it.
#[test]
fn a_checker_that_holds_assumes_the_ensure() {
    let e = judged(true, vec![]);
    let shows = Prop::Named("the checker `pages` shows codes::documented".to_string());
    assert_eq!(
        verdict(&e, "codes::documented"),
        Some(Verdict::Assumed { links: vec![], requires: vec![], paths: vec![], tests: vec![shows.clone()] })
    );
    assert!(e.sources.keys().any(|t| t.prop == shows && t.by == SHOWS));
    let asks: Vec<_> = e.asks.iter().filter(|a| a.code == X012).collect();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert_eq!(asks[0].line, "review codes::documented holds by \"human:<name>\" seeing \"checker:pages\" at \"2c48f1\";");
}

/// A review of the ensure seeing the checker lifts the assumption; one
/// that does not see it reviews the sentence, and leaves it.
#[test]
fn a_review_seeing_the_checker_explains_it() {
    let e = judged(true, vec![review("human:ana", &["checker:pages"])]);
    assert_eq!(verdict(&e, "codes::documented"), Some(Verdict::Explained));
    assert!(e.asks.is_empty(), "{:?}", e.asks);
    assert!(!e.sources.keys().any(|t| t.by == SHOWS));
    let e = judged(true, vec![review("human:ana", &[])]);
    assert!(e.sources.keys().any(|t| t.by == SHOWS));
    assert_eq!(e.asks.len(), 1, "{:?}", e.asks);
}

/// One that says it fails is loud: a finding, and against the ensure.
#[test]
fn a_checker_that_fails_counts_against() {
    let e = judged(false, vec![]);
    assert!(matches!(verdict(&e, "codes::documented"), Some(Verdict::Contradicted { .. })));
    assert!(e.findings.iter().any(|f| f.code == X015), "{:?}", e.findings);
    // Blame may doubt the run, or that it shows the sentence.
    let b = mitra_lang::blame::blame(&model(), &e, &Default::default());
    assert!(!b.diagnoses.is_empty());
}

/// A verdict on what is no ensure, or by a voice that runs nothing.
#[test]
fn a_verdict_out_of_place_is_said() {
    let refused = |j: Ruling| {
        let errors = evidence::check(&model(), &Ledger { rulings: vec![j], ..Default::default() });
        assert_eq!(errors.len(), 1, "{errors:?}");
        (errors[0].code, errors[0].message.clone())
    };
    assert_eq!(refused(said("nothing", "checker:pages", true)).0, V009);
    assert_eq!(refused(said("documented", "human:ana", true)).1, "`human:ana` is no test nor checker: `test:name`, `checker:name`");
}

/// Mitra's own voice weighs as a link no one reviewed, blame doubts it
/// first, and no ledger says it.
#[test]
fn the_voice_is_mitras_own_and_weighs_as_a_link() {
    let e = judged(true, vec![]);
    let (t, _) = e.sources.iter().find(|(t, _)| t.by == SHOWS).unwrap();
    let none = mitra_lang::numbers::Settings { link: 0.0, ..Default::default() };
    assert_eq!(mitra_lang::numbers::fused([t], &none).b, 0.0);
    assert_eq!(mitra_lang::blame::kind(&e, &mitra_lang::blame::Suspect::Taking(t.clone())), 0);
    let errors = evidence::check(&model(), &Ledger { reviews: vec![review(SHOWS, &[])], ..Default::default() });
    assert!(errors.iter().any(|e| e.message.contains("`assumed:judge` is Mitra's own voice")), "{errors:?}");
}

/// A test shows a promise by an evals block: a comment tying it to the
/// sentence is none the reader knows (the user, 2026-12-22).
#[test]
fn a_comment_ties_no_test_to_a_sentence() {
    let code = CODE.replacen("    #[test]", "    // mitra: supports codes::documented\n    #[test]", 1);
    let (_, l, findings) = ledger(&model(), &[("src/lib.rs".to_string(), code)], Some(("report", "test tests::every_code_has_a_page ... ok\n")), None).unwrap();
    assert!(findings.iter().any(|f| f.code == R001), "{findings:?}");
    assert_eq!(l.rulings, vec![]);
}

fn run(report: &str, store: Option<&str>) -> (Explanation, Vec<String>) {
    let m = model();
    let files = vec![("src/lib.rs".to_string(), CODE.to_string())];
    let (_, l, findings) = ledger(&m, &files, Some(("report", report)), store.map(|s| ("evidence.mitra", s))).unwrap();
    assert_eq!(evidence::check(&m, &l), vec![]);
    (explain(&m, &l, &Settings::default()), findings.iter().map(|f| f.to_string()).collect())
}

/// A review of an ensure seeing a test that failed: the reviewer said
/// the test shows the ensure, so it counts against it,
/// and R008 says so (the coordinator's reading of the
/// user's rule, 2026-11-25: a failed test is loud).
#[test]
fn a_seen_test_that_failed_counts_against() {
    let store =
        "review codes::documented holds by \"human:ana\" seeing \"test:tests::something_else\";";
    let report =
        "test tests::every_code_has_a_page ... ok\ntest tests::something_else ... FAILED\n";
    let (e, findings) = run(report, Some(store));
    assert!(matches!(
        verdict(&e, "codes::documented"),
        Some(Verdict::Contradicted { .. })
    ));
    assert!(e
        .findings
        .iter()
        .any(|f| f.code == X015 && f.message.contains("`tests::something_else`")));
    assert!(
        findings.iter().any(|f| f.contains("R008")
            && f.ends_with("; it counts against `codes::documented`")
            || f.contains("it counts against `codes::documented`\n")),
        "{findings:?}"
    );
    // Not in the report: dropped, R008, nothing against.
    let report = "test tests::every_code_has_a_page ... ok\n";
    let (e, _) = run(report, Some(store));
    assert!(!e.findings.iter().any(|f| f.code == X015));
}
