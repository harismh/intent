//! Official Allium parsing in process, with official CLI reports retained verbatim.
//!
//! This module attaches identities and source provenance. It has no Allium grammar,
//! evaluator, replacement checker, or planner.
use crate::{
    catalog, frontend, linked,
    util::{
        self, a, canonical, digest, exact_keys, read_json, resolve, s, sha256, strings, text,
        ProcessResult, TempDir,
    },
    IntentError, Result,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    path::{Path, PathBuf},
};

pub const PROFILE: &str = "allium-ast-3.6.1/1";
pub const ADAPTER_VERSION: &str = "0.8";

fn check(condition: bool, message: impl Into<String>, code: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(IntentError::new(code, message))
    }
}

/// Only the unchanged official crate parses Allium syntax.
pub fn parse_source(source: &str) -> Result<Value> {
    Ok(serde_json::to_value(allium_parser::parse(source))?)
}

pub fn run(binary: &Path, args: &[String], cwd: Option<&Path>) -> Result<ProcessResult> {
    let mut command = vec![binary.to_string_lossy().into_owned()];
    command.extend_from_slice(args);
    let mut result = if let Some(result) = util::callback(
        "allium.run",
        json!(command),
        json!({"cwd": cwd.map(|p| p.to_string_lossy())}),
    ) {
        ProcessResult::from_value(&result?)?
    } else {
        util::run(&command, cwd, None, 60)
            .map_err(|error| IntentError::new("allium_tool_error", error.to_string()))?
    };
    result.stdout = std::str::from_utf8(&result.stdout_bytes)
        .map_err(|error| {
            IntentError::new(
                "allium_tool_error",
                format!("Allium stdout is not valid UTF-8: {error}"),
            )
        })?
        .to_owned();
    result.stderr = std::str::from_utf8(&result.stderr_bytes)
        .map_err(|error| {
            IntentError::new(
                "allium_tool_error",
                format!("Allium stderr is not valid UTF-8: {error}"),
            )
        })?
        .to_owned();
    check(
        matches!(result.status, 0 | 1),
        if result.stderr.trim().is_empty() {
            "Allium command failed"
        } else {
            result.stderr.trim()
        },
        "allium_tool_error",
    )?;
    Ok(result)
}

pub fn documents(output: &str) -> Result<Vec<Value>> {
    let mut result = Vec::new();
    for item in serde_json::Deserializer::from_str(output).into_iter::<Value>() {
        let item = item.map_err(|error| {
            IntentError::new(
                "allium_tool_error",
                format!("Invalid upstream JSON: {error}"),
            )
        })?;
        check(
            item.is_object(),
            "Expected an upstream JSON object",
            "allium_tool_error",
        )?;
        result.push(item);
    }
    check(
        !result.is_empty(),
        "Allium produced no JSON",
        "allium_tool_error",
    )?;
    Ok(result)
}

fn executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn which(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() || path.components().count() > 1 {
        return executable(path).then(|| path.to_path_buf());
    }
    env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .map(|directory| directory.join(path))
            .find(|p| executable(p))
    })
}

/// Resolve the selected installation without executing it or requiring it to exist.
/// Advisory commands use the same selection rules to protect executable provenance.
pub fn selected_path(binary: Option<&Path>) -> Result<Option<PathBuf>> {
    let root = util::root_path()?;
    let local = root.join(".tools/allium/bin/allium");
    let selected = binary
        .map(Path::to_path_buf)
        .or_else(|| env::var_os("INTENT_ALLIUM").map(PathBuf::from))
        .or_else(|| {
            if local.is_file() {
                Some(local)
            } else {
                which(Path::new("allium"))
            }
        });
    selected
        .map(|selected| resolve(&which(&selected).unwrap_or(selected)))
        .transpose()
}

pub fn installation_path(binary: &Path) -> PathBuf {
    binary
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("/"))
        .join("installation.json")
}

