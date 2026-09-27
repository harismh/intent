//! The shell launcher is transport for the Rust executable, including from outside the repo.
use std::{
    fs,
    io::Write,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "intent-launcher-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self { root };
        let launcher = fixture.root.join("bin/intent");
        fs::create_dir_all(launcher.parent().unwrap()).unwrap();
        fs::copy(repository().join("bin/intent"), &launcher).unwrap();
        fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();
        fixture
    }

    fn executable(&self, name: &str, body: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn launcher(&self) -> PathBuf {
        self.root.join("bin/intent")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn default_and_explicit_launcher_select_the_rust_binary_without_build_tools() {
    let fixture = Fixture::new("selection");
    let binary = Path::new(env!("CARGO_BIN_EXE_intent"));
    let installation = fixture.root.join(".tools/intent/bin/intent");
    fs::create_dir_all(installation.parent().unwrap()).unwrap();
    symlink(binary, &installation).unwrap();
    let marker = fixture.root.join("forbidden-tool-called");
    let traps = fixture.root.join("forbidden tools");
    for name in ["python", "python3", "cargo", "curl", "wget"] {
        fixture.executable(
            &format!("forbidden tools/{name}"),
            "#!/bin/sh\nprintf called >> \"$INTENT_LAUNCHER_TRAP\"\nexit 97\n",
        );
    }
    let path = format!("{}:/usr/bin:/bin", traps.display());
    let direct = Command::new(binary)
        .arg("--help")
        .current_dir(std::env::temp_dir())
        .env("PATH", &path)
        .env("INTENT_LAUNCHER_TRAP", &marker)
        .output()
        .unwrap();
    assert!(direct.status.success());
    for selected in [None, Some(binary)] {
        let mut command = Command::new(fixture.launcher());
        command
            .arg("--help")
            .current_dir(std::env::temp_dir())
            .env("PATH", &path)
            .env("INTENT_LAUNCHER_TRAP", &marker)
            .env_remove("INTENT_HOME")
            .env_remove("INTENT_NATIVE_BINARY");
        if let Some(selected) = selected {
            command.env("INTENT_NATIVE_BINARY", selected);
        }
        let result = command.output().unwrap();
        assert_eq!(result.status.code(), direct.status.code());
        assert_eq!(result.stdout, direct.stdout);
        assert_eq!(result.stderr, direct.stderr);
    }
    assert!(!marker.exists(), "the launcher invoked a forbidden tool");
}

fn transport(fixture: &Fixture, probe: &Path, home: Option<&Path>, input: &[u8]) -> Output {
    let args = [
        "space separated",
        "",
        "a'b",
        "\"double\"",
        "$(unexecuted)",
        "日本語",
    ];
    let mut command = Command::new(fixture.launcher());
    command
        .args(args)
        .current_dir(std::env::temp_dir())
        .env("INTENT_NATIVE_BINARY", probe)
        .env_remove("INTENT_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(home) = home {
        command.env("INTENT_HOME", home);
    }
    let mut child = command.spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn launcher_preserves_arguments_stdin_streams_status_and_resource_home() {
    let fixture = Fixture::new("transport");
    let probe = fixture.executable(
        "native transport ; $(unexecuted).sh",
        "#!/bin/sh\nprintf '%s\\000' \"$INTENT_HOME\" \"$@\" >&2\n/bin/cat\nexit 7\n",
    );
    let input = b"stdin\0with\xffbytes\n";
    for home in [None, Some(fixture.root.join("explicit resources"))] {
        let first = transport(&fixture, &probe, home.as_deref(), input);
        let second = transport(&fixture, &probe, home.as_deref(), input);
        let expected_home = home.as_deref().unwrap_or(&fixture.root);
        let mut expected = expected_home.to_string_lossy().into_owned().into_bytes();
        expected.push(0);
        for argument in [
            "space separated",
            "",
            "a'b",
            "\"double\"",
            "$(unexecuted)",
            "日本語",
        ] {
            expected.extend_from_slice(argument.as_bytes());
            expected.push(0);
        }
        for output in [first, second] {
            assert_eq!(output.status.code(), Some(7));
            assert_eq!(output.stdout, input);
            assert_eq!(output.stderr, expected);
        }
    }
}

#[test]
fn missing_or_nonexecutable_selection_fails_without_fallback() {
    let fixture = Fixture::new("missing");
    let unavailable = fixture.root.join("missing native");
    let not_executable = fixture.root.join("not executable");
    fs::write(&not_executable, "not executable\n").unwrap();
    for selected in [&unavailable, &not_executable] {
        let result = Command::new(fixture.launcher())
            .arg("--help")
            .current_dir(std::env::temp_dir())
            .env("INTENT_NATIVE_BINARY", selected)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains("setup_native.sh"));
    }
}
