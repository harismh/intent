#!/usr/bin/env python3
"""Reviewed, disposable public-process application trial. Never changes the source repository.

The host is the retained deterministic protocol fixture, not a live coding agent.
All judgments written by this script are labeled synthetic local trial judgments.
Recorded process observations and artifacts come from actual command execution.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tarfile
import time
import traceback
from datetime import datetime, timezone

BASELINE = "ec6625e0894fa68d95a28b0a792014023d5b5922"
PYTHON_APP = "implementations/python/python_app.py"
JAVASCRIPT_APP = "implementations/javascript/javascript_app.mjs"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def save(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n")


def utc():
    return datetime.now(timezone.utc).isoformat()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--review", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    home, binary, output = args.repository.resolve(), args.binary.resolve(), args.output.resolve()
    approval = json.loads(args.review.read_text())
    reviewer = approval.get("reviewer", {})
    assert approval.get("schema") == "intent-rebuild-trial-review/1"
    assert approval.get("verdict") == "approved"
    assert approval.get("scope") == "disposable-application-trial"
    assert isinstance(reviewer.get("id"), str) and reviewer["id"].strip()
    assert reviewer.get("kind") in ("agent", "human")
    assert isinstance(approval.get("test_author"), str) and approval["test_author"].strip()
    assert reviewer["id"] != approval["test_author"]
    assert approval.get("runner_sha256") == sha(Path(__file__).read_bytes())
    direct_inputs = ("tests/work_execution_support.py", "tests/work_execution_host_fixture.py")
    assert set(approval.get("input_sha256", {})) == set(direct_inputs)
    for path in direct_inputs:
        assert approval["input_sha256"][path] == sha((home / path).read_bytes()), f"Reviewed direct trial input changed: {path}"
    assert not output.exists(), "Use a fresh report directory; previous evidence is immutable"
    output.mkdir(parents=True)
    sys.path.insert(0, str(home / "tests"))
    os.environ["INTENT_WORK_TEST_BINARY"] = str(binary)
    from work_execution_support import PublicWorkFixture, FOCUS, TEST_FILE, write_json

    invocations, interventions, checkpoints = [], [], []
    step = "setup"
    started, started_utc = time.monotonic(), utc()
    report = {"schema": "intent-rebuild-application-trial/1", "status": "running",
              "baseline_source_commit": BASELINE, "binary_sha256": sha(binary.read_bytes()),
              "runner_sha256": sha(Path(__file__).read_bytes()), "review": approval,
              "started_at": started_utc, "host": "deterministic-codex-protocol-fixture",
              "limits": ["The scripted host does not perform live model work.",
                         "Fixture contributor identities are asserted locally; this metadata check is not authentication.",
                         "Finite cases do not establish complete semantic coverage.",
                         "No human productivity, model-token, or user-outcome measurement is claimed."],
              "source_pins": {}, "checkpoints": checkpoints, "scripted_interventions": interventions}

    def captured(argv, cwd, operation, thunk):
        begin, wall = time.monotonic(), utc()
        result = thunk()
        stdout = result.stdout if isinstance(result.stdout, bytes) else (result.stdout or "").encode()
        stderr = result.stderr if isinstance(result.stderr, bytes) else (result.stderr or "").encode()
        index = len(invocations) + 1
        refs = {}
        for name, body in (("stdout", stdout), ("stderr", stderr)):
            digest = sha(body)
            path = output / "bodies" / digest
            path.parent.mkdir(exist_ok=True)
            if path.exists():
                assert path.read_bytes() == body
            else:
                path.write_bytes(body)
            refs[name] = {"path": str(path.relative_to(output)), "sha256": digest, "byte_length": len(body)}
        invocations.append({"sequence": index, "operation": operation, "argv": list(map(str, argv)),
                            "cwd": str(cwd), "started_at": wall, "ended_at": utc(),
                            "wall_ms": (time.monotonic() - begin) * 1000,
                            "exit_code": result.returncode, **refs})
        save(output / "invocations.json", invocations)
        return result

    class Trial(PublicWorkFixture):
        def raw(self, *argv, timeout=60):
            result = captured([self.binary, *argv], home, "intent", lambda: subprocess.run(
                [str(self.binary), *map(str, argv)], cwd=home, env=self.env,
                capture_output=True, text=True, timeout=timeout))
            return self.record_command(argv, result)

        def git(self, *argv, root=None):
            directory = Path(root or self.repo)
            result = captured(["git", "-C", directory, *argv], home, "git", lambda: subprocess.run(
                ["git", "-C", str(directory), *map(str, argv)], cwd=home, capture_output=True, text=True))
            assert result.returncode == 0, result.stderr
            return result.stdout.strip()

        def background(self, *argv):
            invocation = super().background(*argv)
            self.background_started = (time.monotonic(), utc())
            self.unreported_background = invocation
            return invocation

        def finish(self, invocation, allowed=(0,), capture_timeout=20):
            child, argv = invocation
            begin, wall = self.background_started
            def wait_for_owned_child():
                stdout, stderr = child.communicate(timeout=capture_timeout)
                return subprocess.CompletedProcess(child.args, child.returncode, stdout, stderr)
            result = captured(child.args, home, "intent-background", wait_for_owned_child)
            invocations[-1].update(started_at=wall, wall_ms=(time.monotonic()-begin)*1000, exit_code=child.returncode)
            save(output / "invocations.json", invocations)
            self.record_command(argv, result)
            self.unreported_background = None
            assert child.returncode in allowed, (child.returncode, result.stdout, result.stderr)
            return result

        def wait_for_initial_goal(self, invocation, label):
            # This includes Git materialization and preparation, not a domain
            # execution deadline. Keep every later process assertion unchanged.
            child, _ = invocation
            begin = time.monotonic()
            observed = {"label": label, "started_at": utc(), "budget_ms": 60000,
                        "outcome": "waiting", "controller_exit_code": None}
            report.setdefault("readiness_waits", []).append(observed)
            try:
                while time.monotonic() - begin < 60:
                    if (self.path / (label + "-ready.json")).exists():
                        observed["outcome"] = "ready"
                        return
                    code = child.poll()
                    if code is not None:
                        observed.update(outcome="controller_exited", controller_exit_code=code)
                        self.fail("Owned controller exited before the host received the goal")
                    time.sleep(0.01)
                observed["outcome"] = "readiness_timeout"
                self.fail("Timed out waiting for host actually received the goal")
            finally:
                observed.update(ended_at=utc(), wall_ms=(time.monotonic()-begin)*1000)

    trial = Trial()
    serial = 0

    def core(operation, value, rejected=False):
        nonlocal serial
        serial += 1
        path = trial.path / f"trial-core-{serial}.json"
        write_json(path, value)
        argv = ["core", operation, "--store", trial.repo / "intent-records", "--input", path]
        if not rejected:
            return trial.cli(*argv)
        result = trial.raw(*argv)
        assert result.returncode in (1, 2), (result.returncode, result.stdout, result.stderr)
        rejected_body = json.loads(result.stderr or result.stdout)
        assert isinstance(rejected_body, dict) and rejected_body.get("error", {}).get("code")
        assert rejected_body["error"].get("message")
        return rejected_body

    def record(identity, kind, data, *, inputs=None, evidence=None, expected_revision=None):
        value = {"id": identity, "kind": kind, "subject": "money.value", "target": "python",
                 "inputs": inputs or [], "evidence": evidence or [],
                 "limits": ["Synthetic scripted trial judgment; independent script review is retained separately."], "data": data}
        if expected_revision:
            value["expected_revision"] = expected_revision
        return core("record", value)["record"]

    def checkpoint(name, evidence):
        checkpoints.append({"name": name, "at": utc(), "evidence": evidence})
        save(output / "report.json", report)

    def intervention(name, details):
        interventions.append({"name": name, "kind": "scripted-fixture-intervention", "at": utc(), "details": details})

    def refresh_design(summary):
        baseline, _ = trial.output("review-baseline", "--root", trial.repo,
            "--focus", FOCUS[0], "--focus", FOCUS[1], "--target", "python", "--target", "javascript",
            "--test", TEST_FILE, "--test", "implementations/javascript/javascript_tests.mjs",
            "--test", ".trial-tests/currency.py", "--test", ".trial-tests/currency.mjs",
            "--reconciliation", "work-reconciliation.json", "--test-author", "synthetic-trial-test-author", "--test-author-kind", "agent")
        trial.review_record(baseline)
        reviewed = {key: copy.deepcopy(value) for key, value in trial.review.items() if key != "fingerprint"}
        reviewed.update(revision=trial.review["revision"]+1, previous=trial.review["fingerprint"], baseline=baseline["id"],
                        summary=summary)
        trial.review = trial.review_record(reviewed)

    try:
        trial.setUp()
        current_sources = {path: (home / "examples/billing" / path).read_bytes() for path in (PYTHON_APP, JAVASCRIPT_APP)}
        for path, current in current_sources.items():
            command = ["git", "-C", str(home), "show", f"{BASELINE}:examples/billing/{path}"]
            old = captured(command, home, "immutable-source", lambda command=command: subprocess.run(command, capture_output=True))
            assert old.returncode == 0
            report["source_pins"][path] = {"baseline_sha256": sha(old.stdout), "candidate_sha256": sha(current)}
            (trial.repo / path).write_bytes(old.stdout)
        for path in ("specs/harness/rebuild/core.allium", "REBUILD.md", "tests/work_execution_support.py", "tests/work_execution_host_fixture.py"):
            report["source_pins"][path] = sha((home / path).read_bytes())
        intervention("load-before-fix-targets", "Exact ec6625e Git blobs in the disposable application, no manufactured failure")
        core("init", {"root": str(trial.repo), "project": "project.json"})
        trial.prepare_repository()
        probe = trial.repo / ".trial-tests/currency.py"
        probe.parent.mkdir()
        probe.write_text("import pathlib,sys,unittest\n"
                         "sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]/'implementations/python'))\n"
                         "from python_app import money\n"
                         "class CurrencyCase(unittest.TestCase):\n"
                         "    def test_usd(self): self.assertEqual(money(1,'USD')['currency'],'USD')\n"
                         "    def test_empty(self): self.assertEqual(money(1,'')['currency'],'')\n"
                         "    def test_unicode(self): self.assertEqual(money(0,'日本円')['currency'],'日本円')\n"
                         "if __name__=='__main__': unittest.main(verbosity=2)\n")
        js_probe = trial.repo / ".trial-tests/currency.mjs"
        js_probe.write_text("import assert from 'node:assert/strict';\n"
                            "import { money } from '../implementations/javascript/javascript_app.mjs';\n"
                            "for (const currency of ['USD','','日本円']) { assert.equal(money('1',currency).currency,currency); }\n")
        inputs = [{"kind": "test", "key": "currency-cases", "path": str(probe)},
                  {"kind": "implementation", "key": "python-money", "path": str(trial.repo / PYTHON_APP)}]

        def run_currency(label, target):
            return core("run", {"id": f"currency-{label}-{target}", "subject": "money.value", "target": target,
                "argv": ["python3", "-B", str(probe)] if target == "python" else ["node", str(js_probe)],
                "cwd": str(trial.repo), "timeout_ms": 5000, "adapter": "unittest" if target == "python" else "exit_status",
                "inputs": inputs if target == "python" else [
                    {"kind": "test", "key": "javascript-currency-cases", "path": str(js_probe)},
                    {"kind": "implementation", "key": "javascript-money", "path": str(trial.repo / JAVASCRIPT_APP)}]})["record"]

        step = "known-currency-counterexample"
        before = {target: run_currency("before", target) for target in ("python", "javascript")}
        assert all(value["data"]["outcome"] == "failed" for value in before.values()), before
        assert before["python"]["data"]["tests"] == {"passed": 2, "failed": 1, "skipped": 0, "total": 3}
        finding = core("finding", {"action": "open", "id": "trial-empty-currency", "subject": "money.value", "target": "python",
            "observed_revision": trial.pins()["money.value"], "evidence": [before["python"]["id"]],
            "counterexample": "Money.currency is String without a nonempty constraint; empty currency raises.", "blocking": True})["record"]
        checkpoint(step, {target: value["id"] for target, value in before.items()})

        step = "explicit-intent-question-and-decision"
        decision_data = {"status": "open", "question": "Should empty currency be rejected or retain the current String domain?",
                         "rationale": "The implementation and canonical Allium disagree.",
                         "supplier": {"id": "synthetic-trial-intent-reviewer", "kind": "agent"}}
        decision = record("trial-currency-policy", "decision", decision_data)
        blocked = core("gate", {"boundary": "implementation", "subject": "money.value", "target": "python"})
        assert blocked["gate"]["outcome"] == "blocked"
        decision_data.update(status="resolved", choice="Keep the existing unrestricted String currency domain.",
                             rationale="The canonical source has no nonempty constraint; correct the implementation.")
        decision = record("trial-currency-policy", "decision", decision_data, expected_revision=decision["revision"])
        intervention("record-intent-decision", "Scripted policy choice preserves the already-reviewed canonical String domain")
        checkpoint(step, {"decision": decision["id"], "revision": decision["revision"],
                          "blocker_query_wall_ms": invocations[-2]["wall_ms"]})

        step = "apply-maintained-correction-and-resolve"
        for path, source in current_sources.items():
            (trial.repo / path).write_bytes(source)
        intervention("apply-maintained-target-correction", "Copy the exact current maintained target files identified in source_pins")
        correction = trial.commit("Apply independently reviewed maintained currency correction")
        after = {target: run_currency("after", target) for target in ("python", "javascript")}
        assert all(value["data"]["outcome"] == "succeeded" for value in after.values()), after
        assert after["python"]["data"]["tests"] == {"passed": 3, "failed": 0, "skipped": 0, "total": 3}
        snap = core("snapshot", {})
        found = core("query", {"snapshot": snap["snapshot"]["id"], "kind": "findings", "subject": "money.value", "target": "python", "max_bytes": 65536})
        assert any(item == finding for item in found["items"]), "Green tests cannot mutate the finding"
        review = record("trial-currency-resolution-review", "implementation_review", {"verdict": "approved",
            "reviewer": {"id": "synthetic-trial-resolution-reviewer", "kind": "agent"},
            "summary": "The unchanged native empty-currency assertion and USD/Unicode controls now pass.",
            "resolved_findings": [finding["id"]]}, inputs=inputs, evidence=[after["python"]["id"]])
        resolved = core("finding", {"action": "resolve", "resolution_kind": "implementation_correction", "id": finding["id"],
            "expected_revision": finding["revision"], "reason": "Actual correction plus exact scoped run/review references.",
            "correcting_change": correction, "evidence": [after["python"]["id"], review["id"]]})["record"]
        assert resolved["data"]["status"] == "resolved"
        refresh_design("Synthetic trial metadata: current explicit currency decision and independently reviewed currency assertions.")
        intervention("refresh-design-after-explicit-policy", "The new decision changed the canonical review basis; capture and review its exact current baseline before work.")
        trial.base = trial.commit("Retain corrected evidence and explicit finding resolution")
        checkpoint(step, {"correction": correction, "finding_revision": resolved["revision"],
                          "runs": {target: value["id"] for target, value in after.items()}})

        step = "owned-supervisor-interruption-and-explicit-resume"
        trial.create("interrupted")
        barrier = trial.path / "interrupted-go"
        trial.configure_host(label="interrupted-first", gate=str(barrier), authority_repo=str(trial.repo))
        invocation = trial.background(*trial.launch_args("interrupted", "first"))
        trial.wait_for_initial_goal(invocation, "interrupted-first")
        trial.await_host_observation("interrupted", "first")
        trial.wait_for(lambda: trial.current(trial.show("interrupted"))["observation"]["session_id"] == "fixture-session-0001", "retained session")
        initial = trial.current(trial.show("interrupted"))
        invocation[0].send_signal(signal.SIGTERM)
        intervention("interrupt-owned-supervisor", "SIGTERM sent only to the Popen child owned by this script")
        trial.finish(invocation, (1,))
        stopped = trial.current(trial.show("interrupted"))
        assert stopped["status"] == "stopped" and stopped["observation"]["quiescent"] is True
        assert stopped["observation"]["diagnostic"] == "supervisor_interrupted"
        trial.cli(*trial.work_args("work-recover", "interrupted"))
        trial.configure_host(label="interrupted-second")
        trial.launch("interrupted", "second", previous="first")
        continued = trial.current(trial.show("interrupted"))
        delivered = trial.captured("interrupted-second")
        assert delivered["stdin"].strip() and "resume" in delivered["argv"] and "fixture-session-0001" in delivered["argv"]
        assert continued["workspace"] == initial["workspace"] and continued["parent_attempt"] == "first"
        checkpoint(step, {"work": "interrupted", "first": stopped, "continuation": continued})

        step = "requirement-change-invalidates-continuation"
        requirement = {key: copy.deepcopy(value) for key, value in trial.requirement.items() if key != "fingerprint"}
        requirement.update(revision=trial.requirement["revision"]+1, previous=trial.requirement["fingerprint"],
                           outcome="Preserve empty and Unicode currency exactly while retaining billing and exact arithmetic behavior.")
        trial.requirement = trial.review_record(requirement)
        trial.configure_host(label="stale-continuation")
        rejected = trial.reject(trial.launch_args("interrupted", "third", previous="second"))
        assert not (trial.path / "stale-continuation-captured.json").exists()
        assert trial.show("interrupted")["current_attempt"] == "second"
        intervention("clarify-requirement", "Publish a successor requirement; no existing task requirement or approval is silently rewritten")
        checkpoint(step, {"requirement": trial.requirement, "rejection": rejected})

        step = "review-new-basis-and-adopt-exact-delivery"
        refresh_design("Synthetic trial metadata; exact source-derived currency cases are independently reviewed with this script.")
        trial.base = trial.commit("Current clarified requirement and refreshed exact test baseline")
        trial.create("delivery")
        task = core("task", {"id": "trial-delivery", "purpose": "delivery", "subject": FOCUS[0], "target": "python",
            "requirements": [], "findings": [finding["id"]], "dependencies": [], "work_id": "delivery"})["record"]
        trial.configure_host(label="delivery")
        trial.launch("delivery", "delivery-first")
        trial.handoff("delivery")
        accepted = trial.adopt(trial.base)
        work = trial.complete(accepted, "delivery")
        complete = core("complete", {"id": task["id"], "expected_revision": task["revision"],
            "deliverable": "accepted:"+accepted, "limits": ["Disposable scripted trial; no live-agent productivity claim."]})["record"]
        assert work["completion"]["source_commit"] == trial.base and complete["data"]["status"] == "completed"
        assert trial.accepted_basis() == accepted
        checkpoint(step, {"source_commit": trial.base, "accepted_basis": accepted,
                          "work_completion": work["completion"], "task": complete})
        report["status"] = "passed"
    except BaseException as error:
        report.update(status="failed", failed_step=step, error={"type": type(error).__name__, "message": str(error)})
        (output / "failure.txt").write_text(traceback.format_exc())
    finally:
        pending = getattr(trial, "unreported_background", None)
        if pending is not None:
            child, argv = pending
            code = child.poll()
            if code is not None:
                try:
                    # A rejected launch may exit before a ready marker exists.
                    # Retain its actual result without masking the original failure.
                    trial.finish(pending, (code,), capture_timeout=2)
                except BaseException as error:
                    report["background_capture_error"] = {"type": type(error).__name__, "message": str(error),
                                                          "argv": list(map(str, child.args))}
            else:
                report["uncompleted_background"] = {"argv": list(map(str, child.args)),
                    "observation": "Controller completion was not observed at report time; no exit or output is inferred."}
        report["binary_sha256_after"] = sha(binary.read_bytes()) if binary.is_file() else None
        if report["binary_sha256_after"] != report["binary_sha256"]:
            report.update(status="failed", execution_input_drift={"input":"native binary",
                "before":report["binary_sha256"],"after":report["binary_sha256_after"]})
        report.update(ended_at=utc(), wall_ms=(time.monotonic()-started)*1000,
                      measurements={"observed_commands": len(invocations),
                          "stdout_stderr_transport_bytes": sum(item["stdout"]["byte_length"]+item["stderr"]["byte_length"] for item in invocations),
                          "model_tokens": None, "human_reasoning_latency_ms": None,
                          "human_interventions": None, "scripted_interventions": len(interventions)})
        if hasattr(trial, "path") and trial.path.exists():
            with tarfile.open(output / "disposable-workspace.tar.gz", "w:gz") as archive:
                archive.add(trial.path, arcname="disposable-workspace")
            report["retained_workspace"] = {"path": "disposable-workspace.tar.gz",
                "sha256": sha((output / "disposable-workspace.tar.gz").read_bytes())}
        save(output / "invocations.json", invocations)
        save(output / "report.json", report)
        trial.doCleanups()
    print(json.dumps({"status": report["status"], "report": str(output / "report.json"), "failed_step": report.get("failed_step")}))
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())
