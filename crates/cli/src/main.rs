fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("ping") => {
            eprintln!("cli ping: not yet wired (see Task 4)");
        }
        Some(cmd) => {
            eprintln!("ideapot-cli: unknown subcommand '{cmd}'");
            eprintln!("Available: migrate · replay · verify-chain · export · doctor · setup");
            std::process::exit(1);
        }
        None => {
            eprintln!("ideapot-cli: composition root #3");
            eprintln!("Subcommands: migrate · replay · verify-chain · export · doctor · setup");
        }
    }
}
