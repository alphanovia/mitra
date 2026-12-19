//! A tied record against its struct, a tied enum against its enum (your
//! go, 2026-11-24 19:38): R011, R012, R013, and the reader's review.

use mitra_lang::location::Location;
use mitra_lang::model::Model;
use mitra_lang::model::{Path, Tie};
use mitra_lang::parse::{load, Project};
use mitra_rust_reader::reader::{ledger, read_rust};
use mitra_rust_reader::shape::{shapes, VOICE};

const MODEL: &str = r#"
subject Heater {
    record { target: integer, on: bool }
}
subject Thermostat {
    use Option from "std";
    record { name: [~char], heater: Heater, readings: [integer], last: Option<integer>, .. }
}
subject enum Mode { Off, Heat(integer), Pair(bool, [~char]) }
"#;

/// The model, with std mounted (`Option`).
fn model() -> Model {
    let project = Project {
        files: vec![],
        data: vec![],
        model: None,
    };
    load(MODEL, &project, &Default::default()).unwrap_or_else(|e| panic!("{}", e.error))
}

fn run(code: &str) -> (Vec<(String, bool)>, Vec<String>) {
    let model = model();
    let reading = read_rust("src/lib.rs", code, &model);
    assert_eq!(reading.findings, vec![], "{:?}", reading.findings);
    let (reviews, findings) = shapes(
        &model,
        &reading.ties,
        &[("src/lib.rs".to_string(), code.to_string())],
    );
    for r in &reviews {
        assert_eq!(r.by, VOICE);
    }
    (
        reviews
            .iter()
            .map(|r| (r.prop.to_string(), r.holds))
            .collect(),
        findings.iter().map(|f| f.to_string()).collect(),
    )
}

const GOOD: &str = r#"
// mitra: implements Heater
#[derive(Clone, Debug)]
pub struct Heater {
    pub target: i64,
    on: bool,
}

/// A thermostat: what the model states, and a cache it does not.
// mitra: implements Thermostat
pub struct Thermostat {
    pub(crate) name: String,
    pub heater: Box<Heater>,
    #[allow(dead_code)]
    pub readings: Vec<u8>,
    pub last: Option<i32>,
    cache: std::collections::HashMap<String, f64>, // not modelled: `..`
}

// mitra: implements Mode
pub enum Mode {
    Off,
    Heat(u16),
    Pair(bool, &'static str),
}
"#;

#[test]
fn shapes_that_agree_are_reviewed_as_holding() {
    let (reviews, findings) = run(GOOD);
    assert_eq!(findings, Vec::<String>::new());
    assert_eq!(
        reviews,
        [
            ("Heater".to_string(), true),
            ("Mode".to_string(), true),
            ("Thermostat".to_string(), true)
        ]
    );
}

#[test]
fn a_field_on_one_side_is_r011_unless_the_record_has_rest() {
    let code = GOOD.replace("    on: bool,\n}", "    on: bool,\n    cache: Vec<u8>,\n}");
    let (reviews, findings) = run(&code);
    assert_eq!(
        findings,
        ["finding[R011]: field `cache` of struct `Heater` is not in the model's `Heater`: model it, or end the record with `..`, the fields the model does not state\n --> src/lib.rs:4"]
    );
    assert!(
        reviews.contains(&("Heater".to_string(), false)),
        "{reviews:?}"
    );
    // A field of the model the struct lacks; a renamed one is both.
    let code = GOOD.replace(
        "    pub last: Option<i32>,\n",
        "    pub latest: Option<i32>,\n",
    );
    let (_, findings) = run(&code);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].starts_with(
            "finding[R011]: field `last` of the model's `Thermostat` is not in struct `Thermostat`"
        ),
        "{findings:?}"
    );
}

#[test]
fn a_type_that_holds_other_values_is_r012() {
    let code = GOOD.replace("pub target: i64", "pub target: String");
    let (reviews, findings) = run(&code);
    assert_eq!(
        findings,
        ["finding[R012]: field `target` of struct `Heater` is `String`: not every value of it is of `integer`\n --> src/lib.rs:4"]
    );
    assert!(reviews.contains(&("Heater".to_string(), false)));
    let code = GOOD.replace("Heat(u16)", "Heat(u16, u16)");
    let (_, findings) = run(&code);
    assert!(findings[0].starts_with("finding[R012]: variant `Heat` holds 1 values in the model's `Mode`, and 2 in enum `Mode`"), "{findings:?}");
    let code = GOOD.replace("Pair(bool, &'static str)", "Pair(bool, char)");
    let (_, findings) = run(&code);
    assert!(
        findings[0].contains("value 1 of variant `Pair` of enum `Mode` is `char`"),
        "{findings:?}"
    );
}

