#![allow(dead_code)]
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Only fixture I/O and subprocess transport live here. Expectations belong to tests.
pub struct Fixture {
    pub root: PathBuf,
    pub store: PathBuf,
}
impl Fixture {
    pub fn new(label: &str) -> Self {
        let sequence = NEXT.fetch_add(1, Ordering::SeqCst);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "intent-rebuild-{label}-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let store = root.join("intent-records");
        Self { root, store }
    }
    pub fn home() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    }
    pub fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
    pub fn json(&self, relative: &str, value: &Value) -> PathBuf {
        self.write(relative, &serde_json::to_string_pretty(value).unwrap())
    }
    pub fn raw(&self, args: &[String]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_intent"))
            .arg("advanced")
            .args(args)
            .current_dir(&self.root)
            .env("INTENT_HOME", Self::home())
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .expect("start actual native harness binary")
    }
    /// Adapt frozen Python fixtures that still invoke lower-level verbs directly.
    pub fn advanced_binary(&self) -> PathBuf {
        let binary = env!("CARGO_BIN_EXE_intent").replace('\'', "'\\''");
        let wrapper = self.write(
            ".fixture-control/intent-advanced",
            &format!("#!/bin/sh\nexec '{binary}' advanced \"$@\"\n"),
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
        }
        wrapper
    }
    pub fn cli(&self, args: &[String], expected: i32) -> Value {
        let output = self.raw(args);
        assert_eq!(
            output.status.code(),
            Some(expected),
            "argv={args:?}\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let body = if output.stdout.is_empty() {
            &output.stderr
        } else {
            &output.stdout
        };
        serde_json::from_slice(body).unwrap_or_else(|error| {
            panic!(
                "expected public JSON: {error}: {}",
                String::from_utf8_lossy(body)
            )
        })
    }
    pub fn core_raw(&self, operation: &str, request: &Value) -> Output {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let input = self.json(&format!("requests/request-{n}.json"), request);
        self.raw(&strings(&[
            "core",
            operation,
            "--store",
            self.store.to_str().unwrap(),
            "--input",
            input.to_str().unwrap(),
        ]))
    }
    pub fn core(&self, operation: &str, request: &Value) -> Value {
        let output = self.core_raw(operation, request);
        assert!(
            output.status.success(),
            "core {operation}: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("typed public JSON result")
    }
    pub fn reject(&self, operation: &str, request: &Value) -> Value {
        let output = self.core_raw(operation, request);
        assert!(
            !output.status.success(),
            "core {operation} wrongly accepted: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("panicked at"),
            "typed admission must not panic"
        );
        let bytes = if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        };
        let rejection: Value =
            serde_json::from_slice(bytes).expect("rejection is structured public JSON");
        assert!(rejection.is_object(), "Rejection must be a typed object");
        assert!(
            !rejection["error"]["code"].as_str().unwrap_or("").is_empty(),
            "Rejection needs an error code"
        );
        assert!(
            !rejection["error"]["message"]
                .as_str()
                .unwrap_or("")
                .is_empty(),
            "Rejection needs an explanation"
        );
        rejection
    }
    pub fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
    pub fn init_git(&self) {
        self.git(&["init", "-q"]);
        self.git(&[
            "config",
            "user.name",
            "Synthetic rebuild conformance contributor",
        ]);
        self.git(&["config", "user.email", "rebuild-fixture@example.invalid"]);
    }
    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
    pub fn copy_billing(&self) {
        copy_tree(&Self::home().join("examples/billing"), &self.root);
    }
    pub fn command_request(&self, id: &str, test: &str) -> Value {
        let path = self.write(&format!("native-tests/{id}.py"), test);
        json!({"id":id,"subject":"billing.issue","target":"python",
               "argv":["python3",path],"cwd":self.root,"timeout_ms":10000,
               "adapter":"unittest","inputs":[{"kind":"test","key":id,"path":path}]})
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}
pub fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "__pycache__" {
            continue;
        }
        let destination = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}
