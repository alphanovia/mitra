fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(mitra_factory::cli::main_with(&args));
}
