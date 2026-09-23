//! Source: CanonicalAuthorityAndTrial.ExplicitBehaviorOwnership and the REBUILD wire profile.
//! The projection oracle is authored here; it does not call the candidate to generate its expected bytes.
mod rebuild_support;
use rebuild_support::{strings, Fixture};
use serde_json::json;

fn authority_fixture() -> Fixture {
    let f = Fixture::new("authority");
    f.write("specs/service.allium", "-- allium: 3\n-- | # Service behavior\n-- | \n    -- | A recorded run is an observation. 日本語の観測。\nvalue Receipt {\n    id: String\n}\n");
    f.write("SPEC.md", "<!-- Generated from specs/service.allium; edit the Allium source. -->\n\n# Service behavior\n\nA recorded run is an observation. 日本語の観測。\n");
    f.write("INTERFACE.md", "The command prints a typed observation.\n");
    f.json(
        "authority.json",
        &json!({"schema":"intent-authority/1",
        "behaviors":[{"path":"specs/service.allium","scope":"service"}],
        "interfaces":[{"path":"INTERFACE.md","owner":"specs/service.allium"}],
        "generated":[{"path":"SPEC.md","source":"specs/service.allium"}]}),
    );
    f
}

#[test]
fn source_inventory_accepts_exact_projection_and_detects_drift_without_rewriting() {
    let f = authority_fixture();
    let args = strings(&["authority", "--root", f.root.to_str().unwrap(), "--check"]);
    let report = f.cli(&args, 0);
    assert_eq!(report["schema"], "intent-authority-report/1");
    assert_eq!(report["status"], "current");
    assert_eq!(report["diagnostics"], json!([]));
    let stale = "Incorrectly rewritten behavioral promise.\n";
    f.write("SPEC.md", stale);
    let report = f.cli(&args, 1);
    assert_eq!(report["status"], "drift");
    assert!(!report["diagnostics"].as_array().unwrap().is_empty());
    assert_eq!(
        std::fs::read_to_string(f.root.join("SPEC.md")).unwrap(),
        stale,
        "Read-only authority check must not repair its own counterexample"
    );
    let inventory = f.cli(
        &strings(&["authority", "--root", f.root.to_str().unwrap()]),
        0,
    );
    assert_eq!(inventory["status"], "drift");
}

#[test]
fn authority_rejects_missing_sources_duplicate_ownership_and_escaping_paths() {
    for defect in [
        "missing",
        "duplicate",
        "duplicate-scope",
        "unknown-owner",
        "unknown-source",
        "escape",
        "symlink",
        "git-control",
    ] {
        let f = authority_fixture();
        let path = f.root.join("authority.json");
        let mut map: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        match defect {
            "missing" => {
                std::fs::remove_file(f.root.join("specs/service.allium")).unwrap();
            }
            "duplicate" => {
                map["behaviors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"path":"specs/service.allium","scope":"other"}));
            }
            "duplicate-scope" => {
                f.write(
                    "specs/other.allium",
                    "-- allium: 3\nvalue Other { id: String }\n",
                );
                map["behaviors"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"path":"specs/other.allium","scope":"service"}));
            }
            "unknown-owner" => {
                f.write(
                    "specs/unlisted.allium",
                    "-- allium: 3\nvalue Other { id: String }\n",
                );
                map["interfaces"][0]["owner"] = json!("specs/unlisted.allium");
            }
            "unknown-source" => {
                f.write(
                    "specs/unlisted.allium",
                    "-- allium: 3\n-- | Unlisted source\nvalue Other { id: String }\n",
                );
                map["generated"][0]["source"] = json!("specs/unlisted.allium");
            }
            "symlink" => {
                let actual = f.write(
                    "actual-interface.md",
                    "Interface reached through symlink.\n",
                );
                std::fs::remove_file(f.root.join("INTERFACE.md")).unwrap();
                #[cfg(unix)]
                std::os::unix::fs::symlink(actual, f.root.join("INTERFACE.md")).unwrap();
            }
            "git-control" => {
                f.write(".git/control.md", "Not a source interface.\n");
                map["interfaces"][0]["path"] = json!(".git/control.md");
            }
            "escape" => {
                map["interfaces"][0]["path"] = json!("../outside.md");
            }
            _ => unreachable!(),
        }
        f.json("authority.json", &map);
        let out = f.raw(&strings(&[
            "authority",
            "--root",
            f.root.to_str().unwrap(),
            "--check",
        ]));
        assert!(!out.status.success(), "Authority accepted {defect}");
        assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked at"));
        let raw = if out.stdout.is_empty() {
            &out.stderr
        } else {
            &out.stdout
        };
        let rejection: serde_json::Value =
            serde_json::from_slice(raw).expect("actionable typed rejection");
        assert!(
            rejection.is_object(),
            "Rejection for {defect} must be an object"
        );
        if let Some(diagnostics) = rejection["diagnostics"].as_array() {
            assert!(
                !diagnostics.is_empty(),
                "Rejection for {defect} needs diagnostics"
            );
            for diagnostic in diagnostics {
                assert!(!diagnostic["path"].as_str().unwrap_or("").is_empty());
                assert!(!diagnostic["reason"].as_str().unwrap_or("").is_empty());
            }
        } else {
            assert!(!rejection["error"]["code"].as_str().unwrap_or("").is_empty());
            assert!(!rejection["error"]["message"]
                .as_str()
                .unwrap_or("")
                .is_empty());
        }
    }
}
