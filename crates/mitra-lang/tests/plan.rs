//! The plan of `mitra generate` (review/generate-design.md, step P2):
//! how each function becomes code, by its shape alone.

use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::plan::{plan, print, Plan, Proof, Way};
use std::collections::BTreeSet;

const WC: &str = include_str!("../../../examples/wc/wc.mitra");

fn planned(text: &str, tied: &[&str]) -> Plan {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert!(check(&model).is_empty(), "{:?}", check(&model));
    let tied: BTreeSet<String> = tied.iter().map(|s| s.to_string()).collect();
    plan(&model, &tied)
}

fn ways(p: &Plan) -> Vec<(String, Way)> {
    p.steps.iter().map(|s| (s.path.clone(), s.way)).collect()
}

#[test]
fn wc_compiles_its_bodies_and_generates_its_opaque_functions() {
    let p = planned(WC, &[]);
    assert_eq!(p.entries, vec!["Wc::main".to_string()]);
    assert_eq!(
        print(&p),
        "compile   Wc::main          the entry; world: Terminal
compile   Wc::run           world: Stdio::read_all, Stdio::write, Stdio::write_error
compile   Wc::lines         
generate  Wc::shown         against 0 claims, 4 facts, 0 laws, 0 evals tests
test      Wc::two_lines     a test of an evals block
test      Wc::nothing_in    a test of an evals block
test      Wc::cannot_print  a test of an evals block

plan: entry `Wc::main`; 3 compile, 1 generate, 0 link, 0 world, 3 test; 0 needs to test; 0 refused, 0 blocked
"
    );
}

#[test]
fn a_tied_function_is_linked() {
    let p = planned(WC, &["Wc::shown"]);
    let shown = p.steps.iter().find(|s| s.path == "Wc::shown").unwrap();
    assert_eq!(shown.way, Way::Link);
}

#[test]
fn a_hole_is_generated_against_its_function() {
    let text =
        "subject P {\n    fn f(x: integer) -> y: integer { if x > 0 { _ } else { 0 } } where {\n        claim c: y >= 0;\n        fact (0) -> 0;\n    }\n}";
    let p = planned(text, &[]);
    assert_eq!(ways(&p), [("P::f".to_string(), Way::Compile), ("P::f._1".to_string(), Way::Generate)]);
    assert_eq!(p.steps[0].holes, ["P::f._1"]);
    assert_eq!(p.steps[1].against, (1, 1, 0, 0));
    assert!(p.refused.is_empty());
}

#[test]
fn the_world_and_contract_laws() {
    let text = "contract Pos { fn v(self) -> n: integer; claim pos(x: Self): Pos::v(x) >= 0; }\nenvironment E { fn g() -> y: integer; }\nsubject P {\n    record { k: integer }\n    impl Pos { fn v(self) -> n: integer; }\n    fn h(x: integer) -> y: integer { E::g() + x }\n}";
    let p = planned(text, &[]);
    assert_eq!(ways(&p), [("E::g".to_string(), Way::World), ("P::v".to_string(), Way::Generate), ("P::h".to_string(), Way::Compile)]);
    assert_eq!(p.steps[1].against, (0, 0, 1, 0));
    assert_eq!(p.steps[2].world, ["E::g"]);
    assert!(p.entries.is_empty());
}

#[test]
fn nothing_to_generate_against_is_refused() {
    let p = planned("subject P {\n    fn f(x: integer) -> y: integer { if x > 0 { 1 } else { _ } }\n}", &[]);
    let refused: Vec<String> = p.refused.iter().map(|e| e.to_string()).collect();
    assert_eq!(
        refused,
        ["error[G002]: `P::f._1` is to be generated, and nothing says what it gives: no claim, no fact, no law of a contract, no test of an evals block calls it; give it one, or tie it to code\n --> P::f._1"]
    );
}

#[test]
fn the_tests_of_evals_blocks_that_call_it_count() {
    let text = "subject P {\n    fn f(x: integer) -> y: integer where { claim some: y >= x; }\n    evals e {\n        test one {\n            when let y = P::f(1);\n            then y == 2;\n        }\n    }\n}";
    let p = planned(text, &[]);
    assert!(p.refused.is_empty(), "{:?}", p.refused.iter().map(|e| e.to_string()).collect::<Vec<_>>());
    assert_eq!(p.steps.iter().find(|s| s.path == "P::f").unwrap().against, (1, 0, 0, 1));
}

#[test]
fn a_form_that_only_judges_is_refused_in_a_body_to_compile() {
    let text = "environment E { fn g(x: integer) -> y: integer; }\nsubject P {\n    fn k(x: integer) -> y: bool { calls(E::g).len() == 1 }\n}";
    let p = planned(text, &[]);
    let refused: Vec<String> = p.refused.iter().map(|e| e.to_string()).collect();
    assert_eq!(refused.len(), 1);
    assert!(refused[0].starts_with("error[G001]: `P::k` is to be compiled, and its body holds `calls(E::g)`"), "{refused:?}");
}

fn proved(text: &str) -> Plan {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert!(check(&model).is_empty(), "{:?}", check(&model));
    let mut p = plan(&model, &BTreeSet::new());
    let (agreed, _) = mitra_lang::agree::agree(&model, &Default::default());
    mitra_lang::plan::prove(&model, &mut p, &agreed);
    p
}

