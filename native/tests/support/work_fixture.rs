//! Rust public-process fixture for work execution and Git adoption tests.
#![allow(dead_code)]
use crate::rebuild_support::{strings, Fixture};
use crate::review_fixture;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
pub const FOCUS: [&str; 2] = ["billing.refinement.issue", "arithmetic.refinement.sum"];
pub const TEST: &str = "implementations/python/python_tests.py";
pub const RECONCILIATION: &str = "work-reconciliation.json";

pub struct WorkFixture {
    _outer: Fixture,
    pub repo: Fixture,
    pub control: PathBuf,
    pub host: PathBuf,
    pub base: String,
    pub requirement: Value,
    pub review: Value,
}

impl WorkFixture {
    pub fn new(label: &str) -> Self {
        let outer = Fixture::new(label);
        let repo_root = outer.root.join("repository");
        let repo = Fixture {
            root: repo_root.clone(),
            store: repo_root.join("intent-records"),
        };
        repo.copy_billing();
        repo.init_git();
        repo.cli(
            &strings(&["review-init", "--root", repo.root.to_str().unwrap()]),
            0,
        );
        repo.write(
            RECONCILIATION,
            "{\"scope\":\"Synthetic work fixture; unchanged billing assertions are executed.\"}\n",
        );
        repo.commit("Initial isolated work fixture");
        let binary = outer.root.join("intent-test-host");
        let source = Fixture::home().join("native/tests/support/work_host.rs");
        let build = Command::new("rustc")
            .args(["--edition=2021", "-o"])
            .arg(&binary)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "host fixture compile: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let config = outer.root.join("host-config.txt");
        let host = outer.root.join("protocol host ; $(not-a-command)");
        let escaped_binary = shell_quote(&binary);
        let escaped_config = shell_quote(&config);
        fs::write(
            &host,
            format!("#!/bin/sh\nexec {escaped_binary} {escaped_config} \"$@\"\n"),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&host, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let result = Self {
            _outer: outer,
            repo,
            control: config,
            host,
            base: String::new(),
            requirement: Value::Null,
            review: Value::Null,
        };
        result.configure_host("first");
        result
    }

    pub fn configure_host(&self, label: &str) {
        fs::write(
            &self.control,
            format!("{}\n{}\n", self._outer.root.display(), label),
        )
        .unwrap();
    }

    pub fn captured(&self, label: &str) -> Value {
        serde_json::from_slice(
            &fs::read(self._outer.root.join(format!("{label}-captured.json"))).unwrap(),
        )
        .unwrap()
    }

    pub fn captured_path(&self, label: &str) -> PathBuf {
        self._outer.root.join(format!("{label}-captured.json"))
    }
    pub fn version_path(&self, label: &str) -> PathBuf {
        self._outer.root.join(format!("{label}-version.json"))
    }

    /// Observe public Git state, checkout bytes, and host evidence around a rejected command.
    pub fn preserved(&self) -> Value {
        let listed = Command::new("git")
            .arg("-C")
            .arg(&self.repo.root)
            .args([
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
            ])
            .output()
            .unwrap();
        assert!(listed.status.success());
        let mut checkout = BTreeMap::new();
        for name in listed
            .stdout
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
        {
            let name = String::from_utf8(name.to_vec()).unwrap();
            let path = self.repo.root.join(&name);
            let value = if path.is_symlink() {
                format!("symlink:{}", fs::read_link(path).unwrap().display())
            } else if path.is_file() {
                file_hash(&path)
            } else {
                "absent".to_owned()
            };
            checkout.insert(name, value);
        }
        let refs: Vec<_> = self
            .git(&self.repo.root, &["show-ref"])
            .lines()
            .filter(|line| !line.ends_with(" refs/intent/work-execution"))
            .map(str::to_owned)
            .collect();
        json!({"head":self.git(&self.repo.root,&["rev-parse","HEAD"]),
            "index":file_hash(&self.repo.root.join(".git/index")),
            "accepted":self.accepted_basis(),
            "status":self.git(&self.repo.root,&["status","--porcelain"]),
            "work":self.revision(),
            "configuration":file_hash(&self.repo.root.join(".git/intent-registry.json")),
            "refs":refs,"checkout_bytes":checkout,
            "host_artifacts":self.host_artifacts()})
    }

    fn host_artifacts(&self) -> BTreeMap<String, String> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(&self._outer.root).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy();
            let evidence_name = [
                "-captured.json",
                "-version.json",
                "-ready.json",
                "-signals.json",
            ]
            .iter()
            .any(|suffix| name.ends_with(suffix))
                || (name.contains("-exec-start-") && name.ends_with(".json"));
            if path.is_file() && evidence_name {
                paths.push(path);
            }
        }
        collect_files(
            &self.repo.root.join(".git/intent-work-execution"),
            &mut paths,
        );
        paths
            .into_iter()
            .map(|path| (path.to_string_lossy().into_owned(), file_hash(&path)))
            .collect()
    }

    pub fn reject(&self, args: &[String]) -> Value {
        let before = self.preserved();
        let result = self.repo.raw(args);
        assert!(
            matches!(result.status.code(), Some(1 | 2)),
            "rejected command unexpectedly succeeded: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let body = if result.stderr.is_empty() {
            &result.stdout
        } else {
            &result.stderr
        };
        let value: Value = serde_json::from_slice(body).expect("structured rejection");
        assert!(
            value["error"].is_object() || value["diagnostics"].is_array(),
            "{value}"
        );
        assert_eq!(
            self.preserved(),
            before,
            "rejected command changed Git, checkout, or host evidence"
        );
        value
    }

    pub fn prepare_repository(&mut self) {
        let approved = review_fixture::approve(
            &self.repo,
            &FOCUS,
            &["python", "javascript"],
            "work",
            None,
            RECONCILIATION,
        );
        self.requirement = approved.requirement;
        self.review = approved.review;
        self.base = self.repo.commit("Canonical reviewed fixture");
        let args = strings(&[
            "git-init",
            "--repository",
            self.repo.root.to_str().unwrap(),
            "--project",
            "project.json",
            "--manifest",
            "targets.json",
            "--scope",
            "billing",
            "--required-goal",
            "billing.goal.issue",
            "--required-goal",
            "arithmetic.goal.exact",
            "--required-target",
            "python",
            "--required-target",
            "javascript",
            "--require-review",
        ]);
        self.repo.cli(&args, 0);
    }

    pub fn git(&self, root: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    pub fn accepted_basis(&self) -> String {
        self.git(
            &self.repo.root,
            &["rev-parse", "refs/heads/intent-accepted"],
        )
    }

    pub fn revision(&self) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.repo.root)
            .args(["rev-parse", "--verify", "refs/intent/work-execution"])
            .output()
            .unwrap();
        if out.status.success() {
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        } else {
            "none".into()
        }
    }

    pub fn output(&self, args: &[String]) -> (Value, PathBuf) {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = self._outer.root.join(format!("output-{id}.json"));
        let mut command = args.to_vec();
        command.extend(["--output".to_owned(), path.to_str().unwrap().to_owned()]);
        self.repo.cli(&command, 0);
        (
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap(),
            path,
        )
    }

    pub fn definition(&self, identity: &str) -> Value {
        let configuration: Value = serde_json::from_slice(
            &fs::read(self.repo.root.join(".git/intent-registry.json")).unwrap(),
        )
        .unwrap();
        let basis = self.repo.cli(
            &strings(&["git-show", "--repository", self.repo.root.to_str().unwrap()]),
            0,
        )["basis"]
            .clone();
        let mut selections = serde_json::Map::new();
        selections.insert(
            "billing.goal.issue".into(),
            json!("billing.refinement.issue"),
        );
        selections.insert(
            "arithmetic.goal.exact".into(),
            json!("arithmetic.refinement.sum"),
        );
        json!({"schema":"intent-work-definition/1", "id":identity,
            "requirements":[{"id":self.requirement["id"],"revision":self.requirement["fingerprint"]}],
            "focus":["arithmetic.refinement.sum","billing.refinement.issue"],
            "targets":["javascript","python"], "base_revision":self.base,
            "dependencies":[], "preparation_phase":"implementation",
            "required_acceptance":{"accepted_ref":"refs/heads/intent-accepted",
                "authority_fingerprint":basis["authority_fingerprint"],
                "configuration_fingerprint":review_fixture::fingerprint(&configuration),
                "focus":["arithmetic.refinement.sum","billing.refinement.issue"],
                "targets":["javascript","python"], "selections":selections,
                "require_review":true,"require_loop":configuration["require_loop"].as_bool().unwrap_or(false)}})
    }

    pub fn create(&self, identity: &str) -> Value {
        let definition = self.definition(identity);
        let path = self
            ._outer
            .json(&format!("{identity}-definition.json"), &definition);
        let result = self.repo.cli(
            &strings(&[
                "work-create",
                "--repository",
                self.repo.root.to_str().unwrap(),
                "--definition",
                path.to_str().unwrap(),
                "--expected-revision",
                &self.revision(),
            ]),
            0,
        );
        assert_eq!(result["definition"], definition);
        result
    }

    pub fn show(&self, identity: &str) -> Value {
        let result = self.repo.cli(
            &strings(&[
                "work-show",
                "--repository",
                self.repo.root.to_str().unwrap(),
                "--work",
                identity,
            ]),
            0,
        );
        assert_eq!(result["schema"], "intent-work-status/1");
        assert_eq!(result["definition"]["id"], identity);
        result
    }

    pub fn current<'a>(&self, status: &'a Value) -> &'a Value {
        status["attempts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|attempt| attempt["id"] == status["current_attempt"])
            .expect("current attempt")
    }

    pub fn work_args(&self, command: &str, identity: &str, extra: &[&str]) -> Vec<String> {
        let status = self.show(identity);
        let mut args = strings(&[
            command,
            "--repository",
            self.repo.root.to_str().unwrap(),
            "--work",
            identity,
        ]);
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        args.extend([
            "--expected-revision".to_owned(),
            status["revision"].as_str().unwrap().to_owned(),
        ]);
        if [
            "work-cancel",
            "work-hold",
            "work-release",
            "work-recover",
            "work-candidate",
            "work-complete",
        ]
        .contains(&command)
        {
            args.extend([
                "--fence".to_owned(),
                status["fence"].as_u64().unwrap().to_string(),
            ]);
        }
        args
    }

    pub fn launch_args(
        &self,
        identity: &str,
        attempt: &str,
        previous: Option<&str>,
    ) -> Vec<String> {
        let host = self.host.to_str().unwrap();
        let mut extra = vec!["--attempt", attempt, "--host-executable", host];
        if let Some(previous) = previous {
            extra.extend(["--from-attempt", previous]);
        }
        self.work_args(
            if previous.is_some() {
                "work-resume"
            } else {
                "work-launch"
            },
            identity,
            &extra,
        )
    }

    pub fn launch(&self, identity: &str, attempt: &str, previous: Option<&str>) -> Value {
        self.repo
            .cli(&self.launch_args(identity, attempt, previous), 0)
    }

    pub fn handoff(&self, identity: &str) -> Value {
        let status = self.show(identity);
        let current = self.current(&status);
        let workspace = Path::new(current["workspace"].as_str().unwrap());
        let candidate = self.git(workspace, &["rev-parse", "HEAD"]);
        self.repo.cli(
            &self.work_args(
                "work-candidate",
                identity,
                &[
                    "--attempt",
                    current["id"].as_str().unwrap(),
                    "--candidate",
                    &candidate,
                ],
            ),
            0,
        )
    }

    pub fn complete(&self, identity: &str, basis: &str) -> Value {
        let status = self.show(identity);
        let attempt = status["current_attempt"].as_str().unwrap();
        self.repo.cli(
            &self.work_args(
                "work-complete",
                identity,
                &["--attempt", attempt, "--accepted-basis", basis],
            ),
            0,
        )
    }

    pub fn adopt(&self, source: &str) -> String {
        let repo = self.repo.root.to_str().unwrap();
        let (_attempt, attempt_path) = self.output(&strings(&[
            "git-propose",
            "--repository",
            repo,
            "--candidate",
            source,
            "--kind",
            "policy",
            "--select",
            "billing.goal.issue=billing.refinement.issue",
            "--select",
            "arithmetic.goal.exact=arithmetic.refinement.sum",
        ]));
        let (evidence, evidence_path) = self.output(&strings(&[
            "git-verify",
            "--repository",
            repo,
            "--candidate",
            source,
        ]));
        assert_eq!(evidence["summary"]["blocked"], 0);
        assert_eq!(evidence["summary"]["failing"], 0);
        let adopted = self.repo.cli(
            &strings(&[
                "git-adopt",
                "--repository",
                repo,
                "--attempt",
                attempt_path.to_str().unwrap(),
                "--evidence",
                evidence_path.to_str().unwrap(),
                "--reason",
                "Explicit synthetic fixture adoption",
            ]),
            0,
        );
        assert_eq!(adopted["adoption"], "adopted");
        self.accepted_basis()
    }
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

fn file_hash(path: &Path) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn collect_files(root: &Path, output: &mut Vec<PathBuf>) {
    if !root.exists() {
        return;
    }
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_files(&path, output);
        } else if path.is_file() {
            output.push(path);
        }
    }
}
