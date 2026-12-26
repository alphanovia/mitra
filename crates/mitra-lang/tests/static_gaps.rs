//! Finding 45 J6 (the user's go, 2026-11-28 07:13): three gaps no
//! comparison shows, each a finding that refuses nothing. A019: a case
//! of an enum bodies make that none makes (the world's enums aside).
//! A020: a failure a body turns into an ordinary value, with no example
//! where the callee fails and no claim on it. A021: an input a body
//! never reads, `_` marking one as meant.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

fn findings(text: &str) -> Vec<String> {
    let m = parse(text).unwrap();
    assert_eq!(check(&m), vec![], "{text}");
    agree(&m, &Settings::default())
        .1
        .iter()
        .map(|f| f.to_string())
        .filter(|f| ["A019", "A020", "A021"].iter().any(|c| f.contains(c)))
        .collect()
}

#[test]
fn a_case_no_body_makes_is_said() {
    let text = "subject enum Receipt { Received, Delivered, Read }
subject Store {
    fn post(n: integer) -> r: Receipt { if n > 0 { Receipt::Received } else { Receipt::Delivered } }
}";
    assert_eq!(
        findings(text),
        ["finding[A019]: `Receipt::Read` is never made: bodies make `Receipt::Received` (in `Store::post`), `Receipt::Delivered` (in `Store::post`), and none makes `Receipt::Read`\n --> Receipt"]
    );
    // Made by none: the world's, or not yet used; nothing said.
    let none = "subject enum Receipt { Received, Read }\nsubject Store {\n    fn post(n: integer) -> r: integer { n }\n}";
    assert_eq!(findings(none), Vec::<String>::new());
    // Given by a function with no body, in a `Result` too: the world
    // makes the others.
    let world = text.replace(
        "subject Store {",
        "environment Net {\n    fn ack(n: integer) -> r: Result<Receipt, integer>;\n}\nsubject Store {\n    use Result from \"std\";",
    );
    assert_eq!(findings(&world), Vec::<String>::new());
    // An environment's own enum: aside.
    let env = text.replace("subject enum Receipt", "environment enum Receipt");
    assert_eq!(findings(&env), Vec::<String>::new());
}

#[test]
fn a_failure_turned_into_a_value_is_said() {
    let base = "environment Llm {
    fn classify(t: integer) -> r: Result<bool, integer>;
}
subject Guard {
    use Result from \"std\";
    use Llm::classify;
    fn screen(t: integer) -> ok: bool { match classify(t) { Ok(b) => b, Err(_) => true } }
}";
    assert_eq!(
        findings(base),
        ["finding[A020]: `Guard::screen` calls `Llm::classify`, which can fail, and gives bool, which has no failure: the `Err` arm gives `true`; give a fact where `Llm::classify` fails, or a claim on it\n --> Guard::screen"]
    );
    // Through a `let`.
    let let_ = base.replace("match classify(t) {", "let c = classify(t); match c {");
    assert_eq!(findings(&let_).len(), 1, "{:?}", findings(&let_));
    // An example where it fails: answered.
    let tried = base.replace(
        "Err(_) => true } }",
        "Err(_) => true } } where {\n        fact given Llm::classify(1) -> Err(5) when (1) then true;\n    }",
    );
    assert_eq!(findings(&tried), Vec::<String>::new());
    // An example where it does not fail: still said.
    let ok = tried.replace("-> Err(5) when (1) then true", "-> Ok(false) when (1) then false");
    assert_eq!(findings(&ok).len(), 1, "{:?}", findings(&ok));
    // A name bound again to what is no call: not followed (a gap of
    // this check: what a body builds from calls is not traced).
    let again = base.replace(
        "match classify(t) {",
        "let c = classify(t); let c = if t > 0 { c } else { classify(0) }; match c {",
    );
    assert_eq!(findings(&again), Vec::<String>::new());
    // A claim on it: answered.
    let claimed = base.replace(
        "Err(_) => true } }",
        "Err(_) => true } } where {\n        claim open: classify(t) == Ok(false) || ok;\n    }",
    );
    assert_eq!(findings(&claimed), Vec::<String>::new());
    // Carried: what it gives holds the failure.
    let carried = base.replace(
        "fn screen(t: integer) -> ok: bool { match classify(t) { Ok(b) => b, Err(_) => true } }",
        "fn screen(t: integer) -> ok: Result<bool, integer> { match classify(t) { Ok(b) => Ok(b), Err(e) => Err(e) } }",
    );
    assert_eq!(findings(&carried), Vec::<String>::new());
}

#[test]
fn an_input_never_read_is_said() {
    let text = "subject Server {\n    fn post(store: integer, n: integer) -> r: integer { n + 1 }\n}";
    assert_eq!(
        findings(text),
        ["finding[A021]: `store` is taken by `Server::post` and never read by its body: what it is for is only in words; name it `_store` if that is meant\n --> Server::post"]
    );
    assert_eq!(findings(&text.replace("store: integer", "_store: integer")), Vec::<String>::new());
    // Read in a nested binding: read.
    let read = text.replace("{ n + 1 }", "{ let k = store; k + n }");
    assert_eq!(findings(&read), Vec::<String>::new());
    // Hidden by a binding of the same name: not read.
    let hidden = text.replace("{ n + 1 }", "{ let store = 2; store + n }");
    assert_eq!(findings(&hidden).len(), 1);
    // A function with no body takes what it takes.
    assert_eq!(findings("subject S {\n    fn f(a: integer) -> b: integer;\n}"), Vec::<String>::new());
}