pub fn tool(binary: Option<&Path>) -> Result<(PathBuf, Value)> {
    let root = util::root_path()?;
    let lock = read_json(&root.join("allium-tools.lock.json"))?;
    check(
        lock["version"] == env!("INTENT_ALLIUM_PARSER_VERSION")
            && lock["revision"] == env!("INTENT_ALLIUM_PARSER_REVISION"),
        "Runtime Allium toolchain lock does not match the compiled parser pin",
        "unsupported_allium_version",
    )?;
    check(
        sha256(&fs::read(root.join("allium-tools.lock.json"))?)
            == env!("INTENT_ALLIUM_LOCK_SHA256"),
        "Runtime Allium patch series does not match the compiled parser; rebuild the harness",
        "unsupported_allium_version",
    )?;
    let path = selected_path(binary)?.ok_or_else(|| {
        IntentError::new(
            "missing_allium",
            "Allium Tools is required. Run scripts/setup_native.sh or set INTENT_ALLIUM.",
        )
    })?;
    let result = run(&path, &["--version".into()], None)?;
    let version = result.stdout.trim();
    check(
        result.status == 0 && version.starts_with(&format!("allium {} ", s(&lock["version"]))),
        format!(
            "Expected Allium Tools {}; received {version}",
            s(&lock["version"])
        ),
        "unsupported_allium_version",
    )?;
    let fingerprint = sha256(&fs::read(&path)?);
    let receipt_path = installation_path(&path);
    let receipt = if receipt_path.is_file() {
        read_json(&receipt_path)?
    } else {
        json!({})
    };
    let installed = receipt["sha256"] == fingerprint
        && ["repository", "revision", "version", "patches"]
            .iter()
            .all(|key| receipt[*key] == lock[*key]);
    if !a(&lock["patches"]).is_empty() {
        check(
            installed && receipt["source_receipt_sha256"] == env!("INTENT_ALLIUM_VENDOR_SHA256"),
            "Allium CLI must match the compiled parser patch series; run scripts/setup_native.sh",
            "unsupported_allium_version",
        )?;
    }
    let producer = json!({"name": "allium", "version": lock["version"], "version_output": version,
        "patches":lock["patches"], "source_receipt_sha256":receipt["source_receipt_sha256"], "binary_sha256": fingerprint, "expected_revision": lock["revision"],
        "source_revision": if installed { lock["revision"].clone() } else { Value::Null }});
    Ok((path, producer))
}

pub fn normalize_ast(value: &Value, spans: &mut Map<String, Value>, pointer: &str) -> Value {
    match value {
        Value::Object(map) => {
            let mut result = Map::new();
            for (key, child) in map {
                let at = format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"));
                if key == "span" {
                    spans.insert(at, child.clone());
                } else {
                    result.insert(key.clone(), normalize_ast(child, spans, &at));
                }
            }
            Value::Object(result)
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, child)| normalize_ast(child, spans, &format!("{pointer}/{i}")))
                .collect(),
        ),
        _ => value.clone(),
    }
}

pub fn literal(value: &Value) -> Result<String> {
    let parts = value.get("parts").map(a).unwrap_or(&[]);
    check(
        parts
            .iter()
            .all(|part| exact_keys(part, &["Text"]) && part["Text"].is_string()),
        "Interpolated import/question text requires an adapter extension",
        "invalid_allium",
    )?;
    Ok(parts.iter().map(|part| s(&part["Text"])).collect())
}

