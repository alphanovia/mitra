//! `use mitra::{assert, assert_eq};`: the standard asserts, on every
//! shape a test writes, and what they print of the calls.

#![deny(warnings)]
#![allow(clippy::all)]

extern crate mitra_rust_test as mitra;

use mitra::{assert, assert_eq};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Clone, mitra::Observe)]
struct Cart {
    cents: i64,
}
impl Cart {
    fn total(&self, more: i64) -> i64 {
        self.cents + more
    }
    fn add(&mut self, more: i64) -> &mut Cart {
        self.cents += more;
        self
    }
    fn spent(self) -> i64 {
        self.cents
    }
    fn free(&self) -> bool {
        self.cents == 0
    }
}
trait Show {
    fn show(&self) -> String;
    fn made() -> u8
    where
        Self: Sized,
    {
        7
    }
}
impl Show for Cart {
    fn show(&self) -> String {
        format!("{} cents", self.cents)
    }
}

/// No `Observe`.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Bare(u8);

fn bare(n: u8) -> Bare {
    Bare(n)
}
fn unbare(b: Bare) -> u8 {
    b.0
}
fn maybe(b: Option<Bare>) -> bool {
    b.is_none()
}
fn double(n: i64) -> i64 {
    n * 2
}
fn next(n: &mut i64) -> i64 {
    *n += 1;
    *n
}
fn sum(xs: &[i64]) -> i64 {
    xs.iter().sum()
}
fn length(s: &str) -> usize {
    s.len()
}
fn first<'a>(s: &'a str, _by: &str) -> &'a str {
    s.split(' ').next().unwrap_or("")
}
fn read<T: std::str::FromStr>(s: &str) -> Option<T> {
    s.parse().ok()
}
fn mapped(xs: Vec<String>, f: impl Fn(&String) -> usize) -> Vec<usize> {
    xs.iter().map(f).collect()
}
fn boxed(x: Box<dyn Show>) -> String {
    x.show()
}
fn owned(s: impl Into<String>) -> String {
    s.into()
}
fn even(n: i64) -> bool {
    n % 2 == 0
}
fn nine(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8) -> u8 {
    a + b + c + d + e + f + g + h + i
}
fn parsed(s: &str) -> Result<i64, std::num::ParseIntError> {
    s.parse()
}
mod geo {
    pub fn add(a: i64, b: i64) -> i64 {
        a + b
    }
}
use geo::add as plus;

#[test]
fn calls_as_tests_write_them() -> Result<(), std::num::ParseIntError> {
    assert_eq!(double(2), 4);
    assert_eq!(double(2), 4,);
    assert_eq!(double(2), 4, "twice {}", 2);
    assert_eq!(geo::add(1, 2), 3);
    assert_eq!(plus(1, 2), 3);
    let xs = vec![1, 2, 3];
    assert_eq!(sum(&xs), 6);
    assert_eq!(sum(&[]), 0);
    assert_eq!(sum(&xs[1..]), 5);
    let s = String::from("one two");
    assert_eq!(length(&s), 7);
    // What an argument borrows lives as long as the call's.
    assert_eq!(length(String::from("abc").as_str()), 3);
    assert_eq!(first(&format!("{s} three"), &String::from(" ")), "one");
    // A `&mut` name is lent, not moved.
    let mut n = 0;
    let r = &mut n;
    assert_eq!(next(r), 1);
    assert_eq!(next(r), 2);
    assert_eq!(next(&mut n), 3);
    // Types only the comparison tells.
    assert_eq!(read("3"), Some(3u8));
    assert_eq!(read::<u8>("3"), Some(3));
    assert_eq!(double("4".parse()?), 8);
    assert_eq!(sum(&xs.iter().map(|x| x + 1).collect::<Vec<_>>()), 9);
    assert_eq!(double(Default::default()), 0);
    assert_eq!(parsed("5"), Ok(5));
    // Closures.
    assert_eq!(mapped(vec![s.clone()], |s| s.len()), [7]);
    let mut count = 0;
    let mut tick = |by: i64| {
        count += by;
        count
    };
    assert_eq!(tick(1), 1);
    assert_eq!(tick(1), 2);
    // Values Mitra cannot write.
    assert_eq!(bare(1), Bare(1));
    assert_eq!(unbare(Bare(2)), 2);
    assert_eq!(boxed(Box::new(Cart { cents: 1 })), "1 cents");
    assert_eq!(owned("a"), "a");
    assert!(maybe(None));
    assert_eq!(nine(1, 1, 1, 1, 1, 1, 1, 1, 1), 9);
    assert_eq!(Some(3), xs.last().copied());
    Ok(())
}

