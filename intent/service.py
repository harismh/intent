"""Evidence, conformance reporting, and traceable work packets."""
from datetime import datetime, timezone
from pathlib import Path
import json
import os
import tempfile
from .graph import canonical
from .runtime import Runner, boolean, encode, runtime_identity, verifier_hash
from .syntax import IntentError


BLOCKED = {"unbound", "unresolved", "invalid_input", "precondition_not_met", "unknown_reference", "unknown_type", "derived_cycle"}


def write_json(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, prefix=".intent-", delete=False) as stream:
            temporary = stream.name
            json.dump(encode(value), stream, indent=2, ensure_ascii=True)
            stream.write("\n")
        os.replace(temporary, path)
    finally:
        if temporary and os.path.exists(temporary):
            os.unlink(temporary)


def verify(graph, targets):
    records, target_meta = [], {}
    for target in targets:
        target_meta[target["id"]] = {"fingerprint": target["fingerprint"], "runtime": runtime_identity(target)}
        for scenario in graph["nodes"]:
            if scenario["kind"] != "scenario":
                continue
            runner = Runner(graph, target)
            record = {"target_id": target["id"], "scenario_id": scenario["id"], "subject_id": scenario.get("subject"), "obligation_hash": scenario["closure_hash"],
                      "method": "examples", "source": scenario["source"], "expected": [canonical(x) for x in scenario["expects"]]}
            try:
                if scenario["meaning"] != "resolved":
                    raise IntentError("unresolved", "Scenario or a dependency has unresolved/conflicting meaning", scenario["source"])
                inputs = {k: runner.evaluate(v, {}) for k, v in scenario["givens"].items()}
                result = runner.invoke(scenario["subject"], inputs)
                record["actual"] = encode(result)
                for expected in scenario["expects"]:
                    if not boolean(runner.evaluate(expected, {**inputs, "result": result})):
                        raise IntentError("expectation_failed", "Scenario expectation is false", expected["source"])
                record["outcome"] = "passing-examples"
            except IntentError as exc:
                record["outcome"] = "blocked" if exc.detail["code"] in BLOCKED else "failing"
                record["diagnostic"] = exc.detail
                if hasattr(exc, "actual"):
                    record["actual"] = encode(exc.actual)
            record["calls"] = runner.calls
            records.append(record)
    return {"schema": "intent-evidence/1", "method": "examples", "created_at": datetime.now(timezone.utc).isoformat(),
            "graph_fingerprint": graph["fingerprint"], "verifier_fingerprint": verifier_hash(), "targets": target_meta, "records": records,
            "summary": {state: sum(r["outcome"] == state for r in records) for state in ("passing-examples", "failing", "blocked")}}


def load_evidence(path):
    if not path:
        return None
    evidence = json.loads(Path(path).read_text())
    if not isinstance(evidence, dict) or evidence.get("schema") != "intent-evidence/1" or not isinstance(evidence.get("records"), list) or not isinstance(evidence.get("targets"), dict):
        raise IntentError("invalid_evidence", "Expected an intent-evidence/1 document")
    if not isinstance(evidence.get("verifier_fingerprint"), str) or not all(isinstance(meta, dict) and isinstance(meta.get("fingerprint"), str) for meta in evidence["targets"].values()):
        raise IntentError("invalid_evidence", "Missing or malformed evidence fingerprints")
    keys = set()
    for record in evidence["records"]:
        required = ("target_id", "scenario_id", "obligation_hash", "outcome")
        valid = isinstance(record, dict) and all(isinstance(record.get(x), str) for x in required)
        if not valid or (record.get("subject_id") is not None and not isinstance(record["subject_id"], str)) or record["outcome"] not in ("passing-examples", "failing", "blocked"):
            raise IntentError("invalid_evidence", "Malformed evidence record")
        key = (record["target_id"], record["scenario_id"])
        if key in keys:
            raise IntentError("invalid_evidence", "Duplicate target/scenario evidence record")
        keys.add(key)
    return evidence


