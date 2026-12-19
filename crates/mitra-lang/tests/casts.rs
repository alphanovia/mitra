//! `x as T` between integer types (the user's go, 2026-12-19, as
//! Dafny's `as`): checked, never a wrap. A widening always has a value;
//! a narrowing has none past the type's range, as `u8::narrow`.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;
use mitra_lang::print::print;

fn findings(text: &str) -> Vec<String> {
    let model = parse(text).unwrap();
    assert_eq!(check(&model), vec![], "{text}");
    let (_, found) = agree(&model, &Settings::default());
    found.iter().map(|f| f.to_string()).collect()
}

#[test]
fn a_widening_always_fits() {
    let text = "subject N {\n    fn up(b: u8) -> c: i64 { b as i64 * 2 } where {\n        examples { (255) -> 510 }\n        claim small: c <= 510;\n    }\n    fn whole(b: i8) -> c: integer { b as integer } where {\n        examples { (-128) -> -128 }\n    }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
}

#[test]
fn a_narrowing_past_the_range_has_no_value() {
    let text = "subject N {\n    fn down(n: integer) -> c: u8 { n as u8 } where {\n        examples { (200) -> 200, (300) -> 44 }\n    }\n}";
    let found = findings(text);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("A002") && found[0].contains("no value at n = 300"), "{found:?}");
    assert!(found[1].contains("A029"), "{found:?}");
    // Between machine types, both ways.
    let text = "subject N {\n    fn down(n: i64) -> c: i8 { n as i8 } where {\n        examples { (-128) -> -128, (128) -> -128 }\n    }\n}";
    assert_eq!(findings(text).iter().filter(|f| f.contains("A002")).count(), 1);
}

/// A029: a narrowing that bounds over the inputs' types, and the `if`
/// tests around it, do not show fits. It refuses nothing.
#[test]
fn a_narrowing_bounds_do_not_show_fits_is_said() {
    let text = "subject N {\n    fn count(xs: [integer]) -> n: i32 { xs.len() as i32 }\n}";
    let found = findings(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("A029") && found[0].contains("`xs.len() as i32` fits only while `xs.len()` is from -2147483648 to 2147483647"), "{found:?}");
    // Guarded by an `if`: shown.
    let text = "subject N {\n    fn small(n: integer) -> c: i16 { if 0 <= n && n <= 1000 { n as i16 } else { 0 } }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
    // A narrower type: shown.
    let text = "subject N {\n    fn small(n: u8) -> c: i8 { if n <= 100 { n as i8 } else { 100 } }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
}

#[test]
fn a_narrowing_inside_the_range_is_decided_by_bounds() {
    let text = "subject N {\n    fn half(b: u16) -> c: u8 { (b / 512) as u8 } where {\n        claim small: c <= 127;\n    }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
}

#[test]
fn it_is_written_back_as_read() {
    let text = "subject N {\n    fn f(a: u8, b: u8) -> c: i64 { a as i64 * (b as i64 + 1) as i64 }\n}\n";
    let printed = print(&parse(text).unwrap());
    assert!(printed.contains("a as i64 * (b as i64 + 1) as i64"), "{printed}");
    assert_eq!(print(&parse(&printed).unwrap()), printed);
}

#[test]
fn only_integer_types_convert() {
    let said = parse("subject N {\n    fn f(a: u8) -> c: rational { a as rational }\n}\n").unwrap_err().to_string();
    assert!(said.contains("`as` converts to an integer type"), "{said}");
    let model = parse("subject N {\n    fn f(a: rational) -> c: integer { a as integer }\n}\n").unwrap();
    let said: Vec<String> = check(&model).iter().map(|e| e.to_string()).collect();
    assert!(said.iter().any(|s| s.contains("never rounded on its own")), "{said:?}");
}

/// A029 reads a length as a number: an `if` test on it, or a claim of
/// the input's record that bounds it, shows the cast fits (the user's go
/// on bounding the container, 2026-12-19).
#[test]
fn a_bound_on_the_container_shows_it_fits() {
    let guarded = "subject N {\n    fn count(xs: [integer]) -> n: i32 { if xs.len() <= 1000 { xs.len() as i32 } else { 1000 } }\n}";
    assert_eq!(findings(guarded), Vec::<String>::new());
    let text = "subject Basket {\n    record { items: [integer] } where {\n        claim small: self.items.len() <= 10000;\n    }\n    fn size(self) -> n: i16 { self.items.len() as i16 }\n}";
    assert_eq!(findings(text), Vec::<String>::new());
    // Too loose a bound: said, and the container named.
    let loose = text.replace("10000", "100000");
    let found = findings(&loose);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("Bound `self.items.len()`"), "{found:?}");
    // A number field the record's claim bounds.
    let field = "subject Gauge {\n    record { level: integer } where {\n        claim kept: 0 <= self.level && self.level <= 100;\n    }\n    fn byte(self) -> b: u8 { self.level as u8 }\n}";
    assert_eq!(findings(field), Vec::<String>::new());
}
