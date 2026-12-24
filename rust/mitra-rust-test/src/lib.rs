//! Tests that write what they saw. `check_eq!(f(a, b), want)` calls `f`,
//! prints the row it saw, `mitra: row f (a, b) -> got`, then asserts
//! `got == want`. `check!(f(a, b))` does the same for a function that
//! gives `bool`, and asserts it gave `true`.
//!
//! `mitra explain` runs `cargo test --no-fail-fast -- --show-output`,
//! reads each row under its test's name, and finds the model's function
//! through the tie on the Rust one (`// mitra: implements a::f`): a row
//! is a measurement of what the system gave, whether the test passed or
//! not; the test's own verdict is the assert. A row through no tie is
//! R007.
//!
//! `use mitra::{assert, assert_eq};` in a test module reads the tests
//! already written: both assert as the standard ones do, and where what
//! they assert is a call, `assert_eq!(f(a, b), want)`, they print what it
//! was given and gave, `mitra: call shop::f (a, b) -> got`. The path is
//! the one Rust resolved, so a call of any other function, a helper or
//! the standard library's, is known to be another's. What is no call is
//! asserted, and prints nothing.
//!
//! `given!(Sun::light(), v)` gives `v`, and prints what the environment
//! gave the run, `mitra: given Sun::light () -> v`: write it where a
//! test's fake environment answers. The path is the model's function with
//! no body, as written (it is never called). The givens a test printed
//! since its last row are the world of its next row, which `mitra
//! explain` reads as `measure given … when f(a, b) then got`.
//!
//! Values are written as Mitra writes them, by `Observe`: derive it for
//! your types (`#[cfg_attr(test, derive(mitra::Observe))]`). The call is
//! by path, `f(…)`, `geo::flip(…)` or `Heater::decide(h, 18)` for a
//! method, its receiver first, as the model's `self`.

pub use mitra_rust_derive::Observe;

/// A value written as Mitra writes it: `6`, `true`, `"text"`, `[1, 2]`,
/// `Some(3)`, `(1, true)`, `Point { x: 1, y: 2 }`.
pub trait Observe {
    fn observe(&self) -> String;
}

