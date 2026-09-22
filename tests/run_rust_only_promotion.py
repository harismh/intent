"""Run the reviewed Rust-only profile without altering historical runners or tests.

The explicit preservation seed resolves only retired/evolved original paths.
It never supplies implementation answers or masks a changed test body. --list
prints the reviewed inventory; it does not execute tests or claim conformance.
"""
import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import importlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import unittest
import zipfile


ROOT = Path(__file__).resolve().parents[1]
PROFILE = ROOT / "reports/rust-only-promotion/propagate-v1/test-coverage-v1.json"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    return json.loads(path.read_text())


def baseline_changes(profile):
    changed = [name for name, pin in profile["baseline_files"].items()
               if not (ROOT / name).is_file() or sha(ROOT / name) != pin["sha256"]
               or stat.S_IMODE((ROOT / name).stat().st_mode) != pin["mode"]]
    if changed:
        return changed
    expectations = read(ROOT / profile["archive_expectations"])["files"]
    lineage = read(ROOT / profile["historical_document_lineage"])
    for entry in lineage:
        source = ROOT / entry["manifest"]
        document = read(source).get("authorized_document_evolution", {}).get(entry["path"], {})
        if sha(source) != entry["manifest_sha256"] or any(document.get(key) != entry[key]
                for key in ("historical_sha256", "current_sha256")):
            changed.append("invalid historical document lineage: " + entry["path"])
    with zipfile.ZipFile(ROOT / profile["preservation_seed"]) as seed:
        if sorted(seed.namelist()) != sorted(expectations):
            changed.append("preservation seed inventory")
        for path, pin in expectations.items():
            info = seed.getinfo(pin["member"])
            if (hashlib.sha256(seed.read(info)).hexdigest() != pin["sha256"]
                    or stat.S_IMODE(info.external_attr >> 16) != pin["mode"]
                    or not stat.S_ISREG(info.external_attr >> 16)):
                changed.append("preservation seed identity: " + path)

    def matches(path, expected):
        seen = set()
        while (path, expected) not in seen:
            seen.add((path, expected))
            current = ROOT / path
            if current.is_file() and sha(current) == expected:
                return True
            pin = expectations.get(path)
            if pin and pin["sha256"] == expected:
                return True
            next_entries = [item for item in lineage
                            if item["path"] == path and item["historical_sha256"] == expected]
            if len(next_entries) != 1:
                return False
            expected = next_entries[0]["current_sha256"]
        return False

    for name, expected in profile["historical_manifests"].items():
        manifest = ROOT / name
        if not manifest.is_file() or sha(manifest) != expected:
            changed.append("historical manifest identity: " + name)
            continue
        for path, original_hash in read(manifest)["baseline_files"].items():
            if not matches(path, original_hash):
                changed.append(name + " -> " + path + " @ " + original_hash)
    return sorted(set(changed))


def authority():
    def git(*args):
        return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=ROOT).decode().strip()
    index = Path(git("rev-parse", "--git-path", "index"))
    if not index.is_absolute():
        index = ROOT / index
    return {"head": git("rev-parse", "HEAD"),
            "refs": git("for-each-ref", "--format=%(objectname) %(refname)"),
            "index_sha256": sha(index) if index.is_file() else None}


def implementation_state(paths):
    return {path: {"sha256": sha(ROOT / path), "mode": stat.S_IMODE((ROOT / path).stat().st_mode)}
            if (ROOT / path).is_file() else None for path in paths}


def compact(value):
    if isinstance(value, str) and len(value) > 6000:
        return {"preview": value[:4500] + "\n... compacted ...\n" + value[-500:],
                "bytes": len(value.encode()), "sha256": hashlib.sha256(value.encode()).hexdigest()}
    if isinstance(value, dict):
        return {key: compact(item) for key, item in value.items()}
    if isinstance(value, list):
        return [compact(item) for item in value]
    return value


