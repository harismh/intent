//! Immutable selected contexts. Reads check source pins, then load one exact resource.
use crate::{allium, query, retrieval, util::*, workspace, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Body {
    digest: String,
    byte_length: usize,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Inputs {
    project: String,
    manifest: Option<String>,
    targets: Vec<String>,
    execution: Vec<Value>,
    files: BTreeMap<String, Option<String>>,
    discovery: String,
    tool_path: String,
    tool_digest: String,
    method: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    packet: Value,
    resources: BTreeMap<String, Body>,
    nodes: BTreeMap<String, Body>,
    inputs: Inputs,
}
fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_retrieval")
}
fn bytes<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    Ok(literal_json(&serde_json::to_value(value)?).into_bytes())
}
fn cache_path(root: &Path, relative: &str) -> Result<PathBuf> {
    workspace::relative(root, &format!(".intent/cache/{relative}"), false)
}
fn immutable(root: &Path, relative: &str, data: &[u8]) -> Result<()> {
    let path = cache_path(root, relative)?;
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    cache_path(root, relative)?;
    if path.exists() {
        return check(fs::read(path)? == data, "Immutable cache object is corrupt");
    }
    let temporary = parent.join(format!(".write-{}", unique_id()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(data)?;
        file.sync_all()?;
        match fs::hard_link(&temporary, &path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                check(
                    fs::read(&path)? == data,
                    "Immutable cache collision or corruption",
                )?;
            }
            Err(e) => return Err(e.into()),
        }
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    let _ = fs::remove_file(temporary);
    result
}
fn put(root: &Path, value: &Value) -> Result<Body> {
    let data = bytes(value)?;
    let body = Body {
        digest: sha256(&data),
        byte_length: data.len(),
    };
    immutable(root, &format!("bodies/{}.json", body.digest), &data)?;
    Ok(body)
}
fn get(root: &Path, body: &Body) -> Result<Value> {
    check(
        hash_string(&json!(body.digest)),
        "Invalid cache body identity",
    )?;
    let data = fs::read(cache_path(root, &format!("bodies/{}.json", body.digest))?)?;
    check(
        data.len() == body.byte_length && sha256(&data) == body.digest,
        "Cache body is corrupt",
    )?;
    let value: Value = serde_json::from_slice(&data)?;
    check(bytes(&value)? == data, "Cache body is not canonical")?;
    Ok(value)
}
fn file_digest(root: &Path, name: &str) -> Result<Option<String>> {
    let path = workspace::relative(root, name, false)?;
    if !path.exists() {
        return Ok(None);
    }
    check(
        path.is_file(),
        "Captured context input is not a regular file",
    )?;
    Ok(Some(sha256(&fs::read(path)?)))
}
fn insert_pin(
    files: &mut BTreeMap<String, Option<String>>,
    name: String,
    hash: Option<String>,
) -> Result<()> {
    if let Some(previous) = files.insert(name, hash.clone()) {
        check(previous == hash, "Context input changed during preparation")?;
    }
    Ok(())
}

pub fn prepare(
    root: &Path,
    navigation: &Value,
    module: &Value,
    targets: &Value,
    graph: &Value,
    packet: &Value,
    binary: Option<&Path>,
) -> Result<Value> {
    crate::context_graph::validate(graph)?;
    retrieval::validate_packet(packet)?;
    let selection = query::select(
        graph,
        &packet["focus"],
        s(&packet["purpose"]),
        optional_usize(&packet["max_definitions"], "invalid_retrieval")?,
    )?;
    check(
        *packet
            == retrieval::compact_view(
                graph,
                &selection,
                retrieval::budget(&packet["max_bytes"])?,
            )?,
        "Packet does not match the selected cache graph",
    )?;
    let mut files = BTreeMap::new();
    for file in a(&navigation["files"]) {
        insert_pin(
            &mut files,
            s(&file["path"]).into(),
            file["sha256"].as_str().map(str::to_owned),
        )?;
    }
    let project = s(&navigation["project"]).to_owned();
    let project_parent = Path::new(&project).parent().unwrap_or(Path::new(""));
    for file in a(&module["snapshot"]["files"]) {
        insert_pin(
            &mut files,
            project_parent
                .join(s(&file["path"]))
                .to_string_lossy()
                .into_owned(),
            file["sha256"].as_str().map(str::to_owned),
        )?;
    }
    for target in a(targets) {
        let cwd = Path::new(s(&target["cwd"]));
        check(
            cwd.starts_with(root),
            "Target working directory leaves the context root",
        )?;
        if let Some(hashes) = target["artifact_hashes"].as_object() {
            for (name, hash) in hashes {
                insert_pin(
                    &mut files,
                    cwd.strip_prefix(root)
                        .unwrap()
                        .join(name)
                        .to_string_lossy()
                        .into_owned(),
                    hash.as_str().map(str::to_owned),
                )?;
            }
        }
    }
    for (name, expected) in &files {
        check(
            file_digest(root, name)? == *expected,
            "Context input changed during preparation",
        )?;
    }
    let manifest = navigation["manifest"].as_str().map(str::to_owned);
    let discovered = workspace::discover(root, Some(&project), manifest.as_deref())?;
    let tool_path = allium::tool(binary)?.0;
    let inputs = Inputs {
        project,
        manifest,
        targets: a(targets).iter().map(|t| s(&t["id"]).into()).collect(),
        execution: a(targets)
            .iter()
            .map(|t| {
                json!({"cwd":t["cwd"],"command":t["command"],
            "execution_context":t["execution_context"],"execution_anchor":t["execution_anchor"]})
            })
            .collect(),
        files,
        discovery: s(&discovered["fingerprint"]).into(),
        tool_digest: sha256(&fs::read(&tool_path)?),
        tool_path: tool_path.to_string_lossy().into_owned(),
        method: crate::verification::native_verifier_hash()?,
    };
    let mut resources = BTreeMap::new();
    resources.insert(
        "index".into(),
        put(root, &retrieval::index_for(&selection))?,
    );
    for resource in ["scope", "edges", "frontier"] {
        resources.insert(resource.into(), put(root, &selection[resource])?);
    }
    let mut nodes = BTreeMap::new();
    for node in a(&selection["nodes"]) {
        nodes.insert(s(&node["id"]).into(), put(root, node)?);
    }
    let manifest = Manifest {
        schema: "intent-context-cache/1".into(),
        packet: packet.clone(),
        resources,
        nodes,
        inputs,
    };
    let data = bytes(&manifest)?;
    let id = sha256(&data);
    let path = format!("contexts/{id}.json");
    immutable(root, &path, &data)?;
    Ok(json!({"id":id,"manifest":path}))
}

fn load(root: &Path, request: &Value) -> Result<Manifest> {
    let descriptor = &request["cache"];
    check(
        exact_keys(descriptor, &["id", "manifest"]) && hash_string(&descriptor["id"]),
        "Invalid context cache reference",
    )?;
    let name = format!("contexts/{}.json", s(&descriptor["id"]));
    check(
        descriptor["manifest"] == name,
        "Cache path is not its content identity",
    )?;
    let data = fs::read(cache_path(root, &name)?)?;
    check(
        sha256(&data) == s(&descriptor["id"]),
        "Cache manifest is corrupt",
    )?;
    let manifest: Manifest = serde_json::from_slice(&data)?;
    check(
        manifest.schema == "intent-context-cache/1" && bytes(&manifest)? == data,
        "Unsupported or noncanonical cache manifest",
    )?;
    check(
        manifest.packet == request["context"]
            && manifest.inputs.project == s(&request["project"])
            && manifest.inputs.manifest.as_deref() == request["manifest"].as_str()
            && json!(manifest.inputs.targets) == request["targets"]
            && manifest.packet["focus"] == request["focus"],
        "Request differs from its pinned context selection",
    )?;
    retrieval::validate_packet(&manifest.packet)?;
    Ok(manifest)
}

pub fn protected_paths(root: &Path, request: &Value) -> Result<BTreeSet<PathBuf>> {
    let manifest = load(root, request)?;
    let mut paths = BTreeSet::new();
    for name in manifest.inputs.files.keys() {
        paths.insert(resolve(&root.join(name))?);
    }
    for target in &manifest.inputs.execution {
        if let Some(path) = crate::execution_context::tool_path(target) {
            paths.insert(path);
        }
    }
    paths.insert(cache_path(root, s(&request["cache"]["manifest"]))?);
    for body in manifest.resources.values().chain(manifest.nodes.values()) {
        paths.insert(cache_path(root, &format!("bodies/{}.json", body.digest))?);
    }
    Ok(paths)
}

pub fn read(
    root: &Path,
    request: &Value,
    resource: &str,
    cursor: Option<&str>,
    max_bytes: usize,
    binary: Option<&Path>,
) -> Result<Value> {
    let manifest = load(root, request)?;
    for (name, expected) in &manifest.inputs.files {
        check(
            file_digest(root, name)? == *expected,
            &format!("Stale context input {name}; prepare a new request"),
        )?;
    }
    for target in &manifest.inputs.execution {
        check(
            crate::execution_context::current(target)? == target["execution_context"],
            "Context runner identity changed; prepare a new request",
        )?;
    }
    let discovered = workspace::discover(
        root,
        Some(&manifest.inputs.project),
        manifest.inputs.manifest.as_deref(),
    )?;
    check(
        discovered["fingerprint"] == manifest.inputs.discovery,
        "Context navigation changed; prepare a new request",
    )?;
    let tool_path = allium::tool(binary)?.0;
    check(
        tool_path == Path::new(&manifest.inputs.tool_path)
            && sha256(&fs::read(&tool_path)?) == manifest.inputs.tool_digest,
        "Context tool changed; prepare a new request",
    )?;
    check(
        crate::verification::native_verifier_hash()? == manifest.inputs.method,
        "Context method changed; prepare a new request",
    )?;
    let (body, is_node) = if let Some(id) = resource.strip_prefix("node:") {
        (manifest.nodes.get(id), true)
    } else {
        (manifest.resources.get(resource), false)
    };
    let body = body.ok_or_else(|| {
        IntentError::new(
            "invalid_retrieval",
            "Resource is outside the selected context",
        )
    })?;
    let value = get(root, body)?;
    retrieval::read_data(
        &manifest.packet,
        resource,
        cursor,
        max_bytes,
        &value,
        is_node,
    )
}
