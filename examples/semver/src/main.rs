use std::process::ExitCode;

// mitra: implements Semver::main
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match semver::run(&args) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("semver: {}", e.message());
            ExitCode::from(e.code())
        }
    }
}
