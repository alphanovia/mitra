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
        assert_eq!($got, $want, "{}", $line)
    };
    (@assert (holds) $got:ident $line:ident) => {{
        let holds: bool = $got;
        assert!(holds, "{}", $line)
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