#[test]
fn a_form_mitra_cannot_write_is_r013_and_no_review() {
    let code = GOOD.replace("pub target: i64", "pub target: f64");
    let (reviews, findings) = run(&code);
    assert_eq!(findings.len(), 1);
    assert!(findings[0].starts_with("finding[R013]: field `target` of struct `Heater` is `f64`: Mitra has no form for a float yet"), "{findings:?}");
    assert!(!reviews.iter().any(|(p, _)| p == "Heater"), "{reviews:?}");
    let code = GOOD.replace(
        "pub struct Heater {\n    pub target: i64,\n    on: bool,\n}",
        "pub struct Heater(i64, bool);",
    );
    let (_, findings) = run(&code);
    assert!(
        findings[0].starts_with("finding[R012]: the model's `Heater` names its fields, and struct `Heater` holds its values in order (a tuple struct)"),
        "{findings:?}"
    );
    // A variant with named fields has a form now: against the model's
    // `Heat(integer)`, held in order, it is R012.
    let code = GOOD.replace("Heat(u16),", "Heat { level: u16 },");
    let (_, findings) = run(&code);
    assert!(
        findings[0].starts_with("finding[R012]: variant `Heat` holds its values in order in the model's `Mode`, and names its fields in enum `Mode`"),
        "{findings:?}"
    );
}

/// A variant that names its fields, `Heat { level: integer }`, matches
/// Rust's `Heat { level: u16 }` field by field, by name, in any order.
#[test]
fn a_variant_with_named_fields_matches_by_name() {
    let named = |code: &str| {
        let text = MODEL.replace("Heat(integer)", "Heat { level: integer, on: bool }");
        let project = Project { files: vec![], data: vec![], model: None };
        let model = load(&text, &project, &Default::default()).unwrap_or_else(|e| panic!("{}", e.error));
        let reading = read_rust("src/lib.rs", code, &model);
        let (reviews, findings) = shapes(&model, &reading.ties, &[("src/lib.rs".to_string(), code.to_string())]);
        let reviews: Vec<(String, bool)> = reviews.iter().map(|r| (r.prop.to_string(), r.holds)).collect();
        (reviews, findings.iter().map(|f| f.to_string()).collect::<Vec<_>>())
    };
    let code = GOOD.replace("Heat(u16),", "Heat { on: bool, level: u16 },");
    let (reviews, findings) = named(&code);
    assert_eq!(findings, Vec::<String>::new());
    assert!(reviews.contains(&("Mode".to_string(), true)), "{reviews:?}");
    let code = GOOD.replace("Heat(u16),", "Heat { level: u16, hot: bool },");
    let (reviews, findings) = named(&code);
    assert!(findings.iter().any(|f| f.starts_with("finding[R011]: field `on` of variant `Heat` of the model's `Mode` is not in enum `Mode`")), "{findings:?}");
    assert!(findings.iter().any(|f| f.starts_with("finding[R011]: field `hot` of variant `Heat` of enum `Mode` is not in the model's `Mode`")), "{findings:?}");
    assert!(reviews.contains(&("Mode".to_string(), false)), "{reviews:?}");
    let code = GOOD.replace("Heat(u16),", "Heat { level: f64, on: bool },");
    let (_, findings) = named(&code);
    assert!(findings[0].contains("field `level` of variant `Heat` of enum `Mode` is `f64`"), "{findings:?}");
}

/// Type parameters match by place (the user's topic 1, E): a struct with
/// one the model's record has not is R012, not a form Mitra lacks.
#[test]
fn type_parameters_match_by_place() {
    let code = GOOD.replace("pub struct Heater {", "pub struct Heater<T> {");
    let (reviews, findings) = run(&code);
    assert!(
        findings[0].starts_with("finding[R012]: the model's `Heater` has 0 type parameters, and `Heater` 1"),
        "{findings:?}"
    );
    assert!(reviews.contains(&("Heater".to_string(), false)), "{reviews:?}");
}

#[test]
fn a_struct_of_another_name_is_its_record_through_its_tie() {
    let model = model();
    let code = GOOD
        .replace("pub struct Heater {", "pub struct Boiler {")
        .replace("Box<Heater>", "Box<Boiler>");
    let tie = |item: &str, rust: &str| Tie {
        item: Path::to(&[item]),
        at: Location::at(&["src", "lib.rs", rust]),
    };
    let ties = [tie("Heater", "Boiler"), tie("Thermostat", "Thermostat")];
    let (reviews, findings) = shapes(&model, &ties, &[("src/lib.rs".to_string(), code)]);
    assert_eq!(findings.len(), 0, "{findings:?}");
    assert_eq!(reviews.len(), 2);
    assert!(reviews.iter().all(|r| r.holds));
}

