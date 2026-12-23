//! What the code `mitra generate` writes stands on: Mitra's `integer`
//! and `rational`, and std's input and output (std/io.mitra and
//! std/process.mitra in Rust). A contract of std is a trait here; an
//! environment of std, the operating system's, implements it.

use std::io::{Read, Write};

pub use num_bigint::BigInt;
pub use num_rational::BigRational;

/// `xs.decoded()`: a sequence, itself; a text, its letters, each one
/// grapheme by Unicode's rules (UAX #29), as the model reads them.
/// Mitra's `char` is a grapheme, which Rust's `char` (a code point) does
/// not hold: each letter is a `String` (`"e\u{301}"`, `"\r\n"` are one).
pub trait Decoded {
    type Letters;
    fn decoded(self) -> Self::Letters;
}

impl Decoded for String {
    type Letters = Vec<String>;
    fn decoded(self) -> Vec<String> {
        use unicode_segmentation::UnicodeSegmentation;
        self.graphemes(true).map(String::from).collect()
    }
}

impl<T> Decoded for Vec<T> {
    type Letters = Vec<T>;
    fn decoded(self) -> Vec<T> {
        self
    }
}

/// How a program ends (std/process.mitra).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Exit {
    Success,
    Failure(u8),
}

/// `Exit` as the status the system reads.
pub fn exit_code(e: Exit) -> std::process::ExitCode {
    match e {
        Exit::Success => std::process::ExitCode::SUCCESS,
        Exit::Failure(c) => std::process::ExitCode::from(c),
    }
}

/// Why an operation on the outside world failed (std/io.mitra).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum IoError {
    NotFound,
    Denied,
    System(String),
}

impl From<std::io::Error> for IoError {
    fn from(e: std::io::Error) -> IoError {
        match e.kind() {
            std::io::ErrorKind::NotFound => IoError::NotFound,
            std::io::ErrorKind::PermissionDenied => IoError::Denied,
            _ => IoError::System(e.to_string()),
        }
    }
}

/// The world a test plays (the user's shape, 2026-12-19: each
/// environment has its live code, a stub, and later a simulation). A
/// test sets which environments it plays and what each call answers;
/// every call to an environment asks here first, and runs its live code
/// when the test plays nothing for it. Kept per thread: Rust's tests
/// each run on their own.
pub mod world {
    use std::any::Any;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What a call answers: the function, which arguments it fits, and
    /// its answers in turn (the last one again once the others are used).
    struct Given {
        path: String,
        fits: Box<dyn Fn(&dyn Any) -> bool>,
        answers: Vec<Rc<dyn Any>>,
        used: usize,
    }

    /// How a call and its answer are written: `(a, b) -> r`.
    type Told = Box<dyn Fn(&dyn Any, &dyn Any) -> Option<String>>;

    #[derive(Default)]
    struct Played {
        environments: Vec<String>,
        givens: Vec<Given>,
        calls: Vec<(String, Rc<dyn Any>)>,
        told: Vec<(String, Told)>,
    }

    thread_local! {
        static PLAYED: RefCell<Option<Played>> = const { RefCell::new(None) };
    }

    /// The world this test plays, until the value given back is dropped.
    pub struct Playing(());

    impl Drop for Playing {
        fn drop(&mut self) {
            PLAYED.with(|p| *p.borrow_mut() = None);
        }
    }

    /// Play `environments` (`"Terminal"`): their calls are answered by
    /// the givens, a call none fits is a failure of the test.
    pub fn play(environments: &[&str]) -> Playing {
        PLAYED.with(|p| *p.borrow_mut() = Some(Played { environments: environments.iter().map(|e| e.to_string()).collect(), ..Played::default() }));
        Playing(())
    }

    /// What the call `path` answers where its arguments fit, in turn.
    pub fn given<A: 'static, R: 'static>(path: &str, fits: impl Fn(&A) -> bool + 'static, answers: Vec<R>) {
        let fits = move |a: &dyn Any| a.downcast_ref::<A>().is_some_and(&fits);
        let answers = answers.into_iter().map(|r| Rc::new(r) as Rc<dyn Any>).collect();
        PLAYED.with(|p| {
            if let Some(p) = p.borrow_mut().as_mut() {
                p.givens.push(Given { path: path.to_string(), fits: Box::new(fits), answers, used: 0 });
            }
        });
    }

    /// Print what the world answers to each call of `path`, `mitra: given
    /// Disk::read (…) -> …`: the world of the row the test prints next, as
    /// `mitra explain` reads it.
    pub fn tell<A: 'static, R: 'static>(path: &str, shown: impl Fn(&A, &R) -> String + 'static) {
        let told: Told = Box::new(move |a, r| Some(shown(a.downcast_ref::<A>()?, r.downcast_ref::<R>()?)));
        PLAYED.with(|p| {
            if let Some(p) = p.borrow_mut().as_mut() {
                p.told.push((path.to_string(), told));
            }
        });
    }