class ObservedResult(unittest.TextTestResult):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.started = []
        self.passed = []
        self.observations = {}

    def startTest(self, test):
        self.started.append(test.id())
        super().startTest(test)

    def addSuccess(self, test):
        self.passed.append(test.id())
        super().addSuccess(test)

    def stopTest(self, test):
        self.observations[test.id()] = compact({"commands": getattr(test, "commands", []),
                                               "observation": getattr(test, "observation", None)})
        super().stopTest(test)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--manifest", type=Path, default=PROFILE)
    parser.add_argument("--scope", choices=("full", "prior", "promotion"), default="full")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    profile = read(args.manifest)
    prior = read(ROOT / profile["prior_case_identities"])["case_ids"]
    new = [item["id"] for item in profile["tests"]]
    all_ids = prior + new
    if len(prior) != 196 or len(set(all_ids)) != len(all_ids):
        parser.error("The exact prior196 plus distinct reviewed promotion identities are required")
    selected = prior if args.scope == "prior" else new if args.scope == "promotion" else all_ids
    if args.list:
        print("\n".join(selected))
        return 0
    if args.output is None or args.binary is None:
        parser.error("--binary and a fresh --output are required for execution")
    output = args.output.resolve()
    report_root = ROOT / "reports/rust-only-promotion"
    if output.exists() or (ROOT in output.parents and report_root not in output.parents):
        parser.error("Output must be fresh and outside the checkout or within reports/rust-only-promotion")
    review_path = ROOT / profile["independent_review"]
    if not review_path.is_file():
        parser.error("Independent test-design approval has not been recorded")
    review = read(review_path)
    if review.get("verdict") != "approved" or review.get("manifest_sha256") != sha(args.manifest):
        parser.error("Independent review must approve this exact current profile")
    control_before = {str(path.resolve()): sha(path) for path in (args.manifest, review_path)}
    before_changes = baseline_changes(profile)
    if before_changes:
        parser.error("Reviewed inputs changed: " + ", ".join(before_changes))

    sys.path.insert(0, str(ROOT / "tests"))
    from rust_facade import NativeFacade, native_file
    binary = native_file(args.binary)
    binary_hash = sha(binary)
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
    for qualified in sorted({name.rsplit(".", 1)[0] for name in all_ids}):
        module, name = qualified.rsplit(".", 1)
        case_type = getattr(importlib.import_module(module), name)
        actual.extend(case.id() for case in unittest.defaultTestLoader.loadTestsFromTestCase(case_type))
    if Counter(actual) != Counter(all_ids):
        parser.error("Actual case discovery differs from the exact prior196 and reviewed promotion IDs")
    implementation_before = implementation_state(profile["implementation_inputs"])
    authority_before = authority()
    suite = unittest.TestSuite(unittest.defaultTestLoader.loadTestsFromName(name) for name in selected)
    result = unittest.TextTestRunner(verbosity=2, resultclass=ObservedResult).run(suite)
    after_changes = baseline_changes(profile)
    implementation_after = implementation_state(profile["implementation_inputs"])
    authority_after = authority()
    expected = Counter(selected)
    preservation = (implementation_before == implementation_after and authority_before == authority_after
                    and sha(binary) == binary_hash
                    and all(Path(path).is_file() and sha(Path(path)) == expected_hash
                            for path, expected_hash in control_before.items()))
    passed = (result.wasSuccessful() and not result.skipped and not after_changes and preservation
              and Counter(result.started) == expected and Counter(result.passed) == expected)
    full = expected == Counter(all_ids)
    failures = [{"test": getattr(test, "_test_case", test).id(),
                 "classification": "assertion-failure", "traceback": detail}
                for test, detail in result.failures]
    errors = [{"test": getattr(test, "_test_case", test).id(),
               "classification": "execution-error", "traceback": detail}
              for test, detail in result.errors]
    report = {"schema": "intent-rust-only-conformance/1", "created_at": datetime.now(timezone.utc).isoformat(),
              "binary": str(binary), "binary_sha256": binary_hash, "binary_unchanged": sha(binary) == binary_hash,
              "manifest": str(args.manifest), "manifest_sha256": sha(args.manifest),
              "independent_review_sha256": sha(review_path), "scope": args.scope,
              "control_inputs_before": control_before,
              "prior_expected": len(prior), "promotion_expected": len(new),
              "selected_tests": selected, "started_tests": result.started, "passed_tests": result.passed,
              "tests_run": result.testsRun, "failures": len(result.failures), "errors": len(result.errors),
              "skipped": [test.id() for test, _ in result.skipped],
              "missing_or_unexecuted": sorted((expected - Counter(result.started)).elements()),
              "unexpected_or_duplicate": sorted((Counter(result.started) - expected).elements()),
              "baseline_changes": after_changes, "implementation_inputs_before": implementation_before,
              "implementation_inputs_after": implementation_after,
              "authority_before": authority_before, "authority_after": authority_after,
              "preservation_passes": preservation, "selected_conformance_passes": bool(passed),
              "full_conformance_passes": bool(full and passed), "failures_and_errors": failures + errors,
              "observations": result.observations, "legacy_rpc_operations": dict(Counter(facade.operations)),
              "legacy_cli_invocations": compact(facade.cli_events), "limits": profile["limits"]}
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("x") as stream:
        json.dump(report, stream, indent=2)
        stream.write("\n")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
