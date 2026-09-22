"""Exact committed CLI help boundary; no compilation or implementation imports.

This small target is intentionally red on the preserved pre-change binary.
The controller commits the binary and its source/build provenance beforehand.
"""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys


CHECK_IDS = {"help.review-commands", "help.surface", "help.invocation"}
REQUIRED = {"review-init", "review-record", "review-baseline", "review-check"}
ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "artifacts/dogfood/intent"


def check():
    result = subprocess.run([str(BINARY), "--help"], cwd=ROOT,
                            capture_output=True, text=True, timeout=4)
    assert result.returncode == 0, f"--help exit {result.returncode}: {result.stderr}"
    # Tokens must match exactly; substrings such as old-review-check do not count.
    tokens = set(re.findall(r"(?<![A-Za-z0-9_-])[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)+(?![A-Za-z0-9_-])",
                            result.stdout))
    missing = sorted(REQUIRED - tokens)
    assert not missing, "Missing review commands from --help: " + ", ".join(missing)
    binary_hash = hashlib.sha256(BINARY.read_bytes()).hexdigest()
    inventory = json.loads((ROOT / "build-inputs.json").read_text())
    assert inventory["schema"] == "intent-dogfood-build-inputs/1"
    paths = inventory["paths"]
    assert paths and len(paths) == len(set(paths)), "Build input inventory is not unique"
    receipt = json.loads((ROOT / "artifacts/dogfood/build-provenance.json").read_text())
    assert receipt["schema"] == "intent-dogfood-build/1"
    assert receipt["exit_code"] == 0, "Build did not succeed"
    assert isinstance(receipt["build_command"], list) and receipt["build_command"], "No build argv retained"
    assert all(isinstance(arg, str) and arg for arg in receipt["build_command"]), "Invalid build argv"
    assert receipt["binary"] == {"path": "artifacts/dogfood/intent", "sha256": binary_hash}, "Binary differs from build receipt"
    assert set(receipt["source_files"]) == set(paths), "Build receipt omitted or added declared source inputs"
    assert set(receipt["toolchain"]) == {"cargo", "rustc"}
    assert all(isinstance(value, str) and value.strip() for value in receipt["toolchain"].values())
    target = next(item for item in json.loads((ROOT / "targets.json").read_text())["targets"]
                  if item["id"] == "native-dogfood")
    assert set(paths) <= set(target["artifacts"]), "Source inputs are not declared target artifacts"
    for name in paths:
        path = Path(name)
        assert not path.is_absolute() and ".." not in path.parts, "Unsafe build input"
        source = ROOT / path
        assert source.is_file() and not source.is_symlink(), "Missing or aliased build input: " + name
        assert receipt["source_files"][name] == hashlib.sha256(source.read_bytes()).hexdigest(), "Source differs from build receipt: " + name
    return "All four review commands advertised; exact source/build/binary identities checked; binary sha256=" + binary_hash


def main():
    request = json.load(sys.stdin)
    try:
        observed_details = check()
        observed_outcome = "passed"
    except Exception as error:
        observed_outcome = "failed"
        observed_details = type(error).__name__ + ": " + str(error)
    results = []
    for item in request["checks"]:
        try:
            assert item["id"] in CHECK_IDS, "Unknown check: " + str(item["id"])
            details = observed_details
            outcome = observed_outcome
        except Exception as error:
            outcome = "failed"
            details = type(error).__name__ + ": " + str(error)
        results.append({"check_id": item["id"], "outcome": outcome, "details": details})
    print(json.dumps({"schema": "intent-test-results/1", "request_id": request["request_id"],
                      "results": results}))
    return 0 if results and all(item["outcome"] == "passed" for item in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
