"""Run the independently reviewed additive help regression on a native binary.

This records one bounded supplement. It never claims the frozen main suite ran.
"""

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from rust_facade import native_file
from test_help_discovery import HelpDiscovery


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "reports/work-execution/help-regression/conformance.json")
    args = parser.parse_args()
    if args.output.exists():
        parser.error("Retained evidence already exists; choose a new --output path")
    manifest_path = ROOT / "reports/work-execution/help-regression/test-coverage-v1.json"
    manifest = json.loads(manifest_path.read_text())
    review_path = ROOT / manifest["independent_review"]
    review = json.loads(review_path.read_text())
    if review.get("verdict") != "approved" or review.get("manifest_sha256") != sha(manifest_path):
        parser.error("Independent review must approve this exact supplemental manifest")
    def changes():
        return [name for name, expected in manifest["baseline_files"].items()
                if not (ROOT / name).is_file() or sha(ROOT / name) != expected]
    if changes():
        parser.error("Supplemental reviewed input changed: " + ", ".join(changes()))
    binary = native_file(args.binary)
    os.environ["INTENT_HELP_TEST_BINARY"] = str(binary)
    case = HelpDiscovery("test_review_commands_are_discoverable")
    if manifest["tests"] != [case.id()]:
        parser.error("Unexpected supplemental test identity")
    result = unittest.TextTestRunner(verbosity=2).run(unittest.TestSuite([case]))
    observation = getattr(case, "observation", None)
    success = result.wasSuccessful() and result.testsRun == 1 and not result.skipped and not changes()
    failures = [{"test": test.id(), "traceback": detail,
                 "classification": "meaningful-semantic-red" if observation and observation["exit_code"] == 0
                 else "conformance-failure"} for test, detail in result.failures + result.errors]
    report = {"schema": "intent-help-discovery-conformance/1", "created_at": datetime.now(timezone.utc).isoformat(),
        "scope": "one additive help regression; main189-case profile is separate",
        "binary": str(binary), "binary_sha256": sha(binary), "manifest_sha256": sha(manifest_path),
        "independent_review_sha256": sha(review_path), "tests_run": result.testsRun,
        "failures": len(result.failures), "errors": len(result.errors), "skipped": len(result.skipped),
        "baseline_changes": changes(), "regression_passes": success, "observation": observation,
        "failures_and_errors": failures, "limits": manifest["limits"]}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("x") as handle:
        handle.write(json.dumps(report, indent=2) + "\n")
    return 0 if success else 1


if __name__ == "__main__":
    raise SystemExit(main())
