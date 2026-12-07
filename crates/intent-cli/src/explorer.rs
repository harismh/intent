use intent_allium::analyze_workspace;
use intent_model::{
    AdapterKind, DeclarationKind, IntentError, LinkRole, MeaningStatus, ObligationOrigin,
    ObservationState, RecordEnvelope, RecordPayload, Result, ReviewState, SupportState,
    TestBaselineData, WorkspaceConfig,
};
use intent_runtime::{assess_workspace, git_adopt};
use intent_store::Store;
use intent_store::config::load_config;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};

const INDEX_HTML: &str = include_str!("../assets/explorer/index.html");
const APP_JS: &str = include_str!("../assets/explorer/app.js");
const APP_CSS: &str = include_str!("../assets/explorer/app.css");

#[derive(Clone, Debug, Default)]
pub struct ExplorerOptions {
    pub port: u16,
    pub no_open: bool,
    pub editor: Option<String>,
    pub editor_args: Vec<String>,
}

#[derive(Serialize)]
struct ExplorerLink {
    path: String,
    line: u32,
    exists: bool,
}

#[derive(Serialize)]
struct ExplorerCheck {
    id: String,
    covers: Vec<String>,
    links: Vec<ExplorerLink>,
    cases: Vec<String>,
}

#[derive(Serialize)]
struct ExplorerSupportRef {
    obligation: String,
    origin: &'static str,
}

#[derive(Serialize)]
struct ExplorerSupportObs {
    outcome: &'static str,
    currentness: &'static str,
}

#[derive(Serialize)]
struct ExplorerSupportRow {
    reference: ExplorerSupportRef,
    mapping: &'static str,
    review: &'static str,
    observation: Option<ExplorerSupportObs>,
    passing: bool,
}

#[derive(Serialize)]
struct ExplorerBinding {
    target_id: String,
    symbol: String,
    implementation_links: Vec<ExplorerLink>,
    checks: Vec<ExplorerCheck>,
    support: Vec<ExplorerSupportRow>,
    evidence: &'static str,
    freshness: &'static str,
}

#[derive(Serialize)]
struct ExplorerSpecSource {
    path: String,
    line: u32,
}

#[derive(Serialize)]
struct ExplorerSpecNode {
    id: String,
    locator: String,
    name: String,
    kind: &'static str,
    behavioral: bool,
    meaning: &'static str,
    source: ExplorerSpecSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    excerpt: Option<String>,
    bindings: Vec<ExplorerBinding>,
}

#[derive(Serialize)]
struct ExplorerTargetFile {
    path: String,
    role: &'static str,
    exists: bool,
}

#[derive(Serialize)]
struct ExplorerTarget {
    id: String,
    adapter: AdapterKind,
    files: Vec<ExplorerTargetFile>,
}

