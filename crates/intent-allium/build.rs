#[path = "../../tools/allium_patches.rs"]
mod allium_patches;

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Component, Path, PathBuf},
};

const REVISION: &str = "190ea5ce960785ba9a7caff58b673ce234ed41ca";
const VERSION: &str = "3.6.1";

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn read(path: &Path) -> Vec<u8> {
    println!("cargo:rerun-if-changed={}", path.display());
    fs::read(path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

fn collect_files(root: &Path, directory: &Path, files: &mut BTreeSet<String>) {
    for entry in fs::read_dir(directory).expect("Cannot inspect vendored Allium source") {
        let entry = entry.expect("Cannot inspect vendored Allium file");
        let path = entry.path();
        let kind = entry
            .file_type()
            .expect("Cannot inspect vendored Allium file type");
        assert!(
            !kind.is_symlink(),
            "Vendored Allium source must not contain symlinks"
        );
        if kind.is_dir() {
            collect_files(root, &path, files);
        } else if kind.is_file() {
            files.insert(
                path.strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
            );
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.join("../..");
    let source = repo_root.join("vendor/allium-tools");
    let receipt_bytes = read(&repo_root.join("vendor/allium-tools.source.json"));
    let receipt: Value =
        serde_json::from_slice(&receipt_bytes).expect("Invalid Allium source receipt");
    let lock_bytes = read(&repo_root.join("allium-tools.lock.json"));
    let lock: Value = serde_json::from_slice(&lock_bytes).expect("Invalid Allium toolchain lock");

    assert_eq!(receipt["schema"], "intent-allium-vendor/1");
    assert_eq!(receipt["revision"], REVISION);
    assert_eq!(receipt["version"], VERSION);
    for key in ["repository", "revision", "version"] {
        assert_eq!(
            receipt[key], lock[key],
            "Allium source receipt and toolchain lock disagree at {key}"
        );
    }

    read(&repo_root.join("tools/allium_patches.rs"));
    for patch in allium_patches::patches(&repo_root, &receipt, &lock).expect("Invalid patch series")
    {
        read(&patch);
    }
    allium_patches::verify(&repo_root, &source, &receipt, &lock)
        .expect("Invalid patched Allium source");

    let mut expected = BTreeSet::new();
    for file in receipt["files"]
        .as_array()
        .expect("Allium source receipt has no file list")
    {
        let name = file["path"].as_str().expect("Invalid file path");
        let relative = Path::new(name);
        assert!(
            !name.is_empty()
                && relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_))),
            "Invalid Allium source receipt path: {name}"
        );
        assert!(expected.insert(name.to_string()));
        let actual = sha256(&read(&source.join(relative)));
        assert_eq!(Some(actual.as_str()), file["sha256"].as_str());
    }
    let mut actual = BTreeSet::from(["Cargo.toml".into(), "Cargo.lock".into(), "LICENSE".into()]);
    collect_files(&source, &source.join("crates"), &mut actual);
    assert_eq!(actual, expected, "Pinned Allium source file set changed");

    println!("cargo:rustc-env=INTENT_ALLIUM_PARSER_REVISION={REVISION}");
    println!("cargo:rustc-env=INTENT_ALLIUM_PARSER_VERSION={VERSION}");
    println!("cargo:rustc-env=INTENT_ALLIUM_LOCK_SHA256={}", sha256(&lock_bytes));
    println!(
        "cargo:rustc-env=INTENT_ALLIUM_VENDOR_SHA256={}",
        sha256(&receipt_bytes)
    );

    let plan_src = String::from_utf8(read(&source.join("crates/allium/src/test_plan.rs")))
        .expect("test_plan.rs must be UTF-8");
    let stripped: String = plan_src
        .split("\n#[cfg(test)]\n")
        .next()
        .expect("test_plan.rs body")
        .lines()
        .filter(|line| !line.trim_start().starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out_dir.join("test_plan.rs"), stripped).expect("Cannot write stripped test_plan.rs");
}
