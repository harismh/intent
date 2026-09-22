"""Current-profile conformance: unchanged 146 regressions plus work execution.

This additive runner does not modify or invoke the historical frozen runners.
An independent review must bind the exact current manifest before execution.
Native implementation inputs are observed per run, never frozen as test inputs.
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
DEFAULT_MANIFEST = ROOT / "reports/work-execution/test-coverage-v1.json"
HISTORICAL = ROOT / "reports/rust-migration/test-coverage.json"
GOVERNANCE = ROOT / "reports/review-governance/test-coverage.json"
AUTHORIZED_DOCUMENT_EVOLUTION = {"README.md"}
sys.path.insert(0, str(ROOT / "tests"))
from rust_facade import NativeFacade, TransportError, native_file
from test_review_governance import ReviewGovernance
from test_work_execution import WorkExecution
from work_execution_support import PublicWorkFixture


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def changes(manifest):
    return [name for name, expected in manifest["baseline_files"].items()
            if not (ROOT / name).is_file() or sha(ROOT / name) != expected]


def compact(command):
    result = dict(command)
    for stream in ("stdout", "stderr"):
        raw = result[stream]
        result[stream + "_sha256"] = hashlib.sha256(raw.encode()).hexdigest()
        if len(raw) > 6000:
            result[stream] = raw[:4500] + "\n... compacted; full stream identity retained ...\n" + raw[-500:]
            result[stream + "_original_bytes"] = len(raw.encode())
    return result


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
        if isinstance(test, (PublicWorkFixture, ReviewGovernance)):
            self.commands[test.id()] = list(test.commands)
        super().stopTest(test)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    parser.add_argument("--output", type=Path, default=ROOT / "reports/work-execution/conformance.json")
    parser.add_argument("--scope", choices=("full", "legacy", "work"), default="full")
    parser.add_argument("--test", action="append", default=[])
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args(argv)
    manifest = json.loads(args.manifest.read_text())
    historical = json.loads(HISTORICAL.read_text())
    governance = json.loads(GOVERNANCE.read_text())
    legacy_ids = [item["id"] for item in historical["tests"]] + [item["id"] for item in governance["tests"]]
    work_ids = [item["id"] for item in manifest["tests"]]
    actual_work = [f"test_work_execution.WorkExecution.{name}" for name, method in
                   inspect.getmembers(WorkExecution, inspect.isfunction) if name.startswith("test_")]
    if len(legacy_ids) != 146 or work_ids != actual_work:
        parser.error("Exact historical146 or independently reviewed work identities changed")
    for name, expected in manifest["historical_manifests"].items():
        if sha(ROOT / name) != expected:
            parser.error("Immutable historical manifest changed: " + name)
    overrides = manifest["authorized_document_evolution"]
    if set(overrides) - AUTHORIZED_DOCUMENT_EVOLUTION:
        parser.error("Undeclared historical documentation exception")
    for name, expected in governance["baseline_files"].items():
        replacement = overrides.get(name)
        if replacement:
            if replacement["historical_sha256"] != expected:
                parser.error("Historical document identity changed: " + name)
            expected = replacement["current_sha256"]
        if manifest["baseline_files"].get(name) != expected:
            parser.error("Historical baseline removed or weakened: " + name)
    all_ids = legacy_ids + work_ids
    selected = args.test or (legacy_ids if args.scope == "legacy" else work_ids if args.scope == "work" else all_ids)
    if len(set(selected)) != len(selected) or set(selected) - set(all_ids):
        parser.error("Selections must be unique reviewed test identities")
    if args.list:
        print("\n".join(selected))
        return 0
    review_path = ROOT / manifest["independent_review"]
    if not review_path.is_file():
        parser.error("Independent test-design approval has not been recorded")
    review = json.loads(review_path.read_text())
    if review.get("verdict") != "approved" or review.get("manifest_sha256") != sha(args.manifest):
        parser.error("Independent review does not approve this exact manifest")
    if args.binary is None:
        parser.error("--binary must name the actual compiled executable")
    binary = native_file(args.binary)
    before_changes = changes(manifest)
    if before_changes:
        parser.error("Reviewed inputs changed; re-propagation and independent review required: " + ", ".join(before_changes))
    os.environ["INTENT_WORK_TEST_BINARY"] = str(binary)
    os.environ["INTENT_REVIEW_TEST_BINARY"] = str(binary)
    os.environ["INTENT_HOME"] = str(ROOT)
    facade = None
    if set(selected) & set(legacy_ids[:102]):
        facade = NativeFacade(binary, ROOT).install()
        from support import Fixture
        from test_allium import Allium
        facade.bind_cli_helpers(Fixture, Allium)
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromName(identity) for identity in selected)
    result = unittest.TextTestRunner(verbosity=2, resultclass=ObservedResult).run(suite)
    after_changes = changes(manifest)
    expected = Counter(selected)
    passed = result.wasSuccessful() and not result.skipped and not after_changes and (
        Counter(result.started) == expected and Counter(result.passed) == expected)
    failures = []
    for test, detail in result.failures + result.errors:
        identity = getattr(test, "_test_case", test).id()
        observations = result.commands.get(identity, [])
        missing = "Unknown command:" in detail or "Unknown argument:" in detail
        help_red = (identity.endswith(".test_help_advertises_work_commands") and observations
                    and observations[-1]["command"] == ["--help"] and observations[-1]["exit_code"] == 0)
        failures.append({"test": identity,
                         "classification": "unimplemented-public-interface" if missing else
                         "meaningful-semantic-red" if help_red else "conformance-failure",
                         "traceback": detail[:12000]})
    full = expected == Counter(all_ids)
    report = {"schema": "intent-work-execution-conformance/1",
        "created_at": datetime.now(timezone.utc).isoformat(), "binary": str(binary), "binary_sha256": sha(binary),
        "manifest": str(args.manifest), "manifest_sha256": sha(args.manifest),
        "independent_review_sha256": sha(review_path), "scope": "full" if full else "selected",
        "legacy_expected": len(legacy_ids), "work_expected": len(work_ids), "selected_tests": selected,
        "started_tests": result.started, "passed_tests": result.passed, "tests_run": result.testsRun,
        "failures": len(result.failures), "errors": len(result.errors), "skipped": [test.id() for test, _ in result.skipped],
        "missing_or_unexecuted": sorted((expected - Counter(result.started)).elements()),
        "unexpected_or_duplicate": sorted((Counter(result.started) - expected).elements()),
        "baseline_changes": after_changes, "selected_conformance_passes": bool(passed),
        "full_conformance_passes": bool(full and passed), "failures_and_errors": failures,
        "cli_observations": {name: [compact(item) for item in commands] for name, commands in result.commands.items()},
        "legacy_rpc_operations": dict(sorted(Counter(facade.operations).items())) if facade else {},
        "current_native_source_hashes": {str(p.relative_to(ROOT)): sha(p) for p in sorted((ROOT / "native/src").glob("*.rs"))},
        "limits": manifest["limits"]}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n")
    return 0 if passed else 1


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except TransportError as error:
        print("Native conformance transport error: " + str(error), file=sys.stderr)
        raise SystemExit(2)
