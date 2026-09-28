//! Installation of the pinned Allium CLI with the reviewed patch series.
#[path = "../../allium_patches.rs"]
mod allium_patches;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn require(condition: bool, message: impl Into<String>) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into().into())
    }
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing string field: {key}").into())
}

fn json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn output(command: &mut Command) -> Result<String> {
    let result = command.output()?;
    require(
        result.status.success(),
        format!(
            "{} failed: {}",
            command.get_program().to_string_lossy(),
            String::from_utf8_lossy(&result.stderr).trim()
        ),
    )?;
    Ok(String::from_utf8(result.stdout)?.trim().to_string())
}

fn collect(root: &Path, path: &Path, files: &mut BTreeSet<PathBuf>) -> Result<()> {
    let kind = fs::symlink_metadata(path)?.file_type();
    require(
        !kind.is_symlink(),
        format!("Symlink in pinned source: {}", path.display()),
    )?;
    if kind.is_dir() {
        for entry in fs::read_dir(path)? {
            collect(root, &entry?.path(), files)?;
        }
    } else {
        require(
            kind.is_file(),
            format!("Not an ordinary source file: {}", path.display()),
        )?;
        files.insert(path.strip_prefix(root)?.to_path_buf());
    }
    Ok(())
}

fn check_vendored(root: &Path, source: &Path, receipt_path: &Path, lock: &Value) -> Result<()> {
    let receipt = json(receipt_path)?;
    require(
        receipt["schema"] == "intent-allium-vendor/1",
        "Invalid vendored source receipt schema",
    )?;
    for key in ["repository", "revision", "version"] {
        require(
            receipt[key] == lock[key],
            format!("Vendored source receipt disagrees with toolchain lock: {key}"),
        )?;
    }
    allium_patches::verify(root, source, &receipt, lock)?;
    let mut expected = BTreeSet::new();
    for file in receipt["files"]
        .as_array()
        .ok_or("Missing source inventory")?
    {
        let name = Path::new(text(file, "path")?);
        require(
            name.components()
                .all(|part| matches!(part, Component::Normal(_))),
            "Source inventory path escapes its root",
        )?;
        require(
            expected.insert(name.to_path_buf()),
            "Duplicate source inventory path",
        )?;
    }
    let mut actual = BTreeSet::new();
    collect(source, source, &mut actual)?;
    require(
        actual == expected,
        "Vendored source inventory differs from its receipt",
    )?;
    for file in receipt["files"].as_array().unwrap() {
        let name = text(file, "path")?;
        require(
            sha256(&fs::read(source.join(name))?) == text(file, "sha256")?,
            format!("Modified pinned source: {name}"),
        )?;
    }
    Ok(())
}

fn check_checkout(source: &Path, lock: &Value) -> Result<()> {
    let git = |args: &[&str]| {
        output(
            Command::new("git")
                .args(args)
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(source),
        )
    };
    require(
        git(&["rev-parse", "HEAD"])? == text(lock, "revision")?,
        "Expected a checkout at the locked upstream revision",
    )?;
    require(
        git(&["status", "--porcelain", "--untracked-files=normal"])?.is_empty(),
        "Expected a clean upstream checkout",
    )
}

struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install(root: &Path, source_override: Option<&Path>, offline: bool) -> Result<()> {
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        env::current_dir()?.join(root)
    };
    let lock_path = root.join("allium-tools.lock.json");
    let lock_bytes = fs::read(&lock_path)?;
    let lock: Value = serde_json::from_slice(&lock_bytes)?;
    require(
        lock["schema"] == "intent-allium-toolchain/1",
        "Invalid toolchain lock schema",
    )?;
    for key in ["repository", "revision", "version"] {
        text(&lock, key)?;
    }
    let receipt_path = root.join("native/vendor/allium-tools.source.json");
    let source = if let Some(path) = source_override {
        fs::canonicalize(path)?
    } else {
        root.join("native/vendor/allium-tools")
    };
    let receipt_bytes = fs::read(&receipt_path)?;
    let source_receipt: Value = serde_json::from_slice(&receipt_bytes)?;
    let patch_paths = allium_patches::patches(&root, &source_receipt, &lock)?;
    let staged_source = if source_override.is_some() && !patch_paths.is_empty() {
        check_checkout(&source, &lock)?;
        let stage = allium_patches::copy_source(&source, &source_receipt)?;
        allium_patches::apply(&stage.0, &patch_paths, false)?;
        Some(stage)
    } else {
        None
    };
    let build_source = staged_source
        .as_ref()
        .map(|s| s.0.as_path())
        .unwrap_or(&source);
    let validate = || -> Result<()> {
        require(
            fs::read(&lock_path)? == lock_bytes,
            "Toolchain lock changed during setup",
        )?;
        require(
            fs::read(&receipt_path)? == receipt_bytes,
            "Source receipt changed during setup",
        )?;
        allium_patches::patches(&root, &source_receipt, &lock)?;
        if source_override.is_some() {
            check_checkout(&source, &lock)?;
        }
        if source_override.is_none() || staged_source.is_some() {
            check_vendored(&root, build_source, &receipt_path, &lock)?;
        }
        Ok(())
    };
    validate()?;
    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let details = output(Command::new(rustc).arg("-vV"))?;
    let host = details
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("Rust compiler did not report its host target")?;
    require(
        !host.is_empty()
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Invalid Rust host target",
    )?;
    let target = root.join(".tools/allium/target");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut build = Command::new(cargo);
    build
        .args([
            "build",
            "--locked",
            "--release",
            "-p",
            "allium-cli",
            "--manifest-path",
        ])
        .arg(build_source.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .args(["--target", host])
        .current_dir(build_source);
    if offline {
        build.arg("--offline");
    }
    require(
        build.status()?.success(),
        "Allium Cargo build failed; installed tools were not replaced",
    )?;
    validate()?;
    let built = target.join(host).join("release/allium");
    let version_output = output(Command::new(&built).arg("--version"))?;
    let mut version_parts = version_output.split_whitespace();
    require(
        version_parts.next() == Some("allium")
            && version_parts.next() == Some(text(&lock, "version")?),
        format!("Built CLI version differs from lock: {version_output}"),
    )?;
    // Read before publication: a receipt is bound to these exact installed bytes.
    let bytes = fs::read(&built)?;
    let mut receipt = lock.clone();
    receipt["source_receipt_sha256"] = Value::String(sha256(&receipt_bytes));
    receipt["sha256"] = Value::String(sha256(&bytes));
    receipt["version_output"] = Value::String(version_output);
    let home = root.join(".tools/allium");
    fs::create_dir_all(home.join("bin"))?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let stage = Staging(home.join(format!(".install-{}-{nonce}", std::process::id())));
    fs::create_dir(&stage.0)?;
    fs::write(stage.0.join("allium"), bytes)?;
    fs::set_permissions(stage.0.join("allium"), fs::metadata(&built)?.permissions())?;
    fs::write(
        stage.0.join("installation.json"),
        format!("{}\n", serde_json::to_string_pretty(&receipt)?),
    )?;
    let destination = home.join("bin/allium");
    fs::rename(stage.0.join("allium"), &destination)?;
    fs::rename(
        stage.0.join("installation.json"),
        home.join("installation.json"),
    )?;
    println!("{}", destination.display());
    Ok(())
}

fn run() -> Result<()> {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut source = None;
    let mut offline = false;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--root") => root = args.next().ok_or("--root requires a path")?.into(),
            Some("--source") => {
                source = Some(PathBuf::from(
                    args.next().ok_or("--source requires a path")?,
                ))
            }
            Some("--offline") => offline = true,
            Some("--help" | "-h") => {
                println!("Usage: intent-bootstrap [--root REPOSITORY] [--source CLEAN_PINNED_CHECKOUT] [--offline]");
                return Ok(());
            }
            _ => return Err(format!("Unknown argument: {}", arg.to_string_lossy()).into()),
        }
    }
    install(&root, source.as_deref(), offline)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Allium setup failed: {error}");
        std::process::exit(2);
    }
}
