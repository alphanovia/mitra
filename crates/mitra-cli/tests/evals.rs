//! Mitra's own promises, played on Mitra: the system side of the `evals`
//! blocks of the dogfood model, in `*_evals.mitra` beside the code
//! (`tests/real.rs` plays those on whole projects).
//!
//! Each test of a block is a table: what a layer of Mitra is given, a
//! small model most often, and what it must say of it. The table is
//! written once, in the model: a test here reads its lines, runs the
//! layer on each, prints what the layer gave as a row `mitra explain`
//! reads, and then asserts every line, so that a push that breaks one
//! fails `cargo test` too.

use mitra_lang::parse;
use mitra_lang::print;
use mitra_lang::simulation::Value;
use std::path::Path;
use std::sync::OnceLock;

mod layers;
use layers::*;

/// The dogfood model, read as `mitra check` reads it.
fn dogfood() -> &'static mitra_lang::model::Model {
    static MODEL: OnceLock<mitra_lang::model::Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let main = root.join("crates/mitra-cli/src/main.mitra");
        let project = mitra_store::project::project(&root, &main, &[]);
        let source = std::fs::read_to_string(&main).unwrap();
        parse::load(&source, &project, &parse::Settings::default()).unwrap_or_else(|l| panic!("{}: {:?}", l.file, l.error))
    })
}

