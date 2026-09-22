"""Independent weed probe; a deterministic subprocess is not an actual model.

Append one correctly chained but semantically illegal observation in a fresh
temporary authority. No real repository ref/index/source is changed.
"""
import argparse
import copy
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tests"))
from work_execution_support import PublicWorkFixture, WORK_REF, sha, signed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists():
        parser.error("Retained evidence already exists")
    binary = args.binary.resolve()
    original_hash = sha(binary)
    os.environ["INTENT_WORK_TEST_BINARY"] = str(binary)
    fixture = PublicWorkFixture()
    observations = []
    try:
        fixture.setUp()
        fixture.prepare_repository()
        fixture.create()
        fixture.launch()
        before = fixture.show()
        attempt = fixture.current(before)
        assert attempt["status"] == "stopped"
        assert attempt["observation"]["quiescent"] is True
        original = json.loads(fixture.git("show", WORK_REF + ":work-execution.json"))
        revision = fixture.revision()
        for status, outcome in [("running", "running"), ("uncertain", "unknown")]:
            modified = copy.deepcopy(original)
            revived = copy.deepcopy(attempt)
            revived["status"] = status
            revived["observation"].update(outcome=outcome, quiescent=False,
                                           diagnostic="deliberate_terminal_revival_probe")
            record = signed({"schema": "intent-work-record/1", "id": "terminal-revival-" + status,
                "work_id": before["definition"]["id"], "kind": "observation",
                "previous": original["records"][-1]["fingerprint"],
                "payload": {"fence": before["fence"], "attempt": revived}})
            modified["records"].append(record)
            prior = fixture.publish_corrupt_store(modified)
            assert prior == revision
            published = fixture.revision()
            result = fixture.raw("work-show", "--repository", fixture.repo, "--work", "work")
            observations.append({"transition": "stopped -> " + status,
                "before": before, "appended_record": record,
                "published_parent": prior, "published_commit": published,
                "exact_parent_prefix_retained": modified["records"][:-1] == original["records"],
                "show": {"exit_code": result.returncode, "stdout": result.stdout, "stderr": result.stderr},
                "authority_unchanged_by_show": fixture.revision() == published})
            fixture.git("update-ref", WORK_REF, revision, published)
    finally:
        fixture.doCleanups()
    report = {"schema": "intent-independent-weed-probe/1",
        "created_at": datetime.now(timezone.utc).isoformat(),
        "binary": str(binary), "binary_sha256": original_hash,
        "binary_unchanged": sha(binary) == original_hash,
        "probe_sha256": sha(Path(__file__)),
        "scope": "Terminal WorkAttempt transition validation during public work-show replay",
        "spec": "specs/harness/work-execution.allium:359-367",
        "observations": observations, "commands": fixture.commands,
        "limits": ["Synthetic local governance and deterministic child fixture only.",
                   "Corrupt Git store is deliberately produced only in a disposable authority.",
                   "This probe does not claim to have reproduced the possible supervisor/recovery scheduling race."]}
    with args.output.open("x") as handle:
        handle.write(json.dumps(report, indent=2) + "\n")
    rejected = all(item["show"]["exit_code"] in (1, 2) for item in observations)
    print(json.dumps({"terminal_revivals_rejected": rejected, "observations": len(observations),
                      "output": str(args.output)}))
    return 0 if rejected else 1


if __name__ == "__main__":
    raise SystemExit(main())