macro_rules! shown_by_display {
    ($($t:ty),*) => {$(
        impl Observe for $t {
            fn observe(&self) -> String {
                self.to_string()
            }
        }
    )*};
}
shown_by_display!(bool, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// Mitra's `integer` in the code `mitra generate` writes.
#[cfg(feature = "num")]
impl Observe for num_bigint::BigInt {
    fn observe(&self) -> String {
        self.to_string()
    }
}

/// Mitra's `rational` there: `1/3`, whole ones `2/1`.
#[cfg(feature = "num")]
impl Observe for num_rational::BigRational {
    fn observe(&self) -> String {
        format!("{}/{}", self.numer(), self.denom())
    }
}

/// `()`, what a call that gives nothing gives (finding 45 Y10).
impl Observe for () {
    fn observe(&self) -> String {
        "()".to_string()
    }
}

impl Observe for char {
    fn observe(&self) -> String {
        format!("{self:?}")
    }
}
impl Observe for str {
    fn observe(&self) -> String {
        format!("{self:?}")
    }
}
impl Observe for String {
    fn observe(&self) -> String {
        self.as_str().observe()
    }
}
impl<T: Observe + ?Sized> Observe for &T {
    fn observe(&self) -> String {
        (**self).observe()
    }
}
impl<T: Observe + ?Sized> Observe for &mut T {
    fn observe(&self) -> String {
        (**self).observe()
    }
}
impl<T: Observe + ?Sized> Observe for Box<T> {
    fn observe(&self) -> String {
        (**self).observe()
    }
}
impl<T: Observe> Observe for [T] {
    fn observe(&self) -> String {
        let holds: Vec<String> = self.iter().map(Observe::observe).collect();
        format!("[{}]", holds.join(", "))
    }
}
impl<T: Observe, const N: usize> Observe for [T; N] {
    fn observe(&self) -> String {
        self.as_slice().observe()
    }
}
impl<T: Observe> Observe for Vec<T> {
    fn observe(&self) -> String {
        self.as_slice().observe()
    }
}
impl<T: Observe> Observe for Option<T> {
    fn observe(&self) -> String {
        match self {
            Some(v) => format!("Some({})", v.observe()),
            None => "None".to_string(),
        }
    }
}
impl<T: Observe, E: Observe> Observe for Result<T, E> {
    fn observe(&self) -> String {
        match self {
            Ok(v) => format!("Ok({})", v.observe()),
            Err(e) => format!("Err({})", e.observe()),
        }
    }
}

/// What a function was given, `(a, b)`, as a row writes it. Up to
/// eight inputs.
pub trait Inputs {
    fn inputs(&self) -> String;
}


macro_rules! inputs {
    ($(($($a:ident $i:tt),*))*) => {$(
        impl<$($a: Observe),*> Inputs for ($($a,)*) {
            fn inputs(&self) -> String {
                let shown: Vec<String> = vec![$(self.$i.observe()),*];
                format!("({})", shown.join(", "))
            }
        }
        // Mitra has no tuple of one: a pair and up, as outputs.
        inputs!(@tuple $($a $i),*);
    )*};
    (@tuple) => {};
    (@tuple $a:ident $i:tt) => {};
    (@tuple $($a:ident $i:tt),*) => {
        impl<$($a: Observe),*> Observe for ($($a,)*) {
            fn observe(&self) -> String {
                let shown: Vec<String> = vec![$(self.$i.observe()),*];
                format!("({})", shown.join(", "))
            }
        }
    };
}
inputs! {
    ()
    (A 0)
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
    (A 0, B 1, C 2, D 3, E 4)
    (A 0, B 1, C 2, D 3, E 4, G 5)
    (A 0, B 1, C 2, D 3, E 4, G 5, H 6)
    (A 0, B 1, C 2, D 3, E 4, G 5, H 6, I 7)
}

/// The line `mitra explain` reads: `mitra: row f (a, b) -> got`. The
/// path as written in the call, spaces taken out.
#[doc(hidden)]
pub fn row(path: &str, inputs: &str, got: &dyn Observe) -> String {
    let path: String = path.split_whitespace().collect();
    let line = format!("mitra: row {path} {inputs} -> {}", got.observe());
    println!("{line}");
    line
}

/// `check_eq!(f(a, b), want)`: call `f`, print the row seen, then assert
/// it gave `want`. The call is by path, `geo::add(1, 2)`, or a method
/// on a name, `h.decide(18)`, whose row is `Heater::decide (h, 18)`: its
/// receiver first, as the model's `self`. The arguments are passed as in
/// a call, so `&v` reaches a function that takes `&[T]` or `&str`.
#[macro_export]
macro_rules! check_eq {
    ($r:ident . $m:ident ( $($a:expr),* $(,)? ), $want:expr $(,)?) => {
        $crate::__call!(@bind (eq $want) [$r] ($r . $m)
            (&format!("{}::{}", $crate::type_of(&$r), stringify!($m)))
            [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a,)*)
    };
    ($($f:ident)::+ ( $($a:expr),* $(,)? ), $want:expr $(,)?) => {
        $crate::__call!(@bind (eq $want) [] ($($f)::+) (stringify!($($f)::+))
            [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a,)*)
    };
}

/// `check!(f(a, b))`: call `f`, which gives `bool`, print the row seen,
/// then assert it gave `true`. The same calls as `check_eq!`.
#[macro_export]
macro_rules! check {
    ($r:ident . $m:ident ( $($a:expr),* $(,)? ) $(,)?) => {
        $crate::__call!(@bind (holds) [$r] ($r . $m)
            (&format!("{}::{}", $crate::type_of(&$r), stringify!($m)))
            [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a,)*)
    };
    ($($f:ident)::+ ( $($a:expr),* $(,)? ) $(,)?) => {
        $crate::__call!(@bind (holds) [] ($($f)::+) (stringify!($($f)::+))
            [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a,)*)
    };
}

/// The call of `check_eq!` and `check!`: each argument bound once, in
/// order, to a name of its own; what it was given written from those;
/// then the call itself, as written, so Rust's coercions apply to it.
#[doc(hidden)]
#[macro_export]
macro_rules! __call {
    (@bind $how:tt $recv:tt $callee:tt $path:tt [$($b:ident = $e:expr;)*]
        [$next:ident $($names:ident)*] $a:expr, $($more:expr,)*) => {
        $crate::__call!(@bind $how $recv $callee $path [$($b = $e;)* $next = $a;]
            [$($names)*] $($more,)*)
    };
    (@bind $how:tt [$($r:ident)?] ($($callee:tt)*) ($path:expr) [$($b:ident = $e:expr;)*]
        [$($names:ident)*]) => {{
        $(let $b = $e;)*
        let inputs = $crate::Inputs::inputs(&($(&$r,)? $(&$b,)*));
        let got = $($callee)*($($b),*);
        let line = $crate::row($path, &inputs, &got);
        $crate::__call!(@assert $how got line)
    }};
    (@assert (eq $want:expr) $got:ident $line:ident) => {
        ::std::assert_eq!($got, $want, "{}", $line)
    };
    (@assert (holds) $got:ident $line:ident) => {{
        let holds: bool = $got;
        // Not the row alone: a line `mitra: row …` would be read a second time.
        ::std::assert!(holds, "assertion failed: {}", $line)
    }};
}

/// The name of a method's receiver's type as a row writes it,
/// `Heater`: its last name, with no module, reference or type arguments.
#[doc(hidden)]
pub fn type_of<T: ?Sized>(_: &T) -> &'static str {
    let mut name = std::any::type_name::<T>();
    while let Some(inner) = name.strip_prefix('&') {
        name = inner.strip_prefix("mut ").unwrap_or(inner);
    }
    let name = name.split('<').next().unwrap_or(name);
    name.rsplit("::").next().unwrap_or(name)
}

