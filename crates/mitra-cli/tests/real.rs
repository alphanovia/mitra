//! The evaluation of Mitra on the repository's real projects, Mitra's own
//! model among them: the system side of `Generate::real` (generate.mitra)
//! and `Dogfood::own` (dogfood.mitra). Each project is copied, as it is
//! now, out of the repository (generate writes `.mitra/` beside a model),
//! run through `mitra generate`, and where it ends is printed as the
//! model's row, so that explain measures it, and asserted, so that a push
//! that moves one fails here too.

use std::path::{Path, PathBuf};
use std::process::Command;

/// What a run of generate ended with: the model's `Ending`.
#[derive(Debug, PartialEq)]
enum Ending {
    Written,
    Refused(Vec<String>),
    TasksLeft(i64),
}

impl Ending {
    /// As the model writes it.
    fn row(&self) -> String {
        match self {
            Ending::Written => "Ending::Written".to_string(),
            Ending::Refused(codes) => format!("Ending::Refused([{}])", codes.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>().join(", ")),
            Ending::TasksLeft(n) => format!("Ending::TasksLeft({n})"),
        }
    }
}

/// A project of the repository: the folder generate runs in, and its
/// command line there.
struct Project {
    folder: PathBuf,
    args: Vec<&'static str>,
}

/// The repository as it is now, without what builds leave, once per run
/// of the tests.
fn copy() -> PathBuf {
    static COPY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    COPY.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let to = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        copy_dir(&root, &to);
        to
    })
    .clone()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if [".git", "target", ".mitra"].contains(&name.to_string_lossy().as_ref()) {
            continue;
        }
        let path = entry.path();
        match entry.file_type().unwrap().is_dir() {
            true => copy_dir(&path, &to.join(&name)),
            false => {
                std::fs::copy(&path, to.join(&name)).unwrap();
            }
        }
    }
}

