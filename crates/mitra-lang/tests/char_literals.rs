//! Char literals, `'a'` (the user's A, 2026-12-19): one grapheme, as
//! Swift's `Character`, written with Rust's escapes; text takes the same
//! escapes.

use mitra_lang::agree::{agree, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

const LINES: &str = r#"subject Lines {
    fn is_end(c: char) -> e: bool { c == '\n' } where {
        examples {
            ('\n') -> true,
            ('a') -> false,
            ('é') -> false,
            ('\u{1F600}') -> false
        }
    }
    fn quote(c: char) -> q: bool { c == '\'' || c == '"' } where {
        examples { ('\'') -> true, ('"') -> true, ('\\') -> false }
    }
    fn before(a: char, b: char) -> l: bool { a < b } where {
        examples { ('a', 'b') -> true, ('b', 'a') -> false }
    }
    fn escaped() -> s: [~char] { "a\tb\r\n\u{e9}\'\0" } where {
        examples { () -> "a\tb\r\né'\0" }
    }
}
"#;

#[test]
fn a_char_is_written_and_compared() {
    let model = parse(LINES).unwrap();
    assert_eq!(check(&model), vec![]);
    let (agreed, _) = agree(&model, &Settings::default());
    assert!(agreed.len() >= 4);
    for a in &agreed {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
}

#[test]
fn it_is_written_back_as_read() {
    let model = parse(LINES).unwrap();
    let printed = print(&model);
    assert!(printed.contains("c == '\\n'") && printed.contains("('\\'') -> true"), "{printed}");
    assert_eq!(print(&parse(&printed).unwrap()), printed);
}

/// A grapheme of several code points is one char: a family, and e with
/// a combining accent; two graphemes are text, not a char.
#[test]
fn a_char_holds_one_grapheme() {
    let one = |c: &str| format!("subject S {{ fn f() -> c: char {{ '{c}' }} }}\n");
    assert!(parse(&one("👨‍👩‍👧")).is_ok());
    assert!(parse(&one("e\u{301}")).is_ok());
    let said = parse(&one("ab")).unwrap_err().to_string();
    assert!(said.contains("P029") && said.contains("holds 2") && said.contains("\"ab\""), "{said}");
    let said = parse(&one("")).unwrap_err().to_string();
    assert!(said.contains("P029") && said.contains("holds nothing"), "{said}");
}

#[test]
fn an_escape_is_one_rust_writes() {
    let text = |s: &str| format!("subject S {{ fn f() -> t: [~char] {{ \"{s}\" }} }}\n");
    let said = parse(&text("\\q")).unwrap_err().to_string();
    assert!(said.contains("P001") && said.contains("escapes nothing"), "{said}");
    let said = parse(&text("\\u{D800}")).unwrap_err().to_string();
    assert!(said.contains("P001") && said.contains("no Unicode scalar value"), "{said}");
    let said = parse(&text("\\u41")).unwrap_err().to_string();
    assert!(said.contains("write `\\u{…}`"), "{said}");
}

/// `s.decoded()`: a text's letters, its graphemes (the user's go,
/// 2026-12-19); a loop goes over them. `"\r\n"` is one letter.
#[test]
fn a_text_is_decoded_into_its_graphemes() {
    let text = r#"subject Count {
    fn lines(s: [~char]) -> n: integer {
        s.decoded().fold(n: 0) { c -> if c == '\n' { n + 1 } else { n } }
    } where {
        examples { ("") -> 0, ("a\nb\n") -> 2, ("é\n👨‍👩‍👧\n") -> 2, ("a\r\nb") -> 0 }
    }
    fn letters(s: [~char]) -> n: integer { s.decoded().len() } where {
        examples { ("e\u{301}") -> 1, ("abc") -> 3, ("👨‍👩‍👧") -> 1 }
    }
    fn first(s: [~char]) -> c: char { s.decoded()[0] } where {
        examples { ("e\u{301}x") -> 'e\u{301}' }
    }
}
"#;
    let model = parse(text).unwrap();
    assert_eq!(check(&model), vec![]);
    let (agreed, _) = agree(&model, &Settings::default());
    assert!(agreed.len() >= 3);
    for a in &agreed {
        assert!(matches!(a.agreement, Agreement::Holds), "{} {}: {:?}", a.at, a.against, a.agreement);
    }
}
