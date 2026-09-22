#!/usr/bin/env python3
"""Additive actual-trial controller for independently observed deferred cessation.

The frozen original controller and 45-second procedural guidance are imported
unchanged. This profile cannot consume the old failed trial as a successful
interruption. All signalling remains inside the original Popen-owning methods.
"""
import argparse
import ctypes
import errno
import fcntl
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import time
from types import SimpleNamespace

import dogfood_control as original

PROFILE = "intent-dogfood-deferred-cessation/1"
HERE = Path(__file__).resolve()
MANIFEST = HERE.parent / "dogfood-deferred-control-manifest-v1.json"


class ProcBsdInfo(ctypes.Structure):
    # macOS SDK sys/proc_info.h, PROC_PIDTBSDINFO (3). MAXCOMLEN is 16.
    _fields_ = [(name, ctypes.c_uint32) for name in (
        "flags", "status", "xstatus", "pid", "ppid", "uid", "gid", "ruid", "rgid", "svuid", "svgid", "reserved")]
    _fields_ += [("comm", ctypes.c_char * 16), ("name", ctypes.c_char * 32)]
    _fields_ += [(name, ctypes.c_uint32) for name in ("nfiles", "pgid", "pjobc", "tdev", "tpgid")]
    _fields_ += [("nice", ctypes.c_int32), ("start_seconds", ctypes.c_uint64), ("start_microseconds", ctypes.c_uint64)]


def process_birth(pid):
    if sys.platform != "darwin":
        raise ValueError("This separately reviewed actual-trial controller requires macOS process birth observations")
    library = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)
    function = library.proc_pidinfo
    function.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_int]
    function.restype = ctypes.c_int
    value = ProcBsdInfo()
    ctypes.set_errno(0)
    count = function(pid, 3, 0, ctypes.byref(value), ctypes.sizeof(value))
    error = ctypes.get_errno()
    if count == 0 and error == errno.ESRCH:
        return None
    if count != ctypes.sizeof(value) or value.pid != pid or value.start_seconds == 0 or value.start_microseconds >= 1000000:
        raise ValueError(f"macOS process birth observation failed or is ambiguous: pid={pid}, bytes={count}, errno={error}")
    return {"source": "macOS PROC_PIDTBSDINFO", "pid": pid,
            "start_seconds": value.start_seconds, "start_microseconds": value.start_microseconds}