/// Builds the `intent-explorer/1` model JSON matching `assets/explorer/app.js`
/// and returns `(model_json, allowlisted_relative_paths)`.
pub fn build_explorer_model(root: &Path) -> Result<(serde_json::Value, BTreeSet<String>)> {
    let config = load_config(root)?;
    let spec = analyze_workspace(root, &config)?;

    let (records, store_head) = if Store::is_initialized(root) {
        let store = Store::open(root)?;
        (store.current_records()?, store.head().cloned())
    } else {
        (Vec::new(), None)
    };

    let accepted = read_accepted_if_git(root, &config)?;
    let assessment = assess_workspace(
        root,
        &config,
        &spec,
        &records,
        store_head.as_ref(),
        accepted.as_ref(),
    )?;

    let mut allowlist = BTreeSet::new();
    for file in spec.files.keys() {
        allowlist.insert(file.clone());
    }

    let mut file_cache: BTreeMap<String, String> = BTreeMap::new();
    for file in spec.files.keys() {
        if let Ok(content) = fs::read_to_string(root.join(file)) {
            file_cache.insert(file.clone(), content);
        }
    }

    // Index active baselines by target.
    let mut baselines_by_target: BTreeMap<String, Vec<&TestBaselineData>> = BTreeMap::new();
    for rec in &records {
        if let (Some(target), RecordPayload::TestBaseline(tb)) =
            (&rec.content.target, &rec.content.payload)
        {
            baselines_by_target
                .entry(target.as_str().to_string())
                .or_default()
                .push(tb);
            for path in tb.test_files.keys().chain(tb.helper_files.keys()) {
                allowlist.insert(path.clone());
            }
        }
    }

    // Build targets and populate allowlist.
    let mut targets_json = Vec::new();
    for (target_id, target_cfg) in &config.targets {
        let mut files = Vec::new();
        let mut seen_paths = BTreeSet::new();
        let entry_script = infer_runner_entry(target_cfg);

        for art in &target_cfg.artifacts {
            allowlist.insert(art.clone());
            if seen_paths.insert(art.clone()) {
                let role = if entry_script.as_deref() == Some(art.as_str()) {
                    "runner entry"
                } else {
                    "artifact"
                };
                files.push(ExplorerTargetFile {
                    path: art.clone(),
                    role,
                    exists: root.join(art).is_file(),
                });
            }
        }
        for link in &target_cfg.links {
            allowlist.insert(link.path.clone());
        }

        targets_json.push(ExplorerTarget {
            id: target_id.as_str().to_string(),
            adapter: target_cfg.adapter,
            files,
        });
    }

    // Index observations to distinguish failed vs passed stale details if needed.
    let mut latest_obs_by_key: BTreeMap<(String, String), &RecordEnvelope> = BTreeMap::new();
    for rec in &records {
        if let (Some(t), RecordPayload::TestObservation(_)) =
            (&rec.content.target, &rec.content.payload)
        {
            latest_obs_by_key.insert((rec.content.subject.as_str().to_string(), t.as_str().to_string()), rec);
        }
    }

    let mut spec_nodes = Vec::new();
    for decl in spec.declarations.values() {
        let mut bindings = Vec::new();
        for (target_id, target_cfg) in &config.targets {
            let tid = target_id.as_str();
            let has_explicit_binding = target_cfg.bindings.contains_key(&decl.id);
            let has_links = target_cfg.links.iter().any(|l| l.subject == decl.id);
            let matching_rows: Vec<_> = assessment
                .rows
                .iter()
                .filter(|r| r.subject == decl.id && r.target == *target_id)
                .collect();

            if !has_explicit_binding && !has_links && matching_rows.is_empty() {
                continue;
            }

            let symbol = target_cfg
                .bindings
                .get(&decl.id)
                .cloned()
                .unwrap_or_else(|| decl.name.clone());

            let implementation_links: Vec<ExplorerLink> = target_cfg
                .links
                .iter()
                .filter(|l| l.role == LinkRole::Implementation && l.subject == decl.id)
                .map(|l| ExplorerLink {
                    path: l.path.clone(),
                    line: l.line,
                    exists: root.join(&l.path).is_file(),
                })
                .collect();

            let mut checks: Vec<ExplorerCheck> = Vec::new();
            let mut case_covers: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut baseline_test_files: BTreeSet<String> = BTreeSet::new();

            if let Some(tbs) = baselines_by_target.get(tid) {
                for tb in tbs {
                    if tb.subject_closures.contains_key(&decl.id)
                        || tb.mappings.iter().any(|m| m.subject == decl.id)
                    {
                        for tf in tb.test_files.keys() {
                            baseline_test_files.insert(tf.clone());
                        }
                        for m in &tb.mappings {
                            if m.subject == decl.id {
                                let entry = case_covers
                                    .entry(m.case.as_str().to_string())
                                    .or_default();
                                let ob_str = m.obligation.as_str().to_string();
                                if !entry.contains(&ob_str) {
                                    entry.push(ob_str);
                                }
                            }
                        }
                    }
                }
            }

            for (case_id, covers) in &case_covers {
                let mut links: Vec<ExplorerLink> = target_cfg
                    .links
                    .iter()
                    .filter(|l| {
                        l.role == LinkRole::Test
                            && l.subject == decl.id
                            && (l.case.as_ref().map(|c| c.as_str()) == Some(case_id.as_str())
                                || l.case.is_none())
                    })
                    .map(|l| ExplorerLink {
                        path: l.path.clone(),
                        line: l.line,
                        exists: root.join(&l.path).is_file(),
                    })
                    .collect();
                if links.is_empty() {
                    for tf in &baseline_test_files {
                        links.push(ExplorerLink {
                            path: tf.clone(),
                            line: 1,
                            exists: root.join(tf).is_file(),
                        });
                    }
                }
                checks.push(ExplorerCheck {
                    id: case_id.clone(),
                    covers: covers.clone(),
                    links,
                    cases: vec![case_id.clone()],
                });
            }

            if checks.is_empty() {
                let mut by_case: BTreeMap<String, Vec<ExplorerLink>> = BTreeMap::new();
                for l in target_cfg
                    .links
                    .iter()
                    .filter(|l| l.role == LinkRole::Test && l.subject == decl.id)
                {
                    let key = l
                        .case
                        .as_ref()
                        .map(|c| c.as_str().to_string())
                        .unwrap_or_else(|| symbol.clone());
                    by_case.entry(key).or_default().push(ExplorerLink {
                        path: l.path.clone(),
                        line: l.line,
                        exists: root.join(&l.path).is_file(),
                    });
                }
                for (cid, links) in by_case {
                    checks.push(ExplorerCheck {
                        id: cid.clone(),
                        covers: Vec::new(),
                        links,
                        cases: vec![cid],
                    });
                }
            }

            let support: Vec<ExplorerSupportRow> = matching_rows
                .iter()
                .map(|row| {
                    let origin = match row.origin {
                        ObligationOrigin::AlliumPlan => "allium-plan",
                        ObligationOrigin::DeclarationReview => "declaration-review",
                    };
                    let mapping = match row.mapping {
                        SupportState::Proposed => "proposed",
                        SupportState::Stale => "stale",
                        SupportState::Missing => "missing",
                    };
                    let review = match row.review {
                        ReviewState::Approved => "approved",
                        ReviewState::Stale => "stale",
                        ReviewState::Adverse => "adverse",
                        ReviewState::Missing => "missing",
                    };
                    let observation = match row.observation {
                        ObservationState::Missing => None,
                        ObservationState::Passed => Some(ExplorerSupportObs {
                            outcome: "passed",
                            currentness: "current",
                        }),
                        ObservationState::Failed => Some(ExplorerSupportObs {
                            outcome: "failed",
                            currentness: "current",
                        }),
                        ObservationState::Stale => Some(ExplorerSupportObs {
                            outcome: "passed",
                            currentness: "stale",
                        }),
                        ObservationState::Unverified => Some(ExplorerSupportObs {
                            outcome: "unverified",
                            currentness: "current",
                        }),
                    };
                    ExplorerSupportRow {
                        reference: ExplorerSupportRef {
                            obligation: row.obligation.as_str().to_string(),
                            origin,
                        },
                        mapping,
                        review,
                        observation,
                        passing: row.passing,
                    }
                })
                .collect();

            let (evidence, freshness) = if support.is_empty() {
                ("none", "not-applicable")
            } else if support.iter().all(|s| s.passing) {
                ("passing-tests", "current")
            } else if support
                .iter()
                .any(|s| s.observation.as_ref().is_some_and(|o| o.outcome == "failed"))
            {
                ("failing", "current")
            } else if support
                .iter()
                .any(|s| s.observation.as_ref().is_some_and(|o| o.currentness == "stale"))
            {
                ("passing-tests", "stale")
            } else {
                ("none", "not-applicable")
            };

            bindings.push(ExplorerBinding {
                target_id: tid.to_string(),
                symbol,
                implementation_links,
                checks,
                support,
                evidence,
                freshness,
            });
        }

        let excerpt = file_cache.get(&decl.source.file).and_then(|src| {
            let start = decl.source.byte_start.min(src.len());
            let end = decl.source.byte_end.min(src.len());
            if start < end {
                src.get(start..end).map(|s| s.to_string())
            } else {
                None
            }
        });

        spec_nodes.push(ExplorerSpecNode {
            id: decl.id.as_str().to_string(),
            locator: decl.locator.clone(),
            name: decl.name.clone(),
            kind: explorer_kind(decl.kind),
            behavioral: decl.behavioral,
            meaning: match decl.meaning {
                MeaningStatus::Resolved => "resolved",
                MeaningStatus::Unresolved => "unresolved",
                MeaningStatus::Conflicting => "conflicting",
            },
            source: ExplorerSpecSource {
                path: decl.source.file.clone(),
                line: decl.source.line,
            },
            excerpt,
            bindings,
        });
    }

    let relationships: Vec<serde_json::Value> = assessment
        .selections
        .iter()
        .filter(|sel| !sel.relationships.is_empty())
        .map(|sel| {
            let current = sel
                .selected
                .as_ref()
                .is_some_and(|s| spec.declarations.contains_key(s));
            serde_json::json!({
                "rationale": sel.rationale,
                "current": current,
                "relationships": sel.relationships,
            })
        })
        .collect();

    let accepted_json = accepted.as_ref().map(|acc| {
        serde_json::json!({
            "state": "accepted",
            "revision": acc.revision,
            "source_commit": acc.source_commit,
            "kind": acc.kind,
            "adopted_at": acc.adopted_at,
            "adopted_by": acc.adopted_by,
            "reason": acc.reason,
        })
    });

    let model = serde_json::json!({
        "schema": "intent-explorer/1",
        "project": config.namespace,
        "fingerprint": spec.fingerprint,
        "assessment": {
            "schema": assessment.schema,
            "implementation_ready": assessment.implementation_ready,
            "adoption_ready": assessment.adoption_ready,
            "coverage": assessment.coverage,
            "blockers": assessment.blockers,
            "next_action": assessment.next_action,
            "accepted": accepted_json,
            "relationships": relationships,
        },
        "specs": spec_nodes,
        "relations": spec.relations,
        "targets": targets_json,
        "note": "Intent-explorer/1 renders authored Allium declarations, semantic edges, target bindings, and three-boundary support. Git adoption is tracked separately on the accepted ref.",
    });

    Ok((model, allowlist))
}