/// The line `mitra explain` reads: `mitra: given Sun::light () -> v`.
/// The path as written in the call, spaces taken out.
#[doc(hidden)]
pub fn given(path: &str, inputs: &str, gave: &dyn Observe) -> String {
    let path: String = path.split_whitespace().collect();
    let line = format!("mitra: given {path} {inputs} -> {}", gave.observe());
    println!("{line}");
    line
}

/// `given!(Sun::light(), v)`: print what the environment gave the run,
/// `mitra: given Sun::light () -> v`, and give `v`. The path is the
/// model's function with no body; it is never called. The arguments are
/// what the environment was called with: `given!(Clock::hour(day), 7)`.
#[macro_export]
macro_rules! given {
    ($($f:ident)::+ ( $($a:expr),* $(,)? ), $gave:expr $(,)?) => {{
        let inputs = $crate::Inputs::inputs(&($(&$a,)*));
        let gave = $gave;
        $crate::given(stringify!($($f)::+), &inputs, &gave);
        gave
    }};
}

// ------------------------------------------------- the standard asserts

/// `use mitra::assert_eq;`: the standard `assert_eq!`, message and all,
/// that prints what a call it asserts on gave.
///
/// The left side is a call by path, `f(a, b)` or `geo::add(1, 2)`, or a
/// method on a name, `cart.total()`: up to eight arguments, none a
/// closure written in place. Anything else goes to the standard macro
/// as it is.
#[macro_export]
macro_rules! assert_eq {
    ($r:ident . $m:ident ( $($a:tt)* ), $($want:tt)+) => {
        $crate::__seen!(@args {::std::assert_eq!($r.$m($($a)*), $($want)+)}
            (eq $($want)+) (on $r $m) [] [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a)*)
    };
    ($($f:ident)::+ ( $($a:tt)* ), $($want:tt)+) => {
        $crate::__seen!(@args {::std::assert_eq!($($f)::+($($a)*), $($want)+)}
            (eq $($want)+) (by $($f)::+) [] [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a)*)
    };
    ($($other:tt)*) => { ::std::assert_eq!($($other)*) };
}

