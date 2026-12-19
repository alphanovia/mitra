//! A program's entry, `main`, and std's input and output (the user's go
//! of 2026-12-18, review/generate-design.md step P1): `main` takes the
//! command line and gives an `Exit`; its body picks the environments the
//! program runs in; std gives `Stdio`, `Fs` and `Clock` as contracts,
//! each fulfilled by one environment of the operating system.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

const WC: &str = include_str!("../../../examples/wc/wc.mitra");

fn errors(text: &str) -> Vec<String> {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    check(&model).iter().map(|e| e.to_string()).collect()
}

fn findings(text: &str) -> Vec<String> {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    let errors = check(&model);
    assert!(errors.is_empty(), "{errors:?}");
    agree(&model, &Settings::default()).1.iter().map(|f| f.to_string()).collect()
}

#[test]
fn the_example_holds_on_stubbed_streams() {
    // Its facts hold; its claim on a loop is left to test (A007).
    let found = findings(WC);
    assert!(found.len() == 1 && found[0].starts_with("finding[A007]: claim `counted`"), "{found:?}");
}

#[test]
fn a_test_that_breaks_main_is_loud() {
    // The program says it succeeded where it could not print.
    let text = WC.replace("Err(_e) => {", "Err(_e) => { let _x = 0;").replace("                Exit::Failure(1)\n", "                Exit::Success\n");
    let found = findings(&text);
    assert!(found.iter().any(|f| f.contains("cannot_print")), "{found:?}");
}

#[test]
fn main_takes_the_command_line_and_gives_an_exit() {
    let found = errors("subject P {\n    fn main(n: integer) -> exit: integer { n }\n}");
    assert!(found.iter().any(|e| e.contains("M041") && e.contains("takes the command line alone")), "{found:?}");
    assert!(found.iter().any(|e| e.contains("M041") && e.contains("gives an `Exit`")), "{found:?}");
}

#[test]
fn main_has_a_body() {
    let text = "subject P {\n    fn main(args: [[~char]]) -> exit: Exit;\n}";
    let found = errors(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("M041") && found[0].contains("no body"), "{found:?}");
}

#[test]
fn main_is_no_environment_s() {
    let text = "environment P {\n    fn main(args: [[~char]]) -> exit: Exit { Exit::Success }\n}";
    let found = errors(text);
    assert!(found.iter().any(|e| e.contains("M041") && e.contains("is an environment")), "{found:?}");
}

#[test]
fn each_part_may_have_its_main() {
    let text = "subject P {\n    fn main(args: [[~char]]) -> exit: Exit { Exit::Success }\n}\nsubject Q {\n    fn main(args: [[~char]]) -> exit: Exit { Exit::Success }\n}";
    assert_eq!(errors(text), Vec::<String>::new());
}

#[test]
fn two_mains_of_one_program_name_are_refused() {
    let text = "subject HttpServer {\n    fn main(args: [[~char]]) -> exit: Exit { Exit::Success }\n}\nsubject Http {\n    subject Server {\n        fn main(args: [[~char]]) -> exit: Exit { Exit::Success }\n    }\n}";
    let found = errors(text);
    assert_eq!(found.iter().filter(|e| e.contains("M042") && e.contains("the program `http-server`")).count(), 2, "{found:?}");
}

#[test]
fn a_program_is_named_after_its_part() {
    use mitra_lang::check::binary;
    assert_eq!(binary("Cli"), "cli");
    assert_eq!(binary("Assistant::Cli"), "assistant-cli");
    assert_eq!(binary("HttpServer"), "http-server");
    assert_eq!(binary("HTTPServer"), "http-server");
    assert_eq!(binary("cli"), "cli");
}

#[test]
fn main_may_sit_in_the_part_holding_the_others() {
    let text = "subject App {\n    fn main(args: [[~char]]) -> exit: Exit { if args.len() == 0 { Exit::Success } else { Exit::Failure(2) } }\n    subject Inner { ensure e: \"e\"; }\n}";
    assert_eq!(errors(text), Vec::<String>::new());
    // Any other function there is still M028.
    let other = text.replace("subject Inner", "fn f(x: integer) -> y: integer { x }\n    subject Inner");
    assert!(errors(&other).iter().any(|e| e.contains("M028")));
}

#[test]
fn a_part_written_against_a_contract_takes_any_stream() {
    // A stand-in of `Stdio` is checked once, and the real one at `main`.
    let model = parse(WC).unwrap();
    let wc = model.parts.iter().find(|p| p.name == "Wc").unwrap();
    assert!(wc.functions.iter().any(|f| f.name == "run<Terminal>"), "{:?}", wc.functions.iter().map(|f| &f.name).collect::<Vec<_>>());
}

#[test]
fn std_gives_the_three_streams_of_the_system() {
    let text = "subject P {\n    fn t<C: Clock, F: Fs>(c: C, f: F) -> r: Result<[~char], IoError> { if c.now() < 0 { Err(IoError::System(\"before 1970\")) } else { f.read(\"a\") } }\n    fn main(_args: [[~char]]) -> exit: Exit { match t(SystemClock {}, Disk {}) { Ok(_x) => Exit::Success, Err(_e) => Exit::Failure(1) } }\n}";
    assert_eq!(errors(text), Vec::<String>::new());
}
