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
    let (code, stdout, stderr) = intent_harness::cli::execute(&args);
    print!("{stdout}");
    eprint!("{stderr}");
    std::process::exit(code);
}