/// `use mitra::assert;`: the standard `assert!`, message and all, that
/// prints what a call it asserts on gave: `assert!(f(a))` and
/// `assert!(!f(a))`, the same calls as `mitra::assert_eq!`.
#[macro_export]
macro_rules! assert {
    ($r:ident . $m:ident ( $($a:tt)* ) $(, $($said:tt)*)?) => {
        $crate::__seen!(@args {::std::assert!($r.$m($($a)*) $(, $($said)*)?)}
            (is [$r.$m($($a)*)] $($($said)*)?) (on $r $m) [] [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a)*)
    };
    ($($f:ident)::+ ( $($a:tt)* ) $(, $($said:tt)*)?) => {
        $crate::__seen!(@args {::std::assert!($($f)::+($($a)*) $(, $($said)*)?)}
            (is [$($f)::+($($a)*)] $($($said)*)?) (by $($f)::+) [] [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a)*)
    };
    (! $r:ident . $m:ident ( $($a:tt)* ) $(, $($said:tt)*)?) => {
        $crate::__seen!(@args {::std::assert!(!$r.$m($($a)*) $(, $($said)*)?)}
            (not [!$r.$m($($a)*)] $($($said)*)?) (on $r $m) [] [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a)*)
    };
    (! $($f:ident)::+ ( $($a:tt)* ) $(, $($said:tt)*)?) => {
        $crate::__seen!(@args {::std::assert!(!$($f)::+($($a)*) $(, $($said)*)?)}
            (not [!$($f)::+($($a)*)] $($($said)*)?) (by $($f)::+) [] [] [__a0 __a1 __a2 __a3 __a4 __a5 __a6 __a7] $($a)*)
    };
    ($($other:tt)*) => { ::std::assert!($($other)*) };
}

