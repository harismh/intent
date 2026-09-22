"""Conformance tests for the Allium review-governance service contract.

The subject is the actual Rust CLI.  Each case gets an isolated Git repository;
no test imports implementation code, calls __rpc, or changes the user's refs.
Expected policy comes from specs/harness/review-governance.allium and its wire
profile in REVIEW_GOVERNANCE.md.  Record hashes use the documented canonical
JSON algorithm, independently expressed with Python's standard library.

The copied billing example is a real target runner, not a success stub.  Fixture
reviewers/decisions are explicitly synthetic local records: these cases test
enforcement, not the occurrence or quality of an actual human/agent review.
"""

import copy
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
BILLING = "billing.refinement.issue"
ARITHMETIC = "arithmetic.refinement.sum"
TEST = "implementations/python/python_tests.py"
JS_TEST = "implementations/javascript/javascript_tests.mjs"
HELPER = "implementations/python/review_fixture_helper.py"
RECONCILIATION = "review-fixture-reconciliation.json"
SELECTIONS = {
    "billing.goal.issue": BILLING,
    "arithmetic.goal.exact": ARITHMETIC,
}


def digest(value):
    """The published wire algorithm, not the candidate's hash function."""
    raw = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(raw.encode("utf-8")).hexdigest()


def signed(value):
    result = copy.deepcopy(value)
    result.pop("fingerprint", None)
    result["fingerprint"] = digest(result)
    return result


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, sort_keys=True, indent=2) + "\n")