/// Plays the test `at`: `layer`, whose model function is `function`, on
/// each line of its table. A line's last value is what the layer must
/// give, the others what it is given.
fn play(at: &str, function: &str, layer: impl Fn(&[Value]) -> Value) {
    let (part, name) = at.rsplit_once("::").unwrap();
    let test = dogfood()
        .parts
        .iter()
        .filter(|p| p.name == part)
        .flat_map(|p| &p.functions)
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("the model has no test `{at}`"));
    assert!(!test.facts.is_empty(), "`{at}` has no line");
    let mut wrong = vec![];
    for (i, line) in test.facts.iter().enumerate() {
        let (want, given) = line.takes.split_last().unwrap();
        let got = layer(given);
        println!("mitra: row {function} {} -> {}", print::values(given), print::value(&got));
        if &got != want {
            wrong.push(format!("line {} of `{at}`:\n  given {}\n  gave  {}\n  want  {}", i + 1, print::values(given), print::value(&got), print::value(want)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// mitra: implements blame::order_runs
#[test]
fn order_runs() {
    play("blame::order_runs", "blame_doubted", blame_doubted);
}

// mitra: implements blame::likeliest_runs
#[test]
fn likeliest_runs() {
    play("blame::likeliest_runs", "blame_first", blame_first);
}

// mitra: implements check::one_value_runs
#[test]
fn one_value_runs() {
    play("check::one_value_runs", "check_found", check_found);
}

// mitra: implements check::in_ranges_runs
#[test]
fn in_ranges_runs() {
    play("check::in_ranges_runs", "check_found", check_found);
}

// mitra: implements check::empty_sets_runs
#[test]
fn empty_sets_runs() {
    play("check::empty_sets_runs", "check_found", check_found);
}

// mitra: implements check::declared_runs
#[test]
fn declared_runs() {
    play("check::declared_runs", "check_found", check_found);
}

// mitra: implements check::recursion_runs
#[test]
fn recursion_runs() {
    play("check::recursion_runs", "check_found", check_found);
}

// mitra: implements check::short_proofs_runs
#[test]
fn short_proofs_runs() {
    play("check::short_proofs_runs", "check_found", check_found);
}

// mitra: implements check::invariants_runs
#[test]
fn invariants_runs() {
    play("check::invariants_runs", "check_found", check_found);
}

// mitra: implements check::nested_runs
#[test]
fn nested_runs() {
    play("check::nested_runs", "check_found", check_found);
}

// mitra: implements check::type_explained_runs
#[test]
fn type_explained_runs() {
    play("check::type_explained_runs", "check_found", check_found);
}

// mitra: implements structure::grounded_runs
#[test]
fn grounded_runs() {
    play("structure::grounded_runs", "structure_found", structure_found);
}

// mitra: implements structure::said_runs
#[test]
fn a_function_said_nothing_of_is_an_error() {
    play("structure::said_runs", "structure_unsaid", structure_unsaid);
}

// mitra: implements structure::carried_runs
#[test]
fn carried_runs() {
    play("structure::carried_runs", "structure_carries", structure_carries);
}

// mitra: implements cli::goes_on_runs
#[test]
fn goes_on_runs() {
    play("cli::goes_on_runs", "ended", ended);
}

// mitra: implements agree::compared_runs
#[test]
fn compared_runs() {
    play("agree::compared_runs", "agree_found", agree_found);
}

// mitra: implements agree::no_false_none_runs
#[test]
fn no_false_none_runs() {
    play("agree::no_false_none_runs", "agree_found", agree_found);
}

// mitra: implements agree::within_ranges_runs
#[test]
fn within_ranges_runs() {
    play("agree::within_ranges_runs", "agree_found", agree_found);
}

// mitra: implements agree::lengths_runs
#[test]
fn lengths_runs() {
    play("agree::lengths_runs", "agree_found", agree_found);
}

// mitra: implements agree::heights_runs
#[test]
fn heights_runs() {
    play("agree::heights_runs", "agree_found", agree_found);
}

// mitra: implements agree::invariant_runs
#[test]
fn invariant_runs() {
    play("agree::invariant_runs", "agree_found", agree_found);
}

// mitra: implements agree::invariant_reads_runs
#[test]
fn invariant_reads_runs() {
    play("agree::invariant_reads_runs", "agree_found", agree_found);
}

// mitra: implements agree::induction_runs
#[test]
fn induction_runs() {
    play("agree::induction_runs", "agree_found", agree_found);
}

// mitra: implements agree::rows_runs
#[test]
fn rows_runs() {
    play("agree::rows_runs", "agree_found", agree_found);
}

// mitra: implements agree::rows_measured_runs
#[test]
fn rows_measured_runs() {
    play("agree::rows_measured_runs", "says", says);
}

// mitra: implements agree::opaque_read_runs
#[test]
fn opaque_read_runs() {
    play("agree::opaque_read_runs", "agree_decides", agree_decides);
}

// mitra: implements agree::givens_kept_runs
#[test]
fn givens_kept_runs() {
    play("agree::givens_kept_runs", "agree_found", agree_found);
}

// mitra: implements agree::givens_said_runs
#[test]
fn givens_said_runs() {
    play("agree::givens_said_runs", "says", says);
}

// mitra: implements simulation::exact_right_runs
#[test]
fn exact_right_runs() {
    play("simulation::exact_right_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::ranges_sound_runs
#[test]
fn ranges_sound_runs() {
    play("simulation::ranges_sound_runs", "simulation_holds", simulation_holds);
}

// mitra: implements simulation::arithmetic_runs
#[test]
fn arithmetic_runs() {
    play("simulation::arithmetic_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::arithmetic_set_runs
#[test]
fn arithmetic_set_runs() {
    play("simulation::arithmetic_set_runs", "simulation_under", simulation_under);
}

// mitra: implements simulation::arithmetic_bounds_runs
#[test]
fn arithmetic_bounds_runs() {
    play("simulation::arithmetic_bounds_runs", "simulation_holds_under", simulation_holds_under);
}

// mitra: implements simulation::whole_division_runs
#[test]
fn whole_division_runs() {
    play("simulation::whole_division_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::whole_division_set_runs
#[test]
fn whole_division_set_runs() {
    play("simulation::whole_division_set_runs", "simulation_under", simulation_under);
}

// mitra: implements simulation::whole_division_bounds_runs
#[test]
fn whole_division_bounds_runs() {
    play("simulation::whole_division_bounds_runs", "simulation_holds_under", simulation_holds_under);
}

// mitra: implements simulation::faults_named_runs
#[test]
fn faults_named_runs() {
    play("simulation::faults_named_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::faults_found_runs
#[test]
fn faults_found_runs() {
    play("simulation::faults_found_runs", "agree_found", agree_found);
}

// mitra: implements simulation::given_first_runs
#[test]
fn given_first_runs() {
    play("simulation::given_first_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::encoded_runs
#[test]
fn encoded_runs() {
    play("simulation::encoded_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::indexed_runs
#[test]
fn indexed_runs() {
    play("simulation::indexed_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::variants_runs
#[test]
fn variants_runs() {
    play("simulation::variants_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::folds_runs
#[test]
fn folds_runs() {
    play("simulation::folds_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::untils_runs
#[test]
fn untils_runs() {
    play("simulation::untils_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::ranges_checked_runs
#[test]
fn ranges_checked_runs() {
    play("simulation::ranges_checked_runs", "simulation_gives", simulation_gives);
}

// mitra: implements simulation::remembered_runs
#[test]
fn remembered_runs() {
    play("simulation::remembered_runs", "simulation_gives", simulation_gives);
}

// mitra: implements parse::first_error_runs
#[test]
fn first_error_runs() {
    play("parse::first_error_runs", "parse_refuses", parse_refuses);
}

// mitra: implements parse::parts_runs
#[test]
fn parts_runs() {
    play("parse::parts_runs", "parse_refuses", parse_refuses);
}

// mitra: implements parse::lookup_runs
#[test]
fn lookup_runs() {
    play("parse::lookup_runs", "parse_refuses", parse_refuses);
}

// mitra: implements parse::lookup_whole_runs
#[test]
fn lookup_whole_runs() {
    play("parse::lookup_whole_runs", "says", says);
}

// mitra: implements parse::exhaustive_runs
#[test]
fn exhaustive_runs() {
    play("parse::exhaustive_runs", "parse_refuses", parse_refuses);
}

// mitra: implements parse::variants_named_runs
#[test]
fn variants_named_runs() {
    play("parse::variants_named_runs", "parse_refuses", parse_refuses);
}

// mitra: implements parse::variants_said_runs
#[test]
fn variants_said_runs() {
    play("parse::variants_said_runs", "says", says);
}

// mitra: implements parse::rest_runs
#[test]
fn rest_runs() {
    play("parse::rest_runs", "parse_refuses", parse_refuses);
}

// mitra: implements print::reads_back_runs
#[test]
fn reads_back_runs() {
    play("print::reads_back_runs", "print_written", print_written);
}

// mitra: implements evidence::pinned_runs
#[test]
fn pinned_runs() {
    play("evidence::pinned_runs", "explain_says", explain_says);
}

// mitra: implements explain::verdicts_runs
#[test]
fn verdicts_runs() {
    play("explain::verdicts_runs", "explain_says", explain_says);
}

// mitra: implements explain::pieces_runs
#[test]
fn pieces_runs() {
    play("explain::pieces_runs", "explain_says", explain_says);
}

// mitra: implements explain::by_ties_runs
#[test]
fn by_ties_runs() {
    play("explain::by_ties_runs", "explain_says", explain_says);
}

// mitra: implements explain::drift_runs
#[test]
fn drift_runs() {
    play("explain::drift_runs", "explain_found", explain_found);
}

// mitra: implements explain::no_points_runs
#[test]
fn no_points_runs() {
    play("explain::no_points_runs", "explain_found", explain_found);
}

// mitra: implements check::cases_made_runs
#[test]
fn cases_made_runs() {
    play("check::cases_made_runs", "agree_found", agree_found);
}

// mitra: implements check::failures_carried_runs
#[test]
fn failures_carried_runs() {
    play("check::failures_carried_runs", "agree_found", agree_found);
}

// mitra: implements check::inputs_read_runs
#[test]
fn inputs_read_runs() {
    play("check::inputs_read_runs", "agree_found", agree_found);
}

// mitra: implements agree::steps_read_runs
#[test]
fn steps_read_runs() {
    play("agree::steps_read_runs", "agree_found", agree_found);
}

// mitra: implements agree::steps_said_runs
#[test]
fn steps_said_runs() {
    play("agree::steps_said_runs", "says", says);
}

// mitra: implements agree::inlining_runs
#[test]
fn inlining_runs() {
    play("agree::inlining_runs", "says", says);
}

// mitra: implements cli::answers_runs
#[test]
fn answers_runs() {
    play("cli::answers_runs", "exits", exits);
}

// mitra: implements cli::dry_runs_runs
#[test]
fn dry_runs_runs() {
    play("cli::dry_runs_runs", "says", says);
}

// mitra: implements cli::runs_tests_runs
#[test]
fn runs_tests_runs() {
    play("cli::runs_tests_runs", "says", says);
}

// mitra: implements cli::root_runs
#[test]
fn root_runs() {
    play("cli::root_runs", "says", says);
}

// mitra: implements generic::made_at_types_runs
#[test]
fn made_at_types_runs() {
    play("generic::made_at_types_runs", "parse_makes", parse_makes);
}

// mitra: implements generic::made_claims_runs
#[test]
fn made_claims_runs() {
    play("generic::made_claims_runs", "agree_found", agree_found);
}

// mitra: implements generic::made_at_types_refused_runs
#[test]
fn made_at_types_refused_runs() {
    play("generic::made_at_types_refused_runs", "parse_refuses", parse_refuses);
}

// mitra: implements generic::checked_once_runs
#[test]
fn checked_once_runs() {
    play("generic::checked_once_runs", "agree_found", agree_found);
}

// mitra: implements generic::bounds_runs
#[test]
fn bounds_runs() {
    play("generic::bounds_runs", "parse_refuses", parse_refuses);
}

// mitra: implements generic::bounds_known_runs
#[test]
fn bounds_known_runs() {
    play("generic::bounds_known_runs", "agree_found", agree_found);
}

// mitra: implements higher::checked_opaque_runs
#[test]
fn checked_opaque_runs() {
    play("higher::checked_opaque_runs", "agree_found", agree_found);
}

// mitra: implements higher::made_at_functions_runs
#[test]
fn made_at_functions_runs() {
    play("higher::made_at_functions_runs", "agree_found", agree_found);
}

// mitra: implements higher::generic_inputs_runs
#[test]
fn generic_inputs_runs() {
    play("higher::generic_inputs_runs", "agree_found", agree_found);
}

// mitra: implements higher::generic_inputs_bound_runs
#[test]
fn generic_inputs_bound_runs() {
    play("higher::generic_inputs_bound_runs", "parse_refuses", parse_refuses);
}

// mitra: implements higher::only_called_runs
#[test]
fn only_called_runs() {
    play("higher::only_called_runs", "parse_refuses", parse_refuses);
}

// mitra: implements holes::claims_for_every_runs
#[test]
fn claims_for_every_runs() {
    play("holes::claims_for_every_runs", "agree_found", agree_found);
}

// mitra: implements holes::hole_named_runs
#[test]
fn hole_named_runs() {
    play("holes::hole_named_runs", "says", says);
}

// mitra: implements holes::rows_for_some_runs
#[test]
fn rows_for_some_runs() {
    play("holes::rows_for_some_runs", "agree_found", agree_found);
}

// mitra: implements holes::same_inputs_runs
#[test]
fn same_inputs_runs() {
    play("holes::same_inputs_runs", "agree_found", agree_found);
}

// mitra: implements holes::typed_runs
#[test]
fn typed_runs() {
    play("holes::typed_runs", "parse_refuses", parse_refuses);
}

// mitra: implements linear::sound_runs
#[test]
fn sound_runs() {
    play("linear::sound_runs", "linear_follows", linear_follows);
}

// mitra: implements linear::reads_runs
#[test]
fn reads_runs() {
    play("linear::reads_runs", "linear_follows", linear_follows);
}

// mitra: implements model::named_runs
#[test]
fn named_runs() {
    play("model::named_runs", "model_props", model_props);
}

// mitra: implements model::once_runs
#[test]
fn once_runs() {
    play("model::once_runs", "model_props", model_props);
}

// mitra: implements model::rules_runs
#[test]
fn rules_runs() {
    play("model::rules_runs", "model_props", model_props);
}

// mitra: implements model::proved_rule_runs
#[test]
fn proved_rule_runs() {
    play("model::proved_rule_runs", "model_leaves", model_leaves);
}

// mitra: implements model::taken_rule_runs
#[test]
fn taken_rule_runs() {
    play("model::taken_rule_runs", "says", says);
}

// mitra: implements model::links_runs
#[test]
fn links_runs() {
    play("model::links_runs", "model_props", model_props);
}

// mitra: implements model::leaf_runs
#[test]
fn leaf_runs() {
    play("model::leaf_runs", "model_leaves", model_leaves);
}

// mitra: implements model::tied_runs
#[test]
fn tied_runs() {
    play("model::tied_runs", "model_leaves", model_leaves);
}

// mitra: implements model::held_runs
#[test]
fn held_runs() {
    play("model::held_runs", "model_unheld", model_unheld);
}

// mitra: implements model::read_levels_runs
#[test]
fn read_levels_runs() {
    play("model::read_levels_runs", "model_levels", model_levels);
}

// mitra: implements expression::sharing_runs
#[test]
fn sharing_runs() {
    play("expression::sharing_runs", "simulation_gives", simulation_gives);
}

// mitra: implements expression::determinism_runs
#[test]
fn determinism_runs() {
    play("expression::determinism_runs", "simulation_gives", simulation_gives);
    play("expression::determinism_runs", "simulation_gives", simulation_gives);
}

// mitra: implements numbers::weights_runs
#[test]
fn weights_runs() {
    play("numbers::weights_runs", "says", says);
}

// mitra: implements numbers::from_rests_runs
#[test]
fn from_rests_runs() {
    play("numbers::from_rests_runs", "says", says);
}

// mitra: implements numbers::confidence_runs
#[test]
fn confidence_runs() {
    play("numbers::confidence_runs", "says", says);
}

// mitra: implements trust::words_runs
#[test]
fn words_runs() {
    play("trust::words_runs", "says", says);
}

// mitra: implements trust::routes_runs
#[test]
fn routes_runs() {
    play("trust::routes_runs", "says", says);
}

// mitra: implements trust::voices_runs
#[test]
fn voices_runs() {
    play("trust::voices_runs", "says", says);
}

// mitra: implements explain::same_runs_runs
#[test]
fn same_runs_runs() {
    play("explain::same_runs_runs", "says", says);
}

// mitra: implements explain::leaves_taken_runs
#[test]
fn leaves_taken_runs() {
    play("explain::leaves_taken_runs", "says", says);
}

// mitra: implements explain::model_column_runs
#[test]
fn model_column_runs() {
    play("explain::model_column_runs", "says", says);
}

// mitra: implements explain::compiled_runs
#[test]
fn compiled_runs() {
    play("explain::compiled_runs", "says", says);
}

// mitra: implements explain::lent_runs
#[test]
fn lent_runs() {
    play("explain::lent_runs", "says", says);
}

// mitra: implements explain::all_asks_runs
#[test]
fn all_asks_runs() {
    play("explain::all_asks_runs", "says", says);
}

// mitra: implements explain::end_to_end_runs
#[test]
fn end_to_end_runs() {
    play("explain::end_to_end_runs", "says", says);
}

// mitra: implements explain::e2e_blocks_runs
#[test]
fn e2e_blocks_runs() {
    play("explain::e2e_blocks_runs", "exits", exits);
}

// mitra: implements explain::e2e_first_runs
#[test]
fn e2e_first_runs() {
    play("explain::e2e_first_runs", "asked", asked);
}

// mitra: implements explain::ladder_runs
#[test]
fn ladder_runs() {
    play("explain::ladder_runs", "says", says);
}

// mitra: implements explain::strength_runs
#[test]
fn strength_runs() {
    play("explain::strength_runs", "says", says);
}

// mitra: implements blame::claims_held_runs
#[test]
fn claims_held_runs() {
    play("blame::claims_held_runs", "blame_doubted", blame_doubted);
}

// mitra: implements search::mc_runs
#[test]
fn mc_runs() {
    play("search::mc_runs", "says", says);
}

// mitra: implements search::together_runs
#[test]
fn together_runs() {
    play("search::together_runs", "says", says);
}

// mitra: implements search::mc_ranges_runs
#[test]
fn mc_ranges_runs() {
    play("search::mc_ranges_runs", "says", says);
}

// mitra: implements search::needed_runs
#[test]
fn needed_runs() {
    play("search::needed_runs", "says", says);
}

// mitra: implements search::never_all_from_samples_runs
#[test]
fn never_all_from_samples_runs() {
    play("search::never_all_from_samples_runs", "says", says);
}

// mitra: implements search::steps_runs
#[test]
fn steps_runs() {
    play("search::steps_runs", "says", says);
}

// mitra: implements simulation::named_values_runs
#[test]
fn named_values_runs() {
    play("simulation::named_values_runs", "agree_found", agree_found);
}

// mitra: implements parse::files_runs
#[test]
fn files_runs() {
    play("parse::files_runs", "says", says);
}

// mitra: implements reader::store_ties_runs
#[test]
fn store_ties_runs() {
    play("reader::store_ties_runs", "says", says);
}

// mitra: implements reader::calls_read_runs
#[test]
fn calls_read_runs() {
    play("reader::calls_read_runs", "says", says);
}

// mitra: implements reader::failures_order_runs
#[test]
fn failures_order_runs() {
    play("reader::failures_order_runs", "findings", findings);
}

// mitra: implements reader::failures_first_runs
#[test]
fn failures_first_runs() {
    play("reader::failures_first_runs", "says", says);
}

// mitra: implements checks::asserts_alike_runs
#[test]
fn asserts_alike_runs() {
    play("checks::asserts_alike_runs", "asserts", asserts);
}

// mitra: implements reader::ties_view_runs
#[test]
fn ties_view_runs() {
    play("reader::ties_view_runs", "says", says);
}

// mitra: implements agree::ends_runs
#[test]
fn ends_runs() {
    play("agree::ends_runs", "agree_within", agree_within);
}

// mitra: implements simulation::budgeted_runs
#[test]
fn budgeted_runs() {
    play("simulation::budgeted_runs", "simulation_gives", simulation_gives);
}

// mitra: implements cargo::reports_runs
#[test]
fn cargo_reports_runs() {
    play("cargo::reports_runs", "cargo_prints", cargo_prints);
}

// mitra: implements cargo::binaries_runs
#[test]
fn cargo_binaries_runs() {
    play("cargo::binaries_runs", "cargo_prints", cargo_prints);
}

// mitra: implements cargo::kinds_runs
#[test]
fn cargo_kinds_runs() {
    play("cargo::kinds_runs", "cargo_prints", cargo_prints);
}

// mitra: implements reader::ties_read_runs
#[test]
fn ties_read_runs() {
    play("reader::ties_read_runs", "says", says);
}

// mitra: implements reader::nothing_dropped_runs
#[test]
fn nothing_dropped_runs() {
    play("reader::nothing_dropped_runs", "says", says);
}

// mitra: implements parse::calls_runs
#[test]
fn calls_runs() {
    play("parse::calls_runs", "says", says);
}

// mitra: implements search::exact_cases_runs
#[test]
fn exact_cases_runs() {
    play("search::exact_cases_runs", "says", says);
}

// mitra: implements model::generic_claims_runs
#[test]
fn generic_claims_runs() {
    play("model::generic_claims_runs", "says", says);
}

// mitra: implements settings::nothing_unread_runs
#[test]
fn nothing_unread_runs() {
    play("settings::nothing_unread_runs", "says", says);
}

// mitra: implements settings::sections_runs
#[test]
fn sections_runs() {
    play("settings::sections_runs", "says", says);
}

// mitra: implements parse::deep_runs
#[test]
fn deep_runs() {
    play("parse::deep_runs", "says", says);
}

// mitra: implements parse::usable_runs
#[test]
fn usable_runs() {
    play("parse::usable_runs", "says", says);
}

// mitra: implements evidence::no_test_reviews_runs
#[test]
fn no_test_reviews_runs() {
    play("evidence::no_test_reviews_runs", "says", says);
}

// mitra: implements simulation::one_value_runs
#[test]
fn simulation_one_value_runs() {
    play("simulation::one_value_runs", "says", says);
}

// mitra: implements reader::rows_read_runs
#[test]
fn rows_read_runs() {
    play("reader::rows_read_runs", "says", says);
}

// mitra: implements reader::givens_read_runs
#[test]
fn givens_read_runs() {
    play("reader::givens_read_runs", "says", says);
}

// mitra: implements reader::seeing_runs
#[test]
fn seeing_runs() {
    play("reader::seeing_runs", "says", says);
}

// mitra: implements reader::stopped_runs
#[test]
fn stopped_runs() {
    play("reader::stopped_runs", "says", says);
}

// mitra: implements reader::unread_runs
#[test]
fn unread_runs() {
    play("reader::unread_runs", "says", says);
}

// mitra: implements reader::every_test_runs
#[test]
fn every_test_runs() {
    play("reader::every_test_runs", "says", says);
}

// mitra: implements reader::shapes_runs
#[test]
fn shapes_runs() {
    play("reader::shapes_runs", "says", says);
}

// mitra: implements judgement::set_definitions_runs
#[test]
fn set_definitions_runs() {
    play("judgement::set_definitions_runs", "says", says);
}

// mitra: implements explain::worlds_runs
#[test]
fn worlds_runs() {
    play("explain::worlds_runs", "says", says);
}

// mitra: implements checks::prints_rows_runs
#[test]
fn prints_rows_runs() {
    play("checks::prints_rows_runs", "asserts", asserts);
}

// mitra: implements checks::prints_givens_runs
#[test]
fn prints_givens_runs() {
    play("checks::prints_givens_runs", "asserts", asserts);
}

// mitra: implements checks::observed_runs
#[test]
fn observed_runs() {
    play("checks::observed_runs", "asserts", asserts);
}

// mitra: implements num::exact_runs
#[test]
fn exact_runs() {
    play("num::exact_runs", "simulation_gives", simulation_gives);
}

// mitra: implements expression::substitution_runs
#[test]
fn substitution_runs() {
    play("expression::substitution_runs", "expression_writes", expression_writes);
}

// mitra: implements catalogue::documented_runs
#[test]
fn documented_runs() {
    play("catalogue::documented_runs", "codes_of", codes_of);
}

// mitra: implements evidence::pinned_said_runs
#[test]
fn pinned_said_runs() {
    play("evidence::pinned_said_runs", "says", says);
}

// mitra: implements agree::lengths_points_runs
#[test]
fn lengths_points_runs() {
    play("agree::lengths_points_runs", "says", says);
}

// mitra: implements agree::heights_points_runs
#[test]
fn heights_points_runs() {
    play("agree::heights_points_runs", "says", says);
}

/// The claims of `props`, `leaves` and `levels` in
/// crates/mitra-lang/src/model.mitra, of Mitra's own model, and of a small
/// one that says a list twice.
#[test]
fn what_a_model_names_is_named_once() {
    use mitra_lang::model::{leaves, levels, props};
    use std::collections::BTreeSet;
    let twice = mitra_lang::parse::parse(
        "subject a { fn f(n: integer) -> m: integer { n } where { claim c: m == n; claim d: m >= n; rule r: f::c |- f::d; rule s: f::c |- f::d; } require q: \"q\"; ensure e: \"e\" from (f::c) | (f::c); ensure g: \"g\" from (f::c, f::d) | (q); }",
    )
    .unwrap();
    for (model, least) in [(dogfood(), 500), (&twice, 9)] {
        // props::each_once
        let named = props(model);
        let once: BTreeSet<_> = named.iter().collect();
        assert_eq!(once.len(), named.len());
        assert!(named.len() >= least, "{}", named.len());
        // leaves::of_props
        let leaves = leaves(model);
        assert!(!leaves.is_empty() && leaves.len() < named.len());
        assert!(leaves.iter().all(|l| once.contains(l)));
        // levels::one_each
        let levels = levels(model);
        let paths: BTreeSet<_> = levels.iter().map(|(at, _)| at).collect();
        assert!(!levels.is_empty());
        assert_eq!(paths.len(), levels.len());
    }
}

// mitra: implements expression::scoping_runs
#[test]
fn scoping_runs() {
    play("expression::scoping_runs", "expression_writes", expression_writes);
}