fn read_accepted_if_git(
    root: &Path,
    config: &WorkspaceConfig,
) -> Result<Option<intent_model::AcceptedBasis>> {
    let git_check = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--git-dir"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    match git_check {
        Ok(st) if st.success() => {
            Ok(git_adopt::read_accepted(root, &config.policy.accepted_ref)?.map(|(_, _, b)| b))
        }
        _ => Ok(None),
    }
}

fn infer_runner_entry(target: &intent_model::TargetConfig) -> Option<String> {
    for arg in target.command.iter().skip(1) {
        let candidate = if target.cwd == "." {
            arg.clone()
        } else {
            format!("{}/{}", target.cwd.trim_end_matches('/'), arg)
        };
        if target.artifacts.iter().any(|a| a == &candidate) {
            return Some(candidate);
        }
    }
    None
}

fn explorer_kind(kind: DeclarationKind) -> &'static str {
    match kind {
        DeclarationKind::Module => "module",
        DeclarationKind::Entity => "entity",
        DeclarationKind::ExternalEntity => "external_entity",
        DeclarationKind::Value => "value",
        DeclarationKind::Enum => "enum",
        DeclarationKind::Variant => "variant",
        DeclarationKind::Rule => "rule",
        DeclarationKind::Surface => "surface",
        DeclarationKind::Contract => "contract",
        DeclarationKind::Invariant => "invariant",
        DeclarationKind::Config => "config",
        DeclarationKind::Default => "default",
        DeclarationKind::Actor => "actor",
        DeclarationKind::Use => "use",
        DeclarationKind::Deferred => "deferred",
        DeclarationKind::OpenQuestion => "question",
    }
}

