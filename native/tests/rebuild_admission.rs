//! Source: ProtectedInputs, ImmutableAtomicHistory and typed exact record references.
mod rebuild_support;
use rebuild_support::{copy_tree, strings, Fixture};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, path: &Path, items: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            let key = path
                .strip_prefix(base)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            if kind.is_symlink() {
                items.insert(
                    format!("symlink:{key}"),
                    std::fs::read_link(&path)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec(),
                );
            } else if kind.is_dir() {
                items.insert(format!("dir:{key}"), vec![]);
                walk(base, &path, items);
            } else {
                items.insert(format!("file:{key}"), std::fs::read(&path).unwrap());
            }
        }
    }
    let mut items = BTreeMap::new();
    walk(root, root, &mut items);
    items
}
fn rejected_path(f: &Fixture, store: &Path, operation: &str, request: &Value) {
    let input = f.json("path-request.json", request);
    let out = f.raw(&strings(&[
        "core",
        operation,
        "--store",
        store.to_str().unwrap(),
        "--input",
        input.to_str().unwrap(),
    ]));
    assert!(!out.status.success(), "Protected control path was admitted");
    assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked at"));
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(!error["error"]["code"].as_str().unwrap_or("").is_empty());
    let message = error["error"]["message"]
        .as_str()
        .unwrap_or("")
        .to_lowercase();
    assert!(
        message.contains("control") || message.contains("protected"),
        "Explain the actual protected-path rejection: {error}"
    );
}

#[test]
fn core_init_and_load_reject_fake_control_directories_and_aliases_without_any_tree_changes() {
    let f = Fixture::new("safe-core-root");
    f.core("init", &json!({"root":f.root}));
    assert_eq!(
        f.core(
            "gate",
            &json!({"boundary":"discovery","subject":"unmapped"})
        )["gate"]["outcome"],
        "permitted"
    );
    // These are inert temporary sentinel trees, never an actual repository's control paths.
    let controls = Fixture::new("fake-control-trees");
    for name in [".git", ".intent", ".allium-loop", ".tools"] {
        controls.write(
            &format!("{name}/sentinel"),
            "Preserve these exact inert fixture bytes.\n",
        );
        let directory = controls.root.join(name);
        let before = tree(&controls.root);
        rejected_path(
            &f,
            &directory.join("new-store"),
            "init",
            &json!({"root":f.root}),
        );
        assert_eq!(
            tree(&controls.root),
            before,
            "{name}: init must not even create a directory"
        );
        rejected_path(
            &f,
            &f.root.join("unused-store"),
            "init",
            &json!({"root":directory}),
        );
        assert!(!f.root.join("unused-store").exists());
        assert_eq!(tree(&controls.root), before);
        let existing = directory.join("valid-store-fixture");
        copy_tree(&f.store, &existing);
        let before = tree(&controls.root);
        rejected_path(
            &f,
            &existing,
            "status",
            &json!({"boundary":"discovery","subject":"unmapped"}),
        );
        assert_eq!(
            tree(&controls.root),
            before,
            "{name}: valid bytes in a control directory do not confer a usable authority"
        );
        #[cfg(unix)]
        {
            let alias = f
                .root
                .join(format!("alias-{}", name.trim_start_matches('.')));
            std::os::unix::fs::symlink(&directory, &alias).unwrap();
            rejected_path(
                &f,
                &alias.join("new-store"),
                "init",
                &json!({"root":f.root}),
            );
            rejected_path(
                &f,
                &alias.join("valid-store-fixture"),
                "status",
                &json!({"boundary":"discovery","subject":"unmapped"}),
            );
            rejected_path(
                &f,
                &f.root.join("unused-store"),
                "init",
                &json!({"root":alias}),
            );
            assert!(!f.root.join("unused-store").exists());
            assert_eq!(
                tree(&controls.root),
                before,
                "{name}: resolved aliases cannot bypass protection"
            );

            // Preserve the raw spelling too: a reserved alias pointing OUT of a
            // control tree must not erase that control-path boundary on resolve.
            let lexical = Fixture::new("reserved-alias-spelling");
            let safe = Fixture::new("safe-alias-destination");
            safe.core("init", &json!({"root":safe.root}));
            let reserved_alias = lexical.root.join(name);
            std::os::unix::fs::symlink(&safe.root, &reserved_alias).unwrap();
            let safe_before = tree(&safe.root);
            let lexical_before = tree(&lexical.root);
            rejected_path(
                &f,
                &reserved_alias.join("new-store"),
                "init",
                &json!({"root":safe.root}),
            );
            rejected_path(
                &f,
                &reserved_alias.join("intent-records"),
                "status",
                &json!({"boundary":"discovery","subject":"unmapped"}),
            );
            rejected_path(
                &f,
                &lexical.root.join("unused-safe-store"),
                "init",
                &json!({"root":reserved_alias}),
            );
            assert_eq!(
                tree(&safe.root),
                safe_before,
                "{name}: lexical protection must precede following a safe destination"
            );
            assert_eq!(
                tree(&lexical.root),
                lexical_before,
                "{name}: rejected root/store spellings cannot create any directories"
            );
        }
    }
}