#[test]
fn the_ledger_takes_the_reviews_of_shapes() {
    let model = model();
    let files = [("src/lib.rs".to_string(), GOOD.to_string())];
    let (_, ledger, findings) = ledger(&model, &files, None, None).unwrap();
    assert_eq!(findings, vec![]);
    assert_eq!(ledger.reviews.len(), 3);
}

/// A row prints a struct whole: of a record with `..`, it is read known
/// in what the model states, the struct's other fields its `..`; and
/// it measures the function on what it states.
#[test]
fn a_row_of_a_record_with_rest_is_read_in_part() {
    use mitra_lang::parse::parse;
    let model = parse(
        "subject Heater {\n    record { target: integer, on: bool, .. }\n    fn decide(self, t: integer) -> h: Heater { Heater { on: t < self.target, ..self } }\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let ties = [Tie {
        item: Path::to(&["Heater", "decide"]),
        at: Location::at(&["src", "lib.rs", "Heater", "decide"]),
    }];
    let report = "---- tests::warms stdout ----\nmitra: row Heater::decide (Heater { target: 20, on: false, cache: [1, 2] }, 18) -> Heater { target: 20, on: true, cache: [1, 2] }\n\ntest result: ok. 1 passed; 0 failed\n";
    let (found, findings) = mitra_rust_reader::reader::rows(&model, &ties, "cargo test", report);
    assert_eq!(findings, vec![]);
    assert_eq!(found.len(), 1);
    let shown = mitra_lang::print::value(&found[0].outputs[0].1);
    assert_eq!(shown, "Heater { target: 20, on: true, .. }");
    // Explained by the model: the update keeps what is known.
    let ledger = mitra_lang::evidence::Ledger {
        ties: vec![],
        measurements: found,
        ..Default::default()
    };
    let mut tied = model.clone();
    tied.ties = ties.to_vec();
    let explained = mitra_lang::explain::explain(&tied, &ledger, &Default::default());
    let text = format!("{explained:?}");
    assert!(!text.contains("X010"), "{text}");
    assert!(text.contains("Explained"), "{text}");
}

/// Red team: forms around the struct that must not mislead the reader.
#[test]
fn comments_lifetimes_and_functions_are_read_as_written() {
    // A block comment, a doc comment and a lifetime: still `Heater`.
    let code = GOOD.replace(
        "pub struct Heater {\n    pub target: i64,",
        "pub struct Heater<'a> {\n    /* target } in degrees */\n    /// the target\n    pub target: &'a i64,",
    );
    let (reviews, findings) = run(&code);
    assert_eq!(findings, Vec::<String>::new());
    assert!(reviews.contains(&("Heater".to_string(), true)));
    // A function in a field: no form yet, not a wrong type.
    let code = GOOD.replace("pub target: i64", "pub target: Box<dyn Fn(i64) -> i64>");
    let (_, findings) = run(&code);
    assert!(findings[0].starts_with("finding[R013]"), "{findings:?}");
    // A field named `by` is a field like any (finding 12c): the model
    // can name it, so leaving it out is R011.
    let code = GOOD.replace("    on: bool,\n}", "    on: bool,\n    by: String,\n}");
    let (reviews, findings) = run(&code);
    assert!(
        findings[0]
            .starts_with("finding[R011]: field `by` of struct `Heater` is not in the model's"),
        "{findings:?}"
    );
    assert!(
        reviews.contains(&("Heater".to_string(), false)),
        "{reviews:?}"
    );
}