// mitra: implements Repository::project
/// The project of that name, in the copy, with its command line.
fn project(name: &str) -> Project {
    let root = copy();
    let (folder, args): (&str, Vec<&'static str>) = match name {
        "wc" => ("examples/wc", vec!["wc.mitra"]),
        "deploy" => ("examples/deploy", vec!["deploy.mitra", "--code", ".", "--store", "evidence.mitra"]),
        "product" => ("examples/product", vec!["model/product.mitra", "--code", ".", "--store", "evidence/deploy.store"]),
        "semver" => ("examples/semver", vec!["semver.mitra", "--code", ".", "--store", "evidence.mitra"]),
        "tickets" => ("examples/tickets", vec!["tickets.mitra", "--code", ".", "--store", "evidence.mitra"]),
        "div" => ("examples/div", vec!["model.mitra", "--code", ".", "--store", "evidence.mitra"]),
        "heater" => ("examples/heater", vec!["model.mitra", "--code", ".", "--store", "evidence.mitra"]),
        "shop" => ("examples/shop", vec!["model.mitra", "--code", "."]),
        "assistant" => ("examples/assistant", vec!["src/system.mitra", "--code", "src", "--store", "evidence.mitra"]),
        "linked" => ("examples/linked", vec!["model.mitra", "--code", "."]),
        "evals-only" => ("examples/evals-only", vec!["model.mitra"]),
        "rules" => ("examples/rules", vec!["rules.mitra"]),
        "view" => ("examples/view", vec!["view.mitra"]),
        "shared" => ("examples/shared", vec!["model/app.mitra", "--code", "web"]),
        "built-on" => ("examples/built-on", vec!["model.mitra", "--code", "."]),
        // wc, `lines` overridden: in a copy, whose work folder is its own.
        "wc, its lines overridden" => {
            let folder = root.join("examples/wc-overridden");
            if !folder.exists() {
                copy_dir(&root.join("examples/wc"), &folder);
            }
            ("examples/wc-overridden", vec!["wc.mitra", "--override", "Wc::lines"])
        }
        // linked, `Gate::shut` (compiled on your type) overridden.
        "linked, its shut overridden" => {
            let folder = root.join("examples/linked-overridden");
            if !folder.exists() {
                copy_dir(&root.join("examples/linked"), &folder);
            }
            ("examples/linked-overridden", vec!["model.mitra", "--code", ".", "--override", "Gate::shut"])
        }
        // linked, with a bug planted in your code: `earn` gives a level
        // after 10 clean changes, where the model's body asks 20.
        "linked, its earn changed" => {
            let folder = root.join("examples/linked-planted");
            if !folder.exists() {
                copy_dir(&root.join("examples/linked"), &folder);
                let lib = folder.join("src/lib.rs");
                let code = std::fs::read_to_string(&lib).unwrap();
                assert!(code.contains("clean >= 20"), "{code}");
                std::fs::write(&lib, code.replace("clean >= 20", "clean >= 10")).unwrap();
            }
            ("examples/linked-planted", vec!["model.mitra", "--code", "."])
        }
        // wc, its mitra.toml asking clippy's pedantic lints of the code.
        "wc, held to clippy's pedantic lints" => {
            let folder = root.join("examples/wc-pedantic");
            if !folder.exists() {
                copy_dir(&root.join("examples/wc"), &folder);
                let toml = folder.join("mitra.toml");
                let text = std::fs::read_to_string(&toml).unwrap();
                let checks = "[toolchain.rust]\nchecks = [[\"cargo\", \"clippy\", \"--lib\", \"--tests\", \"--\", \"-D\", \"warnings\", \"-W\", \"clippy::pedantic\"]]\n";
                std::fs::write(&toml, format!("{text}\n{checks}")).unwrap();
            }
            ("examples/wc-pedantic", vec!["wc.mitra"])
        }
        // proved, written once with Verus; then, for each name, what
        // changed since, or what Verus is given to read.
        name if name.starts_with("proved") => {
            proved(&root.join("examples/proved"), name);
            ("examples/proved", vec!["model.mitra"])
        }
        "factory" => ("crates/mitra-factory", vec!["src/factory.mitra", "--code", "."]),
        "factory-eval" => ("crates/mitra-factory-eval", vec!["src/eval.mitra", "--code", "."]),
        // Mitra's own crates, not the factory's: it is a project of its
        // own, whose ties name its own model's parts.
        "mitra" => (
            "",
            vec![
                "crates/mitra-cli/src/main.mitra",
                "--code",
                "crates/mitra-lang",
                "--code",
                "crates/mitra-store",
                "--code",
                "crates/mitra-cli",
                "--code",
                "rust",
                "--store",
                "evidence.mitra",
            ],
        ),
        _ => panic!("no project `{name}`"),
    };
    Project { folder: root.join(folder), args }
}

fn mitra(p: &Project, command: &str, more: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_mitra")).current_dir(&p.folder).arg(command).args(&p.args).args(more).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
}

// mitra: implements Generate::generate
/// generate run once on the project: where it ended.
fn generate(p: &Project) -> Ending {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("real-out-{}-{}", std::process::id(), p.folder.file_name().unwrap().to_string_lossy()));
    let (code, text) = mitra(p, "generate", &["--out", out.to_str().unwrap()]);
    match code {
        Some(0) => Ending::Written,
        Some(1) => {
            // Each code refused, in order, once.
            let mut codes: Vec<String> = vec![];
            for line in text.lines() {
                if let Some(c) = line.strip_prefix("error[").and_then(|l| l.split_once(']')).map(|(c, _)| c.to_string()) {
                    if (c.starts_with('G') || c == "M043" || c == "M044") && !codes.contains(&c) {
                        codes.push(c);
                    }
                }
            }
            Ending::Refused(codes)
        }
        Some(3) => {
            let n = text.lines().filter(|l| l.starts_with("task ")).count();
            Ending::TasksLeft(n as i64)
        }
        other => panic!("generate ended with {other:?}:\n{text}"),
    }
}

