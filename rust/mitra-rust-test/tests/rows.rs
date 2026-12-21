//! The rows the macros print, and the values as Mitra writes them.

// What a user's Cargo.toml writes, `mitra = { package = "mitra-rust-test", … }`:
// the derive's paths are `::mitra::…`.
extern crate mitra_rust_test as mitra;

use mitra::{check, check_eq, given, row, Observe};

#[derive(Debug, PartialEq, Observe)]
struct Point {
    x: i64,
    y: i64,
}

#[derive(Debug, PartialEq, Observe)]
enum Shape {
    Dot,
    Line(Point, Point),
    Arc { from: Point, turn: i64 },
}

#[derive(Debug, PartialEq, Observe)]
struct Boxed<T> {
    held: T,
}

#[derive(Debug, PartialEq, Observe)]
struct Unit;

#[derive(Debug, PartialEq, Observe)]
struct Id(u64, bool);

fn flip(p: Point) -> Point {
    Point { x: p.y, y: p.x }
}
fn even(n: u32) -> bool {
    n.is_multiple_of(2)
}
fn none() -> Option<u8> {
    None
}
mod geo {
    pub fn add(a: i64, b: i64) -> i64 {
        a + b
    }
}

#[test]
fn values_are_written_as_mitra_writes_them() {
    assert_eq!(Point { x: 1, y: -2 }.observe(), "Point { x: 1, y: -2 }");
    assert_eq!(Shape::Dot.observe(), "Shape::Dot");
    // Finding 45 Y10: a call that gives nothing gives `()`.
    assert_eq!(().observe(), "()");
    let line = Shape::Line(Point { x: 0, y: 0 }, Point { x: 1, y: 1 });
    assert_eq!(
        line.observe(),
        "Shape::Line(Point { x: 0, y: 0 }, Point { x: 1, y: 1 })"
    );
    assert_eq!(
        Boxed {
            held: vec![Some(1), None]
        }
        .observe(),
        "Boxed { held: [Some(1), None] }"
    );
    assert_eq!(Unit.observe(), "Unit");
    assert_eq!(Id(5, true).observe(), "Id(5, true)");
    let arc = Shape::Arc { from: Point { x: 1, y: 2 }, turn: -3 };
    assert_eq!(arc.observe(), "Shape::Arc { from: Point { x: 1, y: 2 }, turn: -3 }");
    assert_eq!("a\"b".observe(), r#""a\"b""#);
    assert_eq!('c'.observe(), "'c'");
    assert_eq!((1, true).observe(), "(1, true)");
    assert_eq!(Ok::<u8, String>(3).observe(), "Ok(3)");
    assert_eq!([1u8, 2].observe(), "[1, 2]");
}

#[test]
fn a_row_is_the_call_as_written_and_what_it_gave() {
    assert_eq!(
        row("geo :: add", "(1, 2)", &3),
        "mitra: row geo::add (1, 2) -> 3"
    );
    check_eq!(flip(Point { x: 1, y: 2 }), Point { x: 2, y: 1 });
    check_eq!(geo::add(1, 2), 3);
    check_eq!(none(), None);
    check!(even(4));
}

#[test]
#[should_panic(expected = "mitra: row even (3) -> false")]
fn check_says_the_row_when_it_fails() {
    check!(even(3));
}

#[test]
#[should_panic(expected = "mitra: row geo::add (1, 2) -> 3")]
fn check_eq_says_the_row_when_it_fails() {
    check_eq!(geo::add(1, 2), 4);
}

/// A fake environment: what it answers is printed as a given, then the
/// row it was read in.
struct Sun {
    light: i64,
}
impl Sun {
    fn light(&self) -> i64 {
        given!(Sun::light(), self.light)
    }
    fn hour(&self, day: i64) -> i64 {
        given!(Sun::hour(day), 6 + day % 2)
    }
}
const SUN: Sun = Sun { light: 2 };
fn heat(h: i64) -> i64 {
    h * SUN.light() + SUN.hour(3)
}

/// The givens print before the row their run is read in, and the fake
/// gives its values back: 5 * 2 + 7. Each is followed by its row, so
/// the dogfood reads none alone (R014).
#[test]
fn a_given_is_what_the_environment_gave_and_is_given_back() {
    check_eq!(heat(5), 17);
}

/// A method on its receiver, written as Rust calls it: the row is the
/// path the model reads, `Heater::decide`, the receiver first.
#[derive(Debug, PartialEq, Observe)]
struct Heater {
    at: i64,
}
impl Heater {
    fn decide(&self, want: i64) -> bool {
        self.at < want
    }
    fn raise(&mut self, by: i64) -> i64 {
        self.at += by;
        self.at
    }
}
fn sum(xs: &[i64]) -> i64 {
    xs.iter().sum()
}
fn shout(s: &str) -> String {
    s.to_uppercase()
}

#[test]
fn a_method_is_called_on_its_receiver() {
    let h = Heater { at: 16 };
    check!(h.decide(18));
    let mut h = Heater { at: 16 };
    check_eq!(h.raise(2), 18);
    let by_ref = &h;
    check_eq!(by_ref.decide(17), false);
}

#[test]
#[should_panic(expected = "mitra: row Heater::decide (Heater { at: 20 }, 18) -> false")]
fn a_method_row_names_the_type() {
    let h = Heater { at: 20 };
    check!(h.decide(18));
}

/// Arguments are passed as in a call: a `&Vec` reaches a `&[T]`, a
/// `&String` a `&str`, with no `&x[..]`.
#[test]
fn arguments_coerce_as_in_a_call() {
    let xs = vec![1, 2, 3];
    check_eq!(sum(&xs), 6);
    let s = String::from("hi");
    check_eq!(shout(&s), "HI");
    check_eq!(sum(&[4, 5]), 9);
}

#[test]
#[should_panic(expected = "mitra: row sum ([1, 2, 3]) -> 6")]
fn a_coerced_row_shows_the_value() {
    let xs = vec![1, 2, 3];
    check_eq!(sum(&xs), 7);
}
