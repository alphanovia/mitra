//! Parts as types (your design, 2026-11-24 09:18-10:08, "go" 10:21): a
//! part's own record, methods taking `self`, `impl C { … }` in a part, a part
//! reopened, parts nested in a part, and the data shorthand.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

pub const ASSISTANT: &str = include_str!("../../../examples/language/nesting.mitra");

fn errors(text: &str) -> Vec<String> {
    check(&parse(text).unwrap_or_else(|e| panic!("{e}")))
        .iter()
        .map(|e| e.to_string())
        .collect()
}

fn refused(text: &str) -> String {
    parse(text)
        .map(|_| "parsed".to_string())
        .unwrap_or_else(|e| e.to_string())
}

#[test]
fn the_assistant_is_well_formed_and_reads_back() {
    let model = parse(ASSISTANT).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let printed = print(&model);
    let again = parse(&printed).unwrap_or_else(|e| panic!("{e}\n{printed}"));
    assert_eq!(model, again, "{printed}");
    assert_eq!(print(&again), printed);
    // Its example of the whole holds.
    let (agreed, _) = agree(&model, &Settings::default());
    assert!(
        agreed
            .iter()
            .all(|a| !matches!(a.agreement, Agreement::Fails { .. })),
        "{agreed:?}"
    );
}

#[test]
fn a_method_is_called_on_its_value() {
    let text = "subject Counter {
    record { n: integer }
    fn up(self, step: integer) -> c: Counter { Counter { n: self.n + step } }
    fn twice(c: Counter) -> d: Counter { c.up(1).up(1) } where {
        claim two: d.n == c.n + 2;
    }
}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let printed = print(&model);
    assert!(printed.contains("c.up(1).up(1)"), "{printed}");
    assert!(printed.contains("fn up(self, step: integer)"), "{printed}");
    assert_eq!(parse(&printed).unwrap(), model);
    let (agreed, _) = agree(&model, &Settings::default());
    assert!(
        !agreed
            .iter()
            .any(|a| matches!(a.agreement, Agreement::Fails { .. })),
        "{agreed:?}"
    );
    // No such method: P013, which says what a method is.
    let out = refused(&text.replace("c.up(1).up(1)", "c.down(1)"));
    assert!(
        out.contains("error[P013]: `.down(…)` calls a method, and `Counter` has no method `down`"),
        "{out}"
    );
    // A field read with parentheses is no method either.
    let out = refused(&text.replace("c.up(1).up(1)", "Counter { n: c.n() }"));
    assert!(out.contains("error[P013]"), "{out}");
}

