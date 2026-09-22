"""Replay test-design counterexamples; these are not native target evidence."""
import hashlib
import json
from pathlib import Path
import sys
import types


def hypothetical_app(mode):
    """Interpret the Allium contract, optionally introducing a named defect."""
    app = types.ModuleType("app")

    class Rejected(Exception):
        pass

    def create(current, identity, expires_at):
        if current is not None:
            raise Rejected("Existing hold")
        return {"id": identity, "expires_at": expires_at, "status": "open"}

    def expire(hold, tick):
        ready = tick > hold["expires_at"] if mode == "strict-greater" else tick >= hold["expires_at"]
        if hold["status"] != "open" or not ready:
            raise Rejected("Unavailable expiry")
        return {**hold, "status": "expired"}

    def available(record, tick):
        if record is None:
            return {"create"}
        if mode == "hardcoded-zero":
            ready = tick > 0
        elif mode == "strict-greater":
            ready = tick > record["expires_at"]
        else:
            ready = tick >= record["expires_at"]
        return {"expire"} if record["status"] == "open" and ready else set()

    app.Rejected, app.create, app.expire, app.available = Rejected, create, expire, available
    return app


def run_groups(path, mode):
    previous = sys.modules.get("app")
    sys.modules["app"] = hypothetical_app(mode)
    try:
        namespace = {"__name__": "test_design_counterexample"}
        exec(compile(path.read_text(), str(path), "exec"), namespace)
        results = {}
        for identity, test in namespace["GROUPS"].items():
            try:
                test()
                results[identity] = {"outcome": "passed"}
            except Exception as exc:
                results[identity] = {"outcome": "failed", "details": type(exc).__name__ + ": " + str(exc)}
        return results
    finally:
        if previous is None:
            sys.modules.pop("app", None)
        else:
            sys.modules["app"] = previous


def main():
    here = Path(__file__).resolve().parent
    paths = {"draft": here / "draft-tests.py", "reviewed": here.parent / "trial" / "implementations" / "python" / "tests.py"}
    snapshots = {name: json.loads((here / filename).read_text()) for name, filename in
                 (("draft", "draft-baseline.json"), ("reviewed", "reviewed-baseline.json"))}
    modes = ("source-control", "strict-greater", "hardcoded-zero")
    output = {"purpose": "Supplementary test-design discrimination, not real implementation evidence", "baselines": {}}
    for name, path in paths.items():
        expected = snapshots[name]["files"]["implementations/python/tests.py"]
        before = hashlib.sha256(path.read_bytes()).hexdigest()
        if before != expected:
            raise ValueError("Test baseline changed: " + str(path))
        results = {mode: run_groups(path, mode) for mode in modes}
        if hashlib.sha256(path.read_bytes()).hexdigest() != before:
            raise ValueError("Tests changed during replay")
        output["baselines"][name] = {"tests_sha256": before, "counterexamples": results}
    for name, failures in (("draft", (0, 0, 0)), ("reviewed", (0, 3, 1))):
        for mode, expected in zip(modes, failures):
            results = output["baselines"][name]["counterexamples"][mode]
            actual = sum(row["outcome"] == "failed" for row in results.values())
            if actual != expected:
                raise AssertionError((name, mode, expected, actual))
    print(json.dumps(output, indent=2))


if __name__ == "__main__":
    main()
