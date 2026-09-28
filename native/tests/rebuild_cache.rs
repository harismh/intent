//! Source: ImmutableQuestionFocusedQueries plus the current RETRIEVAL_SPEC cache wire.
//! The ordinary loop-read boundary must consume the cache; a separate core-only cache is insufficient.
//! Tool-call instrumentation proves CLI work reuse. Absence of in-process parser/graph
//! revalidation requires independent implementation review, not a fabricated timing assertion.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn prepare(f: &Fixture, audit: &Fixture) -> (Value, PathBuf, PathBuf) {
    f.copy_billing();
    let log = audit.root.join("non-version-invocations");
    let real = Fixture::home().join(".tools/allium/bin/allium");
    assert!(
        real.is_file(),
        "Pinned official Allium executable is a test prerequisite"
    );
    // The literal paths are controlled temporary/root fixture paths, not shell input from a subject.
    let shell_quote = |path: &Path| format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"));
    let wrapper=audit.write("bin/official-allium-forwarder",&format!("#!/bin/sh\nif [ \"$1\" != \"--version\" ]; then printf '%s\\n' \"$1\" >> {}; fi\nexec {} \"$@\"\n",shell_quote(&log),shell_quote(&real)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Controlled test-only instrumentation delegates to the actual pinned CLI.
    // Bind its distinct bytes explicitly; production overrides require the same
    // patch/source receipt rather than relying on a matching version string.
    let mut receipt: Value = serde_json::from_slice(&std::fs::read(Fixture::home().join(".tools/allium/installation.json")).unwrap()).unwrap();
    receipt["sha256"] = json!(intent_harness::util::sha256(&std::fs::read(&wrapper).unwrap()));
    receipt["test_instrumentation"] = json!({"delegates_to":real,"purpose":"count CLI calls for cache reuse"});
    audit.json("installation.json", &receipt);
    let request = f.cli(
        &strings(&[
            "loop-prepare",
            "--root",
            f.root.to_str().unwrap(),
            "--goal",
            "Read selected billing behavior",
            "--slug",
            "cached-billing",
            "--focus",
            "billing.issue",
            "--target",
            "python",
            "--phase",
            "propagate",
            "--context-format",
            "compact",
            "--max-bytes",
            "4096",
            "--allium",
            wrapper.to_str().unwrap(),
        ]),
        0,
    );
    assert_eq!(request["context"]["schema"], "intent-agent-context/3");
    let id = request["cache"]["id"]
        .as_str()
        .expect("ordinary preparation must return its immutable cache identity");
    assert_eq!(id.len(), 64);
    assert_eq!(request["cache"]["manifest"], format!("contexts/{id}.json"));
    assert!(
        log.is_file(),
        "Positive control must observe real official Allium work while preparing"
    );
    let request_path = f.json(".test-control/cached-request.json", &request);
    (request, request_path, wrapper)
}
fn read(
    f: &Fixture,
    request: &Path,
    wrapper: &Path,
    resource: &str,
    cursor: Option<&str>,
    budget: usize,
) -> std::process::Output {
    let mut args = strings(&[
        "loop-read",
        "--root",
        f.root.to_str().unwrap(),
        "--request",
        request.to_str().unwrap(),
        "--resource",
        resource,
        "--allium",
        wrapper.to_str().unwrap(),
        "--max-bytes",
        &budget.to_string(),
    ]);
    if let Some(cursor) = cursor {
        args.extend(strings(&["--cursor", cursor]));
    }
    f.raw(&args)
}
fn page(
    f: &Fixture,
    request: &Path,
    wrapper: &Path,
    resource: &str,
    cursor: Option<&str>,
    budget: usize,
) -> Value {
    let out = read(f, request, wrapper, resource, cursor, budget);
    assert!(
        out.status.success(),
        "loop-read {resource}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.len() <= budget,
        "Entire serialized page has {} bytes, bound {budget}",
        out.stdout.len()
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn rows(f: &Fixture, request: &Path, wrapper: &Path, resource: &str) -> Vec<Value> {
    let mut cursor = None::<String>;
    let mut result = Vec::new();
    for _ in 0..1000 {
        let p = page(f, request, wrapper, resource, cursor.as_deref(), 2048);
        let items = p["items"].as_array().unwrap();
        result.extend(items.iter().cloned());
        match p["next_cursor"].as_str() {
            Some(next) => {
                assert!(!items.is_empty(), "A nonterminal page must advance");
                assert_ne!(cursor.as_deref(), Some(next));
                cursor = Some(next.to_owned());
            }
            None => {
                assert_eq!(result.len() as u64, p["total"].as_u64().unwrap());
                return result;
            }
        }
    }
    panic!("Finite selected list did not terminate");
}
fn reject_read(out: std::process::Output) {
    assert!(
        !out.status.success(),
        "Corrupt/stale/out-of-scope cache was served successfully"
    );
    assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked at"));
    let error: Value =
        serde_json::from_slice(&out.stderr).expect("cache rejection must be structured");
    assert!(!error["error"]["code"].as_str().unwrap_or("").is_empty());
    assert!(!error["error"]["message"].as_str().unwrap_or("").is_empty());
}

#[test]
fn ordinary_cached_pages_are_exact_scoped_bounded_and_do_not_reinvoke_allium_lowering() {
    let f = Fixture::new("cached-read");
    let audit = Fixture::new("cache-audit");
    let (_request, request_path, wrapper) = prepare(&f, &audit);
    let full = f.cli(
        &strings(&[
            "loop-prepare",
            "--root",
            f.root.to_str().unwrap(),
            "--goal",
            "Read selected billing behavior",
            "--slug",
            "uncached-billing",
            "--focus",
            "billing.issue",
            "--target",
            "python",
            "--phase",
            "propagate",
            "--context-format",
            "full",
            "--allium",
            wrapper.to_str().unwrap(),
        ]),
        0,
    );
    let calls = std::fs::read(audit.root.join("non-version-invocations")).unwrap();
    assert!(!calls.is_empty());
    let scope = rows(&f, &request_path, &wrapper, "scope");
    assert!(scope.contains(&json!("billing.issue")));
    assert!(!scope.contains(&json!("telemetry.record")));
    assert_eq!(
        json!(scope),
        full["context"]["scope"],
        "Cached delivery preserves the complete uncached selection"
    );
    for resource in ["edges", "frontier"] {
        assert_eq!(
            json!(rows(&f, &request_path, &wrapper, resource)),
            full["context"]["graph"][resource],
            "Cached {resource} must not silently drop selected relationships"
        );
    }
    let index = rows(&f, &request_path, &wrapper, "index");
    let delivered_ids: std::collections::BTreeSet<_> = index
        .iter()
        .map(|item| item["ref"].as_str().unwrap())
        .collect();
    let expected_ids: std::collections::BTreeSet<_> = full["context"]["graph"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        index.len(),
        delivered_ids.len(),
        "No duplicate delivered nodes"
    );
    assert_eq!(
        delivered_ids, expected_ids,
        "Index preserves every selected node, not its own asserted total alone"
    );
    let selected = index
        .iter()
        .find(|row| row["kind"] == "definition" && row["intent_id"] == "billing.issue")
        .or_else(|| {
            index.iter().find(|row| {
                row["kind"] == "definition" && row.to_string().contains("billing.issue")
            })
        })
        .expect("selected billing definition must be in resource index");
    let node_id = selected["ref"].as_str().unwrap();
    let mut cursor = None::<String>;
    let mut text = String::new();
    let mut terminal = false;
    for _ in 0..1000 {
        let p = page(
            &f,
            &request_path,
            &wrapper,
            &format!("node:{node_id}"),
            cursor.as_deref(),
            2048,
        );
        text.push_str(p["text"].as_str().unwrap());
        match p["next_cursor"].as_str() {
            Some(next) => {
                assert!(!p["text"].as_str().unwrap().is_empty());
                assert_ne!(
                    cursor.as_deref(),
                    Some(next),
                    "Nonterminal node cursor must advance"
                );
                cursor = Some(next.to_owned());
            }
            None => {
                terminal = true;
                break;
            }
        }
    }
    assert!(
        terminal,
        "Finite selected node delivery must terminate within the fixture bound"
    );
    let reconstructed: Value =
        serde_json::from_str(&text).expect("all exact node chunks must form the complete node");
    let graph = f.cli(
        &strings(&[
            "graph",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
        ]),
        0,
    );
    let expected = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["id"] == node_id)
        .unwrap();
    assert_eq!(
        &reconstructed, expected,
        "Cache delivery must preserve the complete public graph node"
    );
    let outside = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| {
            node["kind"] == "definition" && node["data"]["intent_id"] == "telemetry.record"
        })
        .unwrap();
    reject_read(read(
        &f,
        &request_path,
        &wrapper,
        &format!("node:{}", outside["id"].as_str().unwrap()),
        None,
        2048,
    ));
    let first = read(&f, &request_path, &wrapper, "scope", None, 2048);
    let second = read(&f, &request_path, &wrapper, "scope", None, 2048);
    assert_eq!(
        first.stdout, second.stdout,
        "Identical immutable queries repeat byte-for-byte"
    );
    assert_eq!(std::fs::read(audit.root.join("non-version-invocations")).unwrap(),calls,
        "Repeated indexed reads must reuse the validated snapshot; only version identity checks may invoke Allium");
    reject_read(read(&f, &request_path, &wrapper, "scope", None, 1));
}

#[test]
fn ordinary_cache_rejects_body_manifest_and_current_input_tampering() {
    let f = Fixture::new("cache-corruption");
    let audit = Fixture::new("cache-corruption-audit");
    let (request, request_path, wrapper) = prepare(&f, &audit);
    let manifest_path = f
        .root
        .join(".intent/cache")
        .join(request["cache"]["manifest"].as_str().unwrap());
    let original_manifest =
        std::fs::read(&manifest_path).expect("documented immutable manifest exists");
    let mut manifest: Value = serde_json::from_slice(&original_manifest).unwrap();
    let (node_id, reference) = manifest["nodes"]
        .as_object()
        .unwrap()
        .iter()
        .next()
        .expect("selected node body");
    let resource = format!("node:{node_id}");
    let body_path = f
        .root
        .join(".intent/cache/bodies")
        .join(format!("{}.json", reference["digest"].as_str().unwrap()));
    let body = std::fs::read(&body_path).unwrap();
    std::fs::write(&body_path, b"{\"substituted\":true}").unwrap();
    reject_read(read(&f, &request_path, &wrapper, &resource, None, 4096));
    std::fs::write(&body_path, &body).unwrap(); // Explicitly reset our fixture between independent corruptions.
    assert!(read(&f, &request_path, &wrapper, &resource, None, 4096)
        .status
        .success());
    manifest["resources"]["scope"]["digest"] = json!("0".repeat(64));
    std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    reject_read(read(&f, &request_path, &wrapper, "scope", None, 4096));
    std::fs::write(&manifest_path, &original_manifest).unwrap();
    let source = f.root.join("specs/shared/money.allium");
    let original_source = std::fs::read_to_string(&source).unwrap();
    std::fs::write(
        &source,
        format!("{original_source}\n-- Changed reading provenance only.\n"),
    )
    .unwrap();
    reject_read(read(&f, &request_path, &wrapper, "scope", None, 4096));
    std::fs::write(&source, original_source).unwrap();
    assert!(read(&f, &request_path, &wrapper, "scope", None, 4096)
        .status
        .success());
    std::fs::remove_file(&manifest_path).unwrap();
    let calls = std::fs::read(audit.root.join("non-version-invocations")).unwrap();
    reject_read(read(&f, &request_path, &wrapper, "scope", None, 4096));
    assert_eq!(
        std::fs::read(audit.root.join("non-version-invocations")).unwrap(),
        calls,
        "Missing immutable cache needs new preparation, not a silent live rebuild"
    );
}