pub fn questions(value: &Value) -> Result<Vec<String>> {
    fn visit(value: &Value, result: &mut Vec<String>) -> Result<()> {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    if key == "OpenQuestion" {
                        let question = literal(&child["text"])?;
                        if !result.contains(&question) {
                            result.push(question);
                        }
                    } else {
                        visit(child, result)?;
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    visit(item, result)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    let mut result = Vec::new();
    visit(value, &mut result)?;
    Ok(result)
}

pub fn anchor(path: &str, data: &[u8], span: &Value, commit: Option<&str>) -> Result<Value> {
    let start = span["start"].as_u64().and_then(|n| usize::try_from(n).ok());
    let end = span["end"].as_u64().and_then(|n| usize::try_from(n).ok());
    check(
        start
            .zip(end)
            .is_some_and(|(start, end)| start <= end && end <= data.len()),
        "Invalid upstream byte span",
        "allium_tool_error",
    )?;
    let (start, end) = (start.unwrap(), end.unwrap());
    let prefix = std::str::from_utf8(&data[..start])
        .map_err(|_| IntentError::new("allium_tool_error", "Invalid upstream UTF-8 byte span"))?;
    let mut source = json!({"file": path, "line": prefix.bytes().filter(|b| *b == b'\n').count() + 1,
        "column": prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1, "byte_start": start, "byte_end": end});
    if let Some(commit) = commit.filter(|c| !c.is_empty()) {
        source["commit"] = json!(commit);
    }
    Ok(source)
}

fn path_in_root(root: &Path, name: &str) -> Result<String> {
    let path = resolve(&root.join(name))?;
    check(
        path.starts_with(root) && path != root && path.is_file(),
        format!("Input is missing or outside project root: {name}"),
        "invalid_allium",
    )?;
    Ok(path
        .strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/"))
}

fn kind(tag: &str, category: &str) -> &'static str {
    if tag == "Block" {
        match category {
            "Entity" | "ExternalEntity" => "entity",
            "Value" => "value-type",
            "Enum" => "enum",
            "Rule" => "rule",
            "Surface" => "surface",
            "Actor" => "actor",
            "Contract" => "contract",
            "Invariant" => "invariant",
            "Given" => "given",
            "Config" => "config",
            _ => "declaration",
        }
    } else {
        match tag {
            "Use" => "import",
            "Default" => "default",
            "Variant" => "variant",
            "Deferred" => "deferred",
            "OpenQuestion" => "question",
            "Invariant" => "invariant",
            _ => "declaration",
        }
    }
}

fn obligation(kind: &str) -> bool {
    matches!(
        kind,
        "entity"
            | "value-type"
            | "enum"
            | "rule"
            | "surface"
            | "contract"
            | "invariant"
            | "variant"
    )
}

struct Lowering<'a> {
    config: &'a Value,
    sources: &'a BTreeMap<String, Vec<u8>>,
    commit: Option<&'a str>,
    definitions: Vec<Value>,
    edges: BTreeMap<(String, String, String), Value>,
    diagnostics: Vec<Value>,
    selected: BTreeSet<String>,
}

impl Lowering<'_> {
    fn identity(&mut self, path: &str, selector: &str) -> String {
        let key = format!("{path}#{selector}");
        self.selected.insert(key.clone());
        self.config["identities"]
            .get(&key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}:{key}", s(&self.config["namespace"])))
    }

    fn definition(
        &mut self,
        path: &str,
        selector: &str,
        kind: &str,
        name: &str,
        payload: &Value,
        span: &Value,
        version: &Value,
    ) -> Result<usize> {
        let id = self.identity(path, selector);
        let mut spans = Map::new();
        let normalized = normalize_ast(payload, &mut spans, "");
        let mut source = anchor(path, &self.sources[path], span, self.commit)?;
        source["selector"] = json!(selector);
        source["ast_spans"] = Value::Object(spans);
        let definition = json!({"id": id, "kind": kind, "name": name, "profile": PROFILE,
            "body": {"id": id, "kind": kind, "revision": 1, "meaning": null, "questions": questions(payload)?,
                "language_version": version, "allium_ast": normalized}, "source": source, "obligation": obligation(kind)});
        self.definitions.push(definition);
        Ok(self.definitions.len() - 1)
    }

    fn edge(&mut self, from: &str, to: &str, relation: &str, dependency: bool) {
        self.edges.insert(
            (from.to_string(), relation.to_string(), to.to_string()),
            json!({"from": from, "to": to, "relation": relation, "dependency": dependency}),
        );
    }

    fn issue(
        &mut self,
        owner: &str,
        code: &str,
        message: &str,
        source: &Value,
        severity: &str,
        upstream: Option<&Value>,
    ) {
        let mut diagnostic = json!({"intent_id": owner, "code": code, "message": message, "source": source, "severity": severity});
        if let Some(upstream) = upstream {
            diagnostic["upstream"] = upstream.clone();
        }
        self.diagnostics.push(diagnostic);
    }
}