class ReviewGovernance(unittest.TestCase):
    """All commands run as new processes, including every restart observation."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="intent-review-conformance-")
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name).resolve()
        self.repo = self.path / "repository"
        shutil.copytree(ROOT / "examples/billing", self.repo,
                        ignore=shutil.ignore_patterns("__pycache__"))
        self.binary = Path(os.environ.get("INTENT_REVIEW_TEST_BINARY",
                                        str(ROOT / ".tools/intent/bin/intent"))).resolve()
        self.env = {**os.environ, "INTENT_HOME": str(ROOT),
                    "PYTHONDONTWRITEBYTECODE": "1"}
        self.commands = []
        self.counter = 0
        self.git("init", "-q")
        self.git("config", "user.name", "Synthetic conformance contributor")
        self.git("config", "user.email", "conformance@example.invalid")
        (self.repo / HELPER).write_text("# Declared reviewed fixture helper.\n")
        write_json(self.repo / RECONCILIATION, {
            "source": "Allium billing example",
            "requirements": ["billing.issue", "billing.invoice"],
            "test": TEST,
            "limitation": "Synthetic governance fixture; original target assertions run unchanged.",
        })
        self.commit("Initial independent governance fixture")

    @property
    def store_path(self):
        return self.repo / "review-governance.json"

    def git(self, *args):
        result = subprocess.run(["git", "-C", str(self.repo), *args],
                                capture_output=True, text=True, check=True)
        return result.stdout.strip()

    def commit(self, message="Fixture revision"):
        self.git("add", ".")
        self.git("commit", "-qm", message)

    def raw(self, *args):
        result = subprocess.run([str(self.binary), *map(str, args)], cwd=ROOT,
                                env=self.env, capture_output=True, text=True,
                                timeout=60)
        self.commands.append({"command": list(map(str, args)),
                              "exit_code": result.returncode,
                              "stdout": result.stdout, "stderr": result.stderr})
        return result

    def cli(self, *args, code=0):
        result = self.raw(*args)
        self.assertEqual(result.returncode, code,
                         f"{args[0]} exit {result.returncode}: {result.stderr}{result.stdout}")
        payload = result.stderr if code == 2 else result.stdout
        self.assertTrue(payload.strip(), f"{args[0]} omitted structured output")
        return json.loads(payload)

    def output(self, *args, code=0):
        self.counter += 1
        path = self.path / f"output-{self.counter}.json"
        self.cli(*args, "--output", path, code=code)
        return json.loads(path.read_text()), path

    def profile(self):
        """A published wire fixture also usable by the preimplementation binary."""
        value = signed({"schema": "intent-review-governance/1",
                        "profile": "review-enforced", "records": []})
        write_json(self.store_path, value)
        return value

    def store(self):
        return json.loads(self.store_path.read_text())

    def git_initialize(self, require_review=False, targets=("python",)):
        args = ["git-init", "--repository", self.repo, "--project", "project.json",
                "--manifest", "targets.json", "--scope", "billing",
                "--required-goal", "billing.goal.issue", "--required-goal",
                "arithmetic.goal.exact"]
        for target in targets:
            args.extend(["--required-target", target])
        if require_review:
            args.append("--require-review")
        return self.cli(*args)

    def candidate(self, kind="policy"):
        args = ["git-propose", "--repository", self.repo, "--kind", kind]
        for goal, refinement in SELECTIONS.items():
            args.extend(["--select", f"{goal}={refinement}"])
        attempt, attempt_path = self.output(*args)
        evidence, evidence_path = self.output("git-verify", "--repository", self.repo)
        self.assertEqual(evidence["summary"],
                         {"blocked": 0, "failing": 0, "passing-tests": 22})
        return attempt, attempt_path, evidence, evidence_path

    def pins(self, focus):
        graph = self.cli("graph", "--project", self.repo / "project.json")
        wanted = set()
        for node in graph["nodes"]:
            if node["kind"] == "resolution" and node["data"]["intent_id"] in focus:
                wanted.update(node["data"]["closure"])
        self.assertTrue(wanted, f"No canonical closure for {focus}")
        return {node["data"]["intent_id"]: node["data"]["own_hash"]
                for node in graph["nodes"]
                if node["kind"] == "definition" and node["data"]["intent_id"] in wanted}

    def requirement(self, focus=(BILLING,), identity="need.billing"):
        return {"schema": "intent-requirement-revision/1", "id": identity,
                "revision": 1, "previous": None, "scope": sorted(focus),
                "definitions": self.pins(focus),
                "origin": {"kind": "user", "reference": "fixture:original-need",
                           "summary": "Retain an issued record for customer billing."},
                "outcome": "Customers can inspect the issued record.",
                "assumptions": ["Synthetic test metadata; no real human approval."],
                "supplied_by": {"kind": "human", "id": "fixture-requester"}}

    def decision(self, focus=(BILLING,), identity="decision.billing", blocking=True):
        return {"schema": "intent-decision-revision/1", "id": identity,
                "revision": 1, "previous": None, "scope": sorted(focus),
                "definitions": self.pins(focus), "question": "Which issuance policy applies?",
                "options": ["replace", "retain"], "requires_human": True,
                "blocking": blocking, "status": "open", "resolution": None,
                "reason": "Synthetic unresolved domain question."}

    def successor(self, record, **changes):
        result = {k: copy.deepcopy(v) for k, v in record.items() if k != "fingerprint"}
        result.update(revision=record["revision"] + 1, previous=record["fingerprint"])
        result.update(changes)
        return result

    def record(self, record, expected=None, code=0):
        self.counter += 1
        path = self.path / f"record-{self.counter}.json"
        write_json(path, record)
        before = self.store_path.read_bytes()
        value = self.cli("review-record", "--root", self.repo, "--record", path,
                         "--expected", expected or self.store()["fingerprint"], code=code)
        if code:
            self.assertEqual(self.store_path.read_bytes(), before,
                             "Rejected publication changed durable records")
            return value
        retained = signed(record)
        self.assertIn(retained, self.store()["records"])
        self.assertEqual(self.store()["fingerprint"], digest(
            {k: v for k, v in self.store().items() if k != "fingerprint"}))
        return retained

    def baseline(self, focus=(BILLING,), targets=("python",), correction_reason=None):
        args = ["review-baseline", "--root", self.repo]
        for item in focus:
            args.extend(["--focus", item])
        for item in targets:
            args.extend(["--target", item])
        for target in targets:
            args.extend(["--test", TEST if target == "python" else JS_TEST])
        args.extend(["--helper", HELPER,
                     "--reconciliation", RECONCILIATION,
                     "--test-author", "fixture-test-author", "--test-author-kind", "agent"])
        value, _ = self.output(*args)
        if correction_reason is not None:
            value["correction_reason"] = correction_reason
            value = signed(value)
        return value

    def review(self, baseline, identity="review.fixture", verdict="approved"):
        return {"schema": "intent-test-design-review/2", "id": identity,
                "revision": 1, "previous": None, "baseline": baseline["id"],
                "reviewer": {"kind": "agent", "id": "fixture-independent-reviewer"},
                "verdict": verdict,
                "checks": [{"name": name, "result": "pass",
                            "evidence": "Synthetic fixture: declared source and existing target assertions."}
                           for name in ("coverage", "expectations", "judgment", "observation")],
                "findings": [], "human_judgments": [],
                "summary": "Synthetic metadata exercises the enforcement boundary only."}

    def approve(self, focus=(BILLING,), identity="billing", add_requirement=True, targets=("python",)):
        if not self.store_path.exists():
            self.profile()
        if add_requirement:
            self.record(self.requirement(focus, "need." + identity))
        baseline = self.record(self.baseline(focus, targets=targets))
        review = self.record(self.review(baseline, "review." + identity))
        return baseline, review

    def gate(self, phase="implementation", focus=(BILLING,), targets=("python",), code=0):
        args = ["review-check", "--root", self.repo, "--phase", phase]
        for item in focus:
            args.extend(["--focus", item])
        for item in targets:
            args.extend(["--target", item])
        value = self.cli(*args, code=code)
        if code != 2:
            self.assertEqual(value["schema"], "intent-review-check/1")
            self.assertEqual(value["phase"], phase)
            self.assertEqual(value["targets"], sorted(targets))
            self.assertEqual(value["status"], "blocked" if code else "permitted")
            self.assertEqual(bool(value["diagnostics"]), bool(code))
            for item in value["diagnostics"]:
                self.assertIsInstance(item["code"], str)
                self.assertIsInstance(item["subjects"], list)
                self.assertIsInstance(item["targets"], list)
                self.assertTrue(item["message"].strip())
        return value

    def codes(self, value):
        return {item["code"] for item in value["diagnostics"]}

    def prepare(self, phase=None, focus=(BILLING,), code=0):
        args = ["loop-prepare", "--root", self.repo, "--goal", "Exercise review gate",
                "--slug", "review-conformance", "--target", "python"]
        for item in focus:
            args.extend(["--focus", item])
        if phase is not None:
            args.extend(["--phase", phase])
        return self.cli(*args, code=code)

    def edit(self, relative, old, new):
        path = self.repo / relative
        text = path.read_text()
        self.assertIn(old, text)
        path.write_text(text.replace(old, new))

    def test_initialization_and_recording_do_not_stage_or_commit(self):
        """RG-19 AtomicDurablePublication: opt-in is explicit and protects existing records."""
        head = self.git("rev-parse", "HEAD")
        index = self.git("diff", "--cached")
        value = self.cli("review-init", "--root", self.repo)
        self.assertEqual(value, self.store())
        self.assertEqual(value, signed({"schema": "intent-review-governance/1",
                                       "profile": "review-enforced", "records": []}))
        before = self.store_path.read_bytes()
        error = self.cli("review-init", "--root", self.repo, code=2)
        self.assertEqual(error["error"]["code"], "invalid_review_governance")
        self.assertEqual(self.store_path.read_bytes(), before)
        self.record(self.requirement())
        self.assertEqual(self.git("rev-parse", "HEAD"), head)
        self.assertEqual(self.git("diff", "--cached"), index)

    def test_preparatory_phases_remain_available_and_default_entry_is_guarded(self):
        """RG-01 RG-02 ProtectedBoundaries: phase gates permit repair before approval."""
        self.profile()
        missing = self.gate(code=1)
        self.assertIn("review_required", self.codes(missing))
        self.assertIn("requirement_missing", self.codes(missing))
        for phase in ("elicit", "propagate", "review"):
            with self.subTest(phase=phase):
                self.gate(phase=phase)
                self.prepare(phase=phase)
        for phase in (None, "implementation"):
            with self.subTest(protected_phase=phase):
                denied = self.prepare(phase=phase, code=1)
                self.assertEqual(denied["schema"], "intent-review-check/1")
                self.assertEqual(denied["status"], "blocked")
                self.assertIn("review_required", self.codes(denied))
                self.assertNotIn("ledger", denied)
        self.assertFalse((self.repo / ".allium-loop").exists())

    def test_elicitation_can_repair_well_formed_unresolved_source(self):
        """RG-02 RG-20 PermitPreparatoryWork: ambiguity must remain reachable for elicitation."""
        self.profile()
        path = self.repo / "specs/billing/invoices.allium"
        path.write_text(path.read_text() + '\nopen question "Which issuance policy applies?"\n')
        request = self.prepare(phase="elicit")
        self.assertEqual(request["goal"], "Exercise review gate")
        self.assertNotEqual(self.raw("loop-prepare", "--root", self.repo,
                                    "--goal", "Implement unresolved behavior", "--slug", "blocked",
                                    "--focus", BILLING, "--target", "python").returncode, 0)

    def test_baseline_captures_exact_declared_inputs_and_independent_approval(self):
        """RG-03 BaselineCompleteness: capture real pins, inputs, author and reviewed records."""
        baseline, review = self.approve()
        self.assertEqual(baseline["id"], digest(baseline["inputs"]))
        self.assertEqual(baseline, signed(baseline))
        inputs = baseline["inputs"]
        self.assertEqual(inputs["focus"], [BILLING])
        self.assertEqual(set(inputs["scope"]), {
            "billing.create", "billing.goal.issue", "billing.import.money", "billing.invoice",
            "billing.issue", "billing.module", BILLING, "billing.surface", "money.module", "money.value"})
        self.assertEqual(inputs["scope"], self.pins([BILLING]))
        self.assertEqual(inputs["files"], {p: hashlib.sha256((self.repo / p).read_bytes()).hexdigest()
                                           for p in (TEST, HELPER, RECONCILIATION)})
        self.assertEqual(inputs["test_author"], {"kind": "agent", "id": "fixture-test-author"})
        self.assertEqual(inputs["reconciliation"], RECONCILIATION)
        self.assertEqual(inputs["test_files"], [TEST])
        self.assertEqual(inputs["helper_files"], [HELPER])
        self.assertEqual(set(inputs["requirements"]), {"need.billing"})
        self.assertEqual(inputs["decisions"], {})
        target = inputs["targets"]["python"]
        self.assertEqual(target["command"], ["python3", TEST])
        expected_checks = {"billing.create", "billing.invoice", "billing.issue", "billing.surface", "money.value"}
        self.assertEqual(set(target["bindings"]), expected_checks)
        self.assertEqual({check["id"] for check in target["checks"]}, expected_checks)
        declared = json.loads((self.repo / "targets.json").read_text())["targets"][0]
        self.assertEqual(target["bindings"], {key: value for key, value in declared["bindings"].items()
                                             if key in expected_checks})
        self.assertEqual({check["id"]: check for check in target["checks"]},
                         {check["id"]: check for check in declared["checks"] if check["id"] in expected_checks})
        self.assertEqual(baseline["source_commit"], self.git("rev-parse", "HEAD"))
        allowed = self.gate()
        self.assertIn(baseline["id"], allowed["baselines"])
        self.assertIn(review["fingerprint"], allowed["reviews"])
        self.prepare(phase="implementation")

    def test_requirement_revisions_retain_origins_and_reject_stale_writers(self):
        """RG-06 RG-14 AppendOnlyRevisionHistory: requirements have durable identity and provenance."""
        self.profile()
        first = self.record(self.requirement())
        old_digest = self.store()["fingerprint"]
        second = self.record(self.successor(first, outcome="Customers can inspect and export the record."))
        self.assertEqual([r["revision"] for r in self.store()["records"]], [1, 2])
        self.assertEqual(self.store()["records"][0], first)
        self.assertEqual(second["origin"], first["origin"])
        error = self.record(self.requirement([ARITHMETIC], "need.math"), expected=old_digest, code=2)
        self.assertEqual(error["error"]["code"], "review_conflict")
        for invalid in (first, self.successor(first, outcome="Conflicting branch"),
                        {**self.successor(second), "revision": 4}):
            with self.subTest(revision=invalid["revision"]):
                self.record(invalid, code=2)
        self.commit("Retain two requirement revisions")
        retained = json.loads(self.git("show", "HEAD:review-governance.json"))
        self.assertEqual(retained["records"], [first, second])
        # New process re-derives the current requirement head from persisted records.
        value = self.gate(code=1)
        self.assertEqual(value["requirements"], {"need.billing": second["fingerprint"]})

    def test_concurrent_appends_have_one_atomic_winner(self):
        """RG-14 AtomicDurablePublication: one stale CAS writer cannot overwrite another."""
        self.profile()
        for trial in range(3):
            expected = self.store()["fingerprint"]
            retained = list(self.store()["records"])
            records = [self.requirement([BILLING], f"need.first-{trial}"),
                       self.requirement([ARITHMETIC], f"need.second-{trial}")]
            processes = []
            for number, record in enumerate(records):
                path = self.path / f"concurrent-{trial}-{number}.json"
                write_json(path, record)
                processes.append(subprocess.Popen([
                    str(self.binary), "review-record", "--root", str(self.repo),
                    "--record", str(path), "--expected", expected], cwd=ROOT, env=self.env,
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True))
            outputs = [process.communicate(timeout=60) for process in processes]
            self.assertEqual(sorted(process.returncode for process in processes), [0, 2], outputs)
            loser = next(i for i, process in enumerate(processes) if process.returncode == 2)
            self.assertEqual(json.loads(outputs[loser][1])["error"]["code"], "review_conflict")
            self.assertEqual(self.store()["records"], retained + [signed(records[1 - loser])])
            self.assertEqual(self.store(), signed(self.store()))

    def test_unicode_records_use_the_published_canonical_hash_without_losing_text(self):
        """AtomicDurablePublication, LocalAuthorityBoundary: canonical Unicode identity preserves original metadata."""
        self.profile()
        requirement = self.requirement()
        requirement["origin"]["summary"] = "請求書の意図 — café"
        requirement["supplied_by"]["id"] = "試験依頼者"
        expected = signed(requirement)
        retained = self.record(expected)
        self.assertEqual(retained, expected)
        self.assertEqual(retained["origin"]["summary"], "請求書の意図 — café")
        self.assertEqual(retained["supplied_by"]["id"], "試験依頼者")
        self.assertEqual(self.store()["records"], [expected])

    def test_blocking_decision_survives_restart_and_only_blocks_its_scope(self):
        """RG-11 RG-12 RG-13 DurableScopedHolds: durable scoped holds need an actual human-kind resolution."""
        self.approve()
        self.approve([ARITHMETIC], identity="arithmetic")
        opened = self.record(self.decision())
        blocked = self.gate(code=1)
        self.assertIn("human_decision_required", self.codes(blocked))
        self.assertEqual(blocked["decisions"], {opened["id"]: opened["fingerprint"]})
        self.gate(focus=[ARITHMETIC])
        self.commit("Retain a blocking human question")
        # Every gate call starts a fresh OS process. No in-memory hold can pass this.
        self.assertIn("human_decision_required", self.codes(self.gate(code=1)))
        agent = {"choice": "retain", "rationale": "Proposed synthetic resolution.",
                 "supplied_by": {"kind": "agent", "id": "fixture-worker"}}
        error = self.record(self.successor(opened, status="resolved", resolution=agent), code=2)
        self.assertEqual(error["error"]["code"], "invalid_review_governance")
        human = {**agent, "supplied_by": {"kind": "human", "id": "fixture-domain-owner"}}
        resolved = self.record(self.successor(opened, status="resolved", resolution=human))
        self.assertEqual(resolved["resolution"]["supplied_by"]["kind"], "human")
        self.assertIn("review_stale", self.codes(self.gate(code=1)))
        self.approve(identity="after-resolution", add_requirement=False)
        self.gate()
        self.assertIn(opened, self.store()["records"])
        self.assertIn(resolved, self.store()["records"])

    def test_deferred_blocking_decision_holds_but_documented_nonblocking_deferral_does_not(self):
        """RG-11 DurableScopedHolds: deferral is not resolution and preserves its limitation."""
        self.profile()
        requirement = self.record(self.requirement())
        decision = self.decision(blocking=False)
        decision.update(status="deferred", reason="Defer export format; issuance is unaffected.")
        deferred = self.record(decision)
        self.approve(add_requirement=False)
        self.gate()
        blocked = self.record(self.successor(deferred, blocking=True,
                                             reason="The deferred choice now affects issuance."))
        self.assertIn("human_decision_required", self.codes(self.gate(code=1)))
        self.assertEqual(blocked["status"], "deferred")
        self.assertIn(requirement, self.store()["records"])

    def test_rule_focus_cannot_hide_a_refinement_scoped_human_hold(self):
        """RG-11 RG-25 ScopedRequirementSelection: relevance follows semantic scope rather than literal root IDs."""
        self.approve()
        self.approve([ARITHMETIC], identity="arithmetic")
        permitted = self.gate(focus=["billing.issue"])
        self.assertIn("need.billing", permitted["requirements"])
        opened = self.record(self.decision())
        blocked = self.gate(focus=["billing.issue"], code=1)
        self.assertIn("human_decision_required", self.codes(blocked))
        self.assertEqual(blocked["decisions"], {opened["id"]: opened["fingerprint"]})
        self.gate(focus=[ARITHMETIC])

    def test_stale_decision_resolution_cannot_discharge_changed_meaning(self):
        """RG-06 RG-11 ScopedRequirementSelection: semantic changes invalidate a resolved decision basis."""
        self.profile()
        self.record(self.requirement())
        decision = self.decision()
        decision.update(status="resolved", resolution={
            "choice": "retain", "rationale": "Synthetic human resolution of the original meaning.",
            "supplied_by": {"kind": "human", "id": "fixture-domain-owner"}})
        self.record(decision)
        self.approve(add_requirement=False)
        self.edit("specs/billing/invoices.allium", "invoice.amount.amount >= 0", "invoice.amount.amount >= 1")
        result = self.gate(code=1)
        self.assertIn("requirement_stale", self.codes(result))
        self.assertIn("decision_stale", self.codes(result))
        self.assertIn("review_stale", self.codes(result))

    def test_requirement_revision_change_requires_a_fresh_test_design(self):
        """RG-06 ScopedRequirementSelection: provenance decisions are baseline inputs even without changed code."""
        self.approve()
        first = next(r for r in self.store()["records"] if r["schema"] == "intent-requirement-revision/1")
        self.record(self.successor(first, assumptions=sorted(first["assumptions"] + ["A new domain constraint is recorded."])))
        self.assertIn("review_stale", self.codes(self.gate(code=1)))

    def test_declared_reviewed_file_edits_require_new_approval(self):
        """RG-07 SelectiveFreshness: exact test, helper and reconciliation bytes remain frozen."""
        self.approve()
        for name in (TEST, HELPER, RECONCILIATION):
            with self.subTest(path=name):
                path = self.repo / name
                old = path.read_bytes()
                path.write_bytes(old + b"\n")
                result = self.gate(code=1)
                self.assertIn("review_stale", self.codes(result))
                path.write_bytes(old)
                self.gate()

    def test_mapping_runner_and_declared_artifact_inventory_changes_require_review(self):
        """RG-07 BaselineCompleteness: metadata cannot silently repoint approved tests or runner inputs."""
        self.approve()
        path = self.repo / "targets.json"
        original = json.loads(path.read_text())
        def binding(value):
            value["targets"][0]["bindings"]["billing.issue"] = "python_app.another_issue"
        def coverage(value):
            check = next(c for c in value["targets"][0]["checks"] if c["id"] == "billing.issue")
            check["covers"].remove("rule-failure.IssueInvoice.2")
        def runner(value):
            value["targets"][0]["command"].append("--fixture-option")
        def inventory(value):
            value["targets"][0]["artifacts"].append(HELPER)
        for mutation in (binding, coverage, runner, inventory):
            with self.subTest(mutation=mutation.__name__):
                value = copy.deepcopy(original)
                mutation(value)
                write_json(path, value)
                self.assertIn("review_stale", self.codes(self.gate(code=1)))
                write_json(path, original)
                self.gate()

    def test_implementation_unrelated_semantics_and_comment_commits_preserve_design_approval(self):
        """RG-04 RG-05 SelectiveFreshness: relevant semantic/input identity, not whole commit identity, controls freshness."""
        baseline, _ = self.approve()
        changes = [
            ("implementations/python/python_app.py", "\n# Ordinary implementation maintenance.\n"),
            ("specs/billing/invoices.allium", "\n-- Source formatting is not new meaning.\n"),
            ("operator-note.txt", "Unrelated local metadata.\n"),
        ]
        for name, text in changes:
            with self.subTest(path=name):
                path = self.repo / name
                path.write_text((path.read_text() if path.exists() else "") + text)
                self.gate()
        self.edit("specs/telemetry/metrics.allium", 'name: name, value: value', 'name: "metric", value: value')
        self.gate()
        self.commit("Unrelated commit plus implementation maintenance")
        newer = self.baseline()
        self.assertEqual(newer["id"], baseline["id"])
        self.assertEqual(newer["inputs"], baseline["inputs"])
        self.assertNotEqual(newer["source_commit"], baseline["source_commit"])
        self.gate()

    def test_self_authored_and_malformed_approved_reviews_are_rejected(self):
        """RG-09 ReviewApproval: structural review conditions apply before any record can approve."""
        self.profile()
        self.record(self.requirement())
        baseline = self.record(self.baseline())
        valid = self.review(baseline)
        variants = []
        value = copy.deepcopy(valid); value["reviewer"]["id"] = "fixture-test-author"; variants.append(value)
        value = copy.deepcopy(valid); value["reviewer"] = {"kind": "human", "id": "fixture-test-author"}; variants.append(value)
        value = copy.deepcopy(valid); value["checks"].pop(); variants.append(value)
        value = copy.deepcopy(valid); value["checks"].append(copy.deepcopy(value["checks"][0])); variants.append(value)
        value = copy.deepcopy(valid); value["checks"][0]["result"] = "fail"; variants.append(value)
        value = copy.deepcopy(valid); value["checks"][0]["evidence"] = ""; variants.append(value)
        value = copy.deepcopy(valid)
        value["findings"] = [{"source": "billing.issue", "test": TEST,
                               "reason": "A synthetic unresolved assertion-design defect."}]
        variants.append(value)
        value = copy.deepcopy(valid); value["human_judgments"] = ["f" * 64]; variants.append(value)
        value = copy.deepcopy(valid); value["baseline"] = "0" * 64; variants.append(value)
        value = copy.deepcopy(valid); value["schema"] = "intent-test-design-review/1"; variants.append(value)
        value = copy.deepcopy(valid); value["unexpected"] = True; variants.append(value)
        for number, value in enumerate(variants):
            with self.subTest(invalid_variant=number):
                error = self.record(value, code=2)
                self.assertEqual(error["error"]["code"], "invalid_review_governance")
                self.assertIn("review_required", self.codes(self.gate(code=1)))
        self.record(valid)
        self.gate()

    def test_later_nonapproval_cannot_be_bypassed_by_old_or_additional_approval(self):
        """RG-10 ReviewApproval: all current review heads apply; no approval cherry-picking."""
        baseline, first = self.approve()
        rejected = self.successor(first, verdict="changes-requested", summary="Fixture reviewer requires another inspection.")
        rejected["checks"][0]["result"] = "fail"
        current = self.record(rejected)
        self.assertIn("review_not_approved", self.codes(self.gate(code=1)))
        self.record(self.review(baseline, identity="review.additional"))
        self.assertIn("review_not_approved", self.codes(self.gate(code=1)))
        approved = self.successor(current, verdict="approved", checks=self.review(baseline)["checks"])
        self.record(approved)
        self.gate()

    def test_corrected_test_creates_new_baseline_without_rewriting_history(self):
        """RG-08 AppendOnlyRevisionHistory: corrected tests need a new reviewed baseline, even with unchanged Allium."""
        before, _ = self.approve()
        (self.repo / TEST).write_text((self.repo / TEST).read_text() + "\n# Clarify the existing assertion explanation.\n")
        self.assertIn("review_stale", self.codes(self.gate(code=1)))
        after = self.record(self.baseline(correction_reason="Clarified the test translation against unchanged Allium."))
        self.assertNotEqual(before["id"], after["id"])
        self.assertEqual(before["inputs"]["scope"], after["inputs"]["scope"])
        self.assertIn("review_required", self.codes(self.gate(code=1)))
        self.record(self.review(after, identity="review.corrected"))
        self.gate()
        self.assertIn(before, self.store()["records"])
        self.assertIn(after, self.store()["records"])

    def test_forged_baseline_cannot_omit_scope_tests_roles_or_requirement_links(self):
        """RG-20 RG-22 CanonicalCurrentInputs: self-consistent hashes do not excuse omitted reviewed inputs."""
        self.profile()
        self.record(self.requirement())
        original = self.baseline()
        variants = []
        value = copy.deepcopy(original); value["inputs"]["scope"].pop("money.value"); variants.append(value)
        value = copy.deepcopy(original); value["inputs"]["requirements"] = {}; variants.append(value)
        value = copy.deepcopy(original)
        value["inputs"]["targets"]["python"]["checks"] = [check for check in value["inputs"]["targets"]["python"]["checks"]
                                                            if check["id"] != "billing.issue"]
        variants.append(value)
        value = copy.deepcopy(original); value["inputs"]["test_files"] = []; value["inputs"]["files"].pop(TEST); variants.append(value)
        value = copy.deepcopy(original); value["inputs"]["helper_files"] = [TEST]; variants.append(value)
        value = copy.deepcopy(original); value["inputs"]["files"].pop(HELPER); variants.append(value)
        value = copy.deepcopy(original); value["inputs"]["files"][TEST] = "0" * 64; variants.append(value)
        value = copy.deepcopy(original); value["inputs"]["targets"] = {}; variants.append(value)
        for number, value in enumerate(variants):
            with self.subTest(forged_variant=number):
                value["id"] = digest(value["inputs"])
                value = signed(value)
                self.record(value, code=2)
                self.assertFalse(any(r["schema"] == "intent-test-baseline/1" for r in self.store()["records"]))

    def test_malformed_store_and_record_hashes_fail_closed(self):
        """RG-09 CanonicalCurrentInputs: malformed, partial, and inconsistent metadata never imply approval."""
        self.approve()
        good = self.store_path.read_bytes()
        variants = []
        value = self.store(); value["fingerprint"] = "0" * 64; variants.append(json.dumps(value))
        value = self.store(); value["records"][0]["outcome"] = "Rewritten without retaining the original"; variants.append(json.dumps(signed(value)))
        value = self.store(); value["records"].append(value["records"][0]); variants.append(json.dumps(signed(value)))
        value = self.store(); value["profile"] = "disabled"; variants.append(json.dumps(signed(value)))
        variants.append('{"schema":"intent-review-governance/1","records":[')
        variants.append('{"schema":"intent-review-governance/1","schema":"forged"}')
        for number, raw in enumerate(variants):
            with self.subTest(malformed_variant=number):
                self.store_path.write_text(raw)
                error = self.gate(code=2)
                self.assertEqual(error["error"]["code"], "invalid_review_governance")
                self.assertEqual(self.store_path.read_text(), raw)
                self.store_path.write_bytes(good)
        self.gate()

    def test_adoption_phase_cannot_be_called_as_a_narrow_worktree_gate(self):
        """RG-17 CandidateAdoption: adoption requires the Git candidate and configured full scope."""
        self.approve()
        error = self.cli("review-check", "--root", self.repo, "--phase", "adoption",
                         "--focus", BILLING, "--target", "python", code=2)
        self.assertEqual(error["error"]["code"], "invalid_input")

    def test_output_and_dependency_paths_cannot_overwrite_protected_inputs(self):
        """AtomicDurablePublication: output guards and safe paths protect review/source inputs before mutation."""
        self.profile()
        self.record(self.requirement())
        for name in ("review-governance.json", "specs/billing/invoices.allium", TEST, HELPER, RECONCILIATION):
            with self.subTest(output=name):
                path = self.repo / name
                before = path.read_bytes()
                self.cli("review-baseline", "--root", self.repo, "--focus", BILLING,
                         "--target", "python", "--test", TEST, "--helper", HELPER,
                         "--reconciliation", RECONCILIATION, "--test-author", "fixture-test-author",
                         "--test-author-kind", "agent", "--output", path, code=2)
                self.assertEqual(path.read_bytes(), before)
        external = self.path / "outside.py"
        external.write_text("# outside the selected repository\n")
        (self.repo / "escape.py").symlink_to(external)
        for name in ("../outside.py", ".git/HEAD", "escape.py"):
            with self.subTest(input=name):
                output = self.path / "invalid-dependency-baseline.json"
                self.cli("review-baseline", "--root", self.repo, "--focus", BILLING,
                         "--target", "python", "--test", name, "--reconciliation", RECONCILIATION,
                         "--test-author", "fixture-test-author", "--test-author-kind", "agent",
                         "--output", output, code=2)
                self.assertFalse(output.exists())

    def test_worktree_only_approval_cannot_certify_committed_candidate(self):
        """RG-16 RG-17 CandidateAdoption: uncommitted current approval cannot satisfy a committed candidate."""
        self.profile()
        self.commit("Committed opt-in without review")
        self.git_initialize()
        basis = self.git("rev-parse", "refs/heads/intent-accepted")
        self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.gate(focus=[BILLING, ARITHMETIC])
        _, attempt, _, evidence = self.candidate()
        result = self.cli("git-adopt", "--repository", self.repo,
                          "--attempt", attempt, "--evidence", evidence,
                          "--reason", "Must reject uncommitted review", code=1)
        self.assertEqual(result["adoption"], "blocked")
        self.assertIn("review_required", {b["code"] for b in result["blockers"]})
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), basis)

    def test_git_adoption_rechecks_review_after_an_earlier_ready_observation(self):
        """RG-10 RG-16 RecheckCandidateAtAdoption: git-adopt independently enforces current candidate approval."""
        baseline, approved = self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.commit("Reviewed candidate A")
        self.git_initialize()
        _, a, _, e = self.candidate()
        ready = self.cli("git-review", "--repository", self.repo, "--attempt", a, "--evidence", e)
        self.assertEqual(ready["adoption"], "ready-for-decision")
        basis = self.git("rev-parse", "refs/heads/intent-accepted")
        hold = self.successor(approved, verdict="human-decision-required",
                              summary="A new review judgment needs domain confirmation.")
        self.record(hold)
        self.commit("Candidate B retains a nonapproved review head")
        _, b, _, b_evidence = self.candidate()
        result = self.cli("git-adopt", "--repository", self.repo,
                          "--attempt", b, "--evidence", b_evidence,
                          "--reason", "Earlier ready observation cannot bypass a new review hold", code=1)
        self.assertIn("review_not_approved", {item["code"] for item in result["blockers"]})
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), basis)
        self.assertIn(baseline, self.store()["records"])

    def test_successful_adoption_retains_review_references_and_preserves_dirty_checkout(self):
        """RG-18 RG-19 CandidateAdoption: only explicit adoption advances authority and keeps user's work intact."""
        baseline, review = self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.commit("Committed independently reviewed fixture")
        self.git_initialize(require_review=True)
        head = self.git("rev-parse", "HEAD")
        old_basis = self.git("rev-parse", "refs/heads/intent-accepted")
        (self.repo / "operator-staged.txt").write_text("Keep the staged operator content.\n")
        self.git("add", "operator-staged.txt")
        (self.repo / "operator-untracked.txt").write_text("Keep untracked operator content.\n")
        before = (self.git("status", "--porcelain"), self.git("diff", "--cached"))
        _, attempt, _, evidence = self.candidate()
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), old_basis)
        adopted = self.cli("git-adopt", "--repository", self.repo,
                           "--attempt", attempt, "--evidence", evidence,
                           "--reason", "Accept the reviewed synthetic fixture")
        self.assertEqual(adopted["adoption"], "adopted")
        self.assertNotEqual(self.git("rev-parse", "refs/heads/intent-accepted"), old_basis)
        accepted = json.loads(self.git("show", "refs/heads/intent-accepted:.intent/accepted.json"))
        retained = json.dumps(accepted)
        self.assertIn(baseline["id"], retained)
        self.assertIn(review["fingerprint"], retained)
        self.assertEqual(self.git("rev-parse", "HEAD"), head)
        self.assertEqual((self.git("status", "--porcelain"), self.git("diff", "--cached")), before)
        replay = self.cli("git-adopt", "--repository", self.repo,
                          "--attempt", attempt, "--evidence", evidence,
                          "--reason", "Reject stale replay", code=1)
        self.assertEqual(replay["adoption"], "blocked")
        self.assertEqual((self.git("status", "--porcelain"), self.git("diff", "--cached")), before)

    def test_implementation_change_preserves_design_but_requires_fresh_final_evidence(self):
        """RG-04 RG-18 CandidateAdoption: test-design freshness and implementation evidence freshness differ."""
        self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.commit("Reviewed initial candidate")
        self.git_initialize()
        _, initial, _, initial_evidence = self.candidate()
        self.cli("git-adopt", "--repository", self.repo, "--attempt", initial,
                 "--evidence", initial_evidence, "--reason", "Initial reviewed fixture")
        app = self.repo / "implementations/python/python_app.py"
        app.write_text(app.read_text() + "\n# Implementation maintenance, test design unchanged.\n")
        self.commit("Implementation maintenance")
        self.gate(focus=[BILLING, ARITHMETIC])
        _, current, _, current_evidence = self.candidate(kind="implementation")
        stale = self.cli("git-review", "--repository", self.repo,
                         "--attempt", current, "--evidence", initial_evidence, code=1)
        self.assertIn("wrong_source_snapshot", {b["code"] for b in stale["blockers"]})
        adopted = self.cli("git-adopt", "--repository", self.repo,
                           "--attempt", current, "--evidence", current_evidence,
                           "--reason", "Fresh verification of reviewed implementation maintenance")
        self.assertEqual(adopted["adoption"], "adopted")
        self.assertFalse(adopted["policy_changed"])

    def test_candidate_cannot_drop_otherwise_unreferenced_accepted_history(self):
        """RG-15 CandidateAdoption: accepted history is preserved even if removing it leaves selected approval valid."""
        self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        unrelated = self.record(self.requirement(["telemetry.record"], identity="need.telemetry-history"))
        self.commit("Accepted history includes an unrelated originating need")
        self.git_initialize()
        _, initial, _, evidence = self.candidate()
        self.cli("git-adopt", "--repository", self.repo, "--attempt", initial,
                 "--evidence", evidence, "--reason", "Accept retained fixture history")
        basis = self.git("rev-parse", "refs/heads/intent-accepted")
        value = self.store()
        value["records"].remove(unrelated)
        write_json(self.store_path, signed(value))
        self.gate(focus=[BILLING, ARITHMETIC])
        self.commit("Candidate improperly deletes unrelated accepted history")
        _, attempt, _, evidence = self.candidate(kind="implementation")
        result = self.cli("git-adopt", "--repository", self.repo,
                          "--attempt", attempt, "--evidence", evidence,
                          "--reason", "Selected approval must not excuse history removal", code=1)
        codes = {item["code"] for item in result["blockers"]}
        self.assertIn("review_history_changed", codes)
        self.assertNotIn("review_required", codes)
        self.assertNotIn("review_stale", codes)
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), basis)

    def test_required_registry_cannot_downgrade_by_deleting_or_disabling_profile(self):
        """RG-17 CandidateAdoption: required policy persists outside candidate-controlled metadata."""
        self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.commit("Enable committed reviewed profile")
        self.git_initialize()
        basis = self.git("rev-parse", "refs/heads/intent-accepted")
        original = self.store()
        for mode in ("deleted", "disabled"):
            with self.subTest(mode=mode):
                if mode == "deleted":
                    self.store_path.unlink()
                else:
                    write_json(self.store_path, signed({**original, "profile": "disabled"}))
                if mode == "deleted":
                    self.assertIn("review_required", self.codes(self.gate(code=1)))
                    denied = self.prepare(code=1)
                    self.assertEqual(denied["schema"], "intent-review-check/1")
                    self.assertIn("review_required", self.codes(denied))
                else:
                    self.assertEqual(self.gate(code=2)["error"]["code"], "invalid_review_governance")
                    self.assertEqual(self.prepare(code=2)["error"]["code"], "invalid_review_governance")
                self.commit("Candidate attempts to remove required review policy")
                _, attempt, _, evidence = self.candidate()
                result = self.cli("git-adopt", "--repository", self.repo,
                                  "--attempt", attempt, "--evidence", evidence,
                                  "--reason", "Required review cannot be downgraded", code=1)
                self.assertEqual(result["adoption"], "blocked")
                self.assertTrue({b["code"] for b in result["blockers"]} &
                                {"review_required", "invalid_review_governance"})
                self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), basis)

    def test_candidate_target_cannot_escape_review_when_only_python_is_required(self):
        """RG-20 RG-23 BaselineCompleteness: every target in the attempt needs review, including nonrequired extras."""
        self.approve([BILLING, ARITHMETIC], identity="full")
        self.commit("Only Python has a reviewed baseline")
        self.git_initialize(targets=["python"])
        self.gate(focus=[BILLING, ARITHMETIC])
        _, attempt, _, evidence = self.candidate()
        result = self.cli("git-adopt", "--repository", self.repo,
                          "--attempt", attempt, "--evidence", evidence,
                          "--reason", "One target approval cannot stand for two", code=1)
        self.assertIn("review_required", {b["code"] for b in result["blockers"]})
        self.assertIn("javascript", json.dumps(result["blockers"]))

    def test_current_baselines_can_jointly_cover_independent_targets(self):
        """RG-24 BaselineCompleteness: current independently reviewed baselines may jointly cover target pairs."""
        python, _ = self.approve()
        javascript, _ = self.approve(identity="javascript", add_requirement=False, targets=["javascript"])
        value = self.gate(targets=["javascript", "python"])
        self.assertTrue({python["id"], javascript["id"]} <= set(value["baselines"]))
        original = (self.repo / JS_TEST).read_bytes()
        (self.repo / JS_TEST).write_bytes(original + b"\n// Changed reviewed JavaScript assertions.\n")
        self.gate()
        self.assertIn("review_stale", self.codes(self.gate(targets=["javascript", "python"], code=1)))

    def test_stale_broad_baseline_cannot_be_partially_reused_but_narrow_review_can_proceed(self):
        """RG-24 SelectiveFreshness: broad approval is indivisible; an independent narrow review can remain current."""
        self.profile()
        self.record(self.requirement([BILLING], "need.billing"))
        self.record(self.requirement([ARITHMETIC], "need.arithmetic"))
        broad = self.record(self.baseline([BILLING, ARITHMETIC]))
        self.record(self.review(broad, identity="review.broad"))
        self.gate()
        self.edit("specs/arithmetic/totals.allium", "this.amount = 0", "this.amount = 1")
        self.assertIn("review_stale", self.codes(self.gate(code=1)))
        narrow, _ = self.approve(identity="narrow", add_requirement=False)
        value = self.gate()
        self.assertIn(narrow["id"], value["baselines"])
        self.assertNotIn(broad["id"], value["baselines"])

    def test_baseline_union_covers_subject_target_pairs_not_separate_unions(self):
        """RG-24 ComposableApprovalCoverage: diagonal approvals cannot certify missing cross-target subject pairs."""
        bill_python, bill_review = self.approve()
        math_javascript, _ = self.approve([ARITHMETIC], identity="math-js", targets=["javascript"])
        self.assertIn("review_required", self.codes(
            self.gate(focus=[BILLING, ARITHMETIC], targets=["javascript", "python"], code=1)))
        bill_javascript, _ = self.approve(identity="bill-js", add_requirement=False, targets=["javascript"])
        math_python, _ = self.approve([ARITHMETIC], identity="math-py", add_requirement=False)
        covered = self.gate(focus=[BILLING, ARITHMETIC], targets=["javascript", "python"])
        self.assertTrue({b["id"] for b in (bill_python, bill_javascript, math_python, math_javascript)}
                        <= set(covered["baselines"]))
        self.record(self.successor(bill_review, verdict="changes-requested",
                                   summary="Billing Python test design needs another review."))
        self.assertIn("review_not_approved", self.codes(
            self.gate(focus=[BILLING, ARITHMETIC], targets=["javascript", "python"], code=1)))

    def test_requirement_and_decision_shape_validation_is_not_permissive(self):
        """CanonicalCurrentInputs: typed records reject bad fields, values, identities and revisions."""
        self.profile()
        valid = self.requirement()
        for key in valid:
            with self.subTest(requirement_missing=key):
                bad = copy.deepcopy(valid)
                del bad[key]
                self.record(bad, code=2)
        for key, value in (("revision", True), ("revision", 0), ("id", ""),
                           ("scope", []), ("scope", [BILLING, BILLING]),
                           ("definitions", {}), ("outcome", ""), ("unexpected", "ignored?"),
                           ("fingerprint", "f" * 64)):
            with self.subTest(requirement_field=key, value=value):
                self.record({**valid, key: value}, code=2)
        self.record(valid)
        decision = self.decision()
        for key in decision:
            with self.subTest(decision_missing=key):
                bad = copy.deepcopy(decision)
                del bad[key]
                self.record(bad, code=2)
        for key, value in (("options", ["retain", "retain"]), ("requires_human", "true"),
                           ("blocking", 1), ("status", "approved"),
                           ("resolution", {"choice": "missing", "rationale": "Invalid option",
                                           "supplied_by": {"kind": "human", "id": "fixture-owner"}})):
            with self.subTest(decision_field=key):
                bad = {**decision, key: value}
                if key == "resolution":
                    bad["status"] = "resolved"
                self.record(bad, code=2)
        self.record(decision)

    def test_workflow_checkpoint_detects_governance_mutation_after_review(self):
        """RG-21 CandidateAdoption, existing LOOP-03: full witness input pins remain stricter than test-design freshness.

        Native phase records here are synthetic integration inputs. This does not
        claim an upstream weed/witness agent was executed by this test.
        """
        self.approve([BILLING, ARITHMETIC], identity="full")
        request, request_path = self.output(
            "loop-prepare", "--root", self.repo, "--phase", "implementation",
            "--goal", "Exercise retained review governance", "--slug", "review-checkpoint",
            "--focus", BILLING, "--focus", ARITHMETIC, "--target", "python")
        ledger = self.repo / request["ledger"]
        test_hash = hashlib.sha256((self.repo / TEST).read_bytes()).hexdigest()
        write_json(ledger, {
            "goal": request["goal"], "mode": "spec-first", "tick": 1, "open_questions": [],
            "generated_test_hashes": {TEST: test_hash},
            "reconciliation": "11 obligations, 11 covered, 0 uncovered",
            "last_results": {
                "weed": {"phase": "weed", "mode": "check", "verdict": "clean",
                         "divergences": [], "summary": "Synthetic integration record only."},
                "propagate": {"phase": "propagate", "obligations": {"total": 11, "covered": 11, "uncovered": 0},
                              "uncovered_obligations": [], "generated_tests": [{"path": TEST, "hash": test_hash}],
                              "summary": "11 obligations, 11 covered, 0 uncovered"}}})
        ledger.with_suffix(".trace.jsonl").write_text(json.dumps({
            "tick": 1, "tests": {"passed": 11, "failed": 0}, "weed": "clean",
            "uncovered_obligations": 0, "open_questions": {"blocking": 0, "parked": 0}}) + "\n")
        point, point_path = self.output("loop-checkpoint", "--root", self.repo, "--request", request_path)
        witness = {"phase": "witness", "verdict": "PASS", "checks": [
            {"name": name, "result": "pass", "ground_truth": "Synthetic integration input, not an executed witness."}
            for name in ("tests-pass", "no-test-weakened", "coverage", "weed-verdict", "open-questions", "convergence")],
            "violations": [], "record_path": point["witness_path"], "summary": "Synthetic integration fixture."}
        write_json(self.repo / point["witness_path"], witness)
        receipt, _ = self.output("loop-ingest", "--root", self.repo, "--checkpoint", point_path)
        self.assertEqual(receipt["status"], "witness-pass")
        self.record(self.requirement(["telemetry.record"], "need.unrelated-after-checkpoint"))
        self.gate(focus=[BILLING, ARITHMETIC])
        result = self.raw("loop-ingest", "--root", self.repo, "--checkpoint", point_path)
        self.assertEqual(result.returncode, 2, result.stderr + result.stdout)
        error = json.loads(result.stderr)["error"]
        self.assertEqual(error["code"], "invalid_allium_workflow")
        self.assertIn("changed", error["message"].lower())
        self.assertIn("checkpoint", error["message"].lower())

    def test_existing_git_boundary_blocks_unreviewed_profile(self):
        """CandidateAdoption, ProtectedBoundaries: green target tests alone cannot pass the gate.

        Meaningful semantic red uses only existing public commands.  On the
        retained old binary all 22 target assertions pass and git-review returns
        ready-for-decision; this case requires a review_required blocker.
        """
        self.profile()
        self.commit("Require independently reviewed test designs")
        self.git_initialize()
        basis = self.git("rev-parse", "refs/heads/intent-accepted")
        _, attempt, _, evidence = self.candidate()
        result = self.cli("git-review", "--repository", self.repo,
                          "--attempt", attempt, "--evidence", evidence, code=1)
        self.assertEqual(result["adoption"], "blocked")
        self.assertIn("review_required", {item["code"] for item in result["blockers"]})
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), basis)


    def test_broad_target_approval_allows_narrow_implementation_request(self):
        """RG-24 ComposableApprovalCoverage: an intact two-target approval permits a one-target public request."""
        baseline, _ = self.approve(targets=["python", "javascript"])
        self.assertIn(baseline["id"], self.gate()["baselines"])
        request, request_path = self.output(
            "loop-prepare", "--root", self.repo, "--phase", "implementation",
            "--goal", "Use a broad approval for a narrow implementation", "--slug", "narrow-approved",
            "--focus", BILLING, "--target", "python")
        self.assertEqual(request["schema"], "intent-loop-request/1")
        self.assertEqual(request["targets"], ["python"])
        self.assertEqual([(c["target"], c["cwd"], c["argv"]) for c in request["commands"]],
                         [("python", ".", ["python3", TEST])])
        scope = self.cli("loop-read", "--root", self.repo, "--request", request_path, "--resource", "scope")
        self.assertIn("billing.issue", scope["items"])
        self.assertNotIn("arithmetic.sum", scope["items"])

    def test_broad_target_approval_allows_independently_prepared_narrow_checkpoint(self):
        """RG-21 RG-24 ComposableApprovalCoverage: checkpoint rechecks the whole broad baseline, then pins requested targets.

        A preparatory request is created before approval so a broken implementation
        entry cannot mask the checkpoint boundary. Ledger/trace are synthetic valid
        integration records, not a claim that real upstream phase agents executed.
        """
        self.profile()
        request, request_path = self.output(
            "loop-prepare", "--root", self.repo, "--phase", "propagate",
            "--goal", "Checkpoint a narrow target after broad review", "--slug", "narrow-checkpoint",
            "--focus", BILLING, "--focus", ARITHMETIC, "--target", "python")
        self.assertEqual(request["schema"], "intent-loop-request/1")
        baseline, _ = self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.assertIn(baseline["id"], self.gate(focus=[BILLING, ARITHMETIC])["baselines"])
        ledger = self.repo / request["ledger"]
        test_hash = hashlib.sha256((self.repo / TEST).read_bytes()).hexdigest()
        write_json(ledger, {
            "goal": request["goal"], "mode": "spec-first", "tick": 1, "open_questions": [],
            "generated_test_hashes": {TEST: test_hash},
            "reconciliation": "11 obligations, 11 covered, 0 uncovered",
            "last_results": {
                "weed": {"phase": "weed", "mode": "check", "verdict": "clean",
                         "divergences": [], "summary": "Synthetic integration record only."},
                "propagate": {"phase": "propagate", "obligations": {"total": 11, "covered": 11, "uncovered": 0},
                              "uncovered_obligations": [], "generated_tests": [{"path": TEST, "hash": test_hash}],
                              "summary": "11 obligations, 11 covered, 0 uncovered"}}})
        ledger.with_suffix(".trace.jsonl").write_text(json.dumps({
            "tick": 1, "tests": {"passed": 11, "failed": 0}, "weed": "clean",
            "uncovered_obligations": 0, "open_questions": {"blocking": 0, "parked": 0}}) + "\n")
        point, point_path = self.output("loop-checkpoint", "--root", self.repo, "--request", request_path)
        self.assertEqual(point["schema"], "intent-loop-checkpoint/1")
        self.assertEqual(point["request"], request["fingerprint"])
        self.assertEqual(point["targets"], ["python"])
        witness = {"phase": "witness", "verdict": "PASS", "checks": [
            {"name": name, "result": "pass", "ground_truth": "Synthetic integration input only."}
            for name in ("tests-pass", "no-test-weakened", "coverage", "weed-verdict", "open-questions", "convergence")],
            "violations": [], "record_path": point["witness_path"], "summary": "Synthetic integration fixture."}
        write_json(self.repo / point["witness_path"], witness)
        receipt, _ = self.output("loop-ingest", "--root", self.repo, "--checkpoint", point_path)
        self.assertEqual(receipt["status"], "witness-pass")

    def adopt_profile_after_legacy_initialization(self):
        """Real two-target adoption establishes an enabled accepted policy after legacy init."""
        self.git_initialize()
        self.approve([BILLING, ARITHMETIC], identity="full", targets=["python", "javascript"])
        self.commit("Adopt review policy after existing registry initialization")
        _, attempt, _, evidence = self.candidate()
        adopted = self.cli("git-adopt", "--repository", self.repo, "--attempt", attempt,
                           "--evidence", evidence, "--reason", "Enable durable reviewed policy")
        self.assertEqual(adopted["adoption"], "adopted")
        self.assertEqual(adopted["review_governance"]["status"], "permitted")
        return self.store(), self.git("rev-parse", "refs/heads/intent-accepted")

    def test_adopted_late_opt_in_remains_required_at_local_boundaries(self):
        """RG-17 ProfilePersistence: later adoption, not just initialization, persists local enforcement across restarts."""
        original, accepted = self.adopt_profile_after_legacy_initialization()
        for mode in ("deleted", "disabled"):
            with self.subTest(mode=mode):
                if mode == "deleted":
                    self.store_path.unlink()
                else:
                    write_json(self.store_path, signed({**original, "profile": "disabled"}))
                check = self.raw("review-check", "--root", self.repo, "--phase", "implementation",
                                 "--focus", BILLING, "--target", "python")
                prepare = self.raw("loop-prepare", "--root", self.repo, "--goal", "Required after opt in",
                                   "--slug", "late-required", "--focus", BILLING, "--target", "python")
                expected = 1 if mode == "deleted" else 2
                for command, result in (("review-check", check), ("loop-prepare", prepare)):
                    with self.subTest(boundary=command):
                        self.assertEqual(result.returncode, expected, result.stderr + result.stdout)
                        value = json.loads(result.stdout if expected == 1 else result.stderr)
                        if expected == 1:
                            self.assertEqual(value["schema"], "intent-review-check/1")
                            self.assertEqual(value["status"], "blocked")
                            self.assertIn("review_required", self.codes(value))
                            self.assertNotIn("ledger", value)
                        else:
                            self.assertEqual(value["error"]["code"], "invalid_review_governance")
                self.assertFalse((self.repo / ".allium-loop").exists())
                self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), accepted)
                write_json(self.store_path, original)
        self.gate()
        self.assertEqual(self.prepare()["schema"], "intent-loop-request/1")

    def test_adopted_late_opt_in_remains_required_at_both_git_boundaries(self):
        """RG-15 RG-17 CandidateAdoption: a legacy registry cannot accept deletion after successfully adopting a review profile."""
        original, accepted = self.adopt_profile_after_legacy_initialization()
        self.store_path.unlink()
        self.commit("Candidate tries to remove adopted review policy")
        _, attempt, _, evidence = self.candidate(kind="implementation")
        results = [
            ("git-review", self.raw("git-review", "--repository", self.repo, "--attempt", attempt, "--evidence", evidence)),
            ("git-adopt", self.raw("git-adopt", "--repository", self.repo, "--attempt", attempt, "--evidence", evidence,
                                   "--reason", "Previously enabled profile must remain required")),
        ]
        for boundary, result in results:
            with self.subTest(boundary=boundary):
                self.assertEqual(result.returncode, 1, result.stderr + result.stdout)
                value = json.loads(result.stdout)
                self.assertEqual(value["adoption"], "blocked")
                self.assertIn("review_required", {item["code"] for item in value["blockers"]})
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), accepted)
        write_json(self.store_path, original)
        self.commit("Restore exact accepted governance records")
        _, restored_attempt, _, restored_evidence = self.candidate(kind="implementation")
        ready = self.cli("git-review", "--repository", self.repo, "--attempt", restored_attempt,
                         "--evidence", restored_evidence)
        self.assertEqual(ready["adoption"], "ready-for-decision")
        self.assertEqual(ready["review_governance"]["status"], "permitted")

    def ignored_dependency_baseline(self):
        """Declare a genuine baseline input outside advisory discovery, before storing it."""
        self.profile()
        self.record(self.requirement())
        reconciliation = "reports/reviewed-reconciliation.json"
        path = self.repo / reconciliation
        path.parent.mkdir()
        path.write_text('{"reviewed":"fixture source to test mapping"}\n')
        baseline, _ = self.output("review-baseline", "--root", self.repo, "--focus", BILLING,
                                  "--target", "python", "--test", TEST, "--helper", HELPER,
                                  "--reconciliation", reconciliation, "--test-author", "fixture-test-author",
                                  "--test-author-kind", "agent")
        self.assertEqual(baseline["inputs"]["files"][reconciliation],
                         hashlib.sha256(path.read_bytes()).hexdigest())
        return baseline, path

    def reviewed_output_aliases(self, path):
        symbolic = self.path / "reviewed-symbolic-alias.json"
        symbolic.symlink_to(path)
        hard = self.path / "reviewed-hard-alias.json"
        os.link(path, hard)
        return [path, path.parent / ".." / "reports" / path.name, symbolic, hard]

    def test_readonly_outputs_cannot_overwrite_ignored_reviewed_dependency_or_alias(self):
        """RG-19 CLI-01: actual reviewed inputs stay protected even outside discovery, including file aliases."""
        baseline, path = self.ignored_dependency_baseline()
        self.record(baseline)
        self.record(self.review(baseline))
        before = path.read_bytes()
        store_before = self.store_path.read_bytes()
        outputs = self.reviewed_output_aliases(path)
        commands = [
            ["review-check", "--root", self.repo, "--phase", "implementation", "--focus", BILLING, "--target", "python"],
            ["loop-prepare", "--root", self.repo, "--phase", "implementation", "--focus", BILLING, "--target", "python",
             "--goal", "Protect reviewed inputs", "--slug", "protected-output"],
        ]
        for command in commands:
            for output in outputs:
                with self.subTest(boundary=command[0], output=str(output)):
                    try:
                        result = self.raw(*command, "--output", output)
                        self.assertEqual(result.returncode, 2, result.stderr + result.stdout)
                        self.assertEqual(json.loads(result.stderr)["error"]["code"], "invalid_input")
                        self.assertEqual(path.read_bytes(), before)
                        self.assertEqual(self.store_path.read_bytes(), store_before)
                        self.assertFalse((self.repo / ".allium-loop").exists())
                    finally:
                        path.write_bytes(before)
                        self.store_path.write_bytes(store_before)
        valid, _ = self.output(*commands[0])
        self.assertEqual(valid["status"], "permitted")
        self.assertEqual(path.read_bytes(), before)

    def test_incoming_baseline_output_cannot_overwrite_newly_declared_dependency(self):
        """RG-19 AtomicDurablePublication: output protection inspects incoming baseline inputs before append publishes them."""
        baseline, path = self.ignored_dependency_baseline()
        record_path = self.path / "incoming-reviewed-baseline.json"
        write_json(record_path, baseline)
        before = path.read_bytes()
        store_before = self.store_path.read_bytes()
        expected = self.store()["fingerprint"]
        for output in self.reviewed_output_aliases(path):
            with self.subTest(output=str(output)):
                try:
                    result = self.raw("review-record", "--root", self.repo, "--record", record_path,
                                      "--expected", expected, "--output", output)
                    self.assertEqual(result.returncode, 2, result.stderr + result.stdout)
                    self.assertEqual(json.loads(result.stderr)["error"]["code"], "invalid_input")
                    self.assertEqual(path.read_bytes(), before)
                    self.assertEqual(self.store_path.read_bytes(), store_before)
                finally:
                    path.write_bytes(before)
                    self.store_path.write_bytes(store_before)
        self.record(baseline)
        self.record(self.review(baseline))
        self.gate()
        self.assertEqual(path.read_bytes(), before)

    def test_manifest_relocation_changes_runner_baseline_and_requires_review(self):
        """RG-03 RG-07 RG-26 BaselineCompleteness: working directory is reviewed runner configuration, independently of file bytes."""
        baseline, _ = self.approve()
        initial = self.prepare()
        self.assertEqual(initial["commands"][0]["cwd"], ".")
        original_files = {p: (self.repo / p).read_bytes() for p in (TEST, HELPER, RECONCILIATION)}
        alternate = self.repo / "alternate"
        alternate.mkdir()
        shutil.copy(self.repo / "targets.json", alternate / "targets.json")
        shutil.copytree(self.repo / "implementations", alternate / "implementations")
        self.assertEqual((alternate / "targets.json").read_bytes(), (self.repo / "targets.json").read_bytes())
        write_json(self.repo / "allium-workspace.json", {
            "schema": "intent-workspace-config/1", "namespace": "fixture",
            "project": "project.json", "manifest": "alternate/targets.json"})
        preparation = self.prepare(phase="propagate")
        self.assertEqual(preparation["commands"][0]["cwd"], "alternate")
        self.assertEqual(preparation["commands"][0]["argv"], initial["commands"][0]["argv"])
        verified, _ = self.output("verify", "--project", self.repo / "project.json", "--manifest", alternate / "targets.json")
        self.assertEqual(verified["summary"], {"blocked": 0, "failing": 0, "passing-tests": 22})
        current = self.baseline()
        result = self.raw("review-check", "--root", self.repo, "--phase", "implementation",
                          "--focus", BILLING, "--target", "python")
        self.assertEqual({p: (self.repo / p).read_bytes() for p in original_files}, original_files)
        self.assertEqual(current["inputs"]["files"], baseline["inputs"]["files"])
        self.assertEqual(result.returncode, 1, result.stderr + result.stdout)
        self.assertIn("review_stale", self.codes(json.loads(result.stdout)))
        self.assertEqual(baseline["inputs"]["targets"]["python"]["cwd"], ".")
        self.assertEqual(current["inputs"]["targets"]["python"]["cwd"], "alternate")
        expected = copy.deepcopy(baseline["inputs"])
        expected["targets"]["python"]["cwd"] = "alternate"
        self.assertEqual(current["inputs"], expected)
        self.assertNotEqual(current["id"], baseline["id"])
        self.record(current)
        self.record(self.review(current, identity="review.relocated-runner"))
        self.gate()
        self.assertEqual(self.prepare(phase="implementation")["commands"][0]["cwd"], "alternate")

    def test_direct_baselines_require_canonical_runner_cwd(self):
        """RG-03 RG-22 RG-26 CanonicalCurrentInputs: correctly hashed direct records cannot omit or disguise the reviewed runner cwd."""
        self.profile()
        self.record(self.requirement())
        captured = self.baseline()
        store_before = self.store_path.read_bytes()
        for form in (None, "", "./", "./implementations", "implementations/../.", str(self.repo)):
            with self.subTest(cwd=form):
                forged = copy.deepcopy(captured)
                if form is None:
                    forged["inputs"]["targets"]["python"].pop("cwd", None)
                else:
                    forged["inputs"]["targets"]["python"]["cwd"] = form
                forged["id"] = digest(forged["inputs"])
                try:
                    error = self.record(signed(forged), code=2)
                    self.assertEqual(error["error"]["code"], "invalid_review_governance")
                finally:
                    self.store_path.write_bytes(store_before)
        self.assertEqual(captured["inputs"]["targets"]["python"].get("cwd"), ".")
        self.record(captured)
        self.record(self.review(captured))
        self.gate()



    def test_legacy_registry_marker_cannot_hide_adopted_git_review_policy(self):
        """RG-17 ProfilePersistence: backend-selection metadata cannot hide mandatory Git review policy at either local boundary."""
        original, accepted = self.adopt_profile_after_legacy_initialization()
        self.store_path.unlink()
        self.assertIn("review_required", self.codes(self.gate(code=1)))
        self.assertIn("review_required", self.codes(self.prepare(code=1)))
        write_json(self.repo / "registry.json", {})
        before = (self.git("rev-parse", "HEAD"), self.git("status", "--porcelain"),
                  self.git("diff", "--cached"), self.git("rev-parse", "refs/heads/intent-accepted"))
        # Invoke both processes before asserting either result so the first
        # failed guard cannot hide an untested second public boundary.
        results = [
            ("review-check", self.raw("review-check", "--root", self.repo, "--phase", "implementation",
                                      "--focus", BILLING, "--target", "python")),
            ("loop-prepare", self.raw("loop-prepare", "--root", self.repo,
                                     "--goal", "Keep adopted review policy", "--slug", "registry-marker",
                                     "--focus", BILLING, "--target", "python")),
        ]
        for boundary, result in results:
            with self.subTest(boundary=boundary):
                self.assertEqual(result.returncode, 1, result.stderr + result.stdout)
                denied = json.loads(result.stdout)
                self.assertEqual(denied["schema"], "intent-review-check/1")
                self.assertEqual(denied["status"], "blocked")
                self.assertIn("review_required", self.codes(denied))
                self.assertNotIn("ledger", denied)
                self.assertEqual(denied["baselines"], [])
                self.assertEqual(denied["reviews"], [])
        self.assertFalse((self.repo / ".allium-loop").exists())
        self.assertEqual((self.git("rev-parse", "HEAD"), self.git("status", "--porcelain"),
                          self.git("diff", "--cached"), self.git("rev-parse", "refs/heads/intent-accepted")), before)
        self.assertEqual(self.git("rev-parse", "refs/heads/intent-accepted"), accepted)
        # Leaving the legacy marker present must not prevent recovery when the
        # exact adopted review history is restored and remains current.
        write_json(self.store_path, original)
        self.assertEqual(self.gate()["status"], "permitted")
        self.assertEqual(self.prepare()["schema"], "intent-loop-request/1")



if __name__ == "__main__":
    unittest.main(verbosity=2)
