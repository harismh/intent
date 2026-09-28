//! Process-boundary checks for specs/harness/bootstrap.allium.
//! Cargo is controlled here to exercise failures; a separate smoke run builds
//! the real pinned tools with Python blocked.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);
const REVISION: &str = "190ea5ce960785ba9a7caff58b673ce234ed41ca";
const VERSION: &str = "3.6.1";

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn put(path: &Path, content: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn executable(path: &Path, content: &str) {
    put(path, content);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Fixture {
    root: PathBuf,
    source: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "intent bootstrap test {} {}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir(&root).unwrap();
        let source = root.join("native/vendor/allium-tools");
        let mut files = Vec::new();
        for (name, bytes) in [
            ("Cargo.toml", "[workspace]\n"),
            ("Cargo.lock", "# test source\n"),
            ("LICENSE", "fixture\n"),
            ("crates/allium/src/main.rs", "fn main() {}\n"),
        ] {
            put(&source.join(name), bytes);
            files.push(json!({"path": name, "sha256": digest(bytes.as_bytes())}));
        }
        let lock = json!({"schema":"intent-allium-toolchain/1",
            "repository":"https://github.com/juxt/allium-tools.git",
            "revision":REVISION,"version":VERSION});
        put(&root.join("allium-tools.lock.json"), lock.to_string());
        let mut receipt = lock;
        receipt["schema"] = json!("intent-allium-vendor/1");
        receipt["modifications"] = json!([]);
        receipt["files"] = json!(files);
        put(
            &root.join("native/vendor/allium-tools.source.json"),
            receipt.to_string(),
        );
        executable(
            &root.join("fake tools/rustc"),
            "#!/bin/sh\nprintf 'rustc fixture\nhost: aarch64-apple-darwin\n'\n",
        );
        executable(
            &root.join("fake tools/cargo"),
            r#"#!/bin/sh
set -eu
printf '%s\n' "$@" > "$TEST_ROOT/cargo-arguments"
if [ "${TEST_BUILD_FAIL:-0}" != 0 ]; then exit 19; fi
target_dir=''
target=''
while [ "$#" -gt 0 ]; do
    case "$1" in
        --target-dir) target_dir=$2; shift ;;
        --target) target=$2; shift ;;
    esac
    shift
done
mkdir -p "$target_dir/$target/release"
printf '#!/bin/sh\nprintf "allium %s (fixture)\\n"\nexit %s\n' "${TEST_VERSION:-3.6.1}" "${TEST_VERSION_EXIT:-0}" > "$target_dir/$target/release/allium"
chmod +x "$target_dir/$target/release/allium"
if [ -n "${TEST_MUTATE_SOURCE:-}" ]; then printf '\nchanged\n' >> "$TEST_MUTATE_SOURCE"; fi
"#,
        );
        for name in ["python", "python3"] {
            executable(
                &root.join("fake tools").join(name),
                "#!/bin/sh\nprintf forbidden > \"$TEST_ROOT/python-was-used\"\nexit 97\n",
            );
        }
        Self { root, source }
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_intent-bootstrap"));
        command.args(["--root".as_ref(), self.root.as_os_str()]);
        command
            .args(args)
            .current_dir(std::env::temp_dir())
            .env("CARGO", self.root.join("fake tools/cargo"))
            .env("RUSTC", self.root.join("fake tools/rustc"))
            .env("CARGO_BUILD_TARGET", "deliberately-not-the-host")
            .env("TEST_ROOT", &self.root)
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.root.join("fake tools").display(),
                    std::env::var("PATH").unwrap()
                ),
            );
        for (key, value) in env {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    fn prior_install(&self) {
        executable(
            &self.root.join(".tools/allium/bin/allium"),
            "#!/bin/sh\necho old\n",
        );
        put(
            &self.root.join(".tools/allium/installation.json"),
            "old receipt\n",
        );
    }

    fn control(&self, args: &[&str]) {
        let output = self.run(args, &[]);
        assert!(
            output.status.success(),
            "valid setup control failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        fs::remove_file(self.root.join("cargo-arguments")).unwrap();
        self.prior_install();
    }

    fn assert_prior_unchanged(&self) {
        assert_eq!(
            fs::read(self.root.join(".tools/allium/bin/allium")).unwrap(),
            b"#!/bin/sh\necho old\n"
        );
        assert_eq!(
            fs::read(self.root.join(".tools/allium/installation.json")).unwrap(),
            b"old receipt\n"
        );
        assert_eq!(
            fs::metadata(self.root.join(".tools/allium/bin/allium"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
    }

    fn edit_receipt(&self, edit: impl FnOnce(&mut Value)) {
        let p = self.root.join("native/vendor/allium-tools.source.json");
        let mut receipt: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        edit(&mut receipt);
        put(&p, receipt.to_string());
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .current_dir(&self.source)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    fn checkout(&self) {
        self.git(&["init", "-q"]);
        self.git(&["add", "."]);
        self.git(&[
            "-c",
            "user.name=Bootstrap Test",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
        ]);
        let p = self.root.join("allium-tools.lock.json");
        let mut lock: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        lock["revision"] = json!(self.git(&["rev-parse", "HEAD"]));
        put(&p, lock.to_string());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn failed(output: &Output) {
    assert!(
        !output.status.success(),
        "unexpected success: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(!output.stderr.is_empty(), "missing failure diagnostic");
}

#[test]
fn installs_pinned_vendored_cli_without_python_and_records_actual_bytes() {
    let f = Fixture::new();
    let output = f.run(&["--offline"], &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let binary = f.root.join(".tools/allium/bin/allium");
    let receipt: Value =
        serde_json::from_slice(&fs::read(f.root.join(".tools/allium/installation.json")).unwrap())
            .unwrap();
    assert_eq!(receipt["revision"], REVISION);
    assert_eq!(
        receipt["repository"],
        "https://github.com/juxt/allium-tools.git"
    );
    assert_eq!(receipt["version"], VERSION);
    assert_eq!(receipt["version_output"], "allium 3.6.1 (fixture)");
    assert_eq!(receipt["sha256"], digest(&fs::read(&binary).unwrap()));
    assert_ne!(
        fs::metadata(&binary).unwrap().permissions().mode() & 0o111,
        0
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        binary.to_str().unwrap()
    );
    assert!(!f.root.join("python-was-used").exists());
    let args = fs::read_to_string(f.root.join("cargo-arguments")).unwrap();
    for value in [
        "--offline",
        "--locked",
        "--release",
        "allium-cli",
        "aarch64-apple-darwin",
    ] {
        assert!(
            args.lines().any(|line| line == value),
            "missing {value}: {args}"
        );
    }
    assert!(!args.contains("deliberately-not-the-host"));
    assert!(!f.source.join("target").exists());
}

#[test]
fn rejects_modified_vendored_source_before_build_and_preserves_installation() {
    let f = Fixture::new();
    f.control(&[]);
    put(&f.source.join("crates/allium/src/main.rs"), "tampered");
    failed(&f.run(&[], &[]));
    assert!(!f.root.join("cargo-arguments").exists());
    f.assert_prior_unchanged();
}

#[test]
fn rejects_undeclared_duplicate_escaping_and_symlink_source_paths() {
    for scenario in [
        "undeclared",
        "duplicate",
        "escape",
        "symlink",
        "directory-symlink",
    ] {
        let f = Fixture::new();
        f.control(&[]);
        match scenario {
            "undeclared" => put(&f.source.join("crates/extra.rs"), "extra"),
            "duplicate" => f.edit_receipt(|r| {
                let first = r["files"][0].clone();
                r["files"].as_array_mut().unwrap().push(first);
            }),
            "escape" => f.edit_receipt(|r| r["files"][0]["path"] = json!("../elsewhere")),
            "symlink" => {
                fs::remove_file(f.source.join("LICENSE")).unwrap();
                symlink("Cargo.lock", f.source.join("LICENSE")).unwrap();
            }
            _ => {
                fs::rename(f.source.join("crates"), f.root.join("linked-crates")).unwrap();
                symlink(f.root.join("linked-crates"), f.source.join("crates")).unwrap();
            }
        }
        failed(&f.run(&[], &[]));
        assert!(!f.root.join("cargo-arguments").exists(), "{scenario}");
        f.assert_prior_unchanged();
    }
}

#[test]
fn rejects_receipt_lock_mismatch_and_declared_upstream_modifications() {
    for field in ["repository", "revision", "version", "modifications"] {
        let f = Fixture::new();
        f.control(&[]);
        f.edit_receipt(|r| {
            r[field] = if field == "modifications" {
                json!(["change"])
            } else {
                json!("wrong")
            }
        });
        failed(&f.run(&[], &[]));
        assert!(!f.root.join("cargo-arguments").exists());
        f.assert_prior_unchanged();
    }
}

#[test]
fn failed_build_preserves_existing_binary_and_receipt() {
    let f = Fixture::new();
    f.control(&[]);
    failed(&f.run(&["--offline"], &[("TEST_BUILD_FAIL", "1")]));
    assert!(f.root.join("cargo-arguments").exists());
    f.assert_prior_unchanged();
}

#[test]
fn wrong_or_unsuccessful_version_cannot_replace_existing_installation() {
    for env in [
        [("TEST_VERSION", "9.9.9")],
        [("TEST_VERSION", "3.6.10")],
        [("TEST_VERSION_EXIT", "1")],
    ] {
        let f = Fixture::new();
        f.control(&[]);
        failed(&f.run(&[], &env));
        assert!(f.root.join("cargo-arguments").exists());
        f.assert_prior_unchanged();
    }
}

#[test]
fn rejects_source_changes_during_build() {
    for scenario in ["vendored", "external", "receipt", "lock"] {
        let f = Fixture::new();
        if scenario == "external" {
            f.checkout();
        }
        let args = if scenario == "external" {
            vec!["--source", f.source.to_str().unwrap()]
        } else {
            vec![]
        };
        f.control(&args);
        let changed = match scenario {
            "receipt" => f.root.join("native/vendor/allium-tools.source.json"),
            "lock" => f.root.join("allium-tools.lock.json"),
            _ => f.source.join("Cargo.lock"),
        };
        failed(&f.run(&args, &[("TEST_MUTATE_SOURCE", changed.to_str().unwrap())]));
        assert!(f.root.join("cargo-arguments").exists(), "{scenario}");
        f.assert_prior_unchanged();
    }
}

#[test]
fn accepts_clean_pinned_checkout_without_changing_its_git_state() {
    let f = Fixture::new();
    f.checkout();
    let before = f.git(&["rev-parse", "HEAD"]);
    let branch = f.git(&["symbolic-ref", "HEAD"]);
    let index = fs::read(f.source.join(".git/index")).unwrap();
    let output = f.run(&["--source", f.source.to_str().unwrap(), "--offline"], &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(f.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(f.git(&["symbolic-ref", "HEAD"]), branch);
    assert_eq!(fs::read(f.source.join(".git/index")).unwrap(), index);
    assert_eq!(
        f.git(&["status", "--porcelain", "--untracked-files=normal"]),
        ""
    );
    let receipt: Value =
        serde_json::from_slice(&fs::read(f.root.join(".tools/allium/installation.json")).unwrap())
            .unwrap();
    assert_eq!(receipt["revision"], before);
    assert!(!f.source.join("target").exists());
}

#[test]
fn rejects_wrong_revision_and_dirty_checkout() {
    for scenario in ["revision", "tracked", "untracked"] {
        let f = Fixture::new();
        f.checkout();
        f.control(&["--source", f.source.to_str().unwrap()]);
        if scenario == "revision" {
            let p = f.root.join("allium-tools.lock.json");
            let mut lock: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
            lock["revision"] = json!(REVISION);
            put(&p, lock.to_string());
        } else {
            put(
                &f.source.join(if scenario == "tracked" {
                    "LICENSE"
                } else {
                    "extra"
                }),
                "changed",
            );
        }
        failed(&f.run(&["--source", f.source.to_str().unwrap()], &[]));
        assert!(!f.root.join("cargo-arguments").exists());
        f.assert_prior_unchanged();
    }
}

#[test]
fn reports_invalid_arguments_and_installation_io_failures() {
    let f = Fixture::new();
    f.control(&[]);
    failed(&f.run(&["--unknown"], &[]));
    assert!(!f.root.join("cargo-arguments").exists());
    f.assert_prior_unchanged();
    fs::remove_dir_all(f.root.join(".tools/allium")).unwrap();
    put(&f.root.join(".tools/allium/bin"), "not a directory");
    failed(&f.run(&[], &[]));
    assert!(!f.root.join(".tools/allium/installation.json").exists());
}

fn patch_fixture(f: &Fixture, change_source: bool) {
    let patch = "--- a/crates/allium/src/main.rs\n+++ b/crates/allium/src/main.rs\n@@ -1 +1 @@\n-fn main() {}\n+fn main() { /* patched */ }\n";
    let name = "patches/allium-tools/0001-fixture.patch";
    put(&f.root.join(name), patch);
    let series = json!([{"path":name,"sha256":digest(patch.as_bytes())}]);
    let lock_path=f.root.join("allium-tools.lock.json");
    let mut lock:Value=serde_json::from_slice(&fs::read(&lock_path).unwrap()).unwrap();
    lock["patches"]=series.clone();
    put(&lock_path,lock.to_string());
    let changed="fn main() { /* patched */ }\n";
    f.edit_receipt(|r| {
        r["revision"]=lock["revision"].clone();
        r["modifications"]=series;
        for file in r["files"].as_array_mut().unwrap() {
            if file["path"]=="crates/allium/src/main.rs" {
                file["upstream_sha256"]=file["sha256"].clone();
                file["sha256"]=json!(digest(changed.as_bytes()));
            }
        }
    });
    if change_source { put(&f.source.join("crates/allium/src/main.rs"),changed); }
}

#[test]
fn reviewed_patch_is_verified_and_identified_in_installation() {
    let f=Fixture::new();
    patch_fixture(&f,true);
    let output=f.run(&[],&[]);
    assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    let receipt:Value=serde_json::from_slice(&fs::read(f.root.join(".tools/allium/installation.json")).unwrap()).unwrap();
    assert_eq!(receipt["patches"][0]["path"],"patches/allium-tools/0001-fixture.patch");
    assert_eq!(receipt["source_receipt_sha256"],digest(&fs::read(f.root.join("native/vendor/allium-tools.source.json")).unwrap()));
}

#[test]
fn patch_checksum_and_upstream_reconstruction_are_enforced() {
    for corrupt in ["patch", "upstream"] {
        let f=Fixture::new();
        patch_fixture(&f,true);
        f.control(&[]);
        if corrupt=="patch" { put(&f.root.join("patches/allium-tools/0001-fixture.patch"),"tampered\n"); }
        else { f.edit_receipt(|r| { for file in r["files"].as_array_mut().unwrap() { if file.get("upstream_sha256").is_some() { file["upstream_sha256"]=json!("wrong"); } } }); }
        failed(&f.run(&[],&[]));
        f.assert_prior_unchanged();
        assert!(!f.root.join("cargo-arguments").exists());
    }
}

#[test]
fn clean_checkout_is_patched_in_staging_without_mutation() {
    let f=Fixture::new();
    f.checkout();
    patch_fixture(&f,false);
    let output=f.run(&["--source",f.source.to_str().unwrap()],&[]);
    assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    assert!(f.git(&["status","--porcelain"]).is_empty());
    assert_eq!(fs::read_to_string(f.source.join("crates/allium/src/main.rs")).unwrap(),"fn main() {}\n");
}
