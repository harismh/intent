#![allow(dead_code)]
use serde_json::Value;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Transport and ordinary fixture I/O only. No request, catalog or ledger writer.
pub struct Fixture {
    pub root: PathBuf,
    pub authored: RefCell<Vec<String>>,
}
impl Fixture {
    pub fn new(label: &str) -> Self {
        let serial = NEXT.fetch_add(1, Ordering::SeqCst);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "intent-authoring-{label}-{}-{nonce}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self {
            root,
            authored: RefCell::new(Vec::new()),
        };
        fixture.copy(&Self::home().join("reports/authoring/fixtures"), "");
        fixture
    }
    pub fn home() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    }
    fn copy(&self, from: &Path, prefix: &str) {
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            if name == "__pycache__" {
                continue;
            }
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if entry.file_type().unwrap().is_dir() {
                self.copy(&entry.path(), &rel);
            } else {
                self.write(&rel, &fs::read_to_string(entry.path()).unwrap());
            }
        }
    }
    pub fn write(&self, path: &str, contents: &str) {
        assert!(
            !path.ends_with(".json") && !path.ends_with(".jsonl"),
            "ordinary authoring fixtures must not hand-author machinery: {path}"
        );
        assert!(!path.starts_with("intent-records/") && !path.starts_with(".intent/"));
        let full = self.root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, contents).unwrap();
        self.authored.borrow_mut().push(path.to_owned());
    }
    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }
    pub fn append(&self, path: &str, text: &str) {
        self.write(path, &format!("{}{text}", self.read(path)));
    }
    pub fn author(&self, action: &str, arguments: &[&str], diagnostic: bool) -> Output {
        let binary = std::env::var_os("INTENT_AUTHORING_TEST_BINARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_intent")));
        let mut command = Command::new(binary);
        command
            .arg("author")
            .arg(action)
            .arg("--root")
            .arg(&self.root);
        command.args(arguments);
        if diagnostic {
            command.arg("--json");
        }
        command
            .current_dir(&self.root)
            .env("INTENT_HOME", Self::home())
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .expect("invoke real public CLI")
    }
    pub fn success(&self, action: &str, arguments: &[&str]) -> Value {
        let output = self.author(action, arguments, true);
        assert!(
            output.status.success(),
            "author {action} {arguments:?}\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "public JSON diagnostic: {error}: {}",
                String::from_utf8_lossy(&output.stdout)
            )
        });
        assert_eq!(value["schema"], "intent-authoring-result/1");
        assert_eq!(value["action"], action);
        value
    }
    pub fn rejected(&self, action: &str, arguments: &[&str]) -> String {
        let output = self.author(action, arguments, true);
        assert!(
            !output.status.success(),
            "author {action} {arguments:?} accepted: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !text.contains("panicked at"),
            "expected actionable rejection, not panic: {text}"
        );
        assert!(!text.trim().is_empty(), "rejection needs an explanation");
        text
    }
    pub fn git(&self, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .args(arguments)
            .current_dir(&self.root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
    pub fn init_git(&self) {
        self.git(&["init", "-q"]);
        self.git(&[
            "config",
            "user.name",
            "Synthetic authoring conformance contributor",
        ]);
        self.git(&["config", "user.email", "authoring-fixture@example.invalid"]);
    }
    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
    pub fn ordinary_inputs_only(&self) {
        assert!(
            self.authored
                .borrow()
                .iter()
                .all(|p| p.ends_with(".allium") || p.ends_with(".py") || p.ends_with(".md")),
            "ordinary caller authored only specifications, actual tests and implementation source"
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