def observation_budget(deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise TimeoutError("Scoped OS process observation deadline elapsed; no absence is inferred")
    return min(5, remaining)


def confirmed_absence(pid, deadline):
    result = subprocess.run(["ps", "-ww", "-p", str(pid), "-o", "pid="],
                            capture_output=True, text=True, timeout=observation_budget(deadline))
    if result.stderr.strip() or result.returncode not in (0, 1):
        raise ValueError("OS process absence recheck failed")
    return result.returncode == 1 and not result.stdout.strip() and process_birth(pid) is None


def reviewed_inputs():
    manifest = json.loads(MANIFEST.read_text())
    review = json.loads((original.ROOT / manifest["independent_review"]).read_text())
    if review.get("verdict") != "approved" or review.get("manifest_sha256") != original.sha(MANIFEST):
        raise ValueError("This exact additive controller lacks independent approval")
    for name, expected in manifest["files"].items():
        if original.sha(original.ROOT / name) != expected:
            raise ValueError("Frozen procedural input changed: " + name)
    for name, expected in manifest.get("external_files", {}).items():
        if original.sha(Path(name)) != expected:
            raise ValueError("Reviewed external snapshot input changed: " + name)
    return manifest


class Controller(original.Controller):
    def __init__(self, args):
        super().__init__(args)
        original.write(self.run / "supplement.json", {"profile": PROFILE,
            "supplement_sha256": original.sha(HERE), "manifest_sha256": original.sha(MANIFEST),
            "base_helper_sha256": original.sha(Path(original.__file__))})

    def own_result(self, value):
        if value.get("controller_profile") != PROFILE or value.get("supplement_sha256") != original.sha(HERE):
            raise ValueError("Prior stage is not an observation from this reviewed fresh-trial profile")
        if value.get("driver_sha256") != original.sha(self.binary):
            raise ValueError("Actual native driver changed since the retained control stage")
        directory = Path(value["evidence_directory"]).resolve(strict=True)
        if directory.parent != (self.control / "runs").resolve():
            raise ValueError("Prior evidence is outside this control directory")
        return value

    def interrupted_record(self, state):
        prior = self.own_result(self.latest("launch-and-interrupt"))
        attempt = self.attempt(state)
        if not attempt or any(prior[key] != value for key, value in {
            "attempt": attempt["id"], "session": attempt["observation"]["session_id"],
            "workspace": attempt["workspace"], "fence": state["fence"]}.items()):
            raise ValueError("Interruption evidence does not match the current exact attempt/session/workspace/fence")
        return prior

    def record_review(self):
        self.own_result(self.latest("prepare-review"))
        result = super().record_review()
        result["next"] = "cleanup-review-lock, then register-work"
        return result

    def cleanup_review_lock(self):
        self.guard()
        if self.root != self.authority or self.common != self.root / ".git":
            raise ValueError("Cleanup is limited to this marked disposable base before work registration")
        if original.git(self.root, "show-ref", "--verify", "--quiet", "refs/intent/work-execution", check=False).returncode != 1:
            raise ValueError("Cleanup requires no registered work or host invocation")
        prepare = self.own_result(self.latest("prepare-review"))
        reviewed = self.own_result(self.latest("record-review"))
        paths = [Path(prepare["evidence_directory"]) / "requirement.json", Path(prepare["baseline_file"]), Path(reviewed["review_record"])]
        pins = {}
        for path in paths:
            value = json.loads(path.read_text())
            unsigned = {key: item for key, item in value.items() if key != "fingerprint"}
            pins[value["id"]] = {**unsigned, "fingerprint": original.digest(unsigned)}
        if len(pins) != 3 or pins[json.loads(paths[2].read_text())["id"]]["baseline"] != prepare["baseline"]:
            raise ValueError("The actual requirement/baseline/independent review pins are incomplete")

        def regular_file(path):
            value = path.lstat()
            if not stat.S_ISREG(value.st_mode) or path.resolve(strict=True) != path:
                raise ValueError("Expected a direct regular file: " + str(path))
            return value

        def snapshot():
            inventory = {}
            names = original.git(self.root, "ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")
            for name in sorted(set(filter(None, names)) - {".review-governance.lock"}):
                if ".." in Path(name).parts or Path(name).is_absolute():
                    raise ValueError("Invalid authored inventory path")
                path = self.root / name
                metadata = regular_file(path)
                inventory[name] = {"sha256": original.sha(path), "mode": stat.S_IMODE(metadata.st_mode)}
            governance = json.loads((self.root / "review-governance.json").read_text())
            if {row["id"]: row for row in governance["records"]} != pins or len(governance["records"]) != 3:
                raise ValueError("Actual retained governance pins differ from the three recorded inputs")
            return {"head": original.git(self.root, "rev-parse", "HEAD"), "refs": original.git(self.root, "show-ref"),
                "index_sha256": original.sha(self.common / "index"), "config_sha256": original.sha(self.common / "config"),
                "marker_sha256": original.sha(self.marker), "governance_sha256": original.sha(self.root / "review-governance.json"),
                "review_pins": {key: row["fingerprint"] for key, row in pins.items()},
                "retained_inputs": {str(path): original.sha(path) for path in paths}, "authored_inventory": inventory}

        # Reopen the already-held cooperative lock through O_NOFOLLOW. Release
        # and reacquire nonblockingly; any intervening owner causes an abort.
        controller_path = self.control / ".controller-lock"
        secure = os.fdopen(os.open(controller_path, os.O_RDWR | os.O_NOFOLLOW), "r+b")
        try:
            held = os.fstat(secure.fileno())
            current = regular_file(controller_path)
            previous = os.fstat(self.lock.fileno())
            if not stat.S_ISREG(held.st_mode) or held.st_uid != os.getuid() or held.st_nlink != 1 or (held.st_dev, held.st_ino) != (current.st_dev, current.st_ino) or (held.st_dev, held.st_ino) != (previous.st_dev, previous.st_ino):
                raise ValueError("Unsafe controller lock identity")
            self.lock.close()
            fcntl.flock(secure, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.lock = secure
            current = regular_file(controller_path)
            if (held.st_dev, held.st_ino) != (current.st_dev, current.st_ino):
                raise ValueError("Controller lock pathname changed while reacquiring")
            target = self.root / ".review-governance.lock"
            if original.git(self.root, "ls-files", "--error-unmatch", "--", target.name, check=False).returncode != 1:
                raise ValueError("Runtime lock must be untracked")
            regular_file(target)
            with os.fdopen(os.open(target, os.O_RDWR | os.O_NOFOLLOW), "r+b") as native:
                fcntl.flock(native, fcntl.LOCK_EX | fcntl.LOCK_NB)
                metadata = os.fstat(native.fileno())
                pathname = regular_file(target)
                if not stat.S_ISREG(metadata.st_mode) or metadata.st_uid != os.getuid() or metadata.st_nlink != 1 or metadata.st_size != 0 or (metadata.st_dev, metadata.st_ino) != (pathname.st_dev, pathname.st_ino):
                    raise ValueError("Native lock is not the exact owned empty runtime file")
                before = snapshot()
                original.write(self.run / "before.json", before)
                original.write(self.run / "lock-metadata.json", {key: getattr(metadata, key) for key in
                    ("st_dev", "st_ino", "st_mode", "st_uid", "st_gid", "st_size", "st_nlink", "st_mtime_ns", "st_ctime_ns")})
                contents = native.read(1)
                if contents != b"":
                    raise ValueError("Native lock is no longer empty")
                with (self.run / "review-governance.lock.bytes").open("xb") as archive:
                    archive.write(contents)
                    archive.flush()
                    os.fsync(archive.fileno())
                pathname = regular_file(target)
                control_now = regular_file(controller_path)
                if (metadata.st_dev, metadata.st_ino) != (pathname.st_dev, pathname.st_ino) or os.fstat(native.fileno()).st_size != 0 or (held.st_dev, held.st_ino) != (control_now.st_dev, control_now.st_ino):
                    raise ValueError("Native lock changed before unlink")
                target.unlink()
                directory = os.open(self.root, os.O_RDONLY)
                try:
                    os.fsync(directory)
                finally:
                    os.close(directory)
                after = snapshot()
                original.write(self.run / "after.json", after)
                if before != after or target.exists() or target.is_symlink():
                    raise ValueError("Cleanup did not preserve all authored bytes/modes and authority")
            return {"stage": "empty_runtime_lock_archived", "removed": str(target),
                "archived_bytes_sha256": original.sha(self.run / "review-governance.lock.bytes"),
                "only_allowed_change": "Exact untracked zero-byte runtime pathname removed",
                "source_and_authority_unchanged": True, "next": "register-work"}
        except Exception:
            secure.close()
            raise

    def process_snapshot(self, supervisor, known=(), budget=5):
        # Only PID/parent relationships are read globally. Command lines are
        # scoped to the live owned tree or its previously observed identities.
        deadline = time.monotonic() + min(5, budget)
        selected = {supervisor.pid, *[row["pid"] for row in known]}
        if not known:
            table = subprocess.run(["ps", "-A", "-o", "pid=,ppid="],
                                   capture_output=True, text=True, timeout=observation_budget(deadline))
            if table.returncode != 0 or table.stderr.strip() or not table.stdout.strip():
                raise ValueError("OS parent census failed or was empty")
            parents = {}
            for line in table.stdout.splitlines():
                parts = line.split()
                if len(parts) != 2 or not all(value.isdigit() for value in parts) or int(parts[0]) in parents:
                    raise ValueError("OS parent census contained a malformed or duplicate row")
                parents[int(parts[0])] = int(parts[1])
            if supervisor.pid not in parents:
                raise ValueError("Live owned supervisor missing from OS parent census")
            while True:
                expanded = selected | {pid for pid, parent in parents.items() if parent in selected}
                if expanded == selected:
                    break
                selected = expanded
        if len(selected) > 128:
            raise ValueError("Scoped process tree exceeds the reviewed 128-identity bound")
        rows = []
        for pid in sorted(selected):
            observation_budget(deadline)
            birth_before = process_birth(pid)
            result = subprocess.run(["ps", "-ww", "-p", str(pid), "-o", "pid=,ppid=,pgid=,stat=,lstart=,comm=", "-o", "args="],
                                    capture_output=True, text=True, timeout=observation_budget(deadline))
            birth_after = process_birth(pid)
            if result.returncode not in (0, 1) or result.stderr.strip():
                raise ValueError("OS process identity observation failed: " + result.stderr)
            if result.returncode == 1 and not result.stdout.strip():
                if birth_after is not None:
                    raise ValueError("Process identity changed during absence observation")
                continue
            if result.returncode != 0 or not result.stdout.strip() or len(result.stdout.splitlines()) != 1:
                raise ValueError("OS process output did not prove presence or explicit absence")
            if birth_before is None or birth_after != birth_before:
                if birth_before is not None and birth_after is None and confirmed_absence(pid, deadline):
                    continue
                raise ValueError("Process birth changed or ceased during observation; retry the read-only stage")
            for line in result.stdout.splitlines():
                parts = line.split(None, 10)
                if len(parts) != 11 or int(parts[0]) != pid:
                    raise ValueError("Ambiguous scoped OS process identity")
                try:
                    sid = os.getsid(pid)
                except ProcessLookupError as error:
                    if confirmed_absence(pid, deadline):
                        continue
                    raise ValueError("Process ceased before its session could be observed; retry read-only stage") from error
                birth_final = process_birth(pid)
                if birth_final != birth_before:
                    if birth_final is None and confirmed_absence(pid, deadline):
                        continue
                    raise ValueError("Process birth changed while observing its session")
                rows.append({"pid": pid, "ppid": int(parts[1]), "pgid": int(parts[2]),
                    "stat": parts[3], "started": " ".join(parts[4:9]), "comm": parts[9],
                    "argv_text": parts[10], "sid": sid, "birth": birth_before})
        observation_budget(deadline)
        return rows

    @staticmethod
    def remaining(before, after):
        known = {row["pid"]: row for row in before}
        result = []
        for row in after:
            prior = known.get(row["pid"])
            if prior is None or any(row[key] != prior[key] for key in ("birth", "started", "pgid", "sid")):
                raise ValueError("Observed PID identity changed or is ambiguous; no continuation is authorized")
            if row["stat"].startswith("Z"):
                continue
            if any(row[key] != prior[key] for key in ("comm", "argv_text")):
                raise ValueError("Observed live process command changed; no continuation is authorized")
            result.append(row)
        return result

    def observe_until(self, root_pid, before, timeout):
        until = time.monotonic() + (timeout if timeout > 0 else 5)
        latest_complete = None
        while True:
            if latest_complete is not None and time.monotonic() >= until:
                return latest_complete
            try:
                after = self.process_snapshot(SimpleNamespace(pid=root_pid), before, budget=until - time.monotonic())
            except (TimeoutError, subprocess.TimeoutExpired):
                original.write(self.run / "process-observation-incomplete.json", {
                    "latest_complete": latest_complete, "quiescence_proven": False,
                    "reason": "Shared observation budget expired before a complete snapshot; no absence is inferred"})
                raise
            remaining = self.remaining(before, after)
            latest_complete = {"observed": after, "remaining_observed_processes": remaining,
                "known_before": before, "saved_pid_signals": 0,
                "limits": "Read-only macOS microsecond birth plus PID/command/group/session observations of the scoped known tree; absence or zombie proves only these observed identities ceased. ps lstart remains display-only corroboration."}
            if not remaining or timeout == 0 or time.monotonic() >= until:
                return latest_complete
            time.sleep(min(0.25, max(0, until - time.monotonic())))

    def prove_observed_processes_ended(self, process, before):
        observation = self.observe_until(process.pid, before, 0 if self.args.stage == "launch-and-interrupt" else 5)
        original.write(self.run / "processes-after.json", observation)
        self.interruption_process_observation = observation
        if observation["remaining_observed_processes"] and self.args.stage != "launch-and-interrupt":
            raise ValueError("An observed process remains; this stage cannot authorize further work")

    def interrupted_state(self, state, identity, session):
        attempt = self.attempt(state)
        if not attempt or attempt["id"] != identity or attempt["observation"]["session_id"] != session:
            raise ValueError("The interrupted exact attempt/session changed")
        observation = attempt["observation"]
        if self.args.stage == "launch-and-interrupt":
            remaining = self.interruption_process_observation["remaining_observed_processes"]
            if attempt["status"] == "uncertain" and not observation["quiescent"] and observation["outcome"] != "succeeded" and observation["diagnostic"] == "supervisor_interrupted" and state["status"] == "active":
                return attempt
            if remaining:
                raise ValueError("Native state claimed cessation while independently observed processes remain")
            return super().interrupted_state(state, identity, session)
        if state["status"] != "pending" or attempt["status"] != "stopped" or not observation["quiescent"] or observation["outcome"] not in ("cancelled", "unknown", "failed"):
            raise ValueError("No exact-session stopped/quiescent interruption recovery; do not continue")
        return attempt

    def launch_and_interrupt(self):
        result = super().launch_and_interrupt()
        attempt = self.attempt(result["state"])
        result.update(stage="supervisor_exited_quiescence_pending" if attempt["status"] == "uncertain" else "supervisor_interrupted_quiescence_observed",
            fence=result["state"]["fence"], next="observe-cessation, then recover; continuation remains gated")
        return result

    def observe_cessation(self):
        state = self.state()
        prior = self.interrupted_record(state)
        before = json.loads((Path(prior["evidence_directory"]) / "processes-before.json").read_text())["observed"]
        owned_exit = json.loads((Path(prior["evidence_directory"]) / "host.exit.json").read_text())
        signal = json.loads((Path(prior["evidence_directory"]) / "signal.json").read_text())
        if owned_exit["exit_code"] != 1 or owned_exit["still_live"] or signal["target"] != "live Popen-owned supervisor" or signal["signal"] != "SIGTERM":
            raise ValueError("Prior stage did not retain its owned supervisor interruption and exit")
        observation = self.observe_until(signal["pid_observation"], before, self.args.cessation_timeout)
        original.write(self.run / "processes-observed.json", observation)
        if observation["remaining_observed_processes"]:
            raise ValueError("Observed descendants have not ceased; retain uncertainty and regenerate later")
        self.stable_after(state)
        return {"stage": "known_process_cessation_observed", "state": state,
            "session": prior["session"], "attempt": prior["attempt"], "fence": prior["fence"],
            "workspace": prior["workspace"], "interruption_evidence": prior["evidence_directory"],
            "next": "recover; this read-only observation alone does not mutate or certify native state"}

    def recover(self):
        state = self.state()
        prior = self.interrupted_record(state)
        ceased = self.own_result(self.latest("observe-cessation"))
        if ceased["interruption_evidence"] != prior["evidence_directory"]:
            raise ValueError("Cessation evidence belongs to another interruption")
        known = json.loads((Path(ceased["evidence_directory"]) / "processes-observed.json").read_text())["known_before"]
        signal = json.loads((Path(prior["evidence_directory"]) / "signal.json").read_text())
        observation = self.observe_until(signal["pid_observation"], known, 0)
        original.write(self.run / "processes-rechecked.json", observation)
        if observation["remaining_observed_processes"]:
            raise ValueError("Independent cessation no longer holds")
        recovered = self.cli("work-recover", "--repository", self.authority, "--work", original.WORK,
            "--expected-revision", state["revision"], "--fence", str(state["fence"]))
        self.interrupted_record(recovered)
        self.interrupted_state(recovered, prior["attempt"], prior["session"])
        return {"stage": "recovered_deferred_interruption", "state": recovered,
            "session": prior["session"], "attempt": prior["attempt"], "fence": prior["fence"],
            "workspace": prior["workspace"], "cessation_evidence": ceased["evidence_directory"],
            "next": "build in the current quiescent managed workspace, then explicit resume"}

    def resume(self):
        self.own_result(self.latest("recover"))
        return super().resume()

    def stage_command(self, name, root=None):
        argv = super().stage_command(name, root)
        argv[1] = str(HERE)
        return argv

    def commands(self):
        result = super().commands()
        state = result["state"]
        attempt = self.attempt(state)
        if not attempt or attempt["id"] != "trial-start-1":
            return result
        # The original stopped-interruption branch is replaced only for this
        # profile's exact first invocation. Later witness/adoption flow is intact.
        result["actions"] = {"observe": [str(self.binary), "work-status", "--repository", str(self.authority), "--work", original.WORK]}
        try:
            self.interrupted_record(state)
        except ValueError:
            result["notes"].append("No matching successful control-stage observation from this additive fresh-trial profile.")
            return result
        if state["status"] in ("held", "cancelled", "completed", "awaiting_acceptance"):
            return result
        try:
            recovered = self.own_result(self.latest("recover"))
            self.interrupted_state(state, recovered["attempt"], recovered["session"])
        except ValueError:
            try:
                self.own_result(self.latest("observe-cessation"))
            except ValueError:
                result["actions"]["observe_cessation"] = self.stage_command("observe-cessation", self.authority)
            else:
                result["actions"]["recover"] = self.stage_command("recover", self.authority)
        else:
            workspace = Path(attempt["workspace"])
            try:
                self.verify_build(self.latest("build", state), workspace.resolve())
            except ValueError:
                result["actions"]["build_before_resume"] = self.stage_command("build", workspace)
            else:
                if self.args.host_executable:
                    result["actions"]["resume"] = self.stage_command("resume", self.authority)
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", type=Path, required=True)
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--allium", type=Path)
    parser.add_argument("--host-executable", type=Path)
    stages = parser.add_subparsers(dest="stage", required=True)
    stages.add_parser("materialize").add_argument("--snapshot-manifest", type=Path, required=True)
    stages.add_parser("record-review").add_argument("--review-record", type=Path, required=True)
    stages.add_parser("launch-and-interrupt").add_argument("--readiness-timeout", type=int, default=300)
    stages.add_parser("resume").add_argument("--host-timeout", type=int, default=600)
    stages.add_parser("observe-cessation").add_argument("--cessation-timeout", type=int, choices=range(1, 61), default=55)
    for name in ("build", "prepare-review", "cleanup-review-lock", "register-work", "commands", "commit", "recover", "checkpoint", "ingest", "propose", "adopt", "handoff", "complete"):
        stages.add_parser(name)
    args = parser.parse_args()
    reviewed_inputs()
    controller = Controller(args)
    try:
        result = getattr(controller, args.stage.replace("-", "_"))()
        result.update(controller_profile=PROFILE, supplement_sha256=original.sha(HERE),
            driver_sha256=original.sha(controller.binary), evidence_directory=str(controller.run))
        original.write(controller.run / "result.json", result)
        print(json.dumps(result, indent=2))
        return 0
    except Exception as error:
        result = {"stage": args.stage, "error": str(error), "evidence_directory": str(controller.run), "success": False}
        original.write(controller.run / "failure.json", result)
        print(json.dumps(result, indent=2), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
