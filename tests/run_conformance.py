"""Run the acceptance suite and write a requirement-to-test matrix."""
import argparse
import inspect
import re
import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
from test_conformance import Conformance
from intent.service import write_json


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", default="reports/conformance.json")
    args = parser.parse_args()
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(Conformance)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    failed = {getattr(case, "_test_case", case).id() for case, _ in result.failures + result.errors}
    skipped = {case.id() for case, _ in result.skipped}
    tests = []
    for name, method in inspect.getmembers(Conformance, inspect.isfunction):
        if name.startswith("test_"):
            identity = f"test_conformance.Conformance.{name}"
            description = inspect.getdoc(method) or ""
            tests.append({"name": name, "requirements": re.findall(r"[A-Z]+-\d+", description), "description": description,
                          "result": "failed" if identity in failed else "skipped" if identity in skipped else "passed"})
    defined = sorted(set(re.findall(r"\[([A-Z]+-\d+)\]", (ROOT / "SPEC.md").read_text())))
    covered = {requirement for test in tests for requirement in test["requirements"]}
    output = Path(args.output)
    data = {"created_at": datetime.now(timezone.utc).isoformat(), "tests_run": result.testsRun, "failures": len(result.failures), "errors": len(result.errors), "skipped": len(result.skipped),
            "requirements": defined, "unmapped_requirements": sorted(set(defined) - covered), "tests": tests}
    write_json(output, data)
    lines = ["# Prototype conformance", "", f"{result.testsRun} tests; {len(result.failures)} failures; {len(result.errors)} errors; {len(result.skipped)} skipped.", "", "This matrix maps the draft's requirements to executable behavioral checks. It is not a proof of exhaustive conformance.", "", "| Requirement | Tests | Result |", "| --- | --- | --- |"]
    for requirement in defined:
        matches = [test for test in tests if requirement in test["requirements"]]
        lines.append(f"| {requirement} | " + ", ".join(f"`{t['name']}`" for t in matches) + " | " + ("PASS" if matches and all(t["result"] == "passed" for t in matches) else "INCOMPLETE") + " |")
    output.with_suffix(".md").write_text("\n".join(lines) + "\n")
    return 0 if result.wasSuccessful() and not data["unmapped_requirements"] else 1


if __name__ == "__main__":
    sys.exit(main())