/// The call of `assert_eq!` and `assert!`: `@args PLAIN HOW CALLEE
/// [passed] [bound] [names] arguments…`, one argument at a time.
///
/// It must build wherever the standard macro does, and mean the same:
/// - a name is passed as written, so that a `&mut` is lent again and not
///   moved; any other argument is bound once, in a `match`, so that what
///   it borrows lives as long as in the call;
/// - a closure has its types from the call alone, so a call given one is
///   left to the standard macro (`PLAIN`);
/// - what a value's type is may be told only by the call, or by what it
///   is compared with: both are written once more first, in a branch
///   never taken, for Rust to know the types before they are shown.
#[doc(hidden)]
#[macro_export]
macro_rules! __seen {
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt | $($rest:tt)*) => { $($plain)* };
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt || $($rest:tt)*) => { $($plain)* };
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt move $($rest:tt)*) => { $($plain)* };
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt & | $($rest:tt)*) => { $($plain)* };
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt & || $($rest:tt)*) => { $($plain)* };
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt & mut | $($rest:tt)*) => { $($plain)* };
    (@args {$($plain:tt)*} $how:tt $callee:tt $s:tt $b:tt $n:tt & mut || $($rest:tt)*) => { $($plain)* };
    (@args $plain:tt $how:tt $callee:tt [$($s:tt)*] $b:tt [$next:ident $($n:ident)*] $a:ident $(, $($rest:tt)*)?) => {
        $crate::__seen!(@args $plain $how $callee [$($s)* (name $next $a)] $b [$($n)*] $($($rest)*)?)
    };
    (@args $plain:tt $how:tt $callee:tt [$($s:tt)*] [$($b:tt)*] [$next:ident $($n:ident)*] $a:expr $(, $($rest:tt)*)?) => {
        $crate::__seen!(@args $plain $how $callee [$($s)* (bound $next $next)] [$($b)* ($next = $a)] [$($n)*] $($($rest)*)?)
    };
    (@args $plain:tt $how:tt $callee:tt [$(($kind:ident $n:ident $s:ident))*] [$(($b:ident = $e:expr))*] $names:tt) => {
        match ($($e,)*) {
            ($($b,)*) => {
                let __gives = $crate::unknown();
                $($crate::__seen!(@type $kind $n);)*
                let __path = $crate::__seen!(@first $callee __gives [$(($kind $n $s))*]);
                let __given: &[::std::result::Result<::std::string::String, &'static str>] =
                    &$crate::__seen!(@given $callee [$({
                        let __a = &$s;
                        $crate::__seen!(@like $kind $n __a);
                        $crate::__shown!(__a)
                    })*]);
                let __got = $crate::__seen!(@call $callee ($($s),*));
                $crate::like(&__gives, &__got);
                $crate::__seen!(@assert $how __path __given __got)
            }
        }
    };
    // More arguments than names.
    (@args {$($plain:tt)*} $($rest:tt)*) => { $($plain)* };
    // A name is written twice, in the branch never taken and in the call:
    // `None` twice is of two types, unless they are told to be one.
    (@type name $n:ident) => { let $n = $crate::unknown(); };
    (@type bound $n:ident) => {};
    (@like name $n:ident $a:ident) => { $crate::like(&$n, $a) };
    (@like bound $n:ident $a:ident) => {};
    (@pass name $n:ident $a:ident) => {{ let __a = $a; $crate::like(&$n, &__a); __a }};
    (@pass bound $n:ident $a:ident) => { $a };
    // The branch never taken, then the path called.
    (@first (on $r:ident $m:ident) $gives:ident [$(($kind:ident $n:ident $s:ident))*]) => {{
        #[allow(unreachable_code)]
        if false {
            let __got = $r.$m($($crate::__seen!(@pass $kind $n $s)),*);
            $crate::like(&$gives, &__got);
            ::std::unreachable!()
        }
        $crate::method_path(&$r, ::std::stringify!($m))
    }};
    (@first (by $($f:ident)::+) $gives:ident [$(($kind:ident $n:ident $s:ident))*]) => {{
        let __calls = $crate::unknown();
        #[allow(unreachable_code, unused_mut)]
        if false {
            let mut __f = $($f)::+;
            $crate::like(&__calls, &__f);
            let __got = __f($($crate::__seen!(@pass $kind $n $s)),*);
            $crate::like(&$gives, &__got);
            ::std::unreachable!()
        }
        $crate::path_of(&__calls)
    }};
    (@given (on $r:ident $m:ident) [$($s:tt)*]) => { [$crate::__shown!($r) $(, $s)*] };
    (@given (by $($f:ident)::+) [$($s:tt)*]) => { [$($s),*] };
    (@call (on $r:ident $m:ident) $a:tt) => { $r.$m $a };
    (@call (by $($f:ident)::+) $a:tt) => { $($f)::+ $a };
    (@assert (eq $($want:tt)+) $path:ident $given:ident $got:ident) => {{
        #[allow(unreachable_code)]
        if false {
            ::std::assert_eq!($got, $($want)+);
            ::std::unreachable!()
        }
        $crate::called(&$path, $given, $crate::__shown!($got));
        ::std::assert_eq!($got, $($want)+)
    }};
    (@assert (is [$($call:tt)*] $($said:tt)*) $path:ident $given:ident $got:ident) => {{
        let __holds: bool = $got;
        $crate::called(&$path, $given, $crate::__shown!(__holds));
        $crate::__seen!(@holds __holds [$($call)*] $($said)*)
    }};
    (@assert (not [$($call:tt)*] $($said:tt)*) $path:ident $given:ident $got:ident) => {{
        let __holds: bool = $got;
        $crate::called(&$path, $given, $crate::__shown!(__holds));
        $crate::__seen!(@holds (!__holds) [$($call)*] $($said)*)
    }};
    (@holds $holds:tt [$($call:tt)*]) => {
        ::std::assert!($holds, "assertion failed: {}", $crate::as_written(::std::stringify!($($call)*)))
    };
    (@holds $holds:tt [$($call:tt)*] $($said:tt)+) => { ::std::assert!($holds, $($said)+) };
}

/// A value as Mitra writes it, or the name of its type when it has no
/// `Observe`: the first trait is found before the second, one `&` away.
#[doc(hidden)]
#[macro_export]
macro_rules! __shown {
    ($v:ident) => {{
        #[allow(unused_imports)]
        use $crate::{Shown as _, Unshown as _};
        (&$crate::Probe(&$v)).shown()
    }};
}