#[test]
fn a_method_is_seen_where_its_part_is() {
    // A method of another part needs no `use`; a static function does.
    let text = "subject Tool {
    record { name: [~char] }
    fn call(self, input: [~char]) -> out: [~char] { self.name ++ input }
    fn named(n: [~char]) -> t: Tool { Tool { name: n } }
}
subject Harness {
    fn run(t: Tool) -> o: [~char] { t.call(\"go\") }
    fn make(n: [~char]) -> t: Tool { Tool::named(n) }
}";
    // A function of another part written whole needs no use (M018
    // retired, the user's go on `use`, D).
    let out = errors(text);
    assert_eq!(out, Vec::<String>::new());
}

#[test]
fn a_data_part_is_written_short() {
    let text = "environment record Reply { text: [~char], stop: bool }
subject enum Step { Answer([~char]), Stop }
subject Harness {
    fn stopped(r: Reply) -> s: Reply { Reply { stop: true, ..r } } where {
        claim same: s.text == r.text && s.stop;
    }
    fn first(s: Step) -> b: bool { match s { Step::Answer(_) => true, Step::Stop => false } }
}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let printed = print(&model);
    assert!(
        printed.starts_with("environment record Reply { text: [~char], stop: bool }"),
        "{printed}"
    );
    assert!(
        printed.contains("subject enum Step { Answer([~char]), Stop }"),
        "{printed}"
    );
    // The update form: each other field read from `r`.
    assert!(
        printed.contains("Reply { text: r.text, stop: true }"),
        "{printed}"
    );
    assert_eq!(parse(&printed).unwrap(), model);
}

#[test]
fn a_part_is_reopened_of_its_kind() {
    let text = "subject Tool { record { name: [~char] } }
subject Tool { fn shout(self) -> s: [~char] { self.name ++ \"!\" } }";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(model.parts.len(), 1);
    assert_eq!(model.parts[0].functions.len(), 1);
    assert_eq!(check(&model), vec![]);
    let out = refused(&text.replacen("subject Tool { fn", "environment Tool { fn", 1));
    assert!(
        out.contains("error[P012]: `Tool` is a subject, reopened here as an environment: a part keeps its kind"),
        "{out}"
    );
    // Reopened by its path in the part holding it.
    let text = "subject A { subject Tool { record { name: [~char] } } }
subject A::Tool { fn get(self) -> s: [~char] { self.name } }";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    assert_eq!(
        model
            .parts
            .iter()
            .find(|p| p.name == "A::Tool")
            .unwrap()
            .functions
            .len(),
        1
    );
    // A part keeps one record of its own.
    let out = refused("subject T { record { a: bool } record { b: bool } }");
    assert!(
        out.contains("`T` holds one record of its own, given twice"),
        "{out}"
    );
}

#[test]
fn a_nested_part_is_named_by_its_path_or_its_name() {
    let text = "subject A {
    ensure whole: \"whole\" from (B::b);
    subject B {
        ensure b: \"b\";
        fn f(x: integer) -> y: integer { x }
    }
}
subject C {
    use A::B::f;
    fn g(x: integer) -> y: integer { f(x) }
}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    // The parts are written inside the part holding them.
    let printed = print(&model);
    assert!(
        printed.contains("subject A {\n    ensure whole"),
        "{printed}"
    );
    assert!(printed.contains("\n    subject B {\n"), "{printed}");
    assert_eq!(parse(&printed).unwrap(), model);
    let out = refused(&text.replace("use A::B::f;", "use C::B::f;"));
    assert!(
        out.contains("error[P003]: `B` is no part inside `C`"),
        "{out}"
    );
}

#[test]
fn a_part_fulfils_a_contract_with_its_methods() {
    // The methods that fulfil a contract are written in its block, as
    // Rust's `impl Named for Tool { … }` (the user, 2026-12-14).
    let text = "contract Named {
    fn name(self) -> n: [~char];
}
subject Tool {
    record { label: [~char] }
    impl Named {
        fn name(self) -> n: [~char] { self.label }
    }
}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    // The method is the part's, at the part's path.
    let tool = model.parts.iter().find(|p| p.name == "Tool").unwrap();
    assert!(tool.functions.iter().any(|f| f.name == "name"));
    let printed = print(&model);
    assert!(
        printed.contains("    impl Named {\n        fn name(self) -> n: [~char]"),
        "{printed}"
    );
    assert!(
        printed.contains("contract Named {\n    fn name(self)"),
        "{printed}"
    );
    assert_eq!(parse(&printed).unwrap(), model);
    // A method that does not fit: M020.
    let out = errors(&text.replace(
        "fn name(self) -> n: [~char] { self.label }",
        "fn name(self) -> n: bool { true }",
    ));
    assert!(out.iter().any(|e| e.starts_with("error[M020]")), "{out:?}");
    // A method of the contract outside the block does not fulfil it.
    let outside = "contract Named {
    fn name(self) -> n: [~char];
}
subject Tool {
    record { label: [~char] }
    fn name(self) -> n: [~char] { self.label }
    impl Named {}
}";
    let out = errors(outside);
    assert!(
        out.iter().any(|e| e.starts_with("error[M020]") && e.contains("`impl Named` writes no `fn name`")),
        "{out:?}"
    );
    // In a part, an impl is a block.
    let bare = parse(&outside.replace("impl Named {}", "impl Named;")).map(|_| String::new()).unwrap_or_else(|e| e.to_string());
    assert!(bare.contains("expected `{` or `for`"), "{bare}");
    // A function in the block that the contract does not have: M020.
    let out = errors(&text.replace(
        "        fn name(self) -> n: [~char] { self.label }\n",
        "        fn name(self) -> n: [~char] { self.label }\n        fn size(self) -> n: integer { 1 }\n",
    ));
    assert!(
        out.iter().any(|e| e.starts_with("error[M020]") && e.contains("has no function `size`")),
        "{out:?}"
    );
}

