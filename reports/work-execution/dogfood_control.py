#!/usr/bin/env python3
"""Explicit, evidence-retaining stages for the separately reviewed disposable trial.

No review, phase result, witness, or adoption is fabricated. The root controller
invokes each requested stage. Allium owns semantic routing. A cooperative lock
serializes this helper; it is not a lease against unrelated direct CLI users.
"""

import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import shlex
import signal
import subprocess
import sys
import time
import uuid

ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = ROOT / "reports/work-execution/dogfood-template"
GUIDANCE = ROOT / "reports/work-execution/dogfood-trial-guidance.md"
FOCUS = "help.refinement.commands"
TARGET = "native-dogfood"
WORK = "help-discovery"
AUTHOR = "/root/allium_propagate_work_execution"
READY = ".intent-dogfood-ready.json"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()).hexdigest()


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x") as handle:
        handle.write(json.dumps(value, sort_keys=True, indent=2) + "\n")


def copy_new(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open("xb") as handle:
        handle.write(source.read_bytes())
    shutil.copymode(source, destination)


def git(root, *argv, check=True):
    result = subprocess.run(["git", "-C", str(root), *map(str, argv)], check=check,
                            capture_output=True, text=True)
    return result.stdout.strip() if check else result


def regular(root, name):
    path = root / name
    if path.is_symlink() or not path.is_file() or not path.resolve().is_relative_to(root):
        raise ValueError("Missing or aliased input: " + name)
    return path


class Controller:
    def __init__(self, args):
        self.args = args
        self.root = args.repository.resolve(strict=True)
        self.control = args.control.resolve()
        if self.control == self.root or self.root in self.control.parents or self.control == ROOT or ROOT in self.control.parents:
            raise ValueError("Control evidence must be outside the source and disposable checkout")
        self.control.mkdir(parents=True, exist_ok=True)
        self.lock = (self.control / ".controller-lock").open("a")
        fcntl.flock(self.lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        self.run = self.control / "runs" / (str(time.time_ns()) + "-" + args.stage + "-" + uuid.uuid4().hex)
        self.run.mkdir(parents=True, exist_ok=False)
        self.common = Path(git(self.root, "rev-parse", "--path-format=absolute", "--git-common-dir")).resolve()
        self.marker = self.common / "intent-dogfood-controller.json"
        self.binary = args.binary.resolve(strict=True) if args.binary else None
        self.env = {**os.environ, "INTENT_HOME": str(self.root), "PYTHONDONTWRITEBYTECODE": "1"}
        if self.binary:
            self.env["INTENT_NATIVE_BINARY"] = str(self.binary)
        if args.allium:
            self.env["INTENT_ALLIUM"] = str(args.allium.resolve(strict=True))
        self.sequence = 0
        write(self.run / "stage.json", {"stage": args.stage, "repository": str(self.root),
            "binary": str(self.binary) if self.binary else None,
            "binary_sha256": sha(self.binary) if self.binary else None,
            "helper_sha256": sha(Path(__file__)), "guidance_sha256": sha(GUIDANCE)})

    def latest(self, stage, state=None):
        matches = sorted(self.control.glob("runs/*-" + stage + "-*/result.json"))
        if state is not None:
            current = self.attempt(state)
            matches = [path for path in matches if all(json.loads(path.read_text()).get(key) == value
                for key, value in {"workspace": current["workspace"], "attempt": current["id"], "fence": current["fence"]}.items())]
        if not matches:
            raise ValueError("No retained successful " + stage + " stage")
        return json.loads(matches[-1].read_text())

    def guard(self):
        marker = json.loads(self.marker.read_text())
        source = Path(marker["source_repository"]).resolve()
        snapshot = Path(marker["snapshot_repository"]).resolve()
        if self.root == source or self.common != snapshot / ".git":
            raise ValueError("Only the marked disposable repository or its managed worktree is allowed")
        if self.control == source or source in self.control.parents or self.control == snapshot or snapshot in self.control.parents:
            raise ValueError("Control evidence must remain outside source and snapshot")
        self.authority = snapshot
        return marker

    def command(self, argv, accepted=(0,), cwd=None, timeout=180):
        self.sequence += 1
        prefix = self.run / ("command-" + str(self.sequence).zfill(4))
        invocation = {"argv": list(map(str, argv)), "cwd": str(cwd or self.root),
            "environment": {k: self.env[k] for k in ("INTENT_HOME", "INTENT_NATIVE_BINARY", "INTENT_ALLIUM") if k in self.env}}
        write(prefix.with_suffix(".invocation.json"), invocation)
        with prefix.with_suffix(".stdout").open("xb") as out, prefix.with_suffix(".stderr").open("xb") as err:
            try:
                process = subprocess.run(invocation["argv"], cwd=cwd or self.root, env=self.env,
                                         stdout=out, stderr=err, timeout=timeout)
            except Exception as error:
                write(prefix.with_suffix(".exit.json"), {"error": str(error), "exit_code": None})
                raise
        stdout = prefix.with_suffix(".stdout").read_text(errors="replace")
        stderr = prefix.with_suffix(".stderr").read_text(errors="replace")
        write(prefix.with_suffix(".exit.json"), {"exit_code": process.returncode,
              "stdout_sha256": sha(prefix.with_suffix(".stdout")), "stderr_sha256": sha(prefix.with_suffix(".stderr"))})
        if process.returncode not in accepted:
            raise RuntimeError(f"Command exit {process.returncode}; retained at {prefix}: {stderr}{stdout}")
        return subprocess.CompletedProcess(invocation["argv"], process.returncode, stdout, stderr)

    def cli(self, *argv, output=None, accepted=(0,), cwd=None):
        if self.binary is None:
            raise ValueError("--binary must name the actual compiled harness")
        command = [self.binary, *argv]
        if output:
            if output.exists():
                raise ValueError("Refusing to overwrite command output: " + str(output))
            command += ["--output", output]
        result = self.command(command, accepted, cwd=cwd)
        return json.loads(output.read_text() if output else result.stdout)

    def state(self):
        self.guard()
        return self.cli("work-show", "--repository", self.authority, "--work", WORK)

    @staticmethod
    def attempt(state):
        return next((value for value in state["attempts"] if value["id"] == state["current_attempt"]), None)

    def candidate_guard(self):
        self.guard()
        ref_code = git(self.authority, "show-ref", "--verify", "--quiet", "refs/intent/work-execution", check=False).returncode
        if ref_code not in (0, 1):
            raise ValueError("Cannot determine authoritative work-store existence")
        if ref_code == 1:
            if self.root != self.authority:
                raise ValueError("Before work registration, mutate only the disposable base")
            return None
        state = self.state()
        attempt = self.attempt(state)
        if state["status"] != "pending" or not attempt or attempt["status"] != "stopped" or not attempt["observation"]["quiescent"]:
            raise ValueError("Candidate mutation requires pending work with a stopped, proven-quiescent current attempt")
        if Path(attempt["workspace"]).resolve() != self.root:
            raise ValueError("Candidate mutation must select the current managed workspace")
        return state

    def stable_after(self, before):
        if before is not None and self.state()["revision"] != before["revision"]:
            raise ValueError("Work changed during controller stage; retained output is not an approved handoff")

    def context(self, state):
        return {"workspace": str(self.root), "attempt": state["current_attempt"] if state else None,
                "fence": state["fence"] if state else None, "candidate": git(self.root, "rev-parse", "HEAD")}

    def source_scope(self):
        marker = self.guard()
        for name, expected in marker["initial_source_files"].items():
            if name not in ("native/src/cli.rs", "AGENTS.md") and sha(regular(self.root, name)) != expected["sha256"]:
                raise ValueError("Trial changed an unauthorized original input: " + name)
        if sha(regular(self.root, "AGENTS.md")) != marker["agents_sha256"]:
            raise ValueError("Trial procedural guidance changed")
        for name, expected in marker["template_files"].items():
            if sha(regular(self.root, name)) != expected:
                raise ValueError("Reviewed trial input changed: " + name)
        names = set(filter(None, git(self.root, "ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")))
        allowed = set(marker["initial_source_files"]) | set(marker["template_files"]) | {
            "AGENTS.md", "review-governance.json", "dogfood-reconciliation.json", READY,
            "artifacts/dogfood/intent", "artifacts/dogfood/build-provenance.json"}
        unexpected = sorted(name for name in names - allowed if not name.startswith(".allium-loop/"))
        if unexpected:
            raise ValueError("Unexpected trial source files: " + ", ".join(unexpected))

    def record(self, path):
        store = json.loads((self.root / "review-governance.json").read_text())
        self.cli("review-record", "--root", self.root, "--record", path, "--expected", store["fingerprint"])

    def commit(self, message="Retain actual host edits and rebuilt binary provenance"):
        before = self.candidate_guard()
        self.source_scope()
        if before is not None:
            built = self.latest("build", before)
            self.match_stage(built, before)
            self.verify_build(built, self.root)
        self.command(["git", "-C", self.root, "add", "--all"])
        self.command(["git", "-C", self.root, "-c", "user.name=Intent work execution trial", "-c",
            "user.email=intent-trial@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qm", message])
        self.stable_after(before)
        return {"stage": "controller_committed", **self.context(before)}

    def materialize(self):
        receipt = json.loads(self.args.snapshot_manifest.read_text())
        if receipt.get("schema") != "intent.work-execution.source-snapshot.v1":
            raise ValueError("Expected the approved snapshot helper's actual receipt")
        source = Path(receipt["source_repository"]).resolve()
        if Path(receipt["snapshot_repository"]).resolve() != self.root or self.root == source:
            raise ValueError("Receipt does not name this disposable repository")
        if self.control == source or source in self.control.parents or self.common != self.root / ".git":
            raise ValueError("Unexpected authority or evidence location")
        if git(self.root, "rev-parse", "HEAD") != receipt["snapshot_commit"] or self.marker.exists():
            raise ValueError("Snapshot HEAD changed or trial is already materialized")
        for flag in ("source_unchanged_during_copy", "committed_inventory_matches", "committed_blob_bytes_and_modes_match"):
            if receipt.get(flag) is not True:
                raise ValueError("Snapshot receipt lacks a successful " + flag)
        if receipt.get("source_git_state_mutated") is not False:
            raise ValueError("Snapshot receipt did not preserve source Git state")
        listed = git(self.root, "ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")
        if set(filter(None, listed)) != set(receipt["source_files"]):
            raise ValueError("Snapshot checkout inventory changed before materialization")
        if git(self.root, "status", "--porcelain", "--untracked-files=all"):
            raise ValueError("Snapshot checkout is no longer clean")
        for name, expected in receipt["source_files"].items():
            path = regular(self.root, name)
            if sha(path) != expected["sha256"] or path.stat().st_size != expected["bytes"] or bool(path.stat().st_mode & 0o111) != expected["executable"]:
                raise ValueError("Snapshot source bytes or mode changed: " + name)
        copied = {}
        candidates = [path for path in sorted(TEMPLATE.rglob("*")) if path.is_file() and "__pycache__" not in path.parts]
        for path in candidates:
            if path.is_symlink() or (self.root / path.relative_to(TEMPLATE)).exists():
                raise ValueError("Template would replace or alias source: " + str(path))
        agents = self.root / "AGENTS.md"
        previous = regular(self.root, "AGENTS.md").read_bytes() if agents.exists() else b""
        if previous:
            (self.run / "AGENTS.before.md").write_bytes(previous)
        for path in candidates:
            destination = self.root / path.relative_to(TEMPLATE)
            copy_new(path, destination)
            copied[str(path.relative_to(TEMPLATE))] = sha(destination)
        with agents.open("wb" if agents.exists() else "xb") as handle:
            handle.write(previous + (b"\n\n" if previous else b"") + GUIDANCE.read_bytes())
        copy_new(agents, self.run / "AGENTS.materialized.md")
        marker = {"schema": "intent-dogfood-controller/1", "source_repository": str(source),
            "snapshot_repository": str(self.root), "snapshot_commit": receipt["snapshot_commit"],
            "snapshot_manifest": str(self.args.snapshot_manifest.resolve()), "snapshot_manifest_sha256": sha(self.args.snapshot_manifest),
            "template_files": copied, "guidance_sha256": sha(GUIDANCE), "agents_sha256": sha(agents),
            "initial_source_files": receipt["source_files"]}
        write(self.marker, marker)
        write(self.run / "materialization.json", marker)
        # Identity is local to this disposable authority, including commits made
        # by the public Git registry. No global configuration is changed.
        self.command(["git", "-C", self.root, "config", "user.name", "Intent work execution trial"])
        self.command(["git", "-C", self.root, "config", "user.email", "intent-trial@example.invalid"])
        self.command(["git", "-C", self.root, "config", "commit.gpgsign", "false"])
        return {"stage": "materialized", "repository": str(self.root), "materialization_file": str(self.run / "materialization.json"), "next": "build"}

    def build(self):
        before = self.candidate_guard()
        self.source_scope()
        inventory = json.loads(regular(self.root, "build-inputs.json").read_text())
        sources = {name: sha(regular(self.root, name)) for name in inventory["paths"]}
        cargo, rustc = shutil.which("cargo"), shutil.which("rustc")
        if not cargo or not rustc:
            raise ValueError("Rust toolchain unavailable")
        if self.env.get("CARGO_BUILD_TARGET"):
            raise ValueError("Unset CARGO_BUILD_TARGET for this reviewed native build profile")
        argv = [cargo, "build", "--locked", "--release", "--offline", "--manifest-path",
                str(self.root / "native/Cargo.toml"), "--target-dir", str(self.root / "native/target")]
        self.command(argv, timeout=1200)
        if any(sha(regular(self.root, name)) != expected for name, expected in sources.items()):
            raise ValueError("Source changed during build; no provenance published")
        self.stable_after(before)
        binary = self.root / "artifacts/dogfood/intent"
        binary.parent.mkdir(parents=True, exist_ok=True)
        receipt_path = self.root / "artifacts/dogfood/build-provenance.json"
        for path in (binary, receipt_path):
            if path.is_symlink() or not path.resolve().is_relative_to(self.root):
                raise ValueError("Aliased build destination: " + str(path))
            if path.exists():
                copy_new(regular(self.root, str(path.relative_to(self.root))), self.run / (path.name + ".before"))
        shutil.copy2(regular(self.root, "native/target/release/intent"), binary)
        receipt = {"schema": "intent-dogfood-build/1", "build_command": argv, "exit_code": 0,
            "source_files": sources, "binary": {"path": "artifacts/dogfood/intent", "sha256": sha(binary)},
            "toolchain": {"cargo": self.command([cargo, "--version"]).stdout.strip(),
                          "rustc": self.command([rustc, "-vV"]).stdout.strip()}}
        write(self.run / "build-provenance.json", receipt)
        write(self.run / "procedure-binding.json", {"path": "AGENTS.md", "sha256": sha(self.root / "AGENTS.md"),
              "build_receipt_sha256": sha(self.run / "build-provenance.json")})
        receipt_path.write_bytes((self.run / "build-provenance.json").read_bytes())
        self.stable_after(before)
        return {"stage": "built", "binary": str(binary), "sha256": sha(binary), "receipt": str(self.run / "build-provenance.json"), **self.context(before)}

    def verify_build(self, built, workspace):
        receipt = json.loads(Path(built["receipt"]).read_text())
        if built["workspace"] != str(workspace) or built["candidate"] != git(workspace, "rev-parse", "HEAD"):
            raise ValueError("Actual build belongs to another workspace or committed base")
        if sha(regular(workspace, receipt["binary"]["path"])) != receipt["binary"]["sha256"] or any(
            sha(regular(workspace, name)) != expected for name, expected in receipt["source_files"].items()):
            raise ValueError("Candidate inputs changed after the actual build")
        if regular(workspace, "artifacts/dogfood/build-provenance.json").read_bytes() != Path(built["receipt"]).read_bytes():
            raise ValueError("Projected build receipt differs from retained actual build")

    def prepare_review(self):
        self.candidate_guard()
        if (self.root / "review-governance.json").exists():
            raise ValueError("Refusing to replace an existing governance profile")
        red_path = self.run / "help-before-evidence.json"
        evidence = self.cli("verify", "--project", self.root / "project.json", "--manifest", self.root / "targets.json", output=red_path, accepted=(1,))
        if "Missing review commands from --help" not in json.dumps(evidence):
            raise ValueError("Initial failure was not the intended help behavior")
        self.cli("review-init", "--root", self.root)
        graph = self.cli("graph", "--project", self.root / "project.json")
        closure = next(node["data"]["closure"] for node in graph["nodes"] if node["kind"] == "resolution" and node["data"]["intent_id"] == FOCUS)
        definitions = {node["data"]["intent_id"]: node["data"]["own_hash"] for node in graph["nodes"] if node["kind"] == "definition" and node["data"]["intent_id"] in closure}
        requirement = {"schema": "intent-requirement-revision/1", "id": "need.help-discovery", "revision": 1,
            "previous": None, "scope": [FOCUS], "definitions": definitions,
            "origin": {"kind": "agent", "reference": str(red_path), "summary": "Bounded trial selected from the retained actual CLI discovery omission."},
            "outcome": "The canonical ShowHelp requirement is satisfied.",
            "assumptions": ["The four command operations already exist; this changes their discoverability only."],
            "supplied_by": {"kind": "agent", "id": "/root"}}
        requirement_path = self.run / "requirement.json"
        write(requirement_path, requirement)
        self.record(requirement_path)
        write(self.root / "dogfood-reconciliation.json", {"schema": "intent-dogfood-reconciliation/1",
            "source": "specs/command-discovery.allium", "target": TARGET, "test": "tests/check_help.py",
            "mapping": {"help.review-commands": "ShowHelp success observed via exact committed CLI --help",
                "help.surface": "HelpOutput uses the same local CLI observation",
                "help.invocation": "LocalInvocation has no fields or authentication assertion"},
            "limits": ["Three mapping identities share one subprocess observation.", "Build hash consistency does not independently authenticate a build or reviewer."]})
        baseline_path = self.run / "test-baseline.json"
        baseline = self.cli("review-baseline", "--root", self.root, "--focus", FOCUS, "--target", TARGET,
            "--test", "tests/check_help.py", "--helper", "build-inputs.json", "--helper", "AGENTS.md",
            "--reconciliation", "dogfood-reconciliation.json", "--test-author", AUTHOR, "--test-author-kind", "agent", output=baseline_path)
        self.record(baseline_path)
        return {"stage": "awaiting_actual_independent_review", "baseline": baseline["id"], "baseline_file": str(baseline_path),
            "red_evidence": str(red_path), "review_instruction": "Independent reviewer supplies an actual intent-test-design-review/2 record for these exact canonical/tests/mapping/build/guidance bytes. This helper creates no approval."}

    def record_review(self):
        self.candidate_guard()
        baseline = json.loads(Path(self.latest("prepare-review")["baseline_file"]).read_text())
        review = json.loads(self.args.review_record.read_text())
        if review.get("schema") != "intent-test-design-review/2" or review.get("baseline") != baseline["id"]:
            raise ValueError("Actual review must bind this exact baseline")
        if review.get("verdict") != "approved" or review.get("reviewer", {}).get("id") == AUTHOR:
            raise ValueError("Actual independent approval is required")
        retained = self.run / "actual-independent-review.json"
        copy_new(self.args.review_record, retained)
        self.record(retained)
        self.cli("review-check", "--root", self.root, "--focus", FOCUS, "--target", TARGET, "--phase", "implementation")
        return {"stage": "actual_review_recorded", "review_record": str(retained), "next": "register-work"}

    def register_work(self):
        self.candidate_guard()
        self.cli("review-check", "--root", self.root, "--focus", FOCUS, "--target", TARGET, "--phase", "implementation")
        source = self.commit("Freeze reviewed help trial, failing target, actual provenance and procedural guidance")["candidate"]
        self.cli("git-init", "--repository", self.root, "--project", "project.json", "--manifest", "targets.json",
            "--scope", "help-discovery", "--required-goal", "help.goal.discovery", "--required-target", TARGET, "--require-review", "--require-loop")
        configuration = json.loads((self.common / "intent-registry.json").read_text())
        basis = self.cli("git-show", "--repository", self.root)["basis"]
        store = json.loads((self.root / "review-governance.json").read_text())
        requirement = next(record for record in store["records"] if record["schema"] == "intent-requirement-revision/1")
        definition = {"schema": "intent-work-definition/1", "id": WORK,
            "requirements": [{"id": requirement["id"], "revision": requirement["fingerprint"]}],
            "focus": [FOCUS], "targets": [TARGET], "base_revision": source, "dependencies": [], "preparation_phase": "implementation",
            "required_acceptance": {"accepted_ref": configuration["accepted_ref"], "authority_fingerprint": basis["authority_fingerprint"],
                "configuration_fingerprint": digest(configuration), "focus": [FOCUS], "targets": [TARGET],
                "selections": {"help.goal.discovery": FOCUS}, "require_review": True, "require_loop": True}}
        definition_path = self.run / "work-definition.json"
        write(definition_path, definition)
        state = self.cli("work-create", "--repository", self.root, "--definition", definition_path, "--expected-revision", "none")
        return {"stage": "work_registered", "state": state, "next": "commands"}

    def host_argv(self, command, state, *extra):
        if self.args.host_executable is None:
            raise ValueError("--host-executable must name the actual Codex executable for a host stage")
        return [self.binary, command, "--repository", self.authority, "--work", WORK,
            "--expected-revision", state["revision"], "--host-executable", self.args.host_executable.resolve(strict=True), *extra]

    def host_tools(self):
        if self.args.allium is None or self.binary is None:
            raise ValueError("Actual host stages require explicit --allium and --binary selections")
        tool = self.args.allium.resolve(strict=True)
        installation = tool.parent.parent / "installation.json"
        receipt = json.loads(installation.read_text())
        lock = json.loads((self.root / "allium-tools.lock.json").read_text())
        if receipt.get("sha256") != sha(tool) or any(receipt.get(key) != lock[key] for key in ("repository", "revision", "version")):
            raise ValueError("Selected Allium executable lacks its matching pinned installation receipt")
        version = self.command([tool, "--version"]).stdout.strip()
        if not version.startswith("allium " + lock["version"] + " "):
            raise ValueError("Selected Allium executable reports another version")
        copy_new(installation, self.run / "allium-installation.json")
        write(self.run / "host-tools.json", {"allium": {"path": str(tool), "sha256": sha(tool), "version_output": version,
            "installation_receipt_sha256": sha(installation)}, "native": {"path": str(self.binary), "sha256": sha(self.binary)},
            "environment": {key: self.env[key] for key in ("INTENT_HOME", "INTENT_NATIVE_BINARY", "INTENT_ALLIUM")},
            "scope": "Selected executable/receipt identities only; no model credentials or configuration copied"})

    def interrupted_state(self, state, identity, session):
        attempt = self.attempt(state)
        if not attempt or attempt["id"] != identity or state["status"] != "pending":
            raise ValueError("Interrupted work is not current and pending")
        observation = attempt["observation"]
        if attempt["status"] != "stopped" or not observation["quiescent"] or observation["outcome"] != "cancelled" or observation["diagnostic"] != "supervisor_interrupted" or observation["session_id"] != session:
            raise ValueError("No exact-session proven stopped supervisor interruption; do not resume")
        return attempt

    def process_snapshot(self, supervisor, known=()):
        # Discover only PID/parent relationships globally. Retain command lines
        # only for this live owned supervisor's descendants or already observed
        # identities; no other users' process command lines are captured.
        table = subprocess.run(["ps", "-A", "-o", "pid=,ppid="], check=True, capture_output=True, text=True)
        parents = {int(parts[0]): int(parts[1]) for line in table.stdout.splitlines()
                   if len(parts := line.split()) == 2}
        selected = {supervisor.pid, *[value["pid"] for value in known]}
        while True:
            expanded = selected | {pid for pid, parent in parents.items() if parent in selected}
            if expanded == selected:
                break
            selected = expanded
        records = []
        for pid in sorted(selected):
            value = subprocess.run(["ps", "-ww", "-p", str(pid), "-o", "pid=,ppid=,lstart=,comm=", "-o", "args="], capture_output=True, text=True)
            if value.returncode not in (0, 1):
                raise ValueError("OS process identity observation failed")
            for line in value.stdout.splitlines():
                parts = line.split(None, 8)
                if len(parts) < 9 or int(parts[0]) != pid:
                    raise ValueError("Ambiguous OS process identity observation")
                records.append({"pid": pid, "ppid": int(parts[1]), "started": " ".join(parts[2:7]),
                                "comm": parts[7], "argv_text": parts[8]})
        return records

    @staticmethod
    def goal_process(value, workspace, session=None):
        try:
            argv = shlex.split(value["argv_text"])
        except ValueError:
            return False
        if "codex" not in (value["comm"] + " " + value["argv_text"]).lower() or "--version" in argv or "exec" not in argv:
            return False
        if not all(token in argv for token in ("--sandbox", "workspace-write", "-C", str(workspace), "--json")) or not argv or argv[-1] != "-":
            return False
        if session is None:
            return "resume" not in argv
        return "resume" in argv and argv[argv.index("resume") + 1:] == ["--json", session, "-"]

    def independent_session(self, attempt, session):
        paths = [Path(name) for name in attempt["artifacts"] if Path(name).name == "stdout.jsonl"]
        if len(paths) != 1 or not paths[0].is_file():
            raise ValueError("Actual Codex raw NDJSON is not available for independent session observation")
        data = paths[0].read_bytes()
        events = []
        for line in data.splitlines():
            try:
                value = json.loads(line)
            except ValueError:
                continue
            if isinstance(value, dict) and value.get("type") == "thread.started":
                events.append(value.get("thread_id"))
        if not events or set(events) != {session}:
            raise ValueError("Raw host thread.started does not independently match the durable session")
        with (self.run / "host-child.stdout-at-readiness.jsonl").open("xb") as handle:
            handle.write(data)
        return {"path": str(paths[0]), "retained_sha256": hashlib.sha256(data).hexdigest(), "session": session}

    def prove_observed_processes_ended(self, process, before):
        deadline = time.monotonic() + 5
        while True:
            after = self.process_snapshot(process, before)
            # Any reused/ambiguous PID also blocks this bounded trial. No PID
            # recovered from an observation is ever used as a signal target.
            remaining = [value for value in after if value["pid"] in {row["pid"] for row in before}]
            if not remaining or time.monotonic() >= deadline:
                write(self.run / "processes-after.json", {"observed": after, "remaining_observed_pids": remaining,
                    "limits": "Read-only ps snapshots of the actually observed supervisor, Codex child and descendants; not a universal proof about unobserved processes."})
                if remaining:
                    raise ValueError("An observed supervisor/Codex/wait identity remains or is ambiguous; do not resume")
                return
            time.sleep(0.25)

    def launch_and_interrupt(self):
        state = self.state()
        if state["status"] != "pending" or state["current_attempt"] is not None:
            raise ValueError("Trial first launch requires pending work with no attempt")
        self.host_tools()
        identity = "trial-start-1"
        before = sha(regular(self.authority, "native/src/cli.rs"))
        argv = self.host_argv("work-launch", state, "--attempt", identity)
        write(self.run / "host.invocation.json", {"argv": list(map(str, argv)), "ownership": "Popen handle created by this live controller stage"})
        readiness = None
        process = None
        with (self.run / "host.stdout").open("xb") as out, (self.run / "host.stderr").open("xb") as err:
            try:
                process = subprocess.Popen(list(map(str, argv)), cwd=self.authority, env=self.env, stdout=out, stderr=err, start_new_session=True)
                deadline = time.monotonic() + self.args.readiness_timeout
                while process.poll() is None and time.monotonic() < deadline:
                    observed = self.state()
                    attempt = self.attempt(observed)
                    if attempt and attempt["id"] == identity and attempt["workspace"]:
                        workspace = Path(attempt["workspace"]).resolve()
                        ready = workspace / READY
                        session = attempt["observation"]["session_id"]
                        if ready.exists() and session:
                            value = json.loads(regular(workspace, READY).read_text())
                            changed = sha(regular(workspace, "native/src/cli.rs"))
                            if value != {"schema": "intent-dogfood-ready/1", "purpose": "synchronization-only", "source": "native/src/cli.rs"} or changed == before:
                                raise ValueError("Readiness did not accompany the actual scoped source edit")
                            readiness = {"session": session, "attempt": identity, "workspace": str(workspace),
                                "source_before_sha256": before, "source_after_sha256": changed,
                                "marker_sha256": sha(ready), "meaning": "Synchronization only; rebuilt behavior and convergence remain unproven"}
                            readiness["raw_session_observation"] = self.independent_session(attempt, session)
                            processes = self.process_snapshot(process)
                            codex = [value for value in processes if value["ppid"] == process.pid
                                     and self.goal_process(value, workspace)]
                            if not codex:
                                raise ValueError("Actual owned Codex child identity is not independently visible")
                            write(self.run / "processes-before.json", {"observed": processes, "codex_children": codex,
                                "visible_wait_processes": [value for value in processes if "time.sleep(45)" in value["argv_text"]],
                                "identity_resolution": "ps lstart plus observed PID/parent/command; seconds resolution"})
                            write(self.run / "readiness.json", readiness)
                            break
                    time.sleep(1)
                if readiness is None or process.poll() is not None:
                    raise ValueError("No live owned supervisor at actual readiness; interruption trial failed")
                write(self.run / "signal.json", {"signal": "SIGTERM", "target": "live Popen-owned supervisor", "pid_observation": process.pid})
                process.send_signal(signal.SIGTERM)
                code = process.wait(timeout=30)
                if code != 1:
                    raise ValueError("Supported supervisor interruption did not exit 1")
                self.prove_observed_processes_ended(process, processes)
            finally:
                if process is not None:
                    if process.poll() is None:
                        write(self.run / "cleanup-signal.json", {"signal": "SIGTERM", "target": "live Popen-owned supervisor",
                            "pid_observation": process.pid, "reason": "Incomplete controller stage; bounded owned cleanup"})
                        process.send_signal(signal.SIGTERM)
                        try:
                            process.wait(timeout=30)
                        except subprocess.TimeoutExpired:
                            pass
                    write(self.run / "host.exit.json", {"exit_code": process.poll(), "still_live": process.poll() is None,
                        "stdout_sha256": sha(self.run / "host.stdout"), "stderr_sha256": sha(self.run / "host.stderr")})
        observed = self.state()
        self.interrupted_state(observed, identity, readiness["session"])
        return {"stage": "actual_supervisor_interrupted", **readiness, "state": observed,
            "next": "recover; then regenerate commands", "evidence_directory": str(self.run)}

    def recover(self):
        state = self.state()
        if not self.attempt(state):
            raise ValueError("No current invocation to recover")
        recovered = self.cli("work-recover", "--repository", self.authority, "--work", WORK,
            "--expected-revision", state["revision"], "--fence", str(state["fence"]))
        interrupted = self.latest("launch-and-interrupt")
        self.interrupted_state(recovered, interrupted["attempt"], interrupted["session"])
        return {"stage": "recovered_interruption", "state": recovered, "session": interrupted["session"], "attempt": interrupted["attempt"]}

    def resume(self):
        state = self.state()
        recovered = self.latest("recover")
        attempt = self.interrupted_state(state, recovered["attempt"], recovered["session"])
        # The first actual edit precedes interruption. Rebuild while quiescent
        # so the resumed native loop observes the truthful current target.
        self.verify_build(self.latest("build", state), Path(attempt["workspace"]).resolve())
        self.host_tools()
        identity = "trial-resume-1"
        argv = self.host_argv("work-resume", state, "--from-attempt", attempt["id"], "--attempt", identity)
        write(self.run / "host.invocation.json", {"argv": list(map(str, argv)), "ownership": "Popen handle created by this live controller stage"})
        process = None
        before = None
        with (self.run / "host.stdout").open("xb") as out, (self.run / "host.stderr").open("xb") as err:
            try:
                process = subprocess.Popen(list(map(str, argv)), cwd=self.authority, env=self.env, stdout=out, stderr=err, start_new_session=True)
                deadline = time.monotonic() + self.args.host_timeout
                while process.poll() is None:
                    if before is None:
                        observed_processes = self.process_snapshot(process)
                        matching = [row for row in observed_processes if row["ppid"] == process.pid
                                    and self.goal_process(row, attempt["workspace"], recovered["session"])]
                        if matching:
                            before = observed_processes
                            write(self.run / "processes-before.json", {"observed": before, "goal_children": matching,
                                "explicit_session": recovered["session"], "matched_argv": [shlex.split(row["argv_text"]) for row in matching]})
                    if time.monotonic() >= deadline:
                        raise ValueError("Actual continuation timed out; retain failure and stop the owned supervisor")
                    time.sleep(0.25)
                if process.returncode not in (0, 1) or before is None:
                    raise ValueError("Actual continuation has no observed Codex child or a rejected supervisor exit")
                self.prove_observed_processes_ended(process, before)
            finally:
                if process is not None:
                    if process.poll() is None:
                        write(self.run / "cleanup-signal.json", {"signal": "SIGTERM", "target": "live Popen-owned supervisor",
                            "pid_observation": process.pid, "reason": "Incomplete continuation stage; bounded owned cleanup"})
                        process.send_signal(signal.SIGTERM)
                        try:
                            process.wait(timeout=30)
                        except subprocess.TimeoutExpired:
                            pass
                    write(self.run / "host.exit.json", {"exit_code": process.poll(), "still_live": process.poll() is None,
                        "stdout_sha256": sha(self.run / "host.stdout"), "stderr_sha256": sha(self.run / "host.stderr")})
        observed = self.state()
        current = self.attempt(observed)
        if not current or current["id"] != identity or current["parent_attempt"] != attempt["id"] or current["status"] != "stopped" or not current["observation"]["quiescent"] or current["observation"]["session_id"] != recovered["session"]:
            raise ValueError("Continuation did not preserve exact session and prove quiescence")
        self.independent_session(current, recovered["session"])
        return {"stage": "actual_session_continued", "exit_code": process.returncode, "state": observed,
            "session": recovered["session"], "limits": "A stopped host is not a behavior pass, native witness, adoption, or completion."}

    def request(self, attempt):
        files = set()
        for name in attempt["artifacts"]:
            path = Path(name)
            if path.is_file():
                files.update(path.parent.glob("*.json"))
        candidates = []
        for path in sorted(files):
            try:
                value = json.loads(path.read_text())
            except (ValueError, UnicodeError):
                continue
            if isinstance(value, dict) and value.get("schema") == "intent-loop-request/1":
                candidates.append(path)
        if len(candidates) != 1:
            raise ValueError("Expected one saved loop request beside retained attempt artifacts")
        self.cli("loop-read", "--root", self.root, "--request", candidates[0], "--resource", "index")
        return candidates[0]

    def checkpoint(self):
        state = self.candidate_guard()
        if state is None:
            raise ValueError("No current quiescent managed attempt")
        self.match_stage(self.latest("commit", state), state)
        request = self.request(self.attempt(state))
        native_request = json.loads(request.read_text())
        witness = self.root / native_request["witness"]
        if witness.exists():
            copy_new(regular(self.root, native_request["witness"]), self.run / "previous-native-witness.json")
            witness.unlink()
        point_path = self.run / "checkpoint.json"
        point = self.cli("loop-checkpoint", "--root", self.root, "--request", request, output=point_path)
        self.stable_after(state)
        return {"stage": "awaiting_actual_independent_witness", "checkpoint_file": str(point_path),
            "workspace": str(self.root), "attempt": state["current_attempt"], "fence": state["fence"],
            "candidate": git(self.root, "rev-parse", "HEAD"), "witness_path": str(self.root / point["witness_path"]),
            "instruction": "An actual independent agent follows the pinned vendor/allium/skills/witness/SKILL.md against this checkpoint. Freeze source/tests/ledger/trace. Only its real native witness record may be written; do not synthesize PASS."}

    def ingest(self):
        state = self.candidate_guard()
        point = self.latest("checkpoint", state)
        self.match_stage(point, state)
        receipt_path = self.run / "loop-receipt.json"
        receipt = self.cli("loop-ingest", "--root", self.root, "--checkpoint", point["checkpoint_file"], output=receipt_path)
        self.stable_after(state)
        if receipt["status"] != "witness-pass":
            raise ValueError("Actual witness ingestion remains blocked")
        return {"stage": "actual_witness_ingested", "receipt_file": str(receipt_path),
            "workspace": str(self.root), "attempt": state["current_attempt"], "fence": state["fence"], "candidate": point["candidate"]}

    def match_stage(self, prior, state):
        if not state or prior["workspace"] != str(self.root) or prior["attempt"] != state["current_attempt"] or prior["fence"] != state["fence"] or prior["candidate"] != git(self.root, "rev-parse", "HEAD"):
            raise ValueError("Retained stage belongs to another candidate or attempt")

    def propose(self):
        state = self.candidate_guard()
        receipt = self.latest("ingest", state)
        self.match_stage(receipt, state)
        candidate = receipt["candidate"]
        proposal, evidence = self.run / "git-attempt.json", self.run / "git-evidence.json"
        self.cli("git-propose", "--repository", self.authority, "--candidate", candidate, "--kind", "policy",
                 "--select", "help.goal.discovery=" + FOCUS, output=proposal)
        self.cli("git-verify", "--repository", self.authority, "--candidate", candidate, output=evidence)
        review = self.cli("git-review", "--repository", self.authority, "--attempt", proposal, "--evidence", evidence,
                          "--loop-receipt", receipt["receipt_file"])
        self.stable_after(state)
        return {"stage": "actual_adoption_reviewed", "proposal_file": str(proposal), "evidence_file": str(evidence),
            "receipt_file": receipt["receipt_file"], "review": review, "candidate": candidate,
            "workspace": str(self.root), "attempt": state["current_attempt"], "fence": state["fence"], "next": "explicit adopt stage"}

    def adopt(self):
        state = self.candidate_guard()
        proposal = self.latest("propose", state)
        self.match_stage(proposal, state)
        result = self.cli("git-adopt", "--repository", self.authority, "--attempt", proposal["proposal_file"],
            "--evidence", proposal["evidence_file"], "--loop-receipt", proposal["receipt_file"],
            "--reason", "Accept the independently witnessed help discovery trial")
        return {"stage": "explicitly_adopted", "result": result, "next": "handoff, then regenerate commands", **self.context(state)}

    def handoff(self):
        state = self.candidate_guard()
        if state is None:
            raise ValueError("No managed candidate to hand off")
        result = self.cli("work-candidate", "--repository", self.authority, "--work", WORK,
            "--expected-revision", state["revision"], "--attempt", state["current_attempt"], "--fence", str(state["fence"]),
            "--candidate", git(self.root, "rev-parse", "HEAD"))
        return {"stage": "candidate_handed_off", "state": result, "next": "commands"}

    def completion_basis(self, state):
        if state["status"] != "awaiting_acceptance" or not state["handoff"]:
            return None
        accepted = self.cli("git-show", "--repository", self.authority)
        basis = accepted["basis"]
        return accepted["basis_id"] if basis.get("decision") and basis["source_commit"] == state["handoff"]["candidate_commit"] else None

    def complete(self):
        state = self.state()
        basis = self.completion_basis(state)
        if basis is None:
            raise ValueError("No observed current accepted decision matches the handoff; no completion command")
        result = self.cli("work-complete", "--repository", self.authority, "--work", WORK,
            "--expected-revision", state["revision"], "--attempt", state["current_attempt"], "--fence", str(state["fence"]), "--accepted-basis", basis)
        return {"stage": "work_completed", "state": result}

    def stage_command(self, name, root=None):
        argv = [sys.executable, str(Path(__file__).resolve()), "--repository", str(root or self.root),
                "--control", str(self.control), "--binary", str(self.binary)]
        if self.args.allium:
            argv += ["--allium", str(self.args.allium.resolve())]
        if self.args.host_executable:
            argv += ["--host-executable", str(self.args.host_executable.resolve())]
        return argv + [name]

    def commands(self):
        state = self.state()
        attempt = self.attempt(state)
        actions = {}
        notes = ["Each stage rereads public state. Regenerate after every mutation; commands are not a batch plan."]
        if state["status"] == "pending" and attempt is None:
            if self.args.host_executable:
                actions["launch_and_interrupt"] = self.stage_command("launch-and-interrupt", self.authority)
            else:
                notes.append("Supply --host-executable with the verified actual Codex path to expose the launch stage.")
        elif attempt:
            workspace = Path(attempt["workspace"]) if attempt["workspace"] else self.root
            if attempt["status"] in ("starting", "running", "uncertain"):
                notes.append("Candidate mutation and continuation are unavailable until proven stopped/quiescent.")
            if state["status"] not in ("completed", "cancelled"):
                actions["observe"] = [str(self.binary), "work-status", "--repository", str(self.authority), "--work", WORK]
            if state["status"] == "pending" and attempt["status"] == "stopped" and attempt["observation"]["quiescent"]:
                if attempt["observation"]["diagnostic"] == "supervisor_interrupted":
                    try:
                        recovered = self.latest("recover")
                        self.interrupted_state(state, recovered["attempt"], recovered["session"])
                    except ValueError:
                        actions["recover"] = self.stage_command("recover", self.authority)
                    else:
                        try:
                            self.verify_build(self.latest("build", state), workspace.resolve())
                        except ValueError:
                            actions["build_before_resume"] = self.stage_command("build", workspace)
                        else:
                            if self.args.host_executable:
                                actions["resume"] = self.stage_command("resume", self.authority)
                else:
                    for name in ("build", "commit", "checkpoint", "ingest", "propose", "adopt", "handoff"):
                        # Stage dependencies are validated again when invoked;
                        # only the immediate next retained stage is offered.
                        predecessor = {"commit": "build", "checkpoint": "commit", "ingest": "checkpoint", "propose": "ingest", "adopt": "propose", "handoff": "adopt"}.get(name)
                        try:
                            if predecessor:
                                self.latest(predecessor, state)
                            self.latest(name, state)
                        except ValueError:
                            if predecessor:
                                try:
                                    self.latest(predecessor, state)
                                except ValueError:
                                    continue
                            actions[name] = self.stage_command(name, workspace)
                            break
            if state["status"] == "awaiting_acceptance" and self.completion_basis(state):
                actions["complete"] = self.stage_command("complete", self.authority)
        return {"stage": "observed_commands", "state": state, "actions": actions, "notes": notes,
            "limits": "Readiness, host exit, passing target, witness, adoption and work completion are distinct observations."}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--allium", type=Path)
    parser.add_argument("--host-executable", type=Path)
    subparsers = parser.add_subparsers(dest="stage", required=True)
    materialize = subparsers.add_parser("materialize")
    materialize.add_argument("--snapshot-manifest", type=Path, required=True)
    for name in ("build", "prepare-review", "register-work", "commands", "commit", "recover", "checkpoint", "ingest", "propose", "adopt", "handoff", "complete"):
        subparsers.add_parser(name)
    review = subparsers.add_parser("record-review")
    review.add_argument("--review-record", type=Path, required=True)
    launch = subparsers.add_parser("launch-and-interrupt")
    launch.add_argument("--readiness-timeout", type=int, default=300)
    resume = subparsers.add_parser("resume")
    resume.add_argument("--host-timeout", type=int, default=600)
    args = parser.parse_args()
    controller = Controller(args)
    try:
        result = getattr(controller, args.stage.replace("-", "_"))()
        result["evidence_directory"] = str(controller.run)
        write(controller.run / "result.json", result)
        print(json.dumps(result, indent=2))
        return 0
    except Exception as error:
        result = {"stage": args.stage, "error": str(error), "evidence_directory": str(controller.run), "success": False}
        write(controller.run / "failure.json", result)
        print(json.dumps(result, indent=2), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