    /// Whether this thread's test plays the environment of `path`
    /// (`Terminal::write` is `Terminal`'s).
    pub fn plays(path: &str) -> bool {
        let environment = path.rsplit_once("::").map_or(path, |(e, _)| e);
        PLAYED.with(|p| p.borrow().as_ref().is_some_and(|p| p.environments.iter().any(|e| e == environment)))
    }

    /// The answer the test gives the call `path(args)`, recorded. No
    /// given fits it: the test fails, saying the call.
    pub fn answer<A: std::fmt::Debug + 'static, R: Clone + 'static>(path: &str, args: A) -> R {
        let shown = format!("{path}{args:?}");
        let args: Rc<dyn Any> = Rc::new(args);
        PLAYED.with(|p| {
            let mut p = p.borrow_mut();
            let p = p.as_mut().expect("mitra: an answer asked with no world played");
            p.calls.push((path.to_string(), args.clone()));
            let Some(g) = p.givens.iter_mut().find(|g| g.path == path && (g.fits)(&*args)) else {
                panic!("mitra: no given answers the call {shown}: the test plays its environment, and its givens say nothing of this call");
            };
            let k = g.used.min(g.answers.len() - 1);
            g.used += 1;
            if let Some(said) = p.told.iter().find(|(f, _)| f == path).and_then(|(_, told)| told(&*args, &*g.answers[k])) {
                println!("mitra: given {path} {said}");
            }
            g.answers[k].downcast_ref::<R>().cloned().unwrap_or_else(|| panic!("mitra: the given of {path} answers another type than the call takes"))
        })
    }

    /// How many calls to `path` this test made whose arguments fit.
    pub fn calls<A: 'static>(path: &str, fits: impl Fn(&A) -> bool) -> usize {
        PLAYED.with(|p| {
            p.borrow()
                .as_ref()
                .map_or(0, |p| p.calls.iter().filter(|(f, a)| f == path && a.downcast_ref::<A>().is_some_and(&fits)).count())
        })
    }
}

/// The program's standard streams.
pub trait Stdio {
    fn read_all(&self) -> String;
    fn write(&self, t: String) -> Result<(), IoError>;
    fn write_error(&self, t: String) -> Result<(), IoError>;
}

/// The file system.
pub trait Fs {
    fn read(&self, path: String) -> Result<String, IoError>;
    fn write(&self, path: String, t: String) -> Result<(), IoError>;
}

/// The time now, in milliseconds since 1970-01-01 UTC.
pub trait Clock {
    fn now(&self) -> BigInt;
}

/// The operating system's streams.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Terminal {}

impl Stdio for Terminal {
    // mitra: implements Terminal::read_all
    fn read_all(&self) -> String {
        if world::plays("Terminal::read_all") {
            return world::answer("Terminal::read_all", (self.clone(),));
        }
        let mut t = String::new();
        // Input that is not text reads as what was read before it.
        let _ = std::io::stdin().read_to_string(&mut t);
        t
    }
    // mitra: implements Terminal::write
    fn write(&self, t: String) -> Result<(), IoError> {
        if world::plays("Terminal::write") {
            return world::answer("Terminal::write", (self.clone(), t));
        }
        let mut out = std::io::stdout();
        out.write_all(t.as_bytes())?;
        Ok(out.flush()?)
    }
    // mitra: implements Terminal::write_error
    fn write_error(&self, t: String) -> Result<(), IoError> {
        if world::plays("Terminal::write_error") {
            return world::answer("Terminal::write_error", (self.clone(), t));
        }
        Ok(std::io::stderr().write_all(t.as_bytes())?)
    }
}

/// The operating system's file system.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Disk {}

impl Fs for Disk {
    // mitra: implements Disk::read
    fn read(&self, path: String) -> Result<String, IoError> {
        if world::plays("Disk::read") {
            return world::answer("Disk::read", (self.clone(), path));
        }
        Ok(std::fs::read_to_string(path)?)
    }
    // mitra: implements Disk::write
    fn write(&self, path: String, t: String) -> Result<(), IoError> {
        if world::plays("Disk::write") {
            return world::answer("Disk::write", (self.clone(), path, t));
        }
        Ok(std::fs::write(path, t)?)
    }
}

/// The operating system's clock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemClock {}

impl Clock for SystemClock {
    // mitra: implements SystemClock::now
    fn now(&self) -> BigInt {
        if world::plays("SystemClock::now") {
            return world::answer("SystemClock::now", (self.clone(),));
        }
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        BigInt::from(since)
    }
}

/// A whole number as a place in a sequence: a fault (a panic) when it is
/// none, as Rust's `xs[i]` panics past the end.
pub fn place(i: &BigInt) -> usize {
    usize::try_from(i).unwrap_or(usize::MAX)
}

