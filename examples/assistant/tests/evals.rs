//! The assistant's promises, played on the assistant: the system side of
//! the `evals` blocks of `evals.mitra`. Each line of a block's table
//! is what is done, in order, where one then looks, and what must be seen
//! there. The table is written once, in the model: a test here reads its
//! lines, does what each says to the real server, prints what was seen as
//! a row `mitra explain` reads, and then asserts every line.

mod house;
mod wire;

use house::{after, cli, codes, hello, window};
use mitra_lang::simulation::Value;
use mitra_lang::{parse, print};
use std::path::Path;
use std::sync::OnceLock;

/// The assistant's model, read as `mitra check` reads it.
fn model() -> &'static mitra_lang::model::Model {
    static MODEL: OnceLock<mitra_lang::model::Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let main = root.join("src/system.mitra");
        let project = mitra_store::project::project(root, &main, &[]);
        let source = std::fs::read_to_string(&main).unwrap();
        parse::load(&source, &project, &parse::Settings::default())
            .unwrap_or_else(|l| panic!("{}: {:?}", l.file, l.error))
    })
}

/// Plays the test `at` through what the model calls `run.0`: a line's last
/// value is what must be seen, the others what is done.
fn play(at: &str, run: (&str, fn(&[Value]) -> Value)) {
    let (part, name) = at.rsplit_once("::").unwrap();
    let mut parts = model().parts.iter().filter(|p| p.name == part);
    let test = parts
        .find_map(|p| p.functions.iter().find(|f| f.name == name))
        .unwrap_or_else(|| panic!("the model has no test `{at}`"));
    assert!(!test.facts.is_empty(), "`{at}` has no line");
    let mut wrong = vec![];
    for (i, line) in test.facts.iter().enumerate() {
        let (want, given) = line.takes.split_last().unwrap();
        let got = (run.1)(given);
        println!(
            "mitra: row {} {} -> {}",
            run.0,
            print::values(given),
            print::value(&got)
        );
        if &got != want {
            wrong.push(format!(
                "line {} of `{at}`:\n  given {}\n  gave  {}\n  want  {}",
                i + 1,
                print::values(given),
                print::value(&got),
                print::value(want)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const AFTER: (&str, fn(&[Value]) -> Value) = ("after", after);
const CODES: (&str, fn(&[Value]) -> Value) = ("codes", codes);
const HELLO: (&str, fn(&[Value]) -> Value) = ("hello", hello);
const CLI: (&str, fn(&[Value]) -> Value) = ("cli", cli);
const WINDOW: (&str, fn(&[Value]) -> Value) = ("window", window);

// mitra: implements Gateway::delivers_runs
#[test]
fn gateway_delivers() {
    play("Gateway::delivers_runs", AFTER);
}

// mitra: implements Gateway::shows_work_runs
#[test]
fn gateway_shows_work() {
    play("Gateway::shows_work_runs", AFTER);
}

// mitra: implements Gateway::paired_only_runs
#[test]
fn gateway_paired_only() {
    play("Gateway::paired_only_runs", AFTER);
}

// mitra: implements Gateway::own_household_runs
#[test]
fn gateway_own_household() {
    play("Gateway::own_household_runs", AFTER);
}

// mitra: implements Gateway::one_meaning_runs
#[test]
fn gateway_one_meaning() {
    play("Gateway::one_meaning_runs", AFTER);
}

// mitra: implements Gateway::sized_runs
#[test]
fn gateway_sized() {
    play("Gateway::sized_runs", AFTER);
}

// mitra: implements Gateway::receipts_runs
#[test]
fn gateway_receipts() {
    play("Gateway::receipts_runs", AFTER);
}

// mitra: implements Accounts::known_runs
#[test]
fn accounts_known() {
    play("Accounts::known_runs", AFTER);
}

// mitra: implements Stored::append_only_runs
#[test]
fn stored_append_only() {
    play("Stored::append_only_runs", AFTER);
}

// mitra: implements Ahead::kept_runs
#[test]
fn ahead_kept() {
    play("Ahead::kept_runs", AFTER);
}

// mitra: implements Worker::in_order_runs
#[test]
fn worker_in_order() {
    play("Worker::in_order_runs", AFTER);
}

// mitra: implements Worker::recovers_runs
#[test]
fn worker_recovers() {
    play("Worker::recovers_runs", AFTER);
}

// mitra: implements Worker::yes_once_after_crash_runs
#[test]
fn worker_yes_once_after_crash() {
    play("Worker::yes_once_after_crash_runs", AFTER);
}

// mitra: implements Worker::told_what_began_runs
#[test]
fn worker_told_what_began() {
    play("Worker::told_what_began_runs", AFTER);
}

// mitra: implements Worker::takes_up_runs
#[test]
fn worker_takes_up() {
    play("Worker::takes_up_runs", AFTER);
}

// mitra: implements Worker::speaks_back_runs
#[test]
fn worker_speaks_back() {
    play("Worker::speaks_back_runs", AFTER);
}

// mitra: implements Worker::yes_by_code_runs
#[test]
fn worker_yes_by_code() {
    play("Worker::yes_by_code_runs", AFTER);
}

// mitra: implements Worker::owner_told_runs
#[test]
fn worker_owner_told() {
    play("Worker::owner_told_runs", AFTER);
}

// mitra: implements Worker::traced_runs
#[test]
fn worker_traced() {
    play("Worker::traced_runs", AFTER);
}

// mitra: implements Confirmations::owner_only_runs
#[test]
fn confirmations_owner_only() {
    play("Confirmations::owner_only_runs", AFTER);
}

// mitra: implements Confirmations::once_runs
#[test]
fn confirmations_once() {
    play("Confirmations::once_runs", AFTER);
}

// mitra: implements Confirmations::guessing_fails_runs
#[test]
fn confirmations_guessing_fails() {
    play("Confirmations::guessing_fails_runs", AFTER);
}

// mitra: implements Policy::role_bound_runs
#[test]
fn policy_role_bound() {
    play("Policy::role_bound_runs", AFTER);
}

// mitra: implements Policy::confirms_runs
#[test]
fn policy_confirms() {
    play("Policy::confirms_runs", AFTER);
}

// mitra: implements ToolGuard::data_only_runs
#[test]
fn toolguard_data_only() {
    play("ToolGuard::data_only_runs", AFTER);
}

// mitra: implements Purpose::pinned_runs
#[test]
fn purpose_pinned() {
    play("Purpose::pinned_runs", AFTER);
}

// mitra: implements Purpose::asks_back_runs
#[test]
fn purpose_asks_back() {
    play("Purpose::asks_back_runs", AFTER);
}

// mitra: implements Composer::keeps_pin_runs
#[test]
fn composer_keeps_pin() {
    play("Composer::keeps_pin_runs", AFTER);
}

// mitra: implements Reporter::explains_failure_runs
#[test]
fn reporter_explains_failure() {
    play("Reporter::explains_failure_runs", AFTER);
}

// mitra: implements Commands::plain_first_runs
#[test]
fn commands_plain_first() {
    play("Commands::plain_first_runs", AFTER);
}

// mitra: implements Commands::read_only_runs
#[test]
fn commands_read_only() {
    play("Commands::read_only_runs", AFTER);
}

// mitra: implements Commands::help_words_runs
#[test]
fn commands_help_words() {
    play("Commands::help_words_runs", AFTER);
}

// mitra: implements Gate::help_first_runs
#[test]
fn gate_help_first() {
    play("Gate::help_first_runs", AFTER);
}

// mitra: implements Harness::machine_first_runs
#[test]
fn harness_machine_first() {
    play("Harness::machine_first_runs", AFTER);
}

// mitra: implements Harness::benign_only_runs
#[test]
fn harness_benign_only() {
    play("Harness::benign_only_runs", AFTER);
}

// mitra: implements Harness::scored_runs
#[test]
fn harness_scored() {
    play("Harness::scored_runs", AFTER);
}

// mitra: implements Harness::fails_closed_runs
#[test]
fn harness_fails_closed() {
    play("Harness::fails_closed_runs", AFTER);
}

// mitra: implements Harness::guarded_runs
#[test]
fn harness_guarded() {
    play("Harness::guarded_runs", AFTER);
}

// mitra: implements Harness::bounded_runs
#[test]
fn harness_bounded() {
    play("Harness::bounded_runs", AFTER);
}

// mitra: implements Harness::asks_first_runs
#[test]
fn harness_asks_first() {
    play("Harness::asks_first_runs", AFTER);
}

// mitra: implements Harness::noted_runs
#[test]
fn harness_noted() {
    play("Harness::noted_runs", AFTER);
}

// mitra: implements Assistant::safe_runs
#[test]
fn assistant_safe() {
    play("Assistant::safe_runs", AFTER);
}

// mitra: implements Assistant::private_runs
#[test]
fn assistant_private() {
    play("Assistant::private_runs", AFTER);
}

// mitra: implements Server::reachable_runs
#[test]
fn server_reachable() {
    play("Server::reachable_runs", HELLO);
}

// mitra: implements Server::told_busy_runs
#[test]
fn server_told_busy() {
    play("Server::told_busy_runs", HELLO);
}

// mitra: implements Assistant::prompt_runs
#[test]
fn assistant_prompt() {
    play("Assistant::prompt_runs", HELLO);
}

// mitra: implements Assistant::told_runs
#[test]
fn assistant_told() {
    play("Assistant::told_runs", HELLO);
}

// mitra: implements Network::carries_runs
#[test]
fn network_carries() {
    play("Network::carries_runs", CLI);
}

// mitra: implements Cli::sends_once_runs
#[test]
fn cli_sends_once() {
    play("Cli::sends_once_runs", CLI);
}

// mitra: implements Cli::unsent_told_runs
#[test]
fn cli_unsent_told() {
    play("Cli::unsent_told_runs", CLI);
}

// mitra: implements Codes::unguessable_runs
#[test]
fn codes_unguessable() {
    play("Codes::unguessable_runs", CODES);
}

// mitra: implements Llm::refuses_long_runs
#[test]
fn llm_refuses_long() {
    play("Llm::refuses_long_runs", WINDOW);
}