// mitra: implements Generate::ends
/// Each real project, where generate ends on it. All are run before any
/// is asserted, so that a failure says every row.
#[test]
fn ends() {
    let rows: [(&str, Ending); 22] = [
        ("wc", Ending::TasksLeft(1)),
        ("wc, held to clippy's pedantic lints", Ending::Refused(vec!["G012".into()])),
        ("wc, its lines overridden", Ending::TasksLeft(2)),
        ("linked, its shut overridden", Ending::TasksLeft(1)),
        ("rules", Ending::Written),
        ("view", Ending::Written),
        ("shared", Ending::Written),
        ("built-on", Ending::Written),
        ("linked", Ending::Written),
        ("evals-only", Ending::TasksLeft(2)),
        ("linked, its earn changed", Ending::Refused(vec!["G007".into()])),
        ("deploy", Ending::Written),
        ("product", Ending::TasksLeft(3)),
        ("semver", Ending::Refused(vec!["G011".into()])),
        ("tickets", Ending::Refused(vec!["G009".into()])),
        ("div", Ending::Refused(vec!["G009".into()])),
        ("heater", Ending::Refused(vec!["G009".into()])),
        ("shop", Ending::Refused(vec!["G009".into()])),
        ("assistant", Ending::Refused(vec!["M043".into(), "M044".into(), "G009".into()])),
        ("factory", Ending::Refused(vec!["G010".into()])),
        ("factory-eval", Ending::Refused(vec!["M044".into(), "G009".into()])),
        ("mitra", Ending::Refused(vec!["M043".into(), "M044".into(), "G009".into(), "G004".into()])),
    ];
    let mut wrong = vec![];
    for (name, want) in rows {
        let got = generate(&project(name));
        // The world the row ran in: the project, and what generate gave.
        let id: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        println!("mitra: given Repository::project ({name:?}) -> #{id}");
        println!("mitra: given Generate::generate (#{id}) -> {}", got.row());
        println!("mitra: row Generate::ends ({name:?}, {}) -> {}", want.row(), got == want);
        if got != want {
            wrong.push(format!("{name}: generate ended {}, its row says {}", got.row(), want.row()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `examples/proved` in `folder`, generated once by the real Verus, made
/// what `name` says.
fn proved(folder: &Path, name: &str) {
    static WRITTEN: std::sync::OnceLock<[String; 3]> = std::sync::OnceLock::new();
    let files = ["model.mitra", "mitra.toml", "gen/src/lib.rs"];
    let read = |f: &str| std::fs::read_to_string(folder.join(f)).unwrap();
    let [model, toml, lib] = WRITTEN
        .get_or_init(|| {
            let (code, text) = mitra(&Project { folder: folder.to_path_buf(), args: vec!["model.mitra"] }, "generate", &["--out", "gen"]);
            assert_eq!(code, Some(0), "generate with Verus (experiments/verus/README.md says how to get it):\n{text}");
            files.map(read)
        })
        .clone();
    let change = |text: &str, from: &str, to: &str| {
        assert!(text.contains(from), "no `{from}` to change:\n{text}");
        text.replacen(from, to, 1)
    };
    let verus = |command: &str| format!("{toml}\n[toolchain.rust]\nprove = {command}\n");
    // Verus reads the library with a bug in, put back after.
    let planted = |from: &str, to: &str| {
        std::fs::write(folder.join("planted.rs"), change(&lib, from, to)).unwrap();
        std::fs::write(folder.join("plant.sh"), "cp src/lib.rs ../kept.rs && cp ../planted.rs src/lib.rs\ncargo verus focus -- --output-json --time-expanded\nended=$?\ncp ../kept.rs src/lib.rs\nexit $ended\n").unwrap();
        [model.clone(), verus("[\"sh\", \"../plant.sh\"]"), lib.clone()]
    };
    let made = match name {
        "proved" | "proved, explained twice" => [model.clone(), toml.clone(), lib.clone()],
        "proved, last_or giving the first item" => planted("xs[xs.len() - 1]\n", "xs[0]\n"),
        "proved, and giving Unknown for False" => planted("State::False => State::False,\n", "State::False => State::Unknown,\n"),
        "proved, next overflowing" => planted("if n < 100", "if n > 100"),
        "proved, its code edited since" => [model.clone(), toml.clone(), change(&lib, "if n < 100", "if n < 99")],
        "proved, a claim changed since" => [change(&model, "claim nothing: xs.len() != 0", "claim nothing: xs.len() > 0"), toml.clone(), lib.clone()],
        "proved, Verus not there" => [model.clone(), verus("[\"no-such-verus\"]"), lib.clone()],
        _ => panic!("no project `{name}`"),
    };
    for (file, text) in files.iter().zip(made) {
        // One as it was keeps its time: cargo builds it once.
        if read(file) != text {
            std::fs::write(folder.join(file), text).unwrap();
        }
    }
}

/// What explain makes of the proofs of a crate: the model's `Proofs`.
#[derive(Debug, PartialEq)]
struct Proofs {
    asked: i64,
    counted: Vec<String>,
    said: Vec<String>,
    against: i64,
}

impl Proofs {
    /// As the model writes it.
    fn row(&self) -> String {
        format!("Proofs {{ asked: {}, counted: {:?}, said: {:?}, against: {} }}", self.asked, self.counted, self.said, self.against)
    }
}

// mitra: implements Generate::proofs
/// explain run on the crate generate wrote for Verus.
fn proofs(p: &Project) -> Proofs {
    let (code, text) = mitra(p, "explain", &["--code", "gen"]);
    assert_eq!(code, Some(0), "{text}");
    let lock = std::fs::read_to_string(p.folder.join("gen/generate.lock")).unwrap();
    let mut said: Vec<String> = text.lines().filter_map(|l| l.strip_prefix("finding[")?.split_once(']')).map(|(c, _)| c.to_string()).collect();
    said.sort();
    said.dedup();
    let mut counted: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with("explained ") && (l.contains(", machine:verus") || l.contains(" machine:verus,")))
        .map(|l| l.split_whitespace().find(|w| w.contains("::")).unwrap().to_string())
        .filter(|at| lock.lines().any(|l| l.strip_prefix("proved-claim ").is_some_and(|l| l.split(' ').take(2).collect::<Vec<_>>().join("::") == *at)))
        .collect();
    counted.sort();
    Proofs {
        asked: lock.lines().filter(|l| l.starts_with("proved-claim ")).count() as i64,
        counted,
        said,
        against: text.lines().filter(|l| l.starts_with("contradicted ")).count() as i64,
    }
}

// mitra: implements Generate::counted
/// The proofs of examples/proved on the real Verus, bugs planted in turn.
#[test]
#[ignore = "needs Verus: experiments/verus/README.md, then cargo test --release --test real -- --ignored"]
fn counted() {
    let claims = |without: &[&str]| -> Vec<String> {
        let all = ["Judgement::and::false_wins", "Judgement::and::true_needs_both", "Judgement::told::back", "Lists::last_or::last", "Lists::last_or::nothing", "Lists::next::more", "Lists::usable::needs"];
        all.iter().filter(|c| !without.iter().any(|w| c.starts_with(w))).map(|c| c.to_string()).collect()
    };
    let row = |without: &[&str], said: &[&str]| Proofs { asked: 7, counted: claims(without), said: said.iter().map(|s| s.to_string()).collect(), against: 0 };
    let rows = [
        ("proved", row(&[], &[])),
        ("proved, explained twice", row(&[], &[])),
        ("proved, last_or giving the first item", row(&["Lists::last_or"], &["G016"])),
        ("proved, and giving Unknown for False", row(&["Judgement::and", "Lists::usable"], &["G016"])),
        ("proved, next overflowing", row(&["Lists::next"], &["G016"])),
        ("proved, its code edited since", row(&["Judgement", "Lists"], &["R021"])),
        ("proved, a claim changed since", row(&["Lists::last_or::nothing"], &["R021"])),
        ("proved, Verus not there", row(&["Judgement", "Lists"], &["G017"])),
    ];
    let mut wrong = vec![];
    for (name, want) in rows {
        let got = proofs(&project(name));
        let id: String = name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        println!("mitra: given Repository::project ({name:?}) -> #{id}");
        println!("mitra: given Generate::proofs (#{id}) -> {}", got.row());
        println!("mitra: row Generate::counted ({name:?}, {}) -> {}", want.row(), got == want);
        if got != want {
            wrong.push(format!("{name}: {}\n  its row says {}", got.row(), want.row()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A count explain or check says, from its summary line.
fn count(text: &str, line: &str, before: &str) -> i64 {
    let line = text.lines().find(|l| l.starts_with(line)).unwrap_or_else(|| panic!("no `{line}` line:\n{text}"));
    let k = line.find(before).unwrap_or_else(|| panic!("no `{before}` in {line}"));
    line[..k].trim_end().rsplit([' ', ',']).next().unwrap().parse().unwrap()
}

// mitra: implements Dogfood::errors
/// What check refuses: the code and the place of each error, in order.
fn errors(p: &Project) -> Vec<String> {
    let (code, text) = mitra(&Project { folder: p.folder.clone(), args: p.args[..1].to_vec() }, "check", &[]);
    assert!(matches!(code, Some(0) | Some(1)), "check ended {code:?}:\n{text}");
    let mut lines = text.lines();
    let mut found = vec![];
    while let Some(line) = lines.next() {
        if let Some((code, _)) = line.strip_prefix("error[").and_then(|l| l.split_once(']')) {
            // An error with no place under it is said whole.
            let place = lines.next().and_then(|l| l.trim_start().strip_prefix("--> ")).unwrap_or(line);
            found.push(format!("{code} {place}"));
        }
    }
    assert_eq!(code == Some(0), found.is_empty(), "check ended {code:?}:\n{text}");
    found
}

/// explain on the project, its tests not run: the tests are what runs it.
fn explained(p: &Project) -> String {
    let (code, text) = mitra(p, "explain", &["--no-test"]);
    assert!(matches!(code, Some(0) | Some(1)), "explain ended {code:?}:\n{text}");
    text
}

// mitra: implements Dogfood::contradicted
fn contradicted(p: &Project) -> i64 {
    count(&explained(p), "explain:", " contradicted")
}

// mitra: implements Dogfood::contradicted_in_model
fn contradicted_in_model(p: &Project) -> i64 {
    count(&explained(p), "model:", " contradicted")
}

// mitra: implements Dogfood::holds
/// Mitra's own model, checked and explained beside Mitra's code: the
/// promises known to rest on nothing, the functions it says nothing of.
#[test]
fn holds() {
    let p = project("mitra");
    let known = [
        "M043 catalogue::never_reused",
        "M043 expression::termination",
        "M043 float::near",
        "M043 judgement::taken_only",
        "M043 simulation::kept_sound",
        "M043 simulation::known_in_part",
        "M044 settings::read",
        "M044 simulation::lies",
        "M044 Simulation::binds",
        "M044 Simulation::gives",
        "M044 check::check",
    ];
    let (e, c, m) = (errors(&p), contradicted(&p), contradicted_in_model(&p));
    println!("mitra: given Repository::project (\"mitra\") -> #mitra");
    println!("mitra: given Dogfood::errors (#mitra) -> {e:?}");
    println!("mitra: given Dogfood::contradicted (#mitra) -> {c}");
    println!("mitra: given Dogfood::contradicted_in_model (#mitra) -> {m}");
    let got = (e == known, c == 0, m == 0);
    println!("mitra: row Dogfood::holds () -> ({}, {}, {})", got.0, got.1, got.2);
    assert_eq!(got, (true, true, true), "errors {e:?}, contradicted {c}, in the model {m}");
}
