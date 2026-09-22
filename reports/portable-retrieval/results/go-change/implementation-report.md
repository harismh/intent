# Go 96-scalar change

Candidate 0ff105ee41144fbbed41ce93624b658c12ccde0b is committed on trial-go-change; source and executable are frozen for independent checkpoint/interop/witness. Only implementations/go/main.go was committed. Against the imported completed v1 implementation, the entire source delta is two constants: the truncation comparison and slice change from 160 to 96 (delta-from-v1.patch). The reviewed branch itself started with a stub, so the commit contains the full Go implementation.

The meaningful retained red has 19 passing groups and one failure, test_label_fallback_and_scalar_truncation. The revised implementation passes all 20 unchanged reviewed groups (0.498 seconds). Build and go vet pass. Allium check and analyse have no diagnostics or findings. Commands, working directories, environment, stdout, stderr and exit codes are retained in build.*, green.*, vet.*, allium-check.* and allium-analyse.*.

Affected weed review: delivery.allium:129 requires 96 Unicode scalars. main.go:523 adds the definition prefix before :525 converts to runes. :526 sets label_truncated only when rune count exceeds 96, and :528 keeps the first 96 runes. Thus 97 non-BMP scalars become 96 with truncation, exactly 96 remain intact without truncation, and the five-scalar 'rule ' prefix leaves 91 identifier scalars. Selection, node text, ordering, cursor validation, freshness and byte accounting code is byte-identical to v1. The complete 20-group run also exercises packet sizing and exact full-node reconstruction after the hint-length change. The prior mismatch is recorded in weed-before.json; weed.json is the actual clean typed check result using the pinned weed skill. No unresolved divergence or question remains in this bounded review; it is an implementer review, not a witness.

Frozen baseline: 9914f50848510cc8a5fd2084cc382cfa03bf5fc2. All 27 reviewed hashes remain identical to reviews/change-frozen-baseline.json. Frozen-before.json and frozen-after.json retain each comparison. The original go worktree's source and binary also retain their original hashes.

- Source SHA-256: d8601c6dfb120d370ef743da7f4f4a75d66cd807b4015eb6e45c1fd73b232eb3.
- Executable SHA-256: a174ab28db83caa9f87b3522e2efbff9adad13a323b9264cc83f49e0e8a70242.
- Executable: /Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/worktrees/go-change/.build/go/retrieval.
- Typed weed: /Users/hareisu/Documents/Codex/2026-09-18/thinking-of-making-a-new-type/work/portable-retrieval/results/go-change/weed.json.

No tests, manifests, ledger, checkpoint or witness were edited. No Python retrieval or Rust implementation was inspected. Source and binary will remain unchanged while the parent runs independent verification. This report does not claim convergence or adoption authority.