struct Import {
    declaration: Value,
    target: Option<String>,
    unresolved: String,
}

fn snapshot(sources: &BTreeMap<String, Vec<u8>>) -> Value {
    let files: Vec<_> = sources
        .iter()
        .map(|(path, bytes)| json!({"path": path, "sha256": sha256(bytes)}))
        .collect();
    json!({"fingerprint": digest(&json!({"files": files})), "files": files})
}

fn display_json(value: &Value) -> String {
    // Python json.dumps(sort_keys=True) uses spaces after separators and ASCII strings.
    let mut result = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for c in canonical(value).chars() {
        result.push(c);
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
        } else if matches!(c, ':' | ',') {
            result.push(' ');
        }
    }
    result
}

pub fn lower(project: &Path, binary: Option<&Path>) -> Result<Value> {
    lower_with_commit(project, binary, None)
}

pub fn lower_with_commit(
    project: &Path,
    binary: Option<&Path>,
    source_commit: Option<&str>,
) -> Result<Value> {
    let project = resolve(project)?;
    let root = project
        .parent()
        .ok_or_else(|| IntentError::new("invalid_allium", "Project has no directory"))?;
    let config_bytes = fs::read(&project)?;
    let config = util::parse_json(
        std::str::from_utf8(&config_bytes)
            .map_err(|error| IntentError::new("invalid_allium", error.to_string()))?,
    )?;
    check(
        exact_keys(
            &config,
            &["schema", "namespace", "files", "identities", "catalogs"],
        ) && config["schema"] == "intent-allium-project/1",
        "Expected intent-allium-project/1",
        "invalid_allium",
    )?;
    check(
        text(&config["namespace"])
            && strings(&config["files"], true)
            && strings(&config["catalogs"], false),
        "Namespace and source files required",
        "invalid_allium",
    )?;
    check(
        config["identities"]
            .as_object()
            .is_some_and(|m| m.iter().all(|(k, v)| !k.trim().is_empty() && text(v))),
        "Invalid identity mapping",
        "invalid_allium",
    )?;
    let (executable, producer) = tool(binary)?;
    let mut sources = BTreeMap::from([(
        project.file_name().unwrap().to_string_lossy().into_owned(),
        config_bytes,
    )]);
    let catalog_names: Vec<_> = a(&config["catalogs"])
        .iter()
        .map(|p| path_in_root(root, s(p)))
        .collect::<Result<_>>()?;
    for name in &catalog_names {
        sources.insert(name.clone(), fs::read(root.join(name))?);
    }
    let mut parsed = BTreeMap::<String, Value>::new();
    let mut imports = BTreeMap::<String, Vec<Import>>::new();
    let mut reports = BTreeMap::<String, Value>::new();
    {
        let frozen = TempDir::new("intent-allium-")?;
        let mut entries: Vec<_> = a(&config["files"])
            .iter()
            .map(|p| path_in_root(root, s(p)))
            .collect::<Result<_>>()?;
        entries.sort();
        let mut pending = VecDeque::from(entries);
        while let Some(path) = pending.pop_front() {
            if parsed.contains_key(&path) {
                continue;
            }
            check(
                path.ends_with(".allium"),
                "Allium source files must end in .allium",
                "invalid_allium",
            )?;
            let bytes = fs::read(root.join(&path))?;
            let destination = frozen.path().join(&path);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::write(&destination, &bytes)?;
            let source = std::str::from_utf8(&bytes)
                .map_err(|error| IntentError::new("allium_tool_error", error.to_string()))?;
            let output = parse_source(source)?;
            let module = &output["module"];
            check(
                module.is_object()
                    && module["declarations"].is_array()
                    && output["diagnostics"].is_array(),
                "Invalid Allium parse output",
                "allium_tool_error",
            )?;
            let mut uses = Vec::new();
            for declaration in a(&module["declarations"]) {
                let Some(use_declaration) = declaration.get("Use") else {
                    continue;
                };
                let target = literal(&use_declaration["path"])?;
                let candidate =
                    resolve(&root.join(Path::new(&path).parent().unwrap()).join(&target))?;
                let resolved = if !Path::new(&target).is_absolute()
                    && candidate.starts_with(root)
                    && candidate.is_file()
                    && candidate
                        .extension()
                        .is_some_and(|extension| extension == "allium")
                {
                    Some(
                        candidate
                            .strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .replace(std::path::MAIN_SEPARATOR, "/"),
                    )
                } else {
                    None
                };
                if let Some(resolved) = &resolved {
                    pending.push_back(resolved.clone());
                }
                uses.push(Import {
                    declaration: use_declaration.clone(),
                    target: resolved,
                    unresolved: target,
                });
            }
            imports.insert(path.clone(), uses);
            reports.insert(
                path.clone(),
                json!({"parse_diagnostics": output["diagnostics"]}),
            );
            parsed.insert(path.clone(), output);
            sources.insert(path, bytes);
        }
        let paths: Vec<_> = parsed.keys().cloned().collect();
        for command in ["check", "analyse"] {
            let args = std::iter::once(command.to_string())
                .chain(paths.iter().cloned())
                .collect::<Vec<_>>();
            let output = documents(&run(&executable, &args, Some(frozen.path()))?.stdout)?;
            let names: BTreeSet<_> = output
                .iter()
                .filter_map(|r| r["spec_file"].as_str())
                .collect();
            check(
                output.len() == parsed.len()
                    && names == parsed.keys().map(String::as_str).collect(),
                "Incomplete upstream report set",
                "allium_tool_error",
            )?;
            for report in output {
                check(
                    report["diagnostics"].is_array() && report["findings"].is_array(),
                    "Invalid upstream analysis report",
                    "allium_tool_error",
                )?;
                let name = s(&report["spec_file"]).to_string();
                reports.get_mut(&name).unwrap()[command] = report;
            }
        }
        for path in paths {
            let plan = documents(
                &run(
                    &executable,
                    &["plan".into(), path.clone()],
                    Some(frozen.path()),
                )?
                .stdout,
            )?;
            check(
                plan.len() == 1 && plan[0]["obligations"].is_array(),
                "Invalid Allium plan output",
                "allium_tool_error",
            )?;
            reports.get_mut(&path).unwrap()["plan"] = plan[0].clone();
        }
    }
    let mut state = Lowering {
        config: &config,
        sources: &sources,
        commit: source_commit,
        definitions: vec![],
        edges: BTreeMap::new(),
        diagnostics: vec![],
        selected: BTreeSet::new(),
    };
    let mut modules = BTreeMap::new();
    let mut declarations = BTreeMap::<String, Vec<usize>>::new();
    let mut complete = true;
    for (path, parsed_result) in &parsed {
        let ast = &parsed_result["module"];
        let mut header = ast.clone();
        header.as_object_mut().unwrap().remove("declarations");
        let index = state.definition(
            path,
            "Module",
            "module",
            path,
            &header,
            &ast["span"],
            &ast["version"],
        )?;
        state.definitions[index]["body"]["dependency_strategy"] =
            json!("conservative-import-component/1");
        let mut tools = producer.clone();
        tools.as_object_mut().unwrap().extend(json!({"reports": reports[path], "reports_provenance": "derived", "implementation_verified": false,
            "parser": {"name": "allium-parser", "version": env!("INTENT_ALLIUM_PARSER_VERSION"), "method": "in-process",
                "source_revision": env!("INTENT_ALLIUM_PARSER_REVISION"), "source_fingerprint": env!("INTENT_ALLIUM_VENDOR_SHA256")}}).as_object().unwrap().clone());
        state.definitions[index]["source"]["allium_tools"] = tools;
        modules.insert(path.clone(), index);
        let module = state.definitions[index].clone();
        let mut indices = Vec::new();
        let mut counts = BTreeMap::<String, usize>::new();
        for declaration in a(&ast["declarations"]) {
            check(
                declaration.as_object().is_some_and(|m| m.len() == 1),
                "Invalid upstream declaration",
                "allium_tool_error",
            )?;
            let (tag, value) = declaration.as_object().unwrap().iter().next().unwrap();
            let category = if tag == "Block" {
                s(&value["kind"])
            } else {
                tag
            };
            let kind = kind(tag, category);
            let name = if tag == "Use" {
                literal(&value["path"])?
            } else {
                s(&value["name"]["name"]).to_string()
            };
            let count = counts.entry(category.to_string()).or_default();
            let mut selector = format!(
                "{category}:{}",
                if name.is_empty() {
                    count.to_string()
                } else {
                    name.clone()
                }
            );
            *count += 1;
            if indices
                .iter()
                .any(|i: &usize| state.definitions[*i]["source"]["selector"] == selector)
            {
                selector.push_str(&format!(":duplicate:{count}"));
                state.issue(
                    s(&module["id"]),
                    "allium_duplicate_declaration",
                    &format!(
                        "Duplicate Allium declaration {}",
                        if name.is_empty() { "None" } else { &name }
                    ),
                    &module["source"],
                    "conflicting",
                    None,
                );
            }
            let index = state.definition(
                path,
                &selector,
                kind,
                if name.is_empty() { category } else { &name },
                declaration,
                &value["span"],
                &ast["version"],
            )?;
            let definition = state.definitions[index].clone();
            indices.push(index);
            state.edge(s(&definition["id"]), s(&module["id"]), "depends-on", true);
            state.edge(s(&module["id"]), s(&definition["id"]), "depends-on", true);
            if kind == "declaration" {
                complete = false;
                state.issue(
                    s(&definition["id"]),
                    "unsupported_allium_declaration",
                    &format!("Preserved unsupported declaration {tag}"),
                    &definition["source"],
                    "unresolved",
                    None,
                );
            }
            if kind == "deferred" {
                complete = false;
                let target = format!(
                    "allium:deferred:{}",
                    digest(&normalize_ast(value, &mut Map::new(), ""))
                );
                state.edge(s(&definition["id"]), &target, "depends-on", true);
                state.issue(
                    s(&definition["id"]),
                    "allium_deferred",
                    "Deferred behavior requires its specification",
                    &definition["source"],
                    "unresolved",
                    None,
                );
            }
        }
        declarations.insert(path.clone(), indices);
        let mut seen = BTreeSet::new();
        for command in ["check", "analyse"] {
            let report = &reports[path][command];
            for diagnostic in a(&report["diagnostics"]) {
                if diagnostic["severity"] == "info" || !seen.insert(digest(diagnostic)) {
                    continue;
                }
                let location = &diagnostic["location"];
                let mut source = json!({"file": path, "line": location.get("line").unwrap_or(&json!(1)), "column": location.get("col").unwrap_or(&json!(1))});
                if let Some(commit) = source_commit.filter(|c| !c.is_empty()) {
                    source["commit"] = json!(commit);
                }
                let code = diagnostic["code"]
                    .as_str()
                    .filter(|c| !c.is_empty())
                    .unwrap_or("allium.diagnostic");
                state.issue(
                    s(&module["id"]),
                    code,
                    s(&diagnostic["message"]),
                    &source,
                    if diagnostic["severity"] == "error" {
                        "conflicting"
                    } else {
                        "unresolved"
                    },
                    Some(diagnostic),
                );
            }
            for finding in a(&report["findings"]) {
                if seen.insert(digest(finding)) {
                    let message = finding["summary"]
                        .as_str()
                        .filter(|m| !m.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| display_json(finding));
                    state.issue(
                        s(&module["id"]),
                        &format!(
                            "allium.finding.{}",
                            finding["type"].as_str().unwrap_or("unknown")
                        ),
                        &message,
                        &module["source"],
                        "unresolved",
                        Some(finding),
                    );
                }
            }
        }
        if a(&parsed_result["diagnostics"])
            .iter()
            .any(|d| d["severity"] == "Error")
        {
            complete = false;
            state.issue(
                s(&module["id"]),
                "allium_parse_error",
                "Allium returned a partial syntax tree; inspect parser diagnostics",
                &module["source"],
                "conflicting",
                None,
            );
        }
    }
    for (path, uses) in &imports {
        for import in uses {
            let index = declarations[path]
                .iter()
                .find(|index| {
                    state.definitions[**index]["kind"] == "import"
                        && state.definitions[**index]["source"]["byte_start"]
                            == import.declaration["span"]["start"]
                })
                .ok_or_else(|| {
                    IntentError::new("allium_tool_error", "Missing import declaration")
                })?;
            let definition = state.definitions[*index].clone();
            if let Some(target) = &import.target {
                let target_id = s(&state.definitions[modules[target]]["id"]).to_string();
                let from_id = s(&state.definitions[modules[path]]["id"]).to_string();
                state.edge(s(&definition["id"]), &target_id, "depends-on", true);
                state.edge(&target_id, &from_id, "depends-on", true);
            } else {
                complete = false;
                let target = format!(
                    "allium:unresolved-import:{}",
                    digest(&json!({"from": path, "path": import.unresolved}))
                );
                state.edge(s(&definition["id"]), &target, "depends-on", true);
                state.issue(
                    s(&definition["id"]),
                    "allium_unresolved_import",
                    &format!(
                        "Import is unavailable inside this snapshot: {}",
                        import.unresolved
                    ),
                    &definition["source"],
                    "unresolved",
                    None,
                );
            }
        }
    }
    let unused: Vec<_> = config["identities"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|key| !state.selected.contains(*key))
        .cloned()
        .collect();
    if !unused.is_empty() {
        check(
            !complete,
            format!(
                "Identity map contains unknown selectors: {}",
                unused.join(", ")
            ),
            "invalid_allium",
        )?;
        let module = state.definitions[*modules.values().next().unwrap()].clone();
        state.issue(
            s(&module["id"]),
            "allium_unrecovered_identity",
            &format!(
                "Incomplete input did not recover mapped selectors: {}",
                unused.join(", ")
            ),
            &module["source"],
            "unresolved",
            None,
        );
    }
    check(
        state
            .definitions
            .iter()
            .map(|d| s(&d["id"]))
            .collect::<BTreeSet<_>>()
            .len()
            == state.definitions.len(),
        "Logical identities must be unique",
        "invalid_allium",
    )?;
    let mut module = json!({"schema": frontend::SCHEMA, "producer": {"name": "intent-allium-adapter", "version": ADAPTER_VERSION},
        "snapshot": snapshot(&sources), "definitions": state.definitions, "relationships": state.edges.values().collect::<Vec<_>>(),
        "diagnostics": state.diagnostics, "references_complete": complete});
    if !catalog_names.is_empty() {
        let mut graph = frontend::to_linked(&module)?;
        let initial_diagnostics = a(&graph["diagnostics"]).len();
        let frozen = TempDir::new("intent-allium-catalog-")?;
        let paths: Vec<_> = catalog_names
            .iter()
            .map(|name| frozen.path().join(name))
            .collect();
        for (name, path) in catalog_names.iter().zip(&paths) {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, &sources[name])?;
        }
        catalog::attach(&mut graph, &paths)?;
        let known: BTreeSet<_> = state
            .definitions
            .iter()
            .map(|d| s(&d["id"]).to_string())
            .collect();
        let nodes: BTreeMap<_, _> = a(&graph["nodes"])
            .iter()
            .map(|n| (s(&n["id"]), n))
            .collect();
        for node in a(&graph["nodes"]) {
            if known.contains(s(&node["id"])) {
                continue;
            }
            let mut location = node["source"].clone();
            location["file"] = json!(Path::new(s(&location["file"]))
                .strip_prefix(frozen.path())
                .map_err(|_| IntentError::new(
                    "invalid_catalog",
                    "Catalog source escaped snapshot"
                ))?
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/"));
            if let Some(commit) = source_commit.filter(|c| !c.is_empty()) {
                location["commit"] = json!(commit);
            }
            state.definitions.push(json!({"id": node["id"], "kind": node["kind"], "name": node["name"], "profile": frontend::CATALOG,
                "body": linked::authored_body(node)?, "source": location, "obligation": false}));
        }
        for edge in a(&graph["edges"]) {
            state.edge(
                s(&edge["from"]),
                s(&edge["to"]),
                s(&edge["relation"]),
                a(&nodes[s(&edge["from"])]["dependencies"]).contains(&edge["to"]),
            );
        }
        for diagnostic in &a(&graph["diagnostics"])[initial_diagnostics..] {
            let mut diagnostic = diagnostic.clone();
            diagnostic["source"]["file"] = json!(Path::new(s(&diagnostic["source"]["file"]))
                .strip_prefix(frozen.path())
                .map_err(|_| IntentError::new(
                    "invalid_catalog",
                    "Catalog diagnostic escaped snapshot"
                ))?
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/"));
            state.diagnostics.push(diagnostic);
        }
    }
    state
        .definitions
        .sort_by(|a, b| s(&a["id"]).cmp(s(&b["id"])));
    state.diagnostics.sort_by(|a, b| {
        (s(&a["intent_id"]), s(&a["code"]), s(&a["message"])).cmp(&(
            s(&b["intent_id"]),
            s(&b["code"]),
            s(&b["message"]),
        ))
    });
    module["definitions"] = json!(state.definitions);
    module["relationships"] = json!(state.edges.values().collect::<Vec<_>>());
    module["diagnostics"] = json!(state.diagnostics);
    for (path, bytes) in &sources {
        check(
            fs::read(root.join(path))? == *bytes,
            "Source files changed during Allium export; retry from a stable snapshot",
            "invalid_allium",
        )?;
    }
    check(
        sha256(&fs::read(&executable)?) == producer["binary_sha256"],
        "Allium executable changed during export",
        "allium_tool_error",
    )?;
    frontend::validate(&module)?;
    Ok(module)
}

pub fn protected_paths(project: &Path, module: &Value) -> Result<BTreeSet<PathBuf>> {
    let project = resolve(project)?;
    let root = project.parent().unwrap_or_else(|| Path::new("/"));
    a(&module["snapshot"]["files"])
        .iter()
        .map(|file| resolve(&root.join(s(&file["path"]))))
        .collect()
}

pub fn lower_commit(
    repository: &Path,
    revision: &str,
    project: &str,
    binary: Option<&Path>,
) -> Result<Value> {
    check(
        crate::git_registry::relative(project),
        "Committed project path must be repository relative",
        "invalid_allium",
    )?;
    let snapshot = crate::git_registry::snapshot(repository, revision)?;
    lower_with_commit(
        &snapshot.path().join(project),
        binary,
        Some(&snapshot.source),
    )
}
