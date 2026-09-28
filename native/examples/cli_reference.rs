//! Regenerate with cargo run --example cli_reference > docs/CLI_OPTIONS.md.
fn main() {
    println!("# Generated daily command options\n\nGenerated from the same option definitions as the parser and command help.\nRegenerate with `cargo run --locked --manifest-path native/Cargo.toml --example cli_reference > docs/CLI_OPTIONS.md`.\n");
    for action in intent_harness::cli_presentation::ACTIONS {
        if *action == "explore" {
            continue;
        }
        let (code, help, _) = intent_harness::cli_presentation::help_result(action);
        assert_eq!(code, 0);
        println!("## {action}\n\n```text\n{help}```\n");
    }
    println!("Graph explorer: `intent explore --help`. Lower-level options: `intent advanced COMMAND --help`.\n");
}
