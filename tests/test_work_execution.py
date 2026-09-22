"""Independent public CLI contract for specs/harness/work-execution.allium.

Every repository/process is disposable. The host executable is a deterministic
NDJSON protocol fixture, never a model, review, witness, or adoption substitute.
The old 146 tests/helpers/runners are neither imported here nor modified.
"""

import copy
import json
import os
from pathlib import Path
import re
import signal
import shutil
import subprocess
import sys

from work_execution_support import (ACCEPTED_REF, FOCUS, ROOT, SELECTIONS, TEST_FILE,
                                    WORK_REF, PublicWorkFixture, digest, sha, signed, write_json)


class WorkExecution(PublicWorkFixture):
    def setup_work(self, **changes):
        self.prepare_repository()
        return self.create(**changes)

    def stopped(self, identity="work", outcome="succeeded"):
        state = self.show(identity)
        attempt = self.current(state)
        self.assertEqual(attempt["status"], "stopped")
        self.assertTrue(attempt["observation"]["quiescent"])
        self.assertEqual(attempt["observation"]["outcome"], outcome)
        self.assertNotEqual(state["status"], "completed")
        self.assertIsNone(state["completion"])
        return state, attempt

    def gate_launch(self, identity="work", attempt="first", previous=None, mode="success"):
        gate = self.path / (attempt + "-go")
        self.configure_host(mode, attempt, gate=str(gate), authority_repo=str(self.repo))
        invocation = self.background(*self.launch_args(identity, attempt, previous))
        self.wait_for(lambda: (self.path / (attempt + "-ready.json")).exists(), "fixture child ready")
        self.await_host_observation(identity, attempt)
        return invocation, gate

    def test_help_advertises_work_commands(self):
        """WE-05: already implemented --help must advertise the new public surface."""
        result = self.raw("--help")
        self.assertEqual(result.returncode, 0, result.stderr)
        tokens = set(re.findall(r"(?<![A-Za-z0-9_-])work-[a-z]+(?![A-Za-z0-9_-])", result.stdout))
        self.assertTrue({"work-create", "work-show", "work-launch", "work-status", "work-cancel",
                         "work-resume", "work-recover", "work-hold", "work-release",
                         "work-candidate", "work-complete"} <= tokens, result.stdout)

    def test_creation_retains_definition_and_append_only_history_without_checkout_changes(self):
        """WE-01/02: immutable references and byte-retained Git publication."""
        self.prepare_repository()
        (self.repo / "operator-staged.txt").write_text("operator staged\n")
        self.git("add", "operator-staged.txt")
        (self.repo / "operator-untracked.txt").write_text("operator untracked\n")
        before = self.preserved()
        first = self.create()
        first_oid = first["revision"]
        first_bytes = self.git("show", first_oid + ":work-execution.json")
        records = json.loads(first_bytes)["records"]
        self.assertEqual(first["status"], "pending")
        self.assertEqual(first["fence"], 0)
        self.assertIsNone(first["current_attempt"])
        self.assertEqual(first["attempts"], [])
        self.assertIsNone(first["hold"])
        self.assertIsNone(first["handoff"])
        self.assertIsNone(first["completion"])
        self.create("dependent", dependencies=["work"])
        now_records = json.loads(self.git("show", WORK_REF + ":work-execution.json"))["records"]
        self.assertEqual(now_records[:len(records)], records)
        self.assertEqual(self.git("show", first_oid + ":work-execution.json"), first_bytes)
        self.assertEqual({k: v for k, v in self.preserved().items() if k != "work"},
                         {k: v for k, v in before.items() if k != "work"})
        self.assertEqual(self.show()["definition"], first["definition"])
        for record in now_records:
            self.assertEqual(record["fingerprint"], digest({k: v for k, v in record.items() if k != "fingerprint"}))

    def test_invalid_definitions_and_references_fail_before_publication(self):
        """WE-01: every definition references exact canonical meaning and policy."""
        self.setup_work()
        valid = self.definition("other")
        mutations = [
            {"id": "work"}, {"id": "../escape"}, {"id": "bad.id"}, {"id": ""},
            {"schema": "intent-work-definition/9"}, {"unexpected": True},
            {"base_revision": "HEAD"}, {"base_revision": "0" * 40},
            {"requirements": []}, {"requirements": [{"id": "unknown", "revision": "0" * 64}]},
            {"requirements": [{"id": self.requirement["id"], "revision": "0" * 64}]},
            {"requirements": valid["requirements"] * 2}, {"focus": ["not.canonical"]},
            {"targets": ["missing-target"]}, {"targets": ["python", "python"]},
            {"dependencies": ["missing"]}, {"dependencies": ["other"]},
            {"dependencies": ["work", "work"]}, {"preparation_phase": "adoption"},
        ]
        for field, value in (("require_review", False), ("targets", ["python"]),
                             ("selections", {}), ("authority_fingerprint", "0" * 64),
                             ("configuration_fingerprint", "0" * 64), ("accepted_ref", "refs/heads/main")):
            acceptance = copy.deepcopy(valid["required_acceptance"])
            acceptance[field] = value
            mutations.append({"required_acceptance": acceptance})
        for change in mutations:
            with self.subTest(change=change):
                path = self.path / "invalid-definition.json"
                write_json(path, {**valid, **change})
                self.reject(["work-create", "--repository", self.repo, "--definition", path,
                             "--expected-revision", self.revision()])

    def test_stale_revision_and_existing_attempt_ids_do_not_launch_or_signal(self):
        """WE-02/03: CAS and global attempt identity precede host effects."""
        first = self.setup_work()
        self.create("other")
        self.reject(self.launch_args(expected=first["revision"]))
        self.launch()
        self.stopped()
        self.reject(self.launch_args("other", "first"))
        before = self.show()
        self.reject(self.work_args("work-cancel", fence=before["fence"] + 1))
        self.assertEqual(self.show(), before)

    def test_racing_launches_have_one_claim_and_one_child(self):
        """WE-03: concurrent claim failure never retries a launch."""
        state = self.setup_work()
        gate = self.path / "race-go"
        self.configure_host(gate=str(gate))
        one = self.background(*self.launch_args(attempt="race-one", expected=state["revision"]))
        two = self.background(*self.launch_args(attempt="race-two", expected=state["revision"]))
        self.wait_for(lambda: (self.path / "first-ready.json").exists(), "one child")
        state = self.show()
        self.assertEqual(state["fence"], 1)
        self.assertEqual(len(state["attempts"]), 1)
        self.assertIn(state["current_attempt"], ("race-one", "race-two"))
        gate.write_text("continue\n")
        result_one = self.finish(one, (0, 1, 2))
        result_two = self.finish(two, (0, 1, 2))
        self.assertEqual(sum(result.returncode == 0 for result in (result_one, result_two)), 1)
        self.assertEqual(len(self.show()["attempts"]), 1)
        self.assertEqual(len(list(self.path.glob("*-exec-start-*.json"))), 1,
                         "Each goal-bearing process records independently before reading stdin")

    def test_unrelated_publication_during_execution_preserves_both_work_items(self):
        """WE-03: observation CAS retry stays within its owning claim."""
        self.setup_work()
        invocation, gate = self.gate_launch()
        self.create("other")
        other = self.show("other")
        gate.write_text("continue\n")
        self.finish(invocation)
        self.stopped()
        self.assertEqual(self.show("other")["definition"], other["definition"])
        self.assertEqual(self.show("other")["attempts"], [])
        self.assertEqual(len(list(self.path.glob("*-captured.json"))), 1)
        self.assertEqual(len(list(self.path.glob("*-exec-start-*.json"))), 1)

    def test_common_git_aliases_share_one_authority(self):
        """WE-02/04: linked worktrees and path aliases cannot duplicate claims."""
        state = self.setup_work()
        linked = self.path / "linked-checkout"
        self.git("worktree", "add", "--detach", str(linked), self.base)
        alias = self.path / "repository-alias"
        alias.symlink_to(self.repo, target_is_directory=True)
        for root in (linked, alias, self.repo / "."):
            with self.subTest(root=root):
                seen = self.cli("work-show", "--repository", root, "--work", "work")
                self.assertEqual(seen["revision"], state["revision"])
                self.assertEqual(seen["definition"], state["definition"])
        self.launch()
        self.reject(["work-launch", "--repository", linked, "--work", "work", "--attempt", "first",
                     "--expected-revision", self.revision(), "--host-executable", self.host])

    def test_isolated_base_and_exact_host_argv_prompt_artifacts(self):
        """WE-04/05: real child cwd/stdin and retained evidence pin the work."""
        self.setup_work()
        (self.repo / "operator-only.txt").write_text("Do not copy this user change\n")
        app = self.repo / "implementations/python/python_app.py"
        app.write_text(app.read_text() + "\n# Operator uncommitted content\n")
        before = self.preserved()
        self.launch()
        state, attempt = self.stopped()
        workspace = Path(attempt["workspace"])
        self.assertNotEqual(workspace, self.repo)
        self.assertTrue(workspace.is_relative_to(self.repo / ".intent/worktrees/work/first"))
        self.assertEqual(self.git("rev-parse", "HEAD", root=workspace), self.base)
        self.assertFalse((workspace / "operator-only.txt").exists())
        self.assertNotIn("Operator uncommitted", (workspace / "implementations/python/python_app.py").read_text())
        capture = self.captured()
        self.assertEqual(capture["cwd"], str(workspace))
        self.assertEqual(capture["argv"], [str(self.host), "exec", "--json", "--sandbox",
                                          "workspace-write", "-C", str(workspace), "-"])
        self.assertTrue(capture["stdin"].strip())
        for marker in ("work", "first", "allium", "request"):
            self.assertIn(marker, capture["stdin"].lower())
        artifacts = self.artifacts()
        for filename in ("invocation.json", "stdout.jsonl", "stderr.log", "exit.json"):
            self.assertTrue((artifacts / filename).is_file(), filename)
            self.assertIn(str(artifacts / filename), attempt["artifacts"])
        invocation = json.loads((artifacts / "invocation.json").read_text())
        self.assertIn(sha(self.host), json.dumps(invocation))
        self.assertIn("workspace-write", json.dumps(invocation))
        request_path, request = self.saved_request()
        self.assertEqual(request["focus"], sorted(FOCUS))
        self.assertEqual(request["targets"], ["javascript", "python"])
        self.assertFalse(request["authority"]["adopt"])
        workflow = json.loads((ROOT / "allium-workflow.lock.json").read_text())
        self.assertEqual(request["workflow"], {"repository": workflow["repository"],
            "revision": workflow["revision"], "version": workflow["version"], "fingerprint": digest(workflow)})
        self.assertEqual(Path(request["entrypoint"]).resolve(), ROOT / "vendor/allium/skills/allium/SKILL.md")
        self.assertIn(str(request_path), capture["stdin"])
        self.assertIn(request["entrypoint"], capture["stdin"])
        self.cli("loop-read", "--root", workspace, "--request", request_path, "--resource", "index")
        self.assertEqual({k: v for k, v in self.preserved().items() if k != "work"},
                         {k: v for k, v in before.items() if k != "work"})
        self.assertEqual(state["status"], "pending")

    def test_host_success_failure_and_unknown_events_are_distinct_observations(self):
        """WE-06: session+terminal+exit conjunct; synthetic events never adopt."""
        self.prepare_repository()
        basis = self.accepted_basis()
        for number, mode in enumerate(("success", "unknown", "failed", "error", "nonzero", "malformed",
            "missing_terminal", "missing_session", "conflicting_session", "malformed_session",
            "truncated", "terminal_then_failed")):
            with self.subTest(mode=mode):
                identity = "mode" + str(number)
                self.create(identity)
                self.configure_host(mode, identity)
                result = self.raw(*self.launch_args(identity, identity))
                self.assertEqual(result.returncode, 0 if mode in ("success", "unknown") else 1,
                                 result.stdout + result.stderr)
                state = self.show(identity)
                attempt = self.current(state)
                self.assertEqual(attempt["status"], "stopped")
                self.assertTrue(attempt["observation"]["quiescent"])
                if mode in ("success", "unknown"):
                    self.assertEqual(attempt["observation"]["outcome"], "succeeded")
                else:
                    self.assertNotEqual(attempt["observation"]["outcome"], "succeeded")
                    self.assertTrue(attempt["observation"]["diagnostic"] or state["diagnostics"])
                self.assertIsNone(state["completion"])
                self.assertEqual(self.accepted_basis(), basis)
                self.assertTrue((self.artifacts(identity, identity) / "stdout.jsonl").is_file())
                if mode == "missing_session":
                    self.reject(self.launch_args(identity, "no-session-resume", identity))

    def test_unavailable_host_is_visible_and_never_completes(self):
        """WE-05/06: actionable host failure retains a claim or rejects safely."""
        self.setup_work()
        result = self.raw(*self.launch_args(host=self.path / "missing-host"))
        self.assertIn(result.returncode, (1, 2), result.stdout + result.stderr)
        state = self.show()
        self.assertIsNone(state["completion"])
        self.assertNotEqual(state["status"], "completed")
        self.assertFalse((self.path / "first-captured.json").exists())
        self.assertTrue("host" in (result.stdout + result.stderr).lower())

    def test_status_is_read_only_and_recovery_does_not_duplicate_live_host(self):
        """WE-07: reads observe; explicit reconciliation does not schedule."""
        self.setup_work()
        invocation, gate = self.gate_launch()
        with self.paused_publication(invocation):
            before = self.revision()
            state = self.show(command="work-status")
            self.assertEqual(self.revision(), before)
            self.assertFalse(self.current(state)["observation"]["quiescent"])
        self.live_control("work-recover")
        self.assertEqual(len(self.show()["attempts"]), 1)
        with self.paused_publication(invocation):
            self.reject(self.launch_args(attempt="competing"))
        gate.write_text("continue\n")
        self.finish(invocation)
        self.stopped()

    def test_starting_claim_survives_controller_crash_without_invented_launch(self):
        """WE-07: crash after durable claim and before goal exec remains safe."""
        self.setup_work()
        gate = self.path / "version-go"
        self.configure_host(version_gate=str(gate))
        invocation = self.background(*self.launch_args())
        self.wait_for(lambda: (self.path / "first-version.json").exists(), "claimed version probe")
        self.await_host_observation(status="starting", session=None)
        state = self.show()
        self.assertEqual(self.current(state)["status"], "starting")
        invocation[0].kill()
        self.finish(invocation, (-signal.SIGKILL,))
        self.cli(*self.work_args("work-recover"))
        state = self.show()
        self.assertEqual(state["current_attempt"], "first")
        self.assertIsNone(self.current(state)["observation"]["session_id"])
        self.assertNotEqual(self.current(state)["observation"]["outcome"], "succeeded")
        self.assertFalse((self.path / "first-captured.json").exists())
        self.reject(self.launch_args(attempt="second"))
        gate.write_text("release orphan probe\n")

    def test_controller_death_with_live_child_prevents_resume_or_blind_signalling(self):
        """WE-07: controller death alone cannot establish child quiescence."""
        self.setup_work()
        invocation, gate = self.gate_launch()
        child_pid = self.captured()["pid"]
        invocation[0].kill()
        self.finish(invocation, (-signal.SIGKILL,))
        self.cli(*self.work_args("work-recover"))
        state = self.show()
        self.assertFalse(self.current(state)["observation"]["quiescent"])
        self.assertIn(self.current(state)["status"], ("running", "uncertain"))
        self.reject(self.launch_args(attempt="second", previous="first"))
        os.kill(child_pid, 0)
        self.assertFalse((self.path / "first-signals.json").exists())
        gate.write_text("child can exit naturally\n")

    def test_supported_supervisor_interruption_retains_session_for_explicit_resume(self):
        """WE-07/08/10: SIGTERM interrupts an invocation without cancelling work."""
        self.setup_work()
        invocation, _gate = self.gate_launch()
        self.wait_for(lambda: self.current(self.show())["observation"]["session_id"] == "fixture-session-0001",
                      "durably observed explicit session")
        workspace = self.current(self.show())["workspace"]
        invocation[0].send_signal(signal.SIGTERM)
        self.finish(invocation, (1,))
        state, attempt = self.stopped(outcome="cancelled")
        self.assertEqual(state["status"], "pending")
        self.assertEqual(attempt["observation"]["diagnostic"], "supervisor_interrupted")
        self.assertEqual(attempt["observation"]["session_id"], "fixture-session-0001")
        self.assertTrue((self.artifacts() / "stdout.jsonl").read_text().strip())
        self.cli(*self.work_args("work-recover"))
        self.configure_host(label="second")
        self.launch(attempt="second", previous="first")
        state, continuation = self.stopped()
        self.assertEqual(continuation["workspace"], workspace)
        self.assertEqual(continuation["parent_attempt"], "first")
        self.assertEqual(continuation["observation"]["session_id"], "fixture-session-0001")

    def test_cancel_during_starting_revokes_goal_delivery(self):
        """WE-03/08: same fence does not preserve permission after cancellation."""
        self.setup_work()
        gate = self.path / "version-go"
        self.configure_host(version_gate=str(gate))
        invocation = self.background(*self.launch_args())
        self.wait_for(lambda: (self.path / "first-version.json").exists(), "version barrier")
        self.await_host_observation(status="starting", session=None)
        self.live_control("work-cancel")
        self.assertEqual(self.show()["status"], "cancelled")
        gate.write_text("release version probe\n")
        self.finish(invocation, (1,))
        self.assertFalse((self.path / "first-captured.json").exists(), "Goal-bearing host started after cancel")
        self.assertEqual(self.show()["status"], "cancelled")

    def test_cancel_publishes_before_owned_signal_and_retains_evidence(self):
        """WE-08: durable intent is observable before termination signal."""
        self.setup_work()
        invocation, _gate = self.gate_launch()
        workspace = Path(self.current(self.show())["workspace"])
        self.live_control("work-cancel")
        self.finish(invocation, (1,))
        state, attempt = self.stopped(outcome="cancelled")
        self.assertEqual(state["status"], "cancelled")
        self.assertTrue(attempt["cancellation_requested"])
        observed = json.loads((self.path / "first-signals.json").read_text())
        self.assertTrue(observed["signals"])
        self.assertIn("cancel", [record["kind"] for record in observed["authority_at_signal"]["records"]])
        self.assertTrue(workspace.is_dir())
        self.assertTrue((self.artifacts() / "stdout.jsonl").is_file())
        self.reject(self.launch_args(attempt="second", previous="first"))
        self.reject(self.work_args("work-candidate", "work", "--attempt", "first", "--candidate", self.base))

    def test_hold_requires_human_resolution_and_release_does_not_launch(self):
        """WE-09: operational hold persists and cannot manufacture human consent."""
        self.setup_work()
        invocation, _gate = self.gate_launch()
        hold = {"schema": "intent-work-hold/1", "id": "human-judgment", "reason": "Need explicit input",
                "supplier": {"kind": "agent", "id": "synthetic-agent"}, "decision_references": []}
        hold_path = self.path / "hold.json"
        write_json(hold_path, hold)
        self.live_control("work-hold", "work", "--hold", hold_path)
        self.finish(invocation, (1,))
        self.cli(*self.work_args("work-recover"))
        state = self.show()
        self.assertEqual(state["status"], "held")
        self.assertEqual(state["hold"], hold)
        self.reject(self.launch_args(attempt="second", previous="first"))
        resolution = {"schema": "intent-work-resolution/1", "hold_id": hold["id"],
                      "rationale": "Synthetic human-supplied resolution",
                      "supplier": {"kind": "human", "id": "synthetic-human"}}
        path = self.path / "resolution.json"
        for change in ({"supplier": {"kind": "agent", "id": "synthetic-agent"}},
                       {"rationale": ""}, {"hold_id": "foreign"}):
            write_json(path, {**resolution, **change})
            self.reject(self.work_args("work-release", "work", "--resolution", path))
        write_json(path, resolution)
        before = len(list(self.path.glob("*-captured.json")))
        self.cli(*self.work_args("work-release", "work", "--resolution", path))
        state = self.show()
        self.assertEqual(state["status"], "pending")
        self.assertIsNone(state["hold"])
        self.assertIn(resolution, state["resolutions"])
        self.assertEqual(len(list(self.path.glob("*-captured.json"))), before)

    def test_explicit_resume_keeps_session_workspace_and_prior_evidence(self):
        """WE-04/05/10: continuation is new fence, same explicit recorded session."""
        self.setup_work()
        self.launch()
        state, first = self.stopped()
        original = {str(path): sha(path) for path in self.artifacts().iterdir() if path.is_file()}
        workspace = Path(first["workspace"])
        _request_path, request = self.saved_request()
        native = workspace / request["ledger"]
        write_json(native, {"fixture": "prior partial native artifact, no PASS assertion"})
        native_hash = sha(native)
        self.configure_host(label="second")
        self.launch(attempt="second", previous="first")
        state, second = self.stopped()
        self.assertEqual(state["fence"], 2)
        self.assertEqual(second["fence"], 2)
        self.assertEqual(second["parent_attempt"], "first")
        self.assertEqual(second["workspace"], first["workspace"])
        self.assertEqual(second["observation"]["session_id"], first["observation"]["session_id"])
        self.assertEqual(self.captured("second")["argv"], [str(self.host), "exec", "--sandbox",
            "workspace-write", "-C", str(workspace), "resume", "--json", "fixture-session-0001", "-"])
        self.assertEqual({name: sha(Path(name)) for name in original}, original)
        archived = [p for p in (self.repo / ".git/intent-work-execution/artifacts/work").rglob("*") if p.is_file()]
        self.assertTrue(any(sha(path) == native_hash for path in archived), "Prior native artifact was not archived")
        self.reject(self.launch_args(attempt="third", previous="first"))
        self.reject(self.work_args("work-candidate", "work", "--attempt", "first", "--candidate", self.base, fence=1))

    def test_foreign_attempts_and_live_predecessors_cannot_control_work(self):
        """WE-03/10: attempt identity is scoped to its current owning work."""
        self.setup_work()
        self.launch()
        self.create("other")
        self.reject(self.launch_args("other", "second", "first"))
        self.reject(self.work_args("work-candidate", "other", "--attempt", "first", "--candidate", self.base))
        self.reject(self.work_args("work-complete", "other", "--attempt", "first", "--accepted-basis", self.accepted_basis()))
        invocation, gate = self.gate_launch(attempt="second", previous="first")
        with self.paused_publication(invocation):
            self.reject(self.launch_args(attempt="third", previous="second"))
            self.reject(self.work_args("work-cancel", fence=1))
            self.assertFalse((self.path / "second-signals.json").exists())
        gate.write_text("continue\n")
        self.finish(invocation)

    def test_review_gate_is_rechecked_before_launch_and_resume(self):
        """WE-11: preparatory scope never grants implementation after inputs drift."""
        self.prepare_repository(approved=False)
        self.create()
        self.reject(self.launch_args())
        self.create("prepare", preparation_phase="elicit")
        self.configure_host(label="prepare")
        self.launch("prepare", "prepare")
        state = self.show("prepare")
        self.saved_request("prepare", "prepare")
        self.assertEqual(state["definition"]["preparation_phase"], "elicit")
        self.assertIsNone(state["completion"])

    def test_resume_rechecks_reviewed_test_bytes_in_managed_workspace(self):
        """WE-11: a previous permitted request is not continuing approval."""
        self.setup_work()
        self.launch()
        workspace = Path(self.current(self.show())["workspace"])
        reviewed = workspace / TEST_FILE
        reviewed.write_text(reviewed.read_text() + "\n# Changed reviewed bytes\n")
        self.configure_host(label="second")
        self.reject(self.launch_args(attempt="second", previous="first"))

    def test_only_current_quiescent_committed_candidate_can_be_handed_off(self):
        """WE-12: candidate metadata cannot substitute for a commit or live fence."""
        self.setup_work()
        invocation, gate = self.gate_launch()
        with self.paused_publication(invocation):
            self.reject(self.work_args("work-candidate", "work", "--attempt", "first", "--candidate", self.base))
        gate.write_text("continue\n")
        self.finish(invocation)
        for candidate in ("HEAD", "0" * 40, str(self.repo / "project.json")):
            self.reject(self.work_args("work-candidate", "work", "--attempt", "first", "--candidate", candidate))
        foreign = self.git("commit-tree", self.git("rev-parse", self.base + "^{tree}"),
                           "-p", self.base, "-m", "Real full commit outside the current worktree candidate")
        self.reject(self.work_args("work-candidate", "work", "--attempt", "first", "--candidate", foreign))
        basis = self.accepted_basis()
        state = self.handoff()
        self.assertEqual(state["status"], "awaiting_acceptance")
        self.assertEqual(state["handoff"]["candidate_commit"], self.base)
        self.assertEqual(self.accepted_basis(), basis)

    def test_completion_requires_exact_decision_source_and_current_attempt(self):
        """WE-13: no genesis, host-success flag, source ancestry or stale fence acceptance."""
        self.setup_work()
        genesis = self.accepted_basis()
        self.launch()
        self.handoff()
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", genesis))
        workspace = Path(self.current(self.show())["workspace"])
        (workspace / "maintenance.txt").write_text("Different source candidate\n")
        different = self.commit(root=workspace)
        adopted = self.adopt(different)
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", adopted))
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", adopted, "--success", "true"))
        self.assertIsNone(self.show()["completion"])

    def test_completed_dependencies_require_actual_adoption_and_remain_historical(self):
        """WE-01/12/13/14: full exact adoption lifecycle releases dependency only at completion."""
        self.setup_work()
        self.create("dependent", dependencies=["work"])
        self.reject(self.launch_args("dependent", "dependent-first"))
        self.launch()
        self.reject(self.launch_args("dependent", "dependent-first"))
        self.handoff()
        self.reject(self.launch_args("dependent", "dependent-first"))
        accepted = self.adopt(self.base)
        self.assertEqual(self.show()["status"], "awaiting_acceptance")
        completed = self.complete(accepted)
        self.assertEqual(completed["status"], "completed")
        self.assertEqual(completed["completion"]["source_commit"], self.base)
        self.assertEqual(completed["completion"]["accepted_basis"], accepted)
        self.assertTrue(completed["completion"]["decision_id"])
        workspace = Path(self.current(completed)["workspace"])
        (workspace / "later.txt").write_text("Later accepted revision\n")
        later = self.commit(root=workspace)
        self.adopt(later)
        self.assertEqual(self.show()["completion"], completed["completion"])
        self.configure_host(label="dependent")
        self.launch("dependent", "dependent-first")
        self.stopped("dependent")
        self.reject(self.launch_args(attempt="again"))
        self.reject(self.work_args("work-cancel"))

    def test_prior_exact_adoption_is_valid_without_invented_novelty_requirement(self):
        """WE-13/14: a real earlier matching decision may satisfy declared outcome."""
        self.prepare_repository()
        accepted = self.adopt(self.base)
        self.create()
        self.launch()
        self.handoff()
        self.assertEqual(self.complete(accepted)["status"], "completed")

    def test_acceptance_must_follow_record_predecessors_not_second_parent_ancestry(self):
        """WE-13: accepted commits have source parents that are not accepted history."""
        self.setup_work()
        genesis = self.accepted_basis()
        orphaned_acceptance = self.adopt(self.base)
        self.git("update-ref", ACCEPTED_REF, genesis, orphaned_acceptance)
        tree = self.git("rev-parse", self.base + "^{tree}")
        source = self.git("commit-tree", tree, "-p", self.base, "-p", orphaned_acceptance,
                          "-m", "Source ancestry includes unrelated accepted record")
        accepted = self.adopt(source)
        self.git("merge-base", "--is-ancestor", orphaned_acceptance, accepted)
        self.launch()
        self.handoff()
        self.reject(self.work_args("work-complete", "work", "--attempt", "first",
                                   "--accepted-basis", orphaned_acceptance))

    def test_managed_paths_and_output_aliases_are_rejected_before_effects(self):
        """WE-04: output aliases cannot overwrite authority, executable or retained inputs."""
        self.setup_work()
        original_host = sha(self.host)
        for path in (self.repo / ".git/intent-registry.json", self.repo / "project.json", self.host):
            with self.subTest(output=path):
                self.reject(self.launch_args() + ["--output", path])
        alias = self.path / "host-hardlink"
        os.link(self.host, alias)
        self.reject(self.launch_args() + ["--output", alias])
        self.assertEqual(sha(self.host), original_host)
        outside = self.path / "outside"
        outside.mkdir()
        managed = self.repo / ".intent/worktrees"
        managed.parent.mkdir(exist_ok=True)
        managed.symlink_to(outside, target_is_directory=True)
        self.reject(self.launch_args())
        self.assertEqual(list(outside.iterdir()), [])

    def test_retained_artifact_output_alias_is_protected(self):
        """WE-04: read outputs cannot alter prior invocation evidence by alias."""
        self.setup_work()
        self.launch()
        raw = self.artifacts() / "stdout.jsonl"
        before = sha(raw)
        alias = self.path / "stdout-alias"
        alias.symlink_to(raw)
        hardlink = self.path / "stdout-hardlink"
        os.link(raw, hardlink)
        for path in (raw, alias, hardlink):
            self.reject(self.work_args("work-status") + ["--output", path])
        self.assertEqual(sha(raw), before)

    def test_corrupt_history_and_cross_work_record_rewrites_fail_closed(self):
        """WE-02/03: self-consistent rewrites cannot replace retained record bytes."""
        self.setup_work()
        self.launch()
        self.create("other")
        original_ref = self.revision()
        original = json.loads(self.git("show", WORK_REF + ":work-execution.json"))
        corruptions = []
        changed = copy.deepcopy(original)
        changed["schema"] = "intent-work-store/99"
        corruptions.append(changed)
        changed = copy.deepcopy(original)
        changed["records"][0]["fingerprint"] = "0" * 64
        corruptions.append(changed)
        changed = copy.deepcopy(original)
        changed["records"] = changed["records"][1:]
        corruptions.append(changed)
        changed = copy.deepcopy(original)
        changed["records"] = changed["records"][:-1]
        corruptions.append(changed)  # Locally valid chain, but truncates its published parent prefix.
        changed = copy.deepcopy(original)
        claimed = next(record for record in changed["records"] if record["kind"] == "attempt")
        claimed["work_id"] = "other"
        for index, record in enumerate(changed["records"]):
            record["previous"] = changed["records"][index - 1]["fingerprint"] if index else None
            record.update(signed(record))
        corruptions.append(changed)
        for value in corruptions:
            with self.subTest(records=len(value["records"]), schema=value["schema"]):
                self.publish_corrupt_store(value)
                self.reject(["work-show", "--repository", self.repo, "--work", "work"])
                self.git("update-ref", WORK_REF, original_ref)
        self.assertEqual(self.show()["definition"]["id"], "work")

    def test_stored_numeric_pid_cannot_signal_unrelated_process(self):
        """WE-07/08: altered control metadata is not process ownership proof.

        This deterministic numeric-PID alias case does not claim to reproduce
        actual OS PID recycling; it tests the same unsafe signalling boundary.
        """
        self.setup_work()
        invocation, gate = self.gate_launch()
        invocation[0].kill()
        self.finish(invocation, (-signal.SIGKILL,))
        sentinel_ready = self.path / "sentinel-ready"
        sentinel_signal = self.path / "sentinel-signal"
        code = ("import pathlib,signal,time,sys; "
                "signal.signal(signal.SIGTERM,lambda *_:pathlib.Path(sys.argv[2]).write_text('signal')); "
                "pathlib.Path(sys.argv[1]).write_text('ready'); time.sleep(25)")
        sentinel = subprocess.Popen([sys.executable, "-c", code, str(sentinel_ready), str(sentinel_signal)],
                                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.children.append(sentinel)
        self.wait_for(sentinel_ready.exists, "unrelated sentinel process")
        record = self.artifacts() / "invocation.json"
        value = json.loads(record.read_text())
        value.update(pid=sentinel.pid, child_pid=sentinel.pid, process_identity=str(sentinel.pid))
        write_json(record, value)
        for command in ("work-recover", "work-cancel"):
            result = self.raw(*self.work_args(command))
            self.assertIn(result.returncode, (0, 1, 2), result.stdout + result.stderr)
            self.assertIsNone(sentinel.poll())
            self.assertFalse(sentinel_signal.exists())
        self.assertNotEqual(self.show()["status"], "completed")
        self.reject(self.launch_args(attempt="second", previous="first"))
        gate.write_text("original child exit\n")

    def test_inherited_accepted_review_policy_cannot_be_weakened(self):
        """WE-01/11: effective accepted review floor may exceed configuration flag."""
        (self.repo / "review-governance.json").unlink()
        self.commit("Legacy source without review profile")
        self.cli("git-init", "--repository", self.repo, "--project", "project.json", "--manifest",
            "targets.json", "--scope", "billing", "--required-goal", "billing.goal.issue",
            "--required-goal", "arithmetic.goal.exact", "--required-target", "python",
            "--required-target", "javascript")
        configuration = json.loads((self.repo / ".git/intent-registry.json").read_text())
        self.assertFalse(configuration.get("require_review", False))
        write_json(self.repo / "review-governance.json", signed({"schema": "intent-review-governance/1",
                   "profile": "review-enforced", "records": []}))
        self.prepare_repository(initialize=False)
        self.adopt(self.base)
        definition = self.definition()
        definition["required_acceptance"]["require_review"] = False
        path = self.path / "weakened-definition.json"
        write_json(path, definition)
        self.reject(["work-create", "--repository", self.repo, "--definition", path,
                     "--expected-revision", self.revision()])
        self.create()
        self.launch()
        self.stopped()

    def test_required_loop_policy_is_not_satisfied_by_fixture_host_success(self):
        """WE-11/12: real existing loop receipt gate stays authoritative."""
        self.prepare_repository(require_loop=True)
        definition = self.definition()
        weak = copy.deepcopy(definition)
        weak["required_acceptance"]["require_loop"] = False
        path = self.path / "weakened-loop.json"
        write_json(path, weak)
        self.reject(["work-create", "--repository", self.repo, "--definition", path,
                     "--expected-revision", self.revision()])
        self.create()
        self.launch()
        self.handoff()
        args = ["git-propose", "--repository", self.repo, "--candidate", self.base, "--kind", "policy"]
        for goal, refinement in SELECTIONS.items():
            args += ["--select", f"{goal}={refinement}"]
        _attempt, attempt_path = self.output(*args)
        _evidence, evidence_path = self.output("git-verify", "--repository", self.repo, "--candidate", self.base)
        basis = self.accepted_basis()
        blocked = self.cli("git-review", "--repository", self.repo, "--attempt", attempt_path,
                           "--evidence", evidence_path, code=1)
        self.assertEqual(blocked["adoption"], "blocked")
        self.assertIn("workflow_required", {item["code"] for item in blocked["blockers"]})
        self.assertEqual(self.accepted_basis(), basis)
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", basis))

    def test_operational_release_does_not_resolve_canonical_governance_hold(self):
        """WE-09/11: two distinct human hold authorities remain distinct."""
        self.setup_work()
        self.launch()
        workspace = Path(self.current(self.show())["workspace"])
        self.review_record({"schema": "intent-decision-revision/1", "id": "decision.work",
            "revision": 1, "previous": None, "scope": sorted(FOCUS), "definitions": self.pins(),
            "question": "Which policy is permitted?", "options": ["retain", "replace"],
            "requires_human": True, "blocking": True, "status": "open", "resolution": None,
            "reason": "Synthetic unresolved canonical decision."}, root=workspace)
        hold = self.path / "hold.json"
        write_json(hold, {"schema": "intent-work-hold/1", "id": "operational", "reason": "Pause execution",
            "supplier": {"kind": "agent", "id": "synthetic"}, "decision_references": []})
        self.cli(*self.work_args("work-hold", "work", "--hold", hold))
        resolution = self.path / "release.json"
        write_json(resolution, {"schema": "intent-work-resolution/1", "hold_id": "operational",
            "rationale": "Synthetic explicit release", "supplier": {"kind": "human", "id": "synthetic"}})
        self.cli(*self.work_args("work-release", "work", "--resolution", resolution))
        self.reject(self.launch_args(attempt="second", previous="first"))

    def test_held_candidate_returns_to_acceptance_only_after_human_release(self):
        """WE-09/13: held acceptance is blocked, release preserves prior handoff."""
        self.setup_work()
        self.launch()
        handoff = self.handoff()["handoff"]
        accepted = self.adopt(self.base)
        path = self.path / "hold.json"
        write_json(path, {"schema": "intent-work-hold/1", "id": "confirm", "reason": "Confirm outcome",
            "supplier": {"kind": "agent", "id": "synthetic"}, "decision_references": []})
        self.cli(*self.work_args("work-hold", "work", "--hold", path))
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", accepted))
        write_json(path, {"schema": "intent-work-resolution/1", "hold_id": "confirm",
            "rationale": "Synthetic explicit release", "supplier": {"kind": "human", "id": "synthetic"}})
        state = self.cli(*self.work_args("work-release", "work", "--resolution", path))
        self.assertEqual(state["status"], "awaiting_acceptance")
        self.assertEqual(state["handoff"], handoff)
        self.assertEqual(self.complete(accepted)["status"], "completed")

    def test_changed_session_on_explicit_resume_cannot_certify_success(self):
        """WE-05/06/10: first continuation event must match the saved session."""
        self.setup_work()
        self.launch()
        self.configure_host(label="second", session="foreign-initial-session")
        result = self.raw(*self.launch_args(attempt="second", previous="first"))
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        state = self.show()
        attempt = self.current(state)
        self.assertNotEqual(attempt["observation"]["outcome"], "succeeded")
        self.assertNotEqual(attempt["observation"]["session_id"], "foreign-initial-session")
        self.assertIsNone(state["completion"])

    def test_pending_hold_and_cancel_need_no_process(self):
        """WE-08/09: optional-attempt branches are durable without fabricated sessions."""
        self.setup_work()
        path = self.path / "hold.json"
        write_json(path, {"schema": "intent-work-hold/1", "id": "before-start", "reason": "Need input",
            "supplier": {"kind": "human", "id": "synthetic"}, "decision_references": []})
        self.cli(*self.work_args("work-hold", "work", "--hold", path))
        self.assertEqual(self.show()["status"], "held")
        self.assertIsNone(self.show()["current_attempt"])
        self.cli(*self.work_args("work-cancel"))
        self.assertEqual(self.show()["status"], "cancelled")
        self.assertEqual(self.show()["attempts"], [])
        self.assertFalse(list(self.path.glob("*-exec-start-*.json")))

    def test_mixed_case_ids_survive_safe_loop_slug_translation(self):
        """WE-01/05/10: valid operational IDs are not limited by internal loop slugs."""
        self.prepare_repository()
        self.create("Work_Item")
        self.configure_host(label="First_Attempt")
        self.launch("Work_Item", "First_Attempt")
        self.configure_host(label="Next_Attempt")
        self.launch("Work_Item", "Next_Attempt", "First_Attempt")
        state, attempt = self.stopped("Work_Item")
        self.assertEqual(state["definition"]["id"], "Work_Item")
        self.assertEqual(attempt["id"], "Next_Attempt")
        self.assertEqual(attempt["parent_attempt"], "First_Attempt")

    def test_registered_project_and_manifest_override_discovery_decoys(self):
        """WE-01/05/11: immutable configured inputs determine the prepared request."""
        self.prepare_repository(approved=False, initialize=False)
        (self.repo / "project.json").rename(self.repo / "selected-project.json")
        (self.repo / "targets.json").rename(self.repo / "selected-targets.json")
        write_json(self.repo / "project.json", {"schema": "intentionally-invalid-discovery-decoy"})
        write_json(self.repo / "targets.json", {"schema": "intentionally-invalid-discovery-decoy"})
        self.base = self.commit("Explicit selected files beside discovery decoys")
        self.cli("git-init", "--repository", self.repo, "--project", "selected-project.json",
            "--manifest", "selected-targets.json", "--scope", "billing", "--required-goal", "billing.goal.issue",
            "--required-goal", "arithmetic.goal.exact", "--required-target", "python",
            "--required-target", "javascript", "--require-review")
        self.create(preparation_phase="elicit")
        self.launch()
        _path, request = self.saved_request()
        self.assertEqual(request["project"], "selected-project.json")
        self.assertEqual(request["manifest"], "selected-targets.json")
        self.assertEqual(request["targets"], ["javascript", "python"])

    def test_sha256_git_work_lifecycle_uses_full_native_object_ids(self):
        """WE-02/13: inherited Git-01 SHA-256 support survives work authority."""
        shutil.rmtree(self.repo / ".git")
        self.git("init", "-q", "--object-format=sha256")
        self.git("config", "user.name", "Synthetic SHA-256 contributor")
        self.git("config", "user.email", "sha256@example.invalid")
        self.prepare_repository()
        self.assertEqual(len(self.base), 64)
        self.create()
        self.assertEqual(len(self.revision()), 64)
        self.launch()
        self.handoff()
        accepted = self.adopt(self.base)
        self.assertEqual(len(accepted), 64)
        self.assertEqual(self.complete(accepted)["status"], "completed")

    def test_current_configuration_drift_cannot_complete_old_work_identity(self):
        """WE-13: exact accepted source still needs the pinned current configuration."""
        self.prepare_repository()
        shutil.copyfile(self.repo / "project.json", self.repo / "alternate-project.json")
        self.base = self.commit("Equivalent alternate project path prepared before work")
        self.create()
        self.launch()
        self.handoff()
        accepted = self.adopt(self.base)
        state = self.show()
        path = self.repo / ".git/intent-registry.json"
        configuration = json.loads(path.read_text())
        configuration["project"] = "alternate-project.json"
        write_json(path, configuration)
        self.reject(["work-complete", "--repository", self.repo, "--work", "work", "--attempt", "first",
                     "--fence", state["fence"], "--expected-revision", state["revision"], "--accepted-basis", accepted])

    def test_held_and_cancelled_dependencies_do_not_satisfy_readiness(self):
        """WE-01/14: dispositions and human holds are not completion evidence."""
        self.prepare_repository()
        self.create("held")
        self.create("cancelled")
        path = self.path / "held.json"
        write_json(path, {"schema": "intent-work-hold/1", "id": "needs-input", "reason": "Need human input",
            "supplier": {"kind": "agent", "id": "synthetic"}, "decision_references": []})
        self.cli(*self.work_args("work-hold", "held", "--hold", path))
        self.cli(*self.work_args("work-cancel", "cancelled"))
        self.create("depends-held", dependencies=["held"])
        self.create("depends-cancelled", dependencies=["cancelled"])
        self.reject(self.launch_args("depends-held", "blocked-one"))
        self.reject(self.launch_args("depends-cancelled", "blocked-two"))

    def test_awaiting_acceptance_can_resume_or_cancel_without_reusing_handoff(self):
        """WE-08/10/12: continuation invalidates a prior candidate; cancellation stays terminal."""
        self.setup_work()
        self.launch()
        previous = self.handoff()["handoff"]
        self.configure_host(label="second")
        self.launch(attempt="second", previous="first")
        state, _attempt = self.stopped()
        self.assertIsNone(state["handoff"], "Continuation retained an obsolete candidate handoff")
        self.assertEqual(state["fence"], 2)
        current = self.handoff()["handoff"]
        self.assertNotEqual(current["attempt_id"], previous["attempt_id"])
        self.cli(*self.work_args("work-cancel"))
        self.assertEqual(self.show()["status"], "cancelled")
        self.reject(self.launch_args(attempt="third", previous="second"))

    def test_every_control_mutation_rejects_stale_revision_and_fence(self):
        """WE-02/03/09/12/13: valid control requests cannot bypass CAS/fence individually."""
        self.setup_work()
        stale = "f" * len(self.revision())
        self.reject(self.launch_args(expected=stale))
        self.launch()
        self.reject(self.launch_args(attempt="second", previous="first", expected=stale))
        hold_path = self.path / "hold.json"
        write_json(hold_path, {"schema": "intent-work-hold/1", "id": "cas-hold", "reason": "CAS fixture",
            "supplier": {"kind": "agent", "id": "synthetic"}, "decision_references": []})
        operations = [("work-cancel", []), ("work-recover", []), ("work-hold", ["--hold", hold_path]),
            ("work-candidate", ["--attempt", "first", "--candidate", self.base])]
        for command, extra in operations:
            with self.subTest(command=command):
                self.reject(self.work_args(command, "work", *extra, expected=stale))
                self.reject(self.work_args(command, "work", *extra, fence=2))
        path = self.path / "another-definition.json"
        write_json(path, self.definition("another"))
        self.reject(["work-create", "--repository", self.repo, "--definition", path,
                     "--expected-revision", stale])
        self.cli(*self.work_args("work-hold", "work", "--hold", hold_path))
        resolution = self.path / "resolution.json"
        write_json(resolution, {"schema": "intent-work-resolution/1", "hold_id": "cas-hold",
            "rationale": "Synthetic explicit release", "supplier": {"kind": "human", "id": "synthetic"}})
        self.reject(self.work_args("work-release", "work", "--resolution", resolution, expected=stale))
        self.reject(self.work_args("work-release", "work", "--resolution", resolution, fence=2))
        self.cli(*self.work_args("work-release", "work", "--resolution", resolution))
        self.handoff()
        accepted = self.adopt(self.base)
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", accepted,
                                   expected=stale))
        self.reject(self.work_args("work-complete", "work", "--attempt", "first", "--accepted-basis", accepted, fence=2))
