"""Run the unchanged 102 native regressions and the reviewed governance CLI suite.

The historical migration baseline remains immutable. A separately reviewed
manifest permits only explicitly listed documentation evolution and freezes the
new contract, tests, fixtures and this runner. An incomplete selected run is
reported as selected evidence, never full release conformance.
"""

import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import inspect
import json
import os
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "reports/review-governance/test-coverage.json"
HISTORICAL = ROOT / "reports/rust-migration/test-coverage.json"
AUTHORIZED_DOCUMENT_EVOLUTION = {
    "SPEC.md", "TEST_REVIEW.md", "WORKFLOW_SPEC.md", "specs/harness/README.md",
}
sys.path.insert(0, str(ROOT / "tests"))
from rust_facade import NativeFacade, TransportError, native_file
from test_review_governance import ReviewGovernance


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def changed_files(manifest):
    return [name for name, expected in manifest["baseline_files"].items()
            if not (ROOT / name).is_file() or sha(ROOT / name) != expected]


def compact_observation(command):
    """Keep auditable output identities without duplicating every full graph in the report."""
    value = dict(command)
    for stream in ("stdout", "stderr"):
        raw = value[stream]
        value[stream + "_sha256"] = hashlib.sha256(raw.encode()).hexdigest()
        if len(raw) > 4096:
            try:
                data = json.loads(raw)
                summary = {key: data[key] for key in (
                    "schema", "fingerprint", "status", "adoption", "summary", "blockers", "error")
                           if key in data}
                if "nodes" in data:
                    summary["node_count"] = len(data["nodes"])
                value[stream] = json.dumps(summary)
            except (ValueError, TypeError):
                value[stream] = raw[:4096]
            value[stream + "_original_bytes"] = len(raw.encode())
            value[stream + "_compacted"] = True
    return value


class ObservedResult(unittest.TextTestResult):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.started = []
        self.passed = []
        self.commands = {}

    def startTest(self, test):
        self.started.append(test.id())
        super().startTest(test)

    def addSuccess(self, test):
        self.passed.append(test.id())
        super().addSuccess(test)

    def stopTest(self, test):
        if isinstance(test, ReviewGovernance):
            self.commands[test.id()] = list(test.commands)
        super().stopTest(test)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--output", type=Path,
                        default=ROOT / "reports/review-governance/conformance.json")
    parser.add_argument("--scope", choices=("full", "legacy", "governance"), default="full")
    parser.add_argument("--test", action="append", default=[])
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args(argv)
    manifest = json.loads(MANIFEST.read_text())
    historical = json.loads(HISTORICAL.read_text())
    legacy_ids = [test["id"] for test in historical["tests"]]
    new_ids = [test["id"] for test in manifest["tests"]]
    actual_new = [f"test_review_governance.ReviewGovernance.{name}"
                  for name, method in inspect.getmembers(ReviewGovernance, inspect.isfunction)
                  if name.startswith("test_")]
    if new_ids != actual_new or len(legacy_ids) != 102:
        parser.error("Reviewed test identities no longer match the actual 102 original and new cases")
    if sha(HISTORICAL) != manifest["historical_manifest_sha256"]:
        parser.error("Historical migration manifest changed")
    overrides = manifest["authorized_document_evolution"]
    if set(overrides) - AUTHORIZED_DOCUMENT_EVOLUTION:
        parser.error("Only explicitly reviewed documentation may differ from the historical baseline")
    for name, old_hash in historical["baseline_files"].items():
        entry = overrides.get(name)
        expected = entry["current_sha256"] if entry else old_hash
        if entry and entry["historical_sha256"] != old_hash:
            parser.error("Invalid historical documentation reference: " + name)
        if manifest["baseline_files"].get(name) != expected:
            parser.error("Historical test/fixture baseline was removed or changed: " + name)
    all_ids = legacy_ids + new_ids
    selected = args.test or (legacy_ids if args.scope == "legacy" else
                             new_ids if args.scope == "governance" else all_ids)
    if len(set(selected)) != len(selected) or set(selected) - set(all_ids):
        parser.error("Selected tests must be unique members of the reviewed manifests")
    if args.list:
        print("\n".join(selected))
        return 0
    if args.binary is None:
        parser.error("--binary must name the actual compiled executable")
    binary = native_file(args.binary)
    changes = changed_files(manifest)
    if changes:
        parser.error("Reviewed baseline changed; another independent review is required: " + ", ".join(changes))
    os.environ["INTENT_REVIEW_TEST_BINARY"] = str(binary)
    os.environ["INTENT_HOME"] = str(ROOT)
    facade = None
    if set(selected) & set(legacy_ids):
        facade = NativeFacade(binary, ROOT).install()
        from support import Fixture
        from test_allium import Allium
        facade.bind_cli_helpers(Fixture, Allium)
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromName(identity) for identity in selected)
    result = unittest.TextTestRunner(verbosity=2, resultclass=ObservedResult).run(suite)
    changes = changed_files(manifest)
    expected = Counter(selected)
    selected_passes = (result.wasSuccessful() and not result.skipped and not changes
                       and Counter(result.started) == expected and Counter(result.passed) == expected)
    full_scope = expected == Counter(all_ids)
    failures = []
    semantic_id = "test_review_governance.ReviewGovernance.test_existing_git_boundary_blocks_unreviewed_profile"
    for test, detail in result.failures + result.errors:
        identity = getattr(test, "_test_case", test).id()
        commands = result.commands.get(identity, [])
        missing_command = ("Unknown command:" in detail or "Unknown argument: --phase" in detail)
        semantic_red = (identity == semantic_id and commands and commands[-1]["command"][0] == "git-review"
                        and commands[-1]["exit_code"] == 0
                        and json.loads(commands[-1]["stdout"]).get("adoption") == "ready-for-decision")
        failures.append({"test": identity, "traceback": detail if len(detail) < 8192 else
                         detail[:6144] + "\n... oversized output omitted; command output hash retained ...\n" + detail[-1024:],
                         "classification": "meaningful-semantic-red" if semantic_red else
                                           "unimplemented-public-interface" if missing_command else "conformance-failure"})
    report = {
        "schema": "intent-review-governance-conformance/1",
        "created_at": datetime.now(timezone.utc).isoformat(),
        "binary": str(binary), "binary_sha256": sha(binary),
        "coverage_manifest_sha256": sha(MANIFEST),
        "historical_manifest_sha256": sha(HISTORICAL),
        "scope": "full" if full_scope else "selected",
        "legacy_expected": len(legacy_ids), "governance_expected": len(new_ids),
        "selected_tests": selected, "started_tests": result.started, "passed_tests": result.passed,
        "tests_run": result.testsRun, "failures": len(result.failures), "errors": len(result.errors),
        "skipped": [test.id() for test, _ in result.skipped],
        "missing_or_unexecuted": sorted((expected - Counter(result.started)).elements()),
        "unexpected_or_duplicate": sorted((Counter(result.started) - expected).elements()),
        "baseline_changes": changes, "selected_conformance_passes": selected_passes,
        "full_conformance_passes": full_scope and selected_passes,
        "failures_and_errors": failures,
        "governance_cli_observations": {identity: [compact_observation(command) for command in commands]
                                        for identity, commands in result.commands.items()},
        "legacy_rpc_operations": dict(sorted(Counter(facade.operations).items())) if facade else {},
        "limits": manifest["limits"],
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    return 0 if selected_passes else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except TransportError as error:
        print("Native conformance transport error: " + str(error), file=sys.stderr)
        sys.exit(2)
