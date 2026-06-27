fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("comment") => {
            eprintln!("cli comment: not yet wired (see Story 1.2 reference event)");
        }
        Some(cmd) => {
            eprintln!("ideapot-cli: unknown subcommand '{cmd}'");
            eprintln!(
                "Available: comment · migrate · replay · verify-chain · export · doctor · setup"
            );
            std::process::exit(1);
        }
        None => {
            eprintln!("ideapot-cli: composition root #3");
            eprintln!(
                "Subcommands: comment · migrate · replay · verify-chain · export · doctor · setup"
            );
        }
    }
}
