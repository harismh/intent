//! Single declarative `intent.toml` loader and atomic RFC 8785 JCS `intent-records/` store.

pub mod config;
pub mod store;

pub use config::CONFIG_FILE;
pub use store::{STORE_DIR, Store};

#[cfg(test)]
mod tests {
    use crate::config::{
        CONFIG_FILE, discover_allium_files, find_workspace_root, init_workspace, load_config,
        save_config, validate_safe_rel_path,
    };
    use crate::store::{STORE_DIR, Store};
    use intent_jcs::Digest;
    use intent_model::{
        AdapterKind, ArtifactLink, Contributor, ContributorKind, DecisionData, DecisionStatus,
        EpistemicOrigin, IntentError, LinkRole, RecordPayload, SelectionData, SubjectId,
        TargetConfig, TargetId, UnsignedRecord, WorkspaceConfig,
    };
    use std::collections::BTreeMap;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::sync::{Arc, Barrier};
    use tempfile::TempDir;

    fn human(id: &str) -> Contributor {
        Contributor {
            id: id.to_string(),
            kind: ContributorKind::Human,
        }
    }

    fn agent(id: &str) -> Contributor {
        Contributor {
            id: id.to_string(),
            kind: ContributorKind::Agent,
        }
    }

    fn make_selection_record(
        id: &str,
        predecessor: Option<Digest>,
        subject: &str,
        selected: Option<&str>,
    ) -> UnsignedRecord {
        let origin = if selected.is_some() {
            EpistemicOrigin::Decided
        } else {
            EpistemicOrigin::Authored
        };
        let subj = SubjectId::new(subject).unwrap();
        UnsignedRecord {
            schema: "intent-record/2".to_string(),
            id: id.to_string(),
            predecessor,
            origin,
            subject: subj.clone(),
            target: None,
            inputs: Vec::new(),
            evidence: Vec::new(),
            limits: Vec::new(),
            payload: RecordPayload::Selection(SelectionData {
                intent: subj.clone(),
                candidates: vec![subj],
                selected: selected.map(|s| SubjectId::new(s).unwrap()),
                rationale: "initial selection".to_string(),
                contributor: human("alice"),
                relationships: Vec::new(),
            }),
        }
    }

    fn make_decision_record(
        id: &str,
        predecessor: Option<Digest>,
        subject: &str,
        choice: &str,
    ) -> UnsignedRecord {
        UnsignedRecord {
            schema: "intent-record/2".to_string(),
            id: id.to_string(),
            predecessor,
            origin: EpistemicOrigin::Decided,
            subject: SubjectId::new(subject).unwrap(),
            target: None,
            inputs: Vec::new(),
            evidence: Vec::new(),
            limits: Vec::new(),
            payload: RecordPayload::Decision(DecisionData {
                status: DecisionStatus::Resolved,
                question: "Which behavior?".to_string(),
                options: vec!["a".to_string(), "b".to_string()],
                choice: Some(choice.to_string()),
                rationale: "because".to_string(),
                supplier: agent("bot"),
                human_required: false,
                blocking: true,
            }),
        }
    }

    #[test]
    fn config_discovery_and_workspace_root_resolution() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let nested = root.join("src").join("nested");
        fs::create_dir_all(&nested).unwrap();

        // Missing path -> NotFound
        let missing = root.join("does-not-exist");
        assert!(matches!(
            find_workspace_root(&missing),
            Err(IntentError::NotFound(_))
        ));

        // No markers yet -> falls back to canonicalized start
        let fallback = find_workspace_root(&nested).unwrap();
        assert_eq!(fallback, fs::canonicalize(&nested).unwrap());