#[test]
fn requirement_references_pin_the_selected_revision_and_reject_dangling_or_false_exact_revisions() {
    let f = Fixture::new("exact-reference");
    f.core("init", &json!({"root":f.root}));
    let question=f.core("record",&json!({"id":"currency-question","kind":"question","subject":"Money","inputs":[],"evidence":[],"limits":[],
        "data":{"question":"What currency domain is intended?","blocking":false}}))["record"].clone();
    let mut request = json!({"id":"currency-requirement","kind":"requirement","subject":"Money","inputs":[],"evidence":[],"limits":[],
        "data":{"summary":"Answer the retained currency question.","references":[question["id"]]}});
    let retained = f.core("record", &request)["record"].clone();
    let exact = json!({"id":question["id"],"revision":question["revision"]});
    assert_eq!(
        retained["data"]["references"],
        json!([exact]),
        "String input selects and pins the current record revision at publication"
    );
    let updated=f.core("record",&json!({"id":question["id"],"expected_revision":question["revision"],"kind":"question","subject":"Money",
        "inputs":[],"evidence":[],"limits":[],"data":{"question":"The later question asks about Unicode normalization too.","blocking":false}}))["record"].clone();
    assert_ne!(updated["revision"], question["revision"]);
    let snapshot = f.core("snapshot", &json!({}));
    let evidence=f.core("query",&json!({"snapshot":snapshot["snapshot"]["id"],"kind":"evidence","subject":"Money","max_bytes":65536}));
    let reread = &evidence["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["record"]["id"] == "currency-requirement")
        .unwrap()["record"];
    assert_eq!(reread,&retained,"A new process must read the original requirement with its exact earlier referenced revision");
    request["id"] = json!("explicit-original-reference");
    request["data"]["references"] = json!([exact]);
    let historical = f.core("record", &request)["record"].clone();
    assert_eq!(
        historical["data"]["references"], retained["data"]["references"],
        "An explicit known historical revision stays addressable after its head advances"
    );
    request["id"] = json!("new-current-reference");
    request["data"]["references"] = json!([question["id"]]);
    let latest = f.core("record", &request)["record"].clone();
    assert_eq!(
        latest["data"]["references"],
        json!([{"id":question["id"],"revision":updated["revision"]}])
    );
    request["id"] = json!("dangling-reference");
    request["data"]["references"] = json!(["unknown-record"]);
    f.reject("record", &request);
    request["id"] = json!("false-exact-reference");
    request["data"]["references"] = json!([{"id":question["id"],"revision":"0".repeat(64)}]);
    f.reject("record", &request);
}
