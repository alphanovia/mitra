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
        "assistant" => ("examples/assistant", vec!["src/system.mitra", "--code", "src", "--store", "evidence.mitra"]),
        "linked" => ("examples/linked", vec!["model.mitra", "--code", "."]),
        "evals-only" => ("examples/evals-only", vec!["model.mitra"]),
        "rules" => ("examples/rules", vec!["rules.mitra"]),
        "view" => ("examples/view", vec!["view.mitra"]),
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
        "factory" => ("crates/mitra-factory", vec!["src/factory.mitra", "--code", "."]),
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
    let rows: [(&str, Ending); 17] = [
        ("wc", Ending::TasksLeft(1)),
        ("wc, held to clippy's pedantic lints", Ending::Refused(vec!["G012".into()])),
        ("wc, its lines overridden", Ending::TasksLeft(2)),
        ("linked, its shut overridden", Ending::TasksLeft(1)),
        ("rules", Ending::Written),
        ("view", Ending::Written),
        ("built-on", Ending::Written),
        ("linked", Ending::Written),
        ("evals-only", Ending::TasksLeft(2)),
        ("linked, its earn changed", Ending::Refused(vec!["G007".into()])),
        ("deploy", Ending::Written),
        ("product", Ending::TasksLeft(3)),
        ("semver", Ending::Refused(vec!["G011".into()])),
        ("tickets", Ending::Refused(vec!["G009".into()])),
        ("assistant", Ending::Refused(vec!["M043".into(), "M044".into(), "G009".into()])),
        ("factory", Ending::Refused(vec!["G010".into()])),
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

/// A count explain or check says, from its summary line.
fn count(text: &str, line: &str, before: &str) -> i64 {
    let line = text.lines().find(|l| l.starts_with(line)).unwrap_or_else(|| panic!("no `{line}` line:\n{text}"));
    let k = line.find(before).unwrap_or_else(|| panic!("no `{before}` in {line}"));
    line[..k].trim_end().rsplit([' ', ',']).next().unwrap().parse().unwrap()
}

// mitra: implements Dogfood::errors
/// What check refuses: its errors.
fn errors(p: &Project) -> i64 {
    let (code, text) = mitra(&Project { folder: p.folder.clone(), args: p.args[..1].to_vec() }, "check", &[]);
    match code {
        Some(0) => 0,
        _ => text.lines().filter(|l| l.starts_with("error[")).count() as i64,
    }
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
/// Mitra's own model, checked and explained beside Mitra's code.
#[test]
fn holds() {
    let p = project("mitra");
    let (e, c, m) = (errors(&p), contradicted(&p), contradicted_in_model(&p));
    println!("mitra: given Repository::project (\"mitra\") -> #mitra");
    println!("mitra: given Dogfood::errors (#mitra) -> {e}");
    println!("mitra: given Dogfood::contradicted (#mitra) -> {c}");
    println!("mitra: given Dogfood::contradicted_in_model (#mitra) -> {m}");
    let got = (e == 35, c == 0, m == 1);
    println!("mitra: row Dogfood::holds () -> ({}, {}, {})", got.0, got.1, got.2);
    assert_eq!(got, (true, true, true), "errors {e}, contradicted {c}, in the model {m}");
}