#[test]
fn methods_as_tests_write_them() {
    let mut cart = Cart { cents: 5 };
    assert_eq!(cart.total(1), 6);
    assert_eq!(cart.add(1), &Cart { cents: 6 });
    assert_eq!(cart.show(), "6 cents");
    assert_eq!(Cart::show(&cart), "6 cents");
    assert_eq!(Cart::made(), 7);
    assert!(!cart.free());
    assert!(!cart.free(), "not free: {}", cart.cents);
    assert_eq!(cart.clone(), cart);
    assert_eq!(cart.spent(), 6);
    let mut it = vec![1, 2].into_iter();
    assert_eq!(it.next(), Some(1));
    assert_eq!(it.next(), Some(2));
    let m: HashMap<&str, i64> = HashMap::from([("a", 1)]);
    assert_eq!(m.get("a"), Some(&1));
    assert_eq!(m.len(), 1);
}

#[test]
fn what_is_no_call_is_asserted_alone() {
    let x = 3;
    assert_eq!(x, 3);
    assert_eq!(double(1) + 1, x);
    assert_eq!([1, 2].len(), 2, "two");
    assert_eq!({ x }, 3);
    assert_eq!(vec![1], [1]);
    assert!(x == 3);
    assert!(even(x) == false, "odd");
    assert!(matches!(x, 3));
    assert!(true);
    assert!(even(2) && !even(3));
    match x {
        3 => assert_eq!(double(x), 6),
        _ => assert!(even(x)),
    }
    let check = |n: i64| assert_eq!(double(n), n + n);
    check(4);
}

#[test]
#[should_panic(expected = "assertion `left == right` failed: twice\n  left: 4\n right: 5")]
fn a_failed_assert_eq_says_what_the_standard_one_says() {
    assert_eq!(double(2), 5, "twice");
}
#[test]
#[should_panic(expected = "assertion failed: even(3)")]
fn a_failed_assert_says_its_call() {
    assert!(even(3));
}
#[test]
#[should_panic(expected = "assertion failed: !even(2)")]
fn a_failed_assert_says_what_it_denies() {
    assert!(!even(2));
}
#[test]
#[should_panic(expected = "3 is odd")]
fn a_failed_assert_says_its_message() {
    assert!(even(3), "{} is odd", 3);
}

#[test]
fn a_call_is_written_as_mitra_reads_it() {
    let one = |n: i64| -> Result<String, &'static str> { Ok(mitra::Observe::observe(&n)) };
    std::assert_eq!(mitra::called("shop::f", &[one(1), one(2)], one(3)), "mitra: call shop::f (1, 2) -> 3");
    std::assert_eq!(mitra::called("shop::f", &[one(1), Err("shop::Bare")], one(3)), "mitra: unwritten shop::f shop::Bare");
    // The path is the function's own, whatever name the call gives it.
    let path = |f: &dyn Fn() -> String| f();
    std::assert_eq!(path(&|| { let u = mitra::unknown(); mitra::like(&u, &plus); mitra::path_of(&u) }), "asserts::geo::add");
    std::assert_eq!(path(&|| { let u = mitra::unknown(); mitra::like(&u, &<Cart as Show>::show); mitra::path_of(&u) }), "asserts::Cart::show");
    std::assert_eq!(path(&|| { let u = mitra::unknown(); mitra::like(&u, &apart::more); mitra::path_of(&u) }), "asserts::apart::more");
    std::assert_eq!(path(&|| { let u = mitra::unknown(); mitra::like(&u, &Cart::apart); mitra::path_of(&u) }), "asserts::apart::Cart::apart");
    std::assert_eq!(mitra::method_path(&&vec![1u8], "len"), "alloc::vec::Vec::len");
}
mod apart {
    pub fn more() {}
    impl super::Cart {
        pub fn apart(&self) {}
    }
}