/// A data part nested in a part with functions (finding 13): its record
/// is at `agree::Settings::Settings`, and its struct is read through it.
#[test]
fn a_nested_data_part_is_tied_by_its_whole_path() {
    use mitra_lang::parse::parse;
    let model = parse(
        "subject agree {\n    subject record Settings { points: integer }\n    fn defaults() -> s: Settings { Settings { points: 64 } }\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let tie = "tie agree::Settings::Settings at \"src/lib.rs/Settings\";";
    let model = mitra_lang::store::tied(&model, tie).unwrap().0;
    let good = "pub struct Settings {\n    pub points: u32,\n}\n";
    let files = |code: &str| [("src/lib.rs".to_string(), code.to_string())];
    let (reviews, findings) = shapes(&model, &model.ties, &files(good));
    assert_eq!(findings.len(), 0, "{findings:?}");
    let said: Vec<(String, bool)> = reviews
        .iter()
        .map(|r| (r.prop.to_string(), r.holds))
        .collect();
    assert_eq!(said, [("agree::Settings::Settings".to_string(), true)]);
    // A field the model states is missing: R011, at the whole path.
    let (reviews, findings) = shapes(
        &model,
        &model.ties,
        &files("pub struct Settings {\n    pub depth: u32,\n}\n"),
    );
    assert!(reviews.iter().all(|r| !r.holds), "{reviews:?}");
    let text: Vec<String> = findings.iter().map(|f| f.to_string()).collect();
    assert!(
        text.iter().any(|f| f.contains("R011")
            && f.contains("`points` of the model's `agree::Settings::Settings`")),
        "{text:?}"
    );
}

/// A nested data part tied to a struct of another name: a field of its
/// type, in another struct, is read through that name.
#[test]
fn a_nested_record_of_another_name_is_read_in_a_field() {
    use mitra_lang::parse::parse;
    let model = parse(
        "subject agree {\n    subject record Settings { points: integer }\n    fn defaults() -> s: Settings { Settings { points: 64 } }\n}\nsubject record All { agree: agree::Settings }\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let ties = "tie agree::Settings::Settings at \"src/lib.rs/AgreeSettings\";\ntie All::All at \"src/lib.rs/All\";";
    let model = mitra_lang::store::tied(&model, ties).unwrap().0;
    let code = "pub struct AgreeSettings {\n    pub points: u32,\n}\npub struct All {\n    pub agree: AgreeSettings,\n}\n";
    let (reviews, findings) = shapes(
        &model,
        &model.ties,
        &[("src/lib.rs".to_string(), code.to_string())],
    );
    let text: Vec<String> = findings.iter().map(|f| f.to_string()).collect();
    assert_eq!(text, Vec::<String>::new());
    assert_eq!(reviews.len(), 2);
    assert!(reviews.iter().all(|r| r.holds));
}

/// A machine integer of the model (`i64`, the user's choice of
/// 2026-12-19) holds the code's of its kind and size, and smaller.
#[test]
fn a_machine_integer_holds_the_codes_that_fit() {
    let fits = |model_type: &str, code_type: &str| {
        let text = MODEL.replace("record { target: integer, on: bool }", &format!("record {{ target: {model_type}, on: bool }}"));
        let model = mitra_lang::parse::parse(&text).unwrap();
        let code = GOOD.replace("pub target: i64", &format!("pub target: {code_type}"));
        let reading = read_rust("src/lib.rs", &code, &model);
        let (_, findings) = shapes(&model, &reading.ties, &[("src/lib.rs".to_string(), code.to_string())]);
        findings.iter().all(|f| f.code != mitra_lang::catalogue::R012)
    };
    assert!(fits("i64", "i64"));
    assert!(fits("i64", "i32"));
    assert!(fits("i64", "u32"));
    assert!(fits("u64", "usize"));
    assert!(!fits("i32", "i64"));
    assert!(!fits("i64", "u64"));
    assert!(!fits("u64", "i64"));
}

/// A tuple struct, `struct Id(pub u64)`, matches a record that holds its
/// values in order, `record Id(integer)`, value by value.
#[test]
fn a_tuple_struct_matches_a_record_in_order() {
    let text = "subject record Id(integer, bool)\n";
    let project = Project { files: vec![], data: vec![], model: None };
    let model = load(text, &project, &Default::default()).unwrap_or_else(|e| panic!("{}", e.error));
    let read = |code: &str| {
        let reading = read_rust("src/lib.rs", code, &model);
        let (reviews, findings) = shapes(&model, &reading.ties, &[("src/lib.rs".to_string(), code.to_string())]);
        let reviews: Vec<(String, bool)> = reviews.iter().map(|r| (r.prop.to_string(), r.holds)).collect();
        (reviews, findings.iter().map(|f| f.to_string()).collect::<Vec<_>>())
    };
    let (reviews, findings) = read("// mitra: implements Id\npub struct Id(pub u64, bool);\n");
    assert_eq!(findings, Vec::<String>::new());
    assert_eq!(reviews, [("Id".to_string(), true)]);
    let (reviews, findings) = read("// mitra: implements Id\npub struct Id(pub u64, f64);\n");
    assert!(findings[0].contains("field `1` of struct `Id` is `f64`"), "{findings:?}");
    assert!(reviews.is_empty(), "{reviews:?}");
    let (_, findings) = read("// mitra: implements Id\npub struct Id { n: u64, on: bool }\n");
    assert!(findings[0].starts_with("finding[R012]: the model's `Id` holds its values in order, and struct `Id` names its fields"), "{findings:?}");
    let (_, findings) = read("// mitra: implements Id\npub struct Id(pub u64);\n");
    assert!(findings.iter().any(|f| f.starts_with("finding[R011]: field `1` of the model's `Id` is not in struct `Id`")), "{findings:?}");
}