/// `xs[i]`: of text, its byte at place `i`; of a sequence, its value.
/// A fault (a panic) past the end, as Rust's.
pub trait At {
    type Item;
    fn at_place(&self, i: usize) -> Self::Item;
}

impl At for String {
    type Item = u8;
    fn at_place(&self, i: usize) -> u8 {
        self.as_bytes()[i]
    }
}

impl<T: Clone> At for Vec<T> {
    type Item = T;
    fn at_place(&self, i: usize) -> T {
        self[i].clone()
    }
}

impl At for str {
    type Item = u8;
    fn at_place(&self, i: usize) -> u8 {
        self.as_bytes()[i]
    }
}

impl<T: Clone> At for [T] {
    type Item = T;
    fn at_place(&self, i: usize) -> T {
        self[i].clone()
    }
}

pub fn at<S: At + ?Sized>(xs: &S, i: &BigInt) -> S::Item {
    xs.at_place(place(i))
}

/// `a ++ b`: the values of `a`, then those of `b`; of text, its bytes.
pub trait Joined {
    fn joined(self, other: Self) -> Self;
}

impl Joined for String {
    fn joined(mut self, other: String) -> String {
        self.push_str(&other);
        self
    }
}

impl<T> Joined for Vec<T> {
    fn joined(mut self, other: Vec<T>) -> Vec<T> {
        self.extend(other);
        self
    }
}

pub fn join<S: Joined>(a: S, b: S) -> S {
    a.joined(b)
}

/// What a fold goes through: a sequence's values; text's bytes, as
/// `xs[i]` reads them.
pub trait Items {
    type Item;
    type Iter: Iterator<Item = Self::Item>;
    fn items(self) -> Self::Iter;
}

impl Items for String {
    type Item = u8;
    type Iter = std::vec::IntoIter<u8>;
    fn items(self) -> Self::Iter {
        self.into_bytes().into_iter()
    }
}

impl<T> Items for Vec<T> {
    type Item = T;
    type Iter = std::vec::IntoIter<T>;
    fn items(self) -> Self::Iter {
        self.into_iter()
    }
}

pub fn items<S: Items>(s: S) -> S::Iter {
    s.items()
}

/// What a fold goes through, lent where it is: a sequence's values, each
/// by reference; text's bytes. A list is walked, never copied whole.
pub trait Walk {
    type Item<'a>
    where
        Self: 'a;
    fn walk(&self) -> impl Iterator<Item = Self::Item<'_>>;
}

impl Walk for String {
    type Item<'a> = u8;
    fn walk(&self) -> impl Iterator<Item = u8> {
        self.bytes()
    }
}

impl<T> Walk for Vec<T> {
    type Item<'a>
        = &'a T
    where
        T: 'a;
    fn walk(&self) -> impl Iterator<Item = &T> {
        self.iter()
    }
}

/// A text lent (`&str`): its bytes.
impl Walk for str {
    type Item<'a> = u8;
    fn walk(&self) -> impl Iterator<Item = u8> {
        self.bytes()
    }
}

/// A list lent (`&[T]`): its values, each by reference.
impl<T> Walk for [T] {
    type Item<'a>
        = &'a T
    where
        T: 'a;
    fn walk(&self) -> impl Iterator<Item = &T> {
        self.iter()
    }
}

/// A list lent to a function is walked as the list.
impl<S: Walk + ?Sized> Walk for &S {
    type Item<'a>
        = S::Item<'a>
    where
        Self: 'a;
    fn walk(&self) -> impl Iterator<Item = S::Item<'_>> {
        (**self).walk()
    }
}

pub fn walk<S: Walk + ?Sized>(s: &S) -> impl Iterator<Item = S::Item<'_>> {
    s.walk()
}

/// Std's types as a row writes them, for the tests of a crate built on
/// one `mitra generate` wrote (its `observe` feature).
#[cfg(feature = "observe")]
mod observe {
    use super::{Disk, Exit, IoError, SystemClock, Terminal};
    use mitra_rust_test::Observe;

    impl Observe for Exit {
        fn observe(&self) -> String {
            match self {
                Exit::Success => "Exit::Success".to_string(),
                Exit::Failure(c) => format!("Exit::Failure({c})"),
            }
        }
    }

    impl Observe for IoError {
        fn observe(&self) -> String {
            match self {
                IoError::NotFound => "IoError::NotFound".to_string(),
                IoError::Denied => "IoError::Denied".to_string(),
                IoError::System(t) => format!("IoError::System({t:?})"),
            }
        }
    }

    macro_rules! environment {
        ($($name:ident),*) => {$(
            impl Observe for $name {
                fn observe(&self) -> String {
                    concat!(stringify!($name), " { }").to_string()
                }
            }
        )*};
    }
    environment!(Terminal, Disk, SystemClock);
}
