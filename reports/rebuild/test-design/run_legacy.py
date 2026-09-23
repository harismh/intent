"""Execute the original 205 counterexamples against a selected native binary.

The immutable Git source supplies case identities and test/helper bytes. Historical
migration manifest chains are not current gates. Nothing here transforms service
results, changes expected answers, or treats unavailable legacy APIs as passes.
This contributor runner is not part of the product runtime.
"""
from __future__ import annotations

import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import importlib
import json
import os
import shutil
import stat
from pathlib import Path
import subprocess
import sys
import unittest

BASELINE = "ec6625e0894fa68d95a28b0a792014023d5b5922"
ROOT = Path(__file__).resolve().parents[3]
PROFILE = "reports/rust-only-promotion/propagate-v1/test-coverage-v1.json"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def git(*args):
    return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=ROOT)


def original(path):
    return git("show", f"{BASELINE}:{path}")


def original_json(path):
    return json.loads(original(path))


def inventory():
    profile = original_json(PROFILE)
    prior = original_json(profile["prior_case_identities"])["case_ids"]
    ids = prior + [entry["id"] for entry in profile["tests"]]
    if len(ids) != 205 or len(set(ids)) != 205:
        raise RuntimeError("Immutable source does not contain the exact 205 distinct case identities")
    # Freeze the imported original tests plus their transport and fixture helpers.
    # Historical entrypoint runners are not loaded and are not current test inputs.
    modules = {identity.split(".")[0] for identity in ids}
    paths = ["tests/" + name + ".py" for name in sorted(modules)]
    paths += ["tests/rust_facade.py", "tests/support.py", "tests/work_execution_support.py",
              "tests/work_execution_host_fixture.py", "tests/work_execution_descendant_fixture.py"]
    # The original test bodies copy these application assertions and configuration.
    # Application implementation bytes are observed, not frozen by test design.
    fixtures = git("ls-tree", "-r", "--name-only", BASELINE, "examples/billing").decode().splitlines()
    paths += [path for path in fixtures if (path.endswith(".allium") or path.endswith(".json")
              or "_tests." in path)]
    # Preservation fixture data is actually consumed by three original tests.
    paths += ["reports/rust-only-promotion/propagate-v1/archive-expectations.json",
              "reports/rust-only-promotion/propagate-v1/preservation-seed.zip"]
    pins = {path: {"sha256": sha(original(path)),
                   "executable": bool(int(git("ls-tree", BASELINE, path).split()[0], 8) & 0o111)}
            for path in sorted(set(paths))}
    return ids, pins


def changed(pins):
    return [path for path, pin in pins.items()
            if not (ROOT / path).is_file() or sha((ROOT / path).read_bytes()) != pin["sha256"]
            or bool((ROOT / path).stat().st_mode & 0o111) != pin["executable"]]


def state():
    index = Path(git("rev-parse", "--git-path", "index").decode().strip())
    if not index.is_absolute():
        index = ROOT / index
    paths = set()
    for directory in ("native/src", "native/vendor/allium-tools/crates/allium-parser/src", "examples/billing"):
        paths.update(path for path in (ROOT / directory).rglob("*")
                     if path.is_file() and "__pycache__" not in path.parts)
    paths.update(ROOT / name for name in ("native/Cargo.toml", "native/Cargo.lock", "native/build.rs",
                 "bin/intent", "trials/portable-retrieval/host_bridge.py"))
    methods = {sys.executable, os.environ.get("INTENT_ALLIUM"),
               str(ROOT / ".tools/allium/bin/allium"),
               *(shutil.which(name) for name in ("python3", "node", "allium"))}
    paths.update(Path(path) for path in methods if path and Path(path).is_file())
    return {"head": git("rev-parse", "HEAD").decode().strip(),
            "refs": git("for-each-ref", "--format=%(objectname) %(refname)").decode(),
            "index_sha256": sha(index.read_bytes()) if index.exists() else None,
            "runtime_inputs": {str(path): {"sha256": sha(path.read_bytes()),
                                "mode": stat.S_IMODE(path.stat().st_mode)} if path.is_file() else None
                               for path in sorted(paths)}}


