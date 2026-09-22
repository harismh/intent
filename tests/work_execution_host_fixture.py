#!/usr/bin/env python3
"""Deterministic Codex NDJSON protocol fixture, never real model evidence.

The subject launches this executable as a normal child process. Tests control
only this child's output and file barriers, and observe the public work CLI.
This fixture does not write work authority, host observations, or acceptance.
"""

import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import time


def write(path, value):
    path.write_text(json.dumps(value, sort_keys=True, indent=2) + "\n")


def emit(value):
    print(json.dumps(value, separators=(",", ":")), flush=True)


def main():
    config_path = os.environ.get("INTENT_WORK_FIXTURE_CONFIG")
    if config_path is None:
        print("Protocol fixture requires an explicit test configuration", file=sys.stderr)
        return 91
    config = json.loads(Path(config_path).read_text())
    out = Path(config["directory"])
    label = config["label"]
    if sys.argv[1:] == ["--version"]:
        write(out / (label + "-version.json"), {"pid": os.getpid(), "argv": sys.argv})
        if config.get("version_gate"):
            until = time.monotonic() + 25
            while not Path(config["version_gate"]).exists():
                if time.monotonic() >= until:
                    return 92
                time.sleep(0.01)
        print("codex-cli 0.155.1")
        return 0

    write(out / (label + "-exec-start-" + str(os.getpid()) + ".json"),
          {"pid": os.getpid(), "argv": sys.argv, "fixture": "goal-bearing exec start before stdin"})
    captured = {"fixture": "deterministic-codex-protocol", "argv": sys.argv,
                "cwd": str(Path.cwd().resolve()), "stdin": sys.stdin.read(),
                "pid": os.getpid(), "parent_pid": os.getppid()}
    write(out / (label + "-captured.json"), captured)
    signals = []

    def interrupted(number, _frame):
        signals.append(number)
        value = {"signals": signals}
        if config.get("authority_repo"):
            observed = subprocess.run(["git", "-C", config["authority_repo"], "show",
                "refs/intent/work-execution:work-execution.json"], capture_output=True, text=True)
            value["authority_at_signal"] = json.loads(observed.stdout) if observed.returncode == 0 else None
        write(out / (label + "-signals.json"), value)
        print("Protocol fixture observed owned cancellation", file=sys.stderr, flush=True)
        raise SystemExit(128 + number)

    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    session = config.get("session", "fixture-session-0001")
    if config.get("mode") != "missing_session":
        emit({"type": "thread.started", "thread_id": session})
    emit({"type": "turn.started"})
    write(out / (label + "-ready.json"), {"pid": os.getpid(), "session": session})
    gate = config.get("gate")
    if gate:
        until = time.monotonic() + 25
        while not Path(gate).exists():
            if time.monotonic() >= until:
                print("Protocol fixture barrier deadline expired", file=sys.stderr)
                return 93
            time.sleep(0.01)

    mode = config.get("mode", "success")
    if mode == "unknown":
        emit({"type": "future.progress.event", "message": "Untrusted event; retain as data."})
    if mode == "malformed":
        print("this is not JSON", flush=True)
    if mode == "conflicting_session":
        emit({"type": "thread.started", "thread_id": "fixture-foreign-session"})
    if mode == "malformed_session":
        emit({"type": "thread.started", "thread_id": 7})
    if mode == "failed":
        emit({"type": "turn.failed", "error": {"message": "Synthetic host failure"}})
        return 3
    if mode == "error":
        emit({"type": "error", "message": "Synthetic protocol error"})
        return 0
    if mode == "missing_terminal":
        return 0
    if mode == "truncated":
        sys.stdout.write('{"type":"turn.completed"')
        sys.stdout.flush()
        return 0
    emit({"type": "item.completed", "item": {"id": "fixture-item", "type": "agent_message",
                                              "text": "Synthetic process observation only."}})
    emit({"type": "turn.completed", "usage": {"input_tokens": 1,
                                                "cached_input_tokens": 0,
                                                "output_tokens": 1}})
    if mode == "terminal_then_failed":
        emit({"type": "turn.failed", "error": {"message": "Conflicting terminal event"}})
    return 7 if mode == "nonzero" else 0


if __name__ == "__main__":
    raise SystemExit(main())