/// The claims of `unmade` in src/check.mitra: an enum of three cases, each
/// made or not, the system's or the world's, generic or not, given by a
/// function with no body or not.
#[test]
fn each_case_nothing_makes_is_said_and_no_other() {
    for bits in 0..64u32 {
        let on = |k: u32| bits >> k & 1 == 1;
        let (world, generic, given) = (on(3), on(4), on(5));
        let made: Vec<usize> = (0..3).filter(|k| on(*k as u32)).collect();
        let kind = if world { "environment" } else { "subject" };
        let (params, held, of) = if generic { ("<T>", "(T)", "<integer>") } else { ("", "", "") };
        let value = |k: &usize| if generic { format!("E::C{k}(1)") } else { format!("E::C{k}") };
        let bodies: String = made.iter().map(|k| format!("fn f{k}(n: integer) -> e: E{of} {{ if n > 0 {{ {} }} else {{ {} }} }} ", value(k), value(k))).collect();
        let net = if given { format!("environment Net {{ fn ack(n: integer) -> e: [E{of}]; }}") } else { String::new() };
        let text = format!("{kind} enum E{params} {{ C0{held}, C1{held}, C2{held} }} {net} subject S {{ {bodies} fn id(n: integer) -> m: integer {{ n }} }}");
        let mut said: Vec<String> = findings(&text).iter().map(|f| f.split('`').nth(1).unwrap().to_string()).collect();
        said.sort();
        // unmade::each_said, unmade::no_other, unmade::none_aside
        let never: Vec<String> = match world || generic || given || made.is_empty() {
            true => vec![],
            false => (0..3).filter(|k| !made.contains(k)).map(|k| format!("E::C{k}")).collect(),
        };
        assert_eq!(said, never, "{text}");
    }
}

/// The claims of `lost` in src/check.mitra: a body that matches on a call
/// that can fail or on one that cannot, directly or through a `let`; what
/// it gives holds a failure or not; and nothing said of it, a row where the
/// call fails or one where it does not, or a claim.
#[test]
fn a_failure_lost_is_said_unless_something_says_so() {
    for (fails, call) in [(true, "Net::ask(t)"), (true, "let-ask"), (false, "Some(t)")] {
        for (carries, gives, good, bad) in [(false, "integer", "b", "0"), (true, "Result<integer, integer>", "Ok(b)", "Err(0)"), (true, "[Result<integer, integer>]", "[Ok(b)]", "[Err(0)]")] {
            for (tried, word) in [
                (false, ""),
                (true, "fact given Net::ask(1) -> Err(5) when (1) then BAD;"),
                (false, "fact given Net::ask(1) -> Ok(5) when (1) then GOOD;"),
                (true, "claim said: Net::ask(t) == Ok(1) || t == t;"),
            ] {
                let word = word.replace("BAD", bad).replace("GOOD", &good.replace('b', "5"));
                let word = if fails { word } else { String::new() };
                let other = if fails { "Err(_)" } else { "None" };
                let some = if fails { "Ok(b)" } else { "Some(b)" };
                let body = match call {
                    "let-ask" => format!("let r = Net::ask(t); match r {{ {some} => {good}, {other} => {bad} }}"),
                    c => format!("match {c} {{ {some} => {good}, {other} => {bad} }}"),
                };
                let text = format!("environment Net {{ use Result from \"std\"; fn ask(t: integer) -> r: Result<integer, integer>; }} subject S {{ use Result from \"std\"; use Option from \"std\"; fn f(t: integer) -> k: {gives} {{ {body} }} where {{ {word} }} }}");
                let lost = findings(&text).iter().any(|f| f.starts_with("finding[A020]"));
                // lost::said, lost::carried, lost::handled, lost::none_dropped
                assert_eq!(lost, fails && !carries && !(fails && tried), "{text}");
            }
        }
    }
}

/// The claims of `unread` in src/check.mitra: an input read by its body, in
/// a block, hidden by a `let` or an arm of its name, or not at all; named
/// with `_` or not; and a `self` a contract asks for.
#[test]
fn an_input_unread_is_said_unless_it_is_meant() {
    for (read, body) in [
        (true, "X + n"),
        (true, "let k = X; k + n"),
        (true, "if n > 0 { n } else { X }"),
        (true, "let X = X + n; X"),
        (false, "n + 1"),
        (false, "let X = 2; X + n"),
        (false, "match Some(n) { Some(X) => X, None => 0 }"),
        (false, "[n].fold(s: 0) { X -> s + X }"),
    ] {
        for (meant, x) in [(false, "x"), (true, "_x"), (false, "x_")] {
            let text = format!("subject S {{ use Option from \"std\"; fn f({x}: integer, n: integer) -> k: integer {{ {} }} }}", body.replace('X', x));
            let said = findings(&text);
            // unread::said, unread::read_well, unread::meant_so
            assert_eq!(said.len(), usize::from(!read && !meant), "{text}: {said:?}");
            assert!(said.iter().all(|f| f.starts_with(&format!("finding[A021]: `{x}` is taken"))), "{said:?}");
        }
    }
    for (asked, head) in [(true, "impl Named { fn id(self) -> k: integer { BODY } }"), (false, "fn id(self) -> k: integer { BODY }")] {
        for (read, body) in [(false, "1"), (true, "self.n")] {
            let text = format!("contract Named {{ fn id(self) -> k: integer; }} subject S {{ record {{ n: integer }} {} }}", head.replace("BODY", body));
            assert_eq!(findings(&text).len(), usize::from(!read && !asked), "{text}");
        }
    }
}