#[doc(hidden)]
pub struct Probe<'a, T: ?Sized>(pub &'a T);
#[doc(hidden)]
pub trait Shown {
    fn shown(&self) -> Result<String, &'static str>;
}
impl<T: Observe + ?Sized> Shown for Probe<'_, T> {
    fn shown(&self) -> Result<String, &'static str> {
        Ok(self.0.observe())
    }
}
#[doc(hidden)]
pub trait Unshown {
    fn shown(&self) -> Result<String, &'static str>;
}
impl<T: ?Sized> Unshown for &Probe<'_, T> {
    fn shown(&self) -> Result<String, &'static str> {
        Err(lent(std::any::type_name::<T>()))
    }
}

/// A call as `stringify!` gives it, `! geo :: even (3)`, as it is written:
/// `!geo::even(3)`.
#[doc(hidden)]
pub fn as_written(call: &str) -> String {
    let (callee, given) = call.split_once('(').unwrap_or((call, ""));
    let callee: String = callee.split_whitespace().collect();
    format!("{callee}({given}")
}

/// A type Rust has yet to tell, told by `like`.
#[doc(hidden)]
pub struct Unknown<T>(std::marker::PhantomData<T>);
#[doc(hidden)]
pub fn unknown<T>() -> Unknown<T> {
    Unknown(std::marker::PhantomData)
}
#[doc(hidden)]
pub fn like<T>(_: &Unknown<T>, _: &T) {}

/// The path of a function from its crate, as Rust resolved the call:
/// `shop::cart::total`, `shop::Cart::total` for one of an `impl`.
#[doc(hidden)]
pub fn path_of<F>(_: &Unknown<F>) -> String {
    plain_path(std::any::type_name::<F>())
}

/// The path of the method `name` of `on`'s type: `shop::Cart::total`.
#[doc(hidden)]
pub fn method_path<T: ?Sized>(_: &T, name: &str) -> String {
    format!("{}::{name}", plain_path(lent(std::any::type_name::<T>())))
}

/// A type's name with no `&` or `&mut` before it.
fn lent(mut name: &str) -> &str {
    while let Some(inner) = name.strip_prefix('&') {
        name = inner.strip_prefix("mut ").unwrap_or(inner);
    }
    name
}

/// A name of Rust's with no type arguments: `<shop::Cart as shop::Show>::f`
/// and `shop::Cart<u8>::f` are `shop::Cart::f`; `shop::more::<impl
/// shop::Cart>::f`, an `impl` in another module, `shop::more::Cart::f`.
fn plain_path(name: &str) -> String {
    let mut path = String::new();
    let mut rest = name;
    while let Some(open) = rest.find('<') {
        path.push_str(&rest[..open]);
        let mut depth = 0;
        let close = rest[open..]
            .char_indices()
            .find(|&(k, c)| {
                match c {
                    '<' => depth += 1,
                    // Of `->`, no bracket.
                    '>' if !rest[open..open + k].ends_with('-') => depth -= 1,
                    _ => {}
                }
                depth == 0
            })
            .map_or(rest.len(), |(k, _)| open + k);
        let inside = &rest[open + 1..close];
        if let Some(of) = inside.strip_prefix("impl ") {
            let of = plain_path(of.rsplit(" for ").next().unwrap_or(of));
            path.push_str(of.rsplit("::").next().unwrap_or(&of));
        } else if path.is_empty() {
            path = plain_path(inside.split(" as ").next().unwrap_or(inside));
        }
        rest = rest.get(close + 1..).unwrap_or("");
    }
    path.push_str(rest);
    path.replace("::::", "::").split_whitespace().collect()
}

/// The line `mitra explain` reads: `mitra: call shop::f (a, b) -> got`,
/// or, when a value cannot be written, `mitra: unwritten shop::f TYPE`.
#[doc(hidden)]
pub fn called(path: &str, given: &[Result<String, &'static str>], got: Result<String, &'static str>) -> String {
    let given: Result<Vec<&str>, &str> = given.iter().map(|g| g.as_deref().map_err(|t| *t)).collect();
    let line = match (given, got.as_deref().map_err(|t| *t)) {
        (Ok(given), Ok(got)) => format!("mitra: call {path} ({}) -> {got}", given.join(", ")),
        (Err(of), _) | (_, Err(of)) => format!("mitra: unwritten {path} {of}"),
    };
    println!("{line}");
    line
}