#[test]
fn an_impl_of_an_extending_contract_takes_the_types_named_before() {
    let text = "contract Measure {
    type Unit;
    fn measure(self, u: Self::Unit) -> n: integer;
}
contract Weight: Measure {
    fn weight(self, u: Self::Unit) -> w: integer;
}
subject Scale {
    record { }
    impl Measure {
        type Unit = integer;
        fn measure(self, u: integer) -> n: integer { u }
    }
    impl Weight {
        fn weight(self, u: integer) -> w: integer { u }
    }
}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let printed = print(&model);
    assert!(printed.contains("    impl Weight {\n        fn weight"), "{printed}");
    assert!(!printed.contains("    impl Weight {\n        type"), "{printed}");
    // The method of the contract it extends belongs in that block.
    let out = errors(&text
        .replace("        fn measure(self, u: integer) -> n: integer { u }\n", "")
        .replace("    impl Weight {\n", "    impl Weight {\n        fn measure(self, u: integer) -> n: integer { u }\n"));
    assert!(
        out.iter().any(|e| e.starts_with("error[M020]") && e.contains("`impl Weight`, which has no function `measure` of its own")),
        "{out:?}"
    );
}

#[test]
fn a_part_holding_parts_rests_on_their_ensures() {
    let text = "subject A {
    require given: \"given\";
    ensure whole: \"whole\" from (B::b, given);
    subject B {
        require inner: \"inner\";
        ensure b: \"b\";
    }
}";
    assert_eq!(errors(text), Vec::<String>::new());
    // The full path of an inner part is its name.
    assert_eq!(
        errors(&text.replace("from (B::b,", "from (A::B::b,")),
        Vec::<String>::new()
    );
    let m029 = "holds parts, and its ensures rest only on its parts' ensures and its own requires";
    // Not on its own ensures, nor on its parts' requires.
    for wrong in ["from (A::whole, given)", "from (B::inner, given)"] {
        let out = errors(&text.replace("from (B::b, given)", wrong));
        assert!(out.iter().any(|e| e.contains(m029)), "{wrong}: {out:?}");
    }
    // An evals block may sit in a part holding parts: its tests are no
    // functions it holds (M028), and a short name plays a nested part.
    let model = parse(
        "subject A {\n    subject B { fn f(x: integer) -> y: integer { x } }\n    evals whole { test one { when let y = B::f(1); then y == 1; } }\n}",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let one = model.parts.iter().find(|p| p.name == "A").unwrap().functions.iter().find(|f| f.name == "one").unwrap();
    assert_eq!(one.facts[0].named(0), "the scenario of test `one`");
}

#[test]
fn self_comes_first_in_a_part_with_a_record() {
    let out = errors(
        "subject T {\n    record { n: integer }\n    fn g(x: integer, self) -> y: integer { x }\n}",
    );
    assert_eq!(
        out,
        ["error[M030]: `self` is taken by `g` in place 1: a method takes `self` first, and nothing else is so named\n --> T::g"]
    );
}

#[test]
#[ignore]
fn show() {
    println!("{}", print(&parse(ASSISTANT).unwrap()));
}

#[test]
fn a_part_holds_no_named_type() {
    // Every type is a part: a record or an enum is one, written short.
    let out = refused("subject P {\n    record R { a: integer }\n}");
    assert!(
        out.contains("error[P003]: expected `{`, `(`, `;` or `where`, found `R`"),
        "{out}"
    );
    let out = refused("subject P {\n    enum E { A }\n}");
    assert!(out.contains("error[P003]: expected `use`, `require`, `ensure`, `claim`, `record`, `fn`, `impl`, a part, `evals` or `}`, found `enum`"), "{out}");
}

#[test]
fn a_use_names_a_whole_part_by_its_path() {
    let text = "subject A {
    ensure e: \"e\" from (B::b);
    subject B {
        ensure b: \"b\";
        fn f(x: integer) -> y: integer { x }
    }
}
subject C {
    use A::B;
    fn g(x: integer) -> y: integer { B::f(x) }
}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let c = model.parts.iter().find(|p| p.name == "C").unwrap();
    assert_eq!(c.uses[0].part(), "A::B");
    let printed = print(&model);
    assert!(printed.contains("    use A::B;\n"), "{printed}");
    assert_eq!(parse(&printed).unwrap(), model);
}

/// A name a record made is bound to is of that record, whatever its
/// fields hold: an empty list, a whole number in an `i64` field
/// (ouivibe's finding, 2026-12-19: P013 on `b.has(1)`).
#[test]
fn a_record_made_in_a_let_takes_its_methods() {
    let text = "subject B {
    record { items: [I] }
    subject I { record { id: i64, effort: i64 } }
    fn has(self, n: integer) -> h: bool { self.items.len() == n }
    fn none() -> r: bool { let b = B { items: [] }; b.has(0) }
    fn one() -> r: bool { let b = B { items: [I { id: 1, effort: 3 }] }; b.has(1) }
}
";
    assert_eq!(errors(text), Vec::<String>::new());
}
