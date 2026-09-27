//! Standalone Rust Codex protocol fixture compiled by the integration tests.
//! It only reports deterministic process observations; it never edits authority.
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process, thread,
    time::{Duration, Instant},
};
extern "C" {
    fn getppid() -> i32;
}

fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            c if c <= '\u{1f}' => result.push_str(&format!("\\u{:04x}", c as u32)),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}

fn write(path: &Path, body: String) {
    fs::write(path, body).unwrap();
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let config = fs::read_to_string(&args[1]).expect("test host config");
    let mut config = config.lines();
    let directory = config.next().expect("directory");
    let label = config.next().expect("label");
    let gate = config.next().unwrap_or("");
    let output = Path::new(directory);
    let pid = process::id();
    let argv = format!(
        "[{}]",
        args[2..]
            .iter()
            .map(|s| quoted(s))
            .collect::<Vec<_>>()
            .join(",")
    );
    if args[2..] == ["--version"] {
        write(
            &output.join(format!("{label}-version.json")),
            format!("{{\"pid\":{pid},\"argv\":{argv}}}"),
        );
        println!("codex-cli 0.155.1");
        return;
    }
    write(
        &output.join(format!("{label}-exec-start-{pid}.json")),
        format!("{{\"pid\":{pid},\"argv\":{argv}}}"),
    );
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    write(&output.join(format!("{label}-captured.json")), format!(
        "{{\"fixture\":\"deterministic-codex-protocol\",\"argv\":{argv},\"cwd\":{},\"stdin\":{},\"pid\":{pid},\"parent_pid\":{}}}",
        quoted(&env::current_dir().unwrap().to_string_lossy()), quoted(&input), unsafe { getppid() }
    ));
    println!("{{\"type\":\"thread.started\",\"thread_id\":\"fixture-session-0001\"}}");
    println!("{{\"type\":\"turn.started\"}}");
    io::stdout().flush().unwrap();
    write(
        &output.join(format!("{label}-ready.json")),
        format!("{{\"pid\":{pid},\"session\":\"fixture-session-0001\"}}"),
    );
    if !gate.is_empty() {
        let until = Instant::now() + Duration::from_secs(25);
        while !Path::new(gate).exists() {
            if Instant::now() >= until {
                process::exit(93);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    println!("{{\"type\":\"item.completed\",\"item\":{{\"id\":\"fixture-item\",\"type\":\"agent_message\",\"text\":\"Synthetic process observation only.\"}}}}");
    println!("{{\"type\":\"turn.completed\",\"usage\":{{\"input_tokens\":1,\"cached_input_tokens\":0,\"output_tokens\":1}}}}");
}