def operational_closure(node, nodes):
    result, pending = set(), [node["id"]]
    while pending:
        identity = pending.pop()
        if identity in result:
            continue
        result.add(identity)
        pending.extend(nodes[identity]["dependencies"])
    return result


def analyze(graph, targets, evidence=None):
    nodes, rows = {x["id"]: x for x in graph["nodes"]}, []
    records = {(r["target_id"], r["scenario_id"]): r for r in evidence["records"]} if evidence else {}
    engine = verifier_hash()
    for target in targets:
        metadata = evidence.get("targets", {}).get(target["id"], {}) if evidence else {}
        for node in graph["nodes"]:
            if node["kind"] not in ("capability", "action", "derive"):
                continue
            scenarios = [x for x in graph["nodes"] if x.get("subject") == node["id"]]
            dependencies = operational_closure(node, nodes)
            missing = sorted(x for x in dependencies if nodes[x]["kind"] in ("capability", "action") and x not in target["bindings"])
            reasons = [x for identity in dependencies for x in nodes[identity]["diagnostics"]]
            binding = "derived" if node["kind"] == "derive" else "bound" if node["id"] in target["bindings"] else "unbound"
            states, stale, missing_records = [], [], []
            for scenario in scenarios:
                record = records.get((target["id"], scenario["id"]))
                if not record:
                    missing_records.append(scenario["id"])
                    continue
                fresh = scenario["meaning"] == "resolved" and record["obligation_hash"] == scenario["closure_hash"] and metadata.get("fingerprint") == target["fingerprint"] and evidence.get("verifier_fingerprint") == engine
                if fresh:
                    states.append(record["outcome"])
                else:
                    stale.append(scenario["id"])
            status = "failing" if "failing" in states else "blocked" if "blocked" in states else "passing-examples" if scenarios and len(states) == len(scenarios) and all(x == "passing-examples" for x in states) else "none"
            rows.append({"intent_id": node["id"], "name": node["name"], "kind": node["kind"], "target_id": target["id"], "source": node["source"],
                         "meaning": node["meaning"], "binding": binding, "evidence": status,
                         "freshness": "stale" if stale else "current" if states else "not-applicable",
                         "fingerprint": node["closure_hash"], "scenario_ids": [x["id"] for x in scenarios], "stale_scenarios": stale,
                         "missing_evidence": missing_records, "unbound_dependencies": missing, "missing_artifacts": target["missing_artifacts"], "reasons": reasons})
    return {"schema": "intent-status/1", "graph_fingerprint": graph["fingerprint"], "rows": rows, "diagnostics": graph["diagnostics"]}


def plan(report):
    tasks = []
    for row in report["rows"]:
        if row["meaning"] != "resolved":
            kind, acceptance = "clarify", "Resolve the listed questions/conflicts in the source document; relink before implementation."
        elif row["binding"] == "unbound":
            kind, acceptance = "bind", "Inspect existing code or implement the capability; declare a binding and pass its contract scenarios."
        elif row["evidence"] == "failing":
            kind, acceptance = "repair", "Correct the target implementation and rerun every listed scenario against this intent revision."
        elif not row["scenario_ids"]:
            kind, acceptance = "specify-examples", "Author reviewed examples and edge cases before claiming any passing evidence."
        elif row["evidence"] != "passing-examples" or row["freshness"] != "current":
            kind, acceptance = "verify", "Resolve binding/input/precondition blockers and run all listed scenarios with the current implementation."
        else:
            continue
        identity = f"{kind}:{row['target_id']}:{row['intent_id']}"
        tasks.append({"id": identity, "intent_id": row["intent_id"], "target_id": row["target_id"], "kind": kind,
                      "source": row["source"], "fingerprint": row["fingerprint"], "scenario_ids": row["scenario_ids"],
                      "blockers": {"semantic": row["reasons"], "bindings": row["unbound_dependencies"], "artifacts": row["missing_artifacts"]}, "acceptance": acceptance})
    return {"schema": "intent-work/1", "graph_fingerprint": report["graph_fingerprint"], "tasks": tasks}