#[test]
fn a_claim_proven_assuming_what_it_calls() {
    let text = "subject P {\n    fn g(x: integer) -> y: integer where { claim pos: y >= 0; }\n    fn f(x: integer) -> z: integer { g(x) + 1 } where { claim above: z >= 1; }\n}";
    let p = proved(text);
    let f = p.steps.iter().find(|s| s.path == "P::f").unwrap();
    assert_eq!(f.claims, [("above".to_string(), Proof::Proven { assuming: vec!["P::g::pos".to_string()] })]);
    let g = p.steps.iter().find(|s| s.path == "P::g").unwrap();
    assert!(matches!(&g.claims[..], [(n, Proof::ToTest { .. })] if n == "pos"), "{:?}", g.claims);
    assert!(print(&p).contains("prove: 2 claims, 1 proven (1 assuming the claims of what they call), 0 checked on every path (mc), 0 refuted, 1 to test on the code"), "{}", print(&p));
}

#[test]
fn a_claim_the_kernel_cannot_decide_is_a_test() {
    let p = proved(WC);
    let lines = p.steps.iter().find(|s| s.path == "Wc::lines").unwrap();
    assert!(matches!(&lines.claims[..], [(n, Proof::ToTest { .. })] if n == "counted"));
    let semver = proved(include_str!("../../../examples/semver/semver.mitra"));
    let bump = semver.steps.iter().find(|s| s.path == "Semver::Version::bump").unwrap();
    let ways: Vec<(&str, bool)> = bump.claims.iter().map(|(n, p)| (n.as_str(), matches!(p, Proof::Proven { .. }))).collect();
    assert_eq!(ways, [("drops_pre", true), ("grows", false), ("one_step", false)]);
}

#[test]
fn a_body_that_breaks_its_claim_is_refused() {
    let p = proved("subject P {\n    fn f(x: integer) -> y: integer { x - 1 } where { claim up: y >= x; }\n}");
    let refused: Vec<String> = p.refused.iter().map(|e| e.to_string()).collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].starts_with("error[G003]: `P::f` is to be compiled, and its body breaks its claim `up`: false at x = "), "{refused:?}");
}

/// The gates (the user's V1-V2, 2026-12-19): check's agree, the model
/// checker and search, as `mitra generate` runs them.
fn gated(text: &str) -> Plan {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert!(check(&model).is_empty(), "{:?}", check(&model));
    let mut p = plan(&model, &BTreeSet::new());
    let (agreed, findings) = mitra_lang::agree::agree(&model, &Default::default());
    mitra_lang::plan::prove(&model, &mut p, &agreed);
    mitra_lang::plan::gate(&mut p, &findings);
    let search = mitra_lang::search::Settings::default();
    mitra_lang::plan::checked(&mut p, &mitra_lang::search::mc(&model, &search, None));
    mitra_lang::plan::checked(&mut p, &mitra_lang::search::search(&model, &search, true));
    p
}

#[test]
fn a_body_that_disagrees_with_its_fact_blocks() {
    let p = gated("subject P {\n    fn f(x: integer) -> y: integer { x + 1 } where { fact two: (1) -> 3; }\n}");
    let blocked: Vec<String> = p.blocked.iter().map(|f| f.to_string()).collect();
    assert!(blocked.iter().any(|f| f.starts_with("finding[A002]")), "{blocked:?}");
    assert!(print(&p).trim_end().ends_with(", 1 blocked"), "{}", print(&p));
}

#[test]
fn what_is_only_undecided_is_no_block() {
    let p = gated(WC);
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
    let lines = p.steps.iter().find(|s| s.path == "Wc::lines").unwrap();
    assert!(matches!(&lines.claims[..], [(_, Proof::ToTest { .. })]));
}

#[test]
fn a_need_of_search_is_a_test_on_the_callee() {
    let text = "environment Clock {\n    fn now() -> t: integer;\n}\nsubject Timer {\n    fn left(deadline: integer) -> l: integer { deadline - Clock::now() } where {\n        claim within: l <= deadline;\n        fact soon: given Clock::now() -> 3 when (10) then 7;\n    }\n}";
    let p = gated(text);
    let needs: Vec<String> = p.needs.iter().map(|f| f.to_string()).collect();
    assert!(needs.iter().any(|f| f.starts_with("finding[A025]: claim `within` needs `Clock::now()`")), "{needs:?}\n{}", print(&p));
    // mc's break reads `Clock::now()`: a need too, not a block.
    assert!(needs.iter().any(|f| f.starts_with("finding[A024]: claim `within` is false")), "{needs:?}");
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
}

/// A count of machine type moves on past its type's top, unless the
/// record it is in bounds it: a claim of the record holds of what a
/// function is given (it is checked where a value is made), so the model
/// checker reads no path where it is broken (the user's choice for the
/// assistant's counters, 2026-12-19).
#[test]
fn a_record_claim_bounds_what_a_function_is_given() {
    let free = "subject Counter {\n    record { count: i64 }\n    fn next(self) -> c: Counter {\n        Counter { count: self.count + 1 }\n    } where {\n        claim moves_on: c.count == self.count + 1;\n    }\n}\n";
    let p = gated(free);
    assert!(p.blocked.iter().any(|f| f.code == mitra_lang::catalogue::A001 || f.code == mitra_lang::catalogue::A024), "{:?}", p.blocked);
    let bounded = free.replace("record { count: i64 }", "record { count: i64 } where {\n        claim bounded: self.count >= 0 && self.count < 1000000;\n    }");
    let p = gated(&bounded);
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
}