        // Create ignored directories & real specs
        for ignored in [
            ".git",
            ".intent",
            ".tools",
            ".allium-loop",
            "target",
            "vendor",
            "node_modules",
        ] {
            let dir = root.join(ignored);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("ignored.allium"), "-- allium: 3\n").unwrap();
        }
        fs::create_dir_all(root.join("specs/sub")).unwrap();
        fs::write(root.join("specs/z.allium"), "-- allium: 3\n").unwrap();
        fs::write(root.join("specs/sub/a.allium"), "-- allium: 3\n").unwrap();
        fs::write(root.join("specs/readme.txt"), "not allium").unwrap();

        // Symlinked .allium file must be skipped
        symlink(
            root.join("specs/z.allium"),
            root.join("specs/linked.allium"),
        )
        .unwrap();

        let discovered = discover_allium_files(root).unwrap();
        assert_eq!(discovered, vec!["specs/sub/a.allium", "specs/z.allium"]);

        // Init workspace discovers those files and creates intent.toml + intent-records/
        let cfg = init_workspace(root, "acme/billing", Vec::new()).unwrap();
        assert_eq!(cfg.specs, vec!["specs/sub/a.allium", "specs/z.allium"]);
        assert_eq!(cfg.namespace, "acme/billing");
        assert!(Store::is_initialized(root));

        // Root resolution from nested dir finds root
        assert_eq!(
            find_workspace_root(&nested).unwrap(),
            fs::canonicalize(root).unwrap()
        );
    }

    #[test]
    fn config_init_creates_starter_and_preserves_targets_aliases() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("fresh-ws");

        let mut cfg = init_workspace(&root, "acme/orders", Vec::new()).unwrap();
        assert_eq!(cfg.specs, vec!["specs/main.allium"]);
        let starter = fs::read_to_string(root.join("specs/main.allium")).unwrap();
        assert!(starter.contains("-- allium: 3"));
        assert!(starter.contains("open question"));

        // Add targets & aliases and save
        let subj = SubjectId::new("rule:CreateOrder").unwrap();
        cfg.aliases
            .insert("specs/main.allium#Rule:CreateOrder".to_string(), subj.clone());
        let mut bindings = BTreeMap::new();
        bindings.insert(subj.clone(), "test_create_order".to_string());
        cfg.targets.insert(
            TargetId::new("unit").unwrap(),
            TargetConfig {
                command: vec!["cargo".into(), "test".into()],
                cwd: ".".into(),
                adapter: AdapterKind::CargoTest,
                junit_path: None,
                timeout_ms: 30_000,
                artifacts: vec!["src/lib.rs".into()],
                bindings,
                links: vec![ArtifactLink {
                    role: LinkRole::Implementation,
                    subject: subj,
                    case: None,
                    path: "src/lib.rs".into(),
                    line: 10,
                }],
            },
        );
        save_config(&root, &cfg).unwrap();

        // Re-initializing with matching namespace preserves targets & aliases
        let reloaded = init_workspace(&root, "acme/orders", Vec::new()).unwrap();
        assert_eq!(reloaded.aliases, cfg.aliases);
        assert_eq!(reloaded.targets, cfg.targets);

        // Re-initializing with mismatched namespace fails with Conflict
        assert!(matches!(
            init_workspace(&root, "acme/other", Vec::new()),
            Err(IntentError::Conflict(_))
        ));
    }

    #[test]
    fn config_rejects_unsafe_paths_symlinks_and_invalid_toml() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("real")).unwrap();
        symlink(root.join("real"), root.join("sym_dir")).unwrap();

        assert!(validate_safe_rel_path(root, ".").is_ok());
        assert!(validate_safe_rel_path(root, "real/file.allium").is_ok());

        assert!(matches!(
            validate_safe_rel_path(root, ""),
            Err(IntentError::InvalidInput(_))
        ));
        assert!(matches!(
            validate_safe_rel_path(root, "/etc/passwd"),
            Err(IntentError::InvalidInput(_))
        ));
        assert!(matches!(
            validate_safe_rel_path(root, "../escape"),
            Err(IntentError::InvalidInput(_))
        ));
        assert!(matches!(
            validate_safe_rel_path(root, "a/.git/config"),
            Err(IntentError::InvalidInput(_))
        ));
        assert!(matches!(
            validate_safe_rel_path(root, "sym_dir/file.allium"),
            Err(IntentError::InvalidInput(_))
        ));

        // Reject symlinked intent.toml
        fs::write(root.join("real/intent.toml"), "schema = \"intent-config/2\"\nnamespace = \"x\"\n").unwrap();
        symlink(root.join("real/intent.toml"), root.join(CONFIG_FILE)).unwrap();
        assert!(matches!(
            load_config(root),
            Err(IntentError::InvalidInput(_))
        ));
        fs::remove_file(root.join(CONFIG_FILE)).unwrap();

        // Reject invalid schema / empty command / zero timeout
        let mut cfg = WorkspaceConfig {
            schema: "wrong/1".to_string(),
            namespace: "x".to_string(),
            specs: vec![],
            aliases: BTreeMap::new(),
            policy: Default::default(),
            targets: BTreeMap::new(),
        };
        assert!(matches!(
            save_config(root, &cfg),
            Err(IntentError::InvalidInput(_))
        ));

        cfg.schema = "intent-config/2".to_string();
        cfg.targets.insert(
            TargetId::new("t").unwrap(),
            TargetConfig {
                command: vec![],
                cwd: ".".into(),
                adapter: AdapterKind::ExitStatus,
                junit_path: None,
                timeout_ms: 1000,
                artifacts: vec![],
                bindings: BTreeMap::new(),
                links: vec![],
            },
        );
        assert!(matches!(
            save_config(root, &cfg),
            Err(IntentError::InvalidInput(_))
        ));
    }

    #[test]
    fn store_init_open_blobs_and_symlink_rejection() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();

        assert!(!Store::is_initialized(root));
        assert!(matches!(Store::open(root), Err(IntentError::NotFound(_))));

        let store = Store::init(root).unwrap();
        assert!(Store::is_initialized(root));
        assert_eq!(store.head(), None);
        assert_eq!(store.generation(), 0);
        assert!(store.heads_map().is_empty());

        // Idempotent init
        let store2 = Store::init(root).unwrap();
        assert_eq!(store2.head(), None);

        // Put and read blob
        let payload = b"hello world\n";
        let blob_ref = store.put_blob(payload, "text/plain").unwrap();
        assert_eq!(blob_ref.byte_length, payload.len() as u64);
        assert_eq!(blob_ref.digest, Digest::from_bytes(payload));
        assert_eq!(store.read_blob(&blob_ref.digest).unwrap(), payload);

        // Idempotent put_blob succeeds
        let blob_ref2 = store.put_blob(payload, "text/plain").unwrap();
        assert_eq!(blob_ref2, blob_ref);

        // Corrupt blob on disk is detected by read_blob and put_blob
        let blob_path = root.join(STORE_DIR).join("blobs").join(blob_ref.digest.as_str());
        fs::write(&blob_path, b"corrupted").unwrap();
        assert!(matches!(
            store.read_blob(&blob_ref.digest),
            Err(IntentError::InvalidInput(_))
        ));
        assert!(matches!(
            store.put_blob(payload, "text/plain"),
            Err(IntentError::InvalidInput(_))
        ));

        // Symlink inside intent-records is rejected
        let decoy = root.join("decoy");
        fs::write(&decoy, "root\n").unwrap();
        let head_path = root.join(STORE_DIR).join("HEAD");
        fs::remove_file(&head_path).unwrap();
        symlink(&decoy, &head_path).unwrap();
        assert!(matches!(Store::open(root), Err(IntentError::InvalidInput(_))));
    }

    #[test]
    fn store_publish_batch_history_cas_and_corruption_detection() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let mut store = Store::init(root).unwrap();

        // Empty batch rejected
        assert!(matches!(
            store.publish_batch(None, "empty", human("alice"), vec![]),
            Err(IntentError::InvalidInput(_))
        ));

        // Forged epistemic origin rejected
        let mut bad_origin = make_decision_record("dec-1", None, "rule:A", "a");
        bad_origin.origin = EpistemicOrigin::Authored;
        assert!(matches!(
            store.publish_batch(None, "forged", human("alice"), vec![bad_origin]),
            Err(IntentError::InvalidInput(_))
        ));

        // Batch 1 (gen 1)
        let r1 = make_selection_record("sel-1", None, "rule:A", None);
        let d1 = make_decision_record("dec-1", None, "rule:A", "opt-1");
        let (op1, env1) = store
            .publish_batch(Some(None), "initial", human("alice"), vec![r1, d1])
            .unwrap();
        assert_eq!(op1.op.generation, 1);
        assert_eq!(op1.op.parent, None);
        assert_eq!(store.head(), Some(&op1.id));
        assert_eq!(store.generation(), 1);
        assert_eq!(env1.len(), 2);

        // Batch 2 (gen 2) updating dec-1
        let d2 = make_decision_record("dec-1", Some(env1[1].revision.clone()), "rule:A", "opt-2");
        let (op2, env2) = store
            .publish_batch(
                Some(Some(&op1.id)),
                "revise-decision",
                agent("bot"),
                vec![d2],
            )
            .unwrap();
        assert_eq!(op2.op.generation, 2);
        assert_eq!(op2.op.parent, Some(op1.id.clone()));

        // CAS expected_head conflict
        let d3_bad_head =
            make_decision_record("dec-1", Some(env2[0].revision.clone()), "rule:A", "opt-3");
        assert!(matches!(
            store.publish_batch(Some(Some(&op1.id)), "stale", human("alice"), vec![d3_bad_head]),
            Err(IntentError::Conflict(_))
        ));

        // Predecessor conflict
        let d3_bad_pred =
            make_decision_record("dec-1", Some(env1[1].revision.clone()), "rule:A", "opt-3");
        assert!(matches!(
            store.publish_batch(None, "stale-pred", human("alice"), vec![d3_bad_pred]),
            Err(IntentError::Conflict(_))
        ));

        // Verify current_records deterministic order by id ("dec-1" < "sel-1")
        let reopened = Store::open(root).unwrap();
        let current = reopened.current_records().unwrap();
        assert_eq!(
            current
                .iter()
                .map(|r| r.content.id.as_str())
                .collect::<Vec<_>>(),
            vec!["dec-1", "sel-1"]
        );

        // Verify record_history newest-to-oldest
        let hist = reopened.record_history("dec-1").unwrap();
        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].revision, env2[0].revision);
        assert_eq!(hist[1].revision, env1[1].revision);

        // Verify all_operations newest-to-oldest
        let ops = reopened.all_operations().unwrap();
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0].id, op2.id);
        assert_eq!(ops[1].id, op1.id);

        // Corrupt a record file and verify get_record detects it
        let rec_path = root
            .join(STORE_DIR)
            .join("records")
            .join(format!("{}.json", env2[0].revision));
        let mut tampered = env2[0].clone();
        tampered.content.limits.push("tampered".to_string());
        fs::write(&rec_path, serde_json::to_vec(&tampered).unwrap()).unwrap();
        assert!(matches!(
            reopened.head_record("dec-1"),
            Err(IntentError::InvalidInput(_))
        ));

        // Corrupt parent operation and verify all_operations detects it
        let op1_path = root
            .join(STORE_DIR)
            .join("ops")
            .join(format!("{}.json", op1.id));
        let mut tampered_op = op1.clone();
        tampered_op.op.action = "tampered".to_string();
        fs::write(&op1_path, serde_json::to_vec(&tampered_op).unwrap()).unwrap();
        assert!(matches!(
            reopened.all_operations(),
            Err(IntentError::InvalidInput(_))
        ));
    }

    #[test]
    fn store_concurrent_writers_serialized_by_flock() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        Store::init(&root).unwrap();

        let threads = 4usize;
        let barrier = Arc::new(Barrier::new(threads));
        let mut handles = Vec::new();

        for idx in 0..threads {
            let r = root.clone();
            let b = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                let mut s = Store::open(&r).unwrap();
                let rec = make_selection_record(
                    &format!("rec-{idx}"),
                    None,
                    &format!("rule:R{idx}"),
                    None,
                );
                b.wait();
                s.publish_batch(None, &format!("act-{idx}"), agent("worker"), vec![rec])
                    .unwrap();
            }));
        }

        for h in handles {
            h.join().unwrap();
        }

        let final_store = Store::open(&root).unwrap();
        assert_eq!(final_store.generation(), threads as u64);
        assert_eq!(final_store.current_records().unwrap().len(), threads);
        assert_eq!(final_store.all_operations().unwrap().len(), threads);
    }
}
