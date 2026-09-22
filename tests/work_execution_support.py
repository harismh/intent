"""Public-process fixtures for the additive work-execution profile.

No implementation imports or private RPC calls. Governance identities are
explicit synthetic assertions in fresh temporary repositories; they exercise
enforcement and do not impersonate an actual reviewer or human decision.
"""

import copy
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import unittest


ROOT = Path(__file__).resolve().parents[1]
FOCUS = ("billing.refinement.issue", "arithmetic.refinement.sum")
SELECTIONS = {"billing.goal.issue": FOCUS[0], "arithmetic.goal.exact": FOCUS[1]}
TEST_FILE = "implementations/python/python_tests.py"
WORK_REF = "refs/intent/work-execution"
ACCEPTED_REF = "refs/heads/intent-accepted"


def digest(value):
    raw = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(raw.encode()).hexdigest()


def signed(value):
    result = copy.deepcopy(value)
    result.pop("fingerprint", None)
    result["fingerprint"] = digest(result)
    return result


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, sort_keys=True, indent=2) + "\n")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class PublicWorkFixture(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="intent-work-conformance-")
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name).resolve()
        self.repo = self.path / "repository"
        shutil.copytree(ROOT / "examples/billing", self.repo,
                        ignore=shutil.ignore_patterns("__pycache__"))
        self.binary = Path(os.environ["INTENT_WORK_TEST_BINARY"]).resolve()
        self.env = {**os.environ, "INTENT_HOME": str(ROOT), "PYTHONDONTWRITEBYTECODE": "1"}
        self.commands = []
        self.counter = 0
        self.children = []
        self.addCleanup(self.cleanup_children)
        self.git("init", "-q")
        self.git("config", "user.name", "Synthetic work conformance contributor")
        self.git("config", "user.email", "work-conformance@example.invalid")
        write_json(self.repo / "review-governance.json", signed({
            "schema": "intent-review-governance/1", "profile": "review-enforced", "records": []}))
        (self.repo / "work-reconciliation.json").write_text(
            '{"scope":"Synthetic fixture; unchanged billing assertions are actually executed."}\n')
        self.commit("Initial isolated work fixture")
        self.host = self.path / "protocol host ; $(not-a-command).py"
        shutil.copyfile(ROOT / "tests/work_execution_host_fixture.py", self.host)
        self.host.chmod(0o755)
        self.fixture_config = self.path / "host-fixture.json"
        self.env["INTENT_WORK_FIXTURE_CONFIG"] = str(self.fixture_config)
        self.configure_host()

    def cleanup_children(self):
        for child in self.children:
            if child.poll() is None:
                child.kill()
            try:
                child.communicate(timeout=3)
            except subprocess.TimeoutExpired:
                child.kill()
        # Only fixture children whose PID came from our own authenticated file
        # and still have the exact fixture command may need cleanup after a
        # deliberately killed supervisor. This is test cleanup, not subject code.
        for record in [*self.path.glob("*-captured.json"), *self.path.glob("*-version.json"),
                       *self.path.glob("*-exec-start-*.json")]:
            pid = json.loads(record.read_text())["pid"]
            probe = subprocess.run(["ps", "-p", str(pid), "-o", "command="],
                                   capture_output=True, text=True)
            if str(self.host) in probe.stdout:
                try:
                    os.kill(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass

    def git(self, *args, root=None):
        result = subprocess.run(["git", "-C", str(root or self.repo), *map(str, args)],
                                capture_output=True, text=True, check=True)
        return result.stdout.strip()

    def commit(self, message="Synthetic fixture revision", root=None):
        self.git("add", ".", root=root)
        self.git("commit", "-qm", message, root=root)
        return self.git("rev-parse", "HEAD", root=root)

    def record_command(self, args, result):
        self.commands.append({"command": list(map(str, args)), "exit_code": result.returncode,
                              "stdout": result.stdout, "stderr": result.stderr})
        return result

    def raw(self, *args, timeout=60):
        result = subprocess.run([str(self.binary), *map(str, args)], cwd=ROOT, env=self.env,
                                capture_output=True, text=True, timeout=timeout)
        return self.record_command(args, result)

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

    def background(self, *args):
        child = subprocess.Popen([str(self.binary), *map(str, args)], cwd=ROOT, env=self.env,
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.children.append(child)
        return child, args

    def finish(self, invocation, allowed=(0,)):
        child, args = invocation
        stdout, stderr = child.communicate(timeout=12)
        result = subprocess.CompletedProcess(child.args, child.returncode, stdout, stderr)
        self.record_command(args, result)
        self.assertIn(child.returncode, allowed, stdout + stderr)
        return result

    def wait_for(self, predicate, description):
        """Bounded process/file synchronization, not time-based domain policy."""
        until = time.monotonic() + 8
        while time.monotonic() < until:
            value = predicate()
            if value:
                return value
            time.sleep(0.01)
        self.fail("Timed out waiting for " + description)

    def configure_host(self, mode="success", label="first", **extra):
        value = {"mode": mode, "label": label, "directory": str(self.path),
                 "session": "fixture-session-0001", **extra}
        write_json(self.fixture_config, value)
        return value

    def captured(self, label="first"):
        return json.loads((self.path / (label + "-captured.json")).read_text())

    def pins(self):
        graph = self.cli("graph", "--project", self.repo / "project.json")
        wanted = set()
        for node in graph["nodes"]:
            if node["kind"] == "resolution" and node["data"]["intent_id"] in FOCUS:
                wanted.update(node["data"]["closure"])
        self.assertTrue(wanted)
        return {node["data"]["intent_id"]: node["data"]["own_hash"]
                for node in graph["nodes"]
                if node["kind"] == "definition" and node["data"]["intent_id"] in wanted}

    def review_record(self, value, root=None):
        root = root or self.repo
        store = json.loads((root / "review-governance.json").read_text())
        self.counter += 1
        path = self.path / f"record-{self.counter}.json"
        write_json(path, value)
        self.cli("review-record", "--root", root, "--record", path, "--expected", store["fingerprint"])
        return signed(value)

    def prepare_repository(self, approved=True, require_loop=False, initialize=True):
        self.requirement = self.review_record({"schema": "intent-requirement-revision/1",
            "id": "need.work", "revision": 1, "previous": None, "scope": sorted(FOCUS),
            "definitions": self.pins(), "origin": {"kind": "user", "reference": "fixture:work",
                "summary": "Synthetic fixture origin, not a real requested product change."},
            "outcome": "Billing and arithmetic satisfy their canonical Allium.",
            "assumptions": ["Synthetic metadata exercises enforcement only."],
            "supplied_by": {"kind": "human", "id": "synthetic-requester"}})
        if approved:
            baseline, _ = self.output("review-baseline", "--root", self.repo,
                "--focus", FOCUS[0], "--focus", FOCUS[1], "--target", "python",
                "--target", "javascript", "--test", TEST_FILE,
                "--test", "implementations/javascript/javascript_tests.mjs",
                "--reconciliation", "work-reconciliation.json",
                "--test-author", "synthetic-test-author", "--test-author-kind", "agent")
            self.baseline = self.review_record(baseline)
            self.review = self.review_record({"schema": "intent-test-design-review/2",
                "id": "review.work", "revision": 1, "previous": None,
                "baseline": baseline["id"], "reviewer": {"kind": "agent", "id": "synthetic-independent"},
                "verdict": "approved", "checks": [{"name": name, "result": "pass",
                    "evidence": "Synthetic metadata; existing target assertions run unchanged."}
                    for name in ("coverage", "expectations", "judgment", "observation")],
                "findings": [], "human_judgments": [], "summary": "Enforcement fixture only."})
        self.base = self.commit("Canonical reviewed fixture")
        if not initialize:
            return None
        args = ["git-init", "--repository", self.repo, "--project", "project.json", "--manifest",
                "targets.json", "--scope", "billing", "--required-goal", "billing.goal.issue",
                "--required-goal", "arithmetic.goal.exact", "--required-target", "python",
                "--required-target", "javascript", "--require-review"]
        if require_loop:
            args.append("--require-loop")
        self.registry = self.cli(*args)
        return self.registry

    def accepted_basis(self):
        return self.git("rev-parse", ACCEPTED_REF)

    def preserved(self):
        index = self.repo / ".git/index"
        names = self.git("ls-files", "--cached", "--others", "--exclude-standard", "-z").split("\x00")
        checkout = {}
        for name in sorted(set(filter(None, names))):
            path = self.repo / name
            checkout[name] = ("symlink:" + os.readlink(path)) if path.is_symlink() else (
                sha(path) if path.is_file() else "absent")
        return {"head": self.git("rev-parse", "HEAD"), "index": sha(index),
                "accepted": self.accepted_basis(), "status": self.git("status", "--porcelain"),
                "work": self.revision(), "configuration": sha(self.repo / ".git/intent-registry.json"),
                "refs": [line for line in self.git("show-ref").splitlines()
                         if not line.endswith(" " + WORK_REF)], "checkout_bytes": checkout}

    def revision(self):
        result = subprocess.run(["git", "-C", str(self.repo), "rev-parse", "--verify", WORK_REF],
                                capture_output=True, text=True)
        return result.stdout.strip() if result.returncode == 0 else "none"

    def definition(self, identity="work", **changes):
        configuration = json.loads((self.repo / ".git/intent-registry.json").read_text())
        basis = self.cli("git-show", "--repository", self.repo)["basis"]
        value = {"schema": "intent-work-definition/1", "id": identity,
                 "requirements": [{"id": self.requirement["id"],
                                   "revision": self.requirement["fingerprint"]}],
                 "focus": sorted(FOCUS), "targets": ["javascript", "python"],
                 "base_revision": self.base, "dependencies": [], "preparation_phase": "implementation",
                 "required_acceptance": {"accepted_ref": ACCEPTED_REF,
                     "authority_fingerprint": basis["authority_fingerprint"],
                     "configuration_fingerprint": digest(configuration), "focus": sorted(FOCUS),
                     "targets": ["javascript", "python"], "selections": SELECTIONS,
                     "require_review": True, "require_loop": configuration.get("require_loop", False)}}
        value.update(changes)
        return value

    def create(self, identity="work", **changes):
        value = self.definition(identity, **changes)
        path = self.path / (identity + "-definition.json")
        write_json(path, value)
        result = self.cli("work-create", "--repository", self.repo, "--definition", path,
                          "--expected-revision", self.revision())
        self.assertEqual(result["definition"], value)
        return result

    def show(self, identity="work", command="work-show"):
        result = self.cli(command, "--repository", self.repo, "--work", identity)
        self.assertEqual(result["schema"], "intent-work-status/1")
        self.assertEqual(set(result), {"schema", "revision", "definition", "status", "fence",
            "current_attempt", "attempts", "hold", "resolutions", "handoff", "completion", "diagnostics"})
        self.assertEqual(result["definition"]["id"], identity)
        self.assertIn(result["status"], ("pending", "active", "held", "awaiting_acceptance", "completed", "cancelled"))
        self.assertIsInstance(result["revision"], str)
        self.assertIs(type(result["fence"]), int)
        self.assertGreaterEqual(result["fence"], 0)
        self.assertIsInstance(result["resolutions"], list)
        self.assertIsInstance(result["diagnostics"], list)
        self.assertIsInstance(result["attempts"], list)
        self.assertTrue(result["current_attempt"] is None or isinstance(result["current_attempt"], str))
        for attempt in result["attempts"]:
            self.assertEqual(set(attempt), {"id", "work_id", "fence", "parent_attempt", "workspace",
                "status", "observation", "cancellation_requested", "artifacts"})
            self.assertEqual(attempt["work_id"], identity)
            self.assertIsInstance(attempt["id"], str)
            self.assertIs(type(attempt["fence"]), int)
            self.assertTrue(attempt["parent_attempt"] is None or isinstance(attempt["parent_attempt"], str))
            self.assertIsInstance(attempt["workspace"], str)
            self.assertIn(attempt["status"], ("starting", "running", "stopped", "uncertain"))
            self.assertIs(type(attempt["cancellation_requested"]), bool)
            self.assertIsInstance(attempt["artifacts"], list)
            observation = attempt["observation"]
            self.assertEqual(set(observation), {"invocation_id", "process_identity", "session_id",
                "outcome", "quiescent", "evidence", "diagnostic"})
            self.assertEqual(observation["invocation_id"], attempt["id"])
            for nullable in ("process_identity", "session_id", "diagnostic"):
                self.assertTrue(observation[nullable] is None or isinstance(observation[nullable], str))
            self.assertIn(observation["outcome"], ("pending", "running", "succeeded", "failed", "cancelled", "unknown"))
            self.assertIs(type(observation["quiescent"]), bool)
            self.assertIsInstance(observation["evidence"], list)
            if attempt["status"] == "stopped":
                self.assertTrue(observation["quiescent"])
        if result["current_attempt"] is not None:
            current = self.current(result)
            self.assertEqual(current["fence"], result["fence"])
        if result["status"] == "held":
            self.assertIsInstance(result["hold"], dict)
        if result["status"] == "completed":
            self.assertEqual(result["completion"]["source_commit"], result["handoff"]["candidate_commit"])
        for resolution in result["resolutions"]:
            self.assertEqual(resolution["supplier"]["kind"], "human")
        return result

    def current(self, state):
        return next(item for item in state["attempts"] if item["id"] == state["current_attempt"])

    def work_args(self, command, identity="work", *extra, expected=None, fence=None):
        args = [command, "--repository", self.repo, "--work", identity, *extra]
        fenced = command in ("work-cancel", "work-hold", "work-release", "work-recover",
                             "work-candidate", "work-complete")
        state = self.show(identity) if (command not in ("work-show", "work-status") and
                                       (expected is None or (fenced and fence is None))) else None
        if command not in ("work-show", "work-status"):
            args += ["--expected-revision", state["revision"] if expected is None else expected]
        if fenced:
            args += ["--fence", state["fence"] if fence is None else fence]
        return args

    def await_host_observation(self, identity="work", attempt="first", status="running", session="fixture-session-0001"):
        def observed():
            state = self.show(identity)
            if state["current_attempt"] != attempt:
                return False
            current = self.current(state)
            observation = current["observation"]
            return (state if current["status"] == status and observation["process_identity"]
                    and observation["session_id"] == session and not observation["quiescent"] else False)
        return self.wait_for(observed, "durable public " + status + " process/session observation")

    def live_control(self, command, identity="work", *extra):
        """Retry only explicit CAS conflicts caused by the same live supervisor.

        Each public call remains retained. This is never used for a rejection
        assertion, launch, resume, explicit stale input, or a different fence.
        """
        self.assertIn(command, ("work-cancel", "work-hold", "work-recover"))
        state = self.show(identity)
        anchor = (state["current_attempt"], state["fence"], state["status"])
        self.assertIsNotNone(anchor[0])
        self.assertEqual(anchor[2], "active")
        for index in range(4):
            self.assertEqual((state["current_attempt"], state["fence"], state["status"]), anchor,
                             "Never retry a changed attempt, fence, or disposition")
            result = self.raw(*self.work_args(command, identity, *extra,
                expected=state["revision"], fence=state["fence"]))
            if result.returncode == 0:
                self.assertTrue(result.stdout.strip())
                return json.loads(result.stdout)
            payload = json.loads(result.stderr if result.returncode == 2 else result.stdout)
            error = payload.get("error", {})
            stale = any(item.get("code") == "stale_work_revision" for item in payload.get("diagnostics", []))
            stale = stale or (error.get("code") == "stale_work_revision") or (
                error.get("code") == "invalid_work_execution" and
                error.get("message") == "Work revision changed; inspect and retry explicitly")
            self.assertTrue(result.returncode in (1, 2) and stale, result.stdout + result.stderr)
            fresh = self.show(identity)
            self.assertNotEqual(fresh["revision"], state["revision"], "Retry needs a genuinely changed public revision")
            self.assertEqual((fresh["current_attempt"], fresh["fence"], fresh["status"]), anchor,
                             "Never retry a changed attempt, fence, or disposition")
            state = fresh
        self.fail("Same-attempt live control exceeded four explicit CAS attempts")

    @contextmanager
    def paused_publication(self, invocation):
        """Attribute reads/rejections without an independent publisher racing.

        Only our live Popen-owned supervisor is signalled. The gated fixture
        stays live. Full authority/artifact comparisons remain unchanged.
        """
        child, args = invocation
        self.assertIsNone(child.poll())
        attempt = args[args.index("--attempt") + 1]
        fixture_pid = json.loads((self.path / (str(attempt) + "-ready.json")).read_text())["pid"]
        child.send_signal(signal.SIGSTOP)
        self.commands.append({"command": ["test-controller", "SIGSTOP", "owned-supervisor"],
                              "exit_code": 0, "stdout": json.dumps({"pid": child.pid}), "stderr": ""})
        try:
            self.wait_for(lambda: subprocess.run(["ps", "-p", str(child.pid), "-o", "stat="],
                capture_output=True, text=True, check=True).stdout.strip().startswith("T"), "owned supervisor stopped")
            def auxiliary_children_stopped():
                result = subprocess.run(["ps", "-A", "-o", "pid=,ppid=,stat="],
                                        capture_output=True, text=True, check=True)
                return not any(int(row[1]) == child.pid and int(row[0]) != fixture_pid and not row[2].startswith("Z")
                               for line in result.stdout.splitlines() if len(row := line.split()) == 3)
            self.wait_for(auxiliary_children_stopped, "any already-started publication subprocess ended")
            yield
        finally:
            if child.poll() is None:
                child.send_signal(signal.SIGCONT)
                self.commands.append({"command": ["test-controller", "SIGCONT", "owned-supervisor"],
                                      "exit_code": 0, "stdout": json.dumps({"pid": child.pid}), "stderr": ""})

    def launch_args(self, identity="work", attempt="first", previous=None, expected=None, host=None):
        extra = ["--attempt", attempt, "--host-executable", host or self.host]
        if previous is not None:
            extra += ["--from-attempt", previous]
        return self.work_args("work-resume" if previous else "work-launch", identity,
                              *extra, expected=expected)

    def launch(self, identity="work", attempt="first", previous=None, code=0):
        return self.cli(*self.launch_args(identity, attempt, previous), code=code)

    def reject(self, args):
        before = self.preserved()
        def artifacts():
            paths = [*self.path.glob("*-captured.json"), *self.path.glob("*-version.json"),
                     *self.path.glob("*-ready.json"), *self.path.glob("*-signals.json"),
                     *self.path.glob("*-exec-start-*.json")]
            paths += [p for p in (self.repo / ".git/intent-work-execution").rglob("*") if p.is_file()]
            return {str(p): sha(p) for p in paths}
        captures = artifacts()
        result = self.raw(*args)
        self.assertIn(result.returncode, (1, 2), result.stdout + result.stderr)
        payload = json.loads(result.stderr if result.returncode == 2 else result.stdout)
        self.assertNotIn("Unknown command:", json.dumps(payload),
                         "Missing commands are interface reds, not semantic rejection evidence")
        self.assertTrue(payload.get("error") or payload.get("diagnostics"), payload)
        self.assertEqual(self.preserved(), before, "Rejected operation changed authority or checkout")
        self.assertEqual(artifacts(), captures,
                         "Rejected operation changed control/probe/child/signal evidence")
        return payload

    def publish_corrupt_store(self, value):
        """Deliberate isolated Git corruption; the subject must reject it."""
        previous = self.revision()
        blob = subprocess.run(["git", "-C", str(self.repo), "hash-object", "-w", "--stdin"],
                              input=json.dumps(value), capture_output=True, text=True, check=True).stdout.strip()
        tree = subprocess.run(["git", "-C", str(self.repo), "mktree"],
                              input=f"100644 blob {blob}\twork-execution.json\n",
                              capture_output=True, text=True, check=True).stdout.strip()
        commit = self.git("commit-tree", tree, "-p", previous, "-m", "Deliberate corrupt fixture state")
        self.git("update-ref", WORK_REF, commit, previous)
        return previous

    def artifacts(self, identity="work", attempt="first"):
        return self.repo / ".git/intent-work-execution/artifacts" / identity / attempt

    def saved_request(self, identity="work", attempt="first"):
        requests = []
        for path in self.artifacts(identity, attempt).rglob("*.json"):
            value = json.loads(path.read_text())
            if isinstance(value, dict) and value.get("schema") == "intent-loop-request/1":
                requests.append((path, value))
        self.assertEqual(len(requests), 1, "One actual saved loop request belongs to this invocation")
        return requests[0]

    def handoff(self, identity="work", attempt=None, candidate=None):
        state = self.show(identity)
        current = self.current(state)
        candidate = candidate or self.git("rev-parse", "HEAD", root=current["workspace"])
        return self.cli(*self.work_args("work-candidate", identity, "--attempt", attempt or current["id"],
                                       "--candidate", candidate))

    def complete(self, basis, identity="work", attempt=None):
        state = self.show(identity)
        return self.cli(*self.work_args("work-complete", identity, "--attempt",
                                       attempt or state["current_attempt"], "--accepted-basis", basis))

    def adopt(self, source):
        args = ["git-propose", "--repository", self.repo, "--candidate", source, "--kind", "policy"]
        for goal, refinement in SELECTIONS.items():
            args.extend(["--select", f"{goal}={refinement}"])
        attempt, attempt_path = self.output(*args)
        evidence, evidence_path = self.output("git-verify", "--repository", self.repo, "--candidate", source)
        self.assertEqual(evidence["summary"]["blocked"], 0)
        self.assertEqual(evidence["summary"]["failing"], 0)
        adopted = self.cli("git-adopt", "--repository", self.repo, "--attempt", attempt_path,
                           "--evidence", evidence_path, "--reason", "Explicit synthetic fixture adoption")
        self.assertEqual(adopted["adoption"], "adopted")
        return self.accepted_basis()