class ObservedResult(unittest.TextTestResult):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.started = []
        self.passed = []

    def startTest(self, test):
        self.started.append(test.id())
        super().startTest(test)

    def addSuccess(self, test):
        self.passed.append(test.id())
        super().addSuccess(test)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--approval", type=Path)
    parser.add_argument("--test", action="append", default=[])
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    ids, pins = inventory()
    selected = args.test or ids
    if len(set(selected)) != len(selected) or set(selected) - set(ids):
        parser.error("Selected case identities must be distinct members of immutable original205")
    if args.list:
        print("\n".join(selected))
        return 0
    if args.binary is None or args.output is None or args.approval is None:
        parser.error("Execution requires --binary, a fresh --output, and independent --approval")
    output = args.output.resolve()
    if output.exists() or (ROOT in output.parents and ROOT / "reports/rebuild" not in output.parents):
        parser.error("Output must be fresh and outside the checkout or under reports/rebuild")
    approval_bytes = args.approval.read_bytes()
    approval = json.loads(approval_bytes)
    runner_hash = sha(Path(__file__).read_bytes())
    pins_hash = sha(json.dumps(pins, sort_keys=True, separators=(",", ":")).encode())
    reviewer = approval.get("reviewer", {})
    author = approval.get("test_author")
    if (approval.get("schema") != "intent-rebuild-test-review/1"
            or approval.get("scope") != "original205-regression-runner"
            or approval.get("verdict") != "approved"
            or not isinstance(reviewer, dict)
            or reviewer.get("kind") not in ("agent", "human")
            or not isinstance(reviewer.get("id"), str) or not reviewer["id"].strip()
            or not isinstance(author, str) or not author.strip()
            or reviewer["id"] == author
            or approval.get("baseline_source_commit") != BASELINE
            or approval.get("runner_sha256") != runner_hash
            or approval.get("baseline_inputs_sha256") != pins_hash):
        parser.error("Independent review must approve this runner and immutable test input selection")
    before_changes = changed(pins)
    if before_changes:
        parser.error("Original test logic or fixtures changed: " + ", ".join(before_changes))
    sys.path.insert(0, str(ROOT / "tests"))
    from rust_facade import NativeFacade, native_file
    binary = native_file(args.binary)
    binary_hash = sha(binary.read_bytes())
    for key in ("INTENT_REVIEW_TEST_BINARY", "INTENT_WORK_TEST_BINARY", "INTENT_HELP_TEST_BINARY",
                "INTENT_PROMOTION_TEST_BINARY"):
        os.environ[key] = str(binary)
    os.environ["INTENT_HOME"] = str(ROOT)
    os.environ["PYTHONDONTWRITEBYTECODE"] = "1"
    sys.dont_write_bytecode = True
    facade = NativeFacade(binary, ROOT).install()
    from support import Fixture
    from test_allium import Allium
    facade.bind_cli_helpers(Fixture, Allium)
    actual = []
    for qualified in sorted({identity.rsplit(".", 1)[0] for identity in ids}):
        module, name = qualified.rsplit(".", 1)
        case_type = getattr(importlib.import_module(module), name)
        actual.extend(case.id() for case in unittest.defaultTestLoader.loadTestsFromTestCase(case_type))
    if Counter(actual) != Counter(ids):
        parser.error("Actual discovery differs from the original205 identities")
    before = state()
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromName(name) for name in selected)
    result = unittest.TextTestRunner(verbosity=2, resultclass=ObservedResult).run(suite)
    after_changes = changed(pins)
    after = state()
    expected = Counter(selected)
    preservation = (before == after and not after_changes and sha(binary.read_bytes()) == binary_hash
                    and args.approval.read_bytes() == approval_bytes
                    and sha(Path(__file__).read_bytes()) == runner_hash)
    passed = (result.wasSuccessful() and not result.skipped and not result.expectedFailures
              and not result.unexpectedSuccesses and preservation
              and Counter(result.started) == expected and Counter(result.passed) == expected)
    report = {"schema": "intent-rebuild-legacy-conformance/1",
              "created_at": datetime.now(timezone.utc).isoformat(),
              "baseline_source_commit": BASELINE,
              "baseline_inputs": pins, "baseline_inputs_sha256": pins_hash,
              "runner_sha256": runner_hash, "approval_sha256": sha(approval_bytes),
              "binary": str(binary), "binary_sha256": binary_hash,
              "selected_tests": selected, "started_tests": result.started, "passed_tests": result.passed,
              "tests_run": result.testsRun, "failures": len(result.failures), "errors": len(result.errors),
              "skipped": [test.id() for test, _ in result.skipped],
              "missing_or_unexecuted": sorted((expected - Counter(result.started)).elements()),
              "unexpected_or_duplicate": sorted((Counter(result.started) - expected).elements()),
              "source_changes": after_changes, "preservation_passes": preservation,
              "selected_conformance_passes": bool(passed),
              "full_original205_conformance_passes": bool(passed and expected == Counter(ids)),
              "failures_and_errors": [{"test": test.id(), "traceback": detail}
                                      for test, detail in result.failures + result.errors],
              "state_before": before, "state_after": after,
              "legacy_rpc_operations": dict(Counter(facade.operations)),
              "limits": ["These case identities preserve historical counterexamples, not permanent public wire compatibility.",
                         "Unsupported interfaces and errors remain failures; no oracle or result normalization is added.",
                         "Process census requires host permission; denial is infrastructure evidence, not semantic red.",
                         "Review metadata validates recorded distinct identities but does not authenticate or attest reviewers.",
                         "Runtime source/tool preservation covers recorded paths and resolved local executables, not transitive OS/library attestation."]}
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("x") as stream:
        json.dump(report, stream, indent=2)
        stream.write("\n")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
