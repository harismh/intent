#[path = "../tools/allium_patches.rs"]
mod allium_patches;
// Check that the parser built in-process is the reviewed upstream source plus its locked patch series.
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
    let native = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let source = native.join("vendor/allium-tools");
    let receipt_bytes = read(&native.join("vendor/allium-tools.source.json"));
    let receipt: Value =
        serde_json::from_slice(&receipt_bytes).expect("Invalid Allium source receipt");
    let lock: Value = serde_json::from_slice(&read(&native.join("../allium-tools.lock.json")))
        .expect("Invalid Allium toolchain lock");
    assert_eq!(receipt["schema"], "intent-allium-vendor/1");
    assert_eq!(
        receipt["revision"], REVISION,
        "Unreviewed Allium source revision"
    );
    assert_eq!(
        receipt["version"], VERSION,
        "Unreviewed Allium source version"
    );
    assert_eq!(
        receipt["repository"],
        "https://github.com/juxt/allium-tools.git"
    );
    for key in ["repository", "revision", "version"] {
        assert_eq!(
            receipt[key], lock[key],
            "Allium source receipt and toolchain lock disagree at {key}"
        );
    }
    read(&native.join("../tools/allium_patches.rs"));
    for patch in
        allium_patches::patches(&native.join(".."), &receipt, &lock).expect("Invalid patch series")
    {
        read(&patch);
    }
    allium_patches::verify(&native.join(".."), &source, &receipt, &lock)
        .expect("Invalid patched Allium source");
    println!(
        "cargo:rustc-env=INTENT_ALLIUM_LOCK_SHA256={}",
        sha256(&read(&native.join("../allium-tools.lock.json")))
    );
    let mut expected = BTreeSet::new();
    for file in receipt["files"]
        .as_array()
        .expect("Allium source receipt has no file list")
    {
        let name = file["path"]
            .as_str()
            .expect("Allium source receipt has an invalid path");
        let relative = Path::new(name);
        assert!(
            !name.is_empty()
                && relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_))),
            "Invalid Allium source receipt path: {name}"
        );
        assert!(
            expected.insert(name.to_string()),
            "Duplicate Allium source receipt path: {name}"
        );
        let actual = sha256(&read(&source.join(relative)));
        assert_eq!(
            Some(actual.as_str()),
            file["sha256"].as_str(),
            "Modified pinned Allium source: {name}"
        );
    }
    let mut actual = BTreeSet::from(["Cargo.toml".into(), "Cargo.lock".into(), "LICENSE".into()]);
    collect_files(&source, &source.join("crates"), &mut actual);
    assert_eq!(actual, expected, "Pinned Allium source file set changed");
    println!("cargo:rerun-if-changed={}", source.join("crates").display());
    println!("cargo:rustc-env=INTENT_ALLIUM_PARSER_REVISION={REVISION}");
    println!("cargo:rustc-env=INTENT_ALLIUM_PARSER_VERSION={VERSION}");
    println!(
        "cargo:rustc-env=INTENT_ALLIUM_VENDOR_SHA256={}",
        sha256(&receipt_bytes)
    );
}
