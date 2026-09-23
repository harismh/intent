//! Source: NativeWorkflowAndRetainedBoundaries.ExplicitStableIdentity.
//! Source edits belong to the caller; the identity operation updates only the declared mapping.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::{json, Value};

const SOURCE: &str = "-- allium: 3\nvalue Money {\n    amount: Decimal\n    currency: String\n    invariant NonNegative { this.amount >= 0 }\n}\nentity Receipt {\n    amount: Money\n}\nrule CreateReceipt {\n    when: CreateReceipt(amount)\n    ensures: Receipt.created(amount: amount)\n}\nsurface Accounting {\n    provides: CreateReceipt(amount: Money)\n}\n";
const OLD: &str = "specs/money.allium#Value:Money";
const NEW: &str = "specs/relocated.allium#Value:Money";

fn fixture(label: &str) -> Fixture {
    let f = Fixture::new(label);
    f.write("specs/money.allium", SOURCE);
    f.json(
        "project.json",
        &json!({"schema":"intent-allium-project/1","namespace":"identity",
        "files":["specs/money.allium"],"identities":{"specs/money.allium#Module":"money.module",
        "specs/money.allium#Value:Money":"money.value"},"catalogs":[]}),
    );
    f.core("init", &json!({"root":f.root,"project":"project.json"}));
    f
}
fn graph(f: &Fixture, name: &str) -> (Value, std::path::PathBuf) {
    let path = f.root.join(format!("{name}-graph.json"));
    f.cli(
        &strings(&[
            "graph",
            "--project",
            f.root.join("project.json").to_str().unwrap(),
            "--output",
            path.to_str().unwrap(),
        ]),
        0,
    );
    (
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap(),
        path,
    )
}
fn definition(graph: &Value) -> Value {
    let definitions: Vec<_> = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == "definition" && n["data"]["intent_id"] == "money.value")
        .collect();
    assert_eq!(
        definitions.len(),
        1,
        "The public graph must retain one stable definition"
    );
    definitions[0]["data"].clone()
}
fn caller_moves_source(f: &Fixture) {
    std::fs::rename(
        f.root.join("specs/money.allium"),
        f.root.join("specs/relocated.allium"),
    )
    .unwrap();
    let mut project: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("project.json")).unwrap()).unwrap();
    project["files"] = json!(["specs/relocated.allium"]);
    // The caller updates other source navigation; the subject's old mapping is left for the operation.
    project["identities"]
        .as_object_mut()
        .unwrap()
        .remove("specs/money.allium#Module");
    project["identities"]["specs/relocated.allium#Module"] = json!("money.module");
    f.json("project.json", &project);
}

#[test]
fn explicit_file_move_preserves_definition_identity_and_invalidates_old_navigation_context() {
    let f = fixture("identity-move");
    let (before, before_path) = graph(&f, "before");
    let original = definition(&before);
    let packet = f.cli(
        &strings(&[
            "context",
            "--graph",
            before_path.to_str().unwrap(),
            "--focus",
            "money.value",
            "--format",
            "full",
        ]),
        0,
    );
    let packet_path = f.json("old-context.json", &packet);
    let current = f.cli(
        &strings(&[
            "context-check",
            "--graph",
            before_path.to_str().unwrap(),
            "--packet",
            packet_path.to_str().unwrap(),
        ]),
        0,
    );
    assert_eq!(current["status"], "current");
    caller_moves_source(&f);
    let request = json!({"id":"money.value","old_locator":OLD,"new_locator":NEW,
        "expected_definition":original["own_hash"]});
    let moved = f.core("identity", &request);
    assert_eq!(moved["schema"], "intent-core-result/1");
    let project: Value =
        serde_json::from_slice(&std::fs::read(f.root.join("project.json")).unwrap()).unwrap();
    assert!(project["identities"].get(OLD).is_none());
    assert_eq!(project["identities"][NEW], "money.value");
    assert_eq!(
        std::fs::read_to_string(f.root.join("specs/relocated.allium")).unwrap(),
        SOURCE
    );
    assert!(!f.root.join("specs/money.allium").exists());
    let (after, after_path) = graph(&f, "after");
    assert_eq!(
        definition(&after),
        original,
        "Relocation changes navigation, not the declared definition"
    );
    let location = after["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "source" && n["data"]["intent_id"] == "money.value")
        .unwrap();
    assert_eq!(
        location["data"]["location"]["file"],
        "specs/relocated.allium"
    );
    let stale = f.cli(
        &strings(&[
            "context-check",
            "--graph",
            after_path.to_str().unwrap(),
            "--packet",
            packet_path.to_str().unwrap(),
        ]),
        1,
    );
    assert_eq!(stale["status"], "stale");
    let fresh = f.cli(
        &strings(&[
            "context",
            "--graph",
            after_path.to_str().unwrap(),
            "--focus",
            "money.value",
            "--format",
            "full",
        ]),
        0,
    );
    let fresh_path = f.json("new-context.json", &fresh);
    assert_eq!(
        f.cli(
            &strings(&[
                "context-check",
                "--graph",
                after_path.to_str().unwrap(),
                "--packet",
                fresh_path.to_str().unwrap()
            ]),
            0
        )["status"],
        "current"
    );
    let mapped_bytes = std::fs::read(f.root.join("project.json")).unwrap();
    f.reject("identity", &request);
    assert_eq!(
        std::fs::read(f.root.join("project.json")).unwrap(),
        mapped_bytes,
        "Replaying the stale old locator must not alter the current mapping"
    );
}

#[test]
fn identity_move_rejects_changed_definition_wrong_basis_and_destination_collision_atomically() {
    for defect in ["changed-definition", "wrong-basis", "collision"] {
        let f = fixture(defect);
        let (before, _) = graph(&f, "before");
        caller_moves_source(&f);
        let mut request = json!({"id":"money.value","old_locator":OLD,"new_locator":NEW,
            "expected_definition":definition(&before)["own_hash"]});
        match defect {
            "changed-definition" => {
                f.write("specs/relocated.allium", &SOURCE.replace(">= 0", "> 0"));
            }
            "wrong-basis" => request["expected_definition"] = json!("0".repeat(64)),
            "collision" => {
                let mut project: Value =
                    serde_json::from_slice(&std::fs::read(f.root.join("project.json")).unwrap())
                        .unwrap();
                project["identities"][NEW] = json!("other.money");
                f.json("project.json", &project);
            }
            _ => unreachable!(),
        }
        let project_before = std::fs::read(f.root.join("project.json")).unwrap();
        let source_before = std::fs::read(f.root.join("specs/relocated.allium")).unwrap();
        f.reject("identity", &request);
        assert_eq!(
            std::fs::read(f.root.join("project.json")).unwrap(),
            project_before,
            "{defect}"
        );
        assert_eq!(
            std::fs::read(f.root.join("specs/relocated.allium")).unwrap(),
            source_before,
            "{defect}"
        );
    }
}