fn random_hex_token_24() -> Result<String> {
    let mut buf = [0u8; 24];
    let mut f = fs::File::open("/dev/urandom")?;
    f.read_exact(&mut buf)?;
    let mut hex = String::with_capacity(48);
    for b in buf {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(hex)
}

pub fn serve_explorer(root: &Path, options: ExplorerOptions) -> Result<()> {
    let (model, allowlist) = build_explorer_model(root)?;
    let token = random_hex_token_24()?;
    let data_payload = serde_json::to_vec(&serde_json::json!({
        "token": token,
        "model": model,
    }))?;

    let listener = TcpListener::bind(("127.0.0.1", options.port))?;
    let addr = listener.local_addr()?;
    let url = format!("http://127.0.0.1:{}", addr.port());
    println!("{url}");

    if !options.no_open {
        let _ = open_browser_url(&url);
    }

    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let _ = handle_connection(
            &mut stream,
            root,
            &token,
            &data_payload,
            &allowlist,
            &options,
        );
    }

    Ok(())
}

fn handle_connection(
    stream: &mut std::net::TcpStream,
    root: &Path,
    expected_token: &str,
    data_payload: &[u8],
    allowlist: &BTreeSet<String>,
    options: &ExplorerOptions,
) -> Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    let path = raw_target.split('?').next().unwrap_or("/");

    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = val.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }

    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => {
            write_http_response(stream, "200 OK", "text/html; charset=utf-8", INDEX_HTML.as_bytes())
        }
        ("GET", "/app.js") => write_http_response(
            stream,
            "200 OK",
            "application/javascript; charset=utf-8",
            APP_JS.as_bytes(),
        ),
        ("GET", "/app.css") => write_http_response(
            stream,
            "200 OK",
            "text/css; charset=utf-8",
            APP_CSS.as_bytes(),
        ),
        ("GET", "/data") => {
            write_http_response(stream, "200 OK", "application/json; charset=utf-8", data_payload)
        }
        ("POST", "/open") => {
            if content_length > 64 * 1024 {
                return write_json_error(stream, "400 Bad Request", "Request body too large");
            }
            let mut body = vec![0u8; content_length];
            reader.read_exact(&mut body)?;
            let parsed: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(_) => return write_json_error(stream, "400 Bad Request", "Invalid JSON body"),
            };
            let supplied_token = parsed.get("token").and_then(|v| v.as_str()).unwrap_or("");
            if !constant_time_eq(supplied_token.as_bytes(), expected_token.as_bytes()) {
                return write_json_error(stream, "403 Forbidden", "Invalid CSRF token");
            }
            let rel_path = parsed.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if !allowlist.contains(rel_path) {
                return write_json_error(
                    stream,
                    "403 Forbidden",
                    "Requested path is not in workspace allowlist",
                );
            }
            let line = parsed.get("line").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
            let full_path = root.join(rel_path);
            if !full_path.is_file() {
                return write_json_error(stream, "404 Not Found", "File does not exist on disk");
            }
            match open_in_editor(&full_path, line, options) {
                Ok(()) => write_http_response(
                    stream,
                    "200 OK",
                    "application/json; charset=utf-8",
                    br#"{"ok":true}"#,
                ),
                Err(e) => write_json_error(
                    stream,
                    "500 Internal Server Error",
                    &format!("Failed to launch editor: {e}"),
                ),
            }
        }
        _ => write_json_error(stream, "404 Not Found", "Not found"),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn write_json_error(stream: &mut std::net::TcpStream, status: &str, msg: &str) -> Result<()> {
    let body = serde_json::to_vec(&serde_json::json!({ "error": msg }))?;
    write_http_response(stream, status, "application/json; charset=utf-8", &body)
}

fn write_http_response(
    stream: &mut std::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

fn open_browser_url(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

fn open_in_editor(path: &Path, line: u32, options: &ExplorerOptions) -> std::result::Result<(), IntentError> {
    let path_str = path.to_string_lossy().to_string();
    if let Some(ref prog) = options.editor {
        let mut cmd = Command::new(prog);
        cmd.args(&options.editor_args);
        let prog_name = Path::new(prog)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if prog_name.contains("code") || prog_name.contains("cursor") {
            cmd.arg("--goto").arg(format!("{path_str}:{line}"));
        } else {
            cmd.arg(&path_str);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        return Ok(());
    }

    if let Ok(editor_env) = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")) {
        let trimmed = editor_env.trim();
        if !trimmed.is_empty() {
            let mut parts = trimmed.split_whitespace();
            if let Some(prog) = parts.next() {
                let mut cmd = Command::new(prog);
                cmd.args(parts).arg(&path_str);
                cmd.stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()?;
                return Ok(());
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&path_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        Command::new("xdg-open")
            .arg(&path_str)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
    }
    Ok(())
}
