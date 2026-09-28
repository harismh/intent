fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["__rpc"] {
        if let Err(error) = intent_harness::rpc::serve() {
            eprintln!("{}", error);
            std::process::exit(2);
        }
        return;
    }
    if args == ["--version"] {
        println!("intent {} (Rust)", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.first().is_some_and(|arg| arg == "explore") {
        std::process::exit(intent_harness::explorer::run_cli(&args[1..]));
    }
    let running = args.first().is_some_and(|a| a == "run")
        || (args.first().is_some_and(|a| a == "advanced")
            && (args
                .get(1)
                .is_some_and(|a| matches!(a.as_str(), "run" | "verify"))
                || (args.get(1).is_some_and(|a| a == "core")
                    && (args.get(2).is_some_and(|a| a == "run")
                        || args[2..]
                            .windows(2)
                            .any(|pair| pair == ["--operation", "run"])
                        || args.iter().any(|a| a == "--operation=run")))));
    if running && !args.iter().any(|a| matches!(a.as_str(), "--help" | "-h")) {
        intent_harness::cli_runtime::start(!args.iter().any(|a| a == "--quiet"));
    }
    let (code, stdout, stderr) = intent_harness::cli::execute(&args);
    print!("{stdout}");
    eprint!("{stderr}");
    let signal = intent_harness::cli_runtime::signal();
    std::process::exit(if signal == 0 { code } else { 128 + signal });
}
