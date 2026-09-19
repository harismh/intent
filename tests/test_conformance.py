"""Behavioral acceptance tests for SPEC.md; identifiers link tests to requirements."""
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from decimal import Decimal
from pathlib import Path
from unittest.mock import patch

from intent.graph import link, impact
from intent.syntax import IntentError, Parser
from intent.runtime import Runner, decode, encode, load_manifest
from intent.service import analyze, load_evidence, plan, verify, write_json
from intent.demo import run_demo

ROOT = Path(__file__).resolve().parent.parent


class Conformance(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="intent-test-")
        self.addCleanup(temporary.cleanup)
        self.path = Path(temporary.name)
        for folder in ("examples", "adapters"):
            shutil.copytree(ROOT / folder, self.path / folder)
        self.roots = [self.path / "examples/billing.intent", self.path / "examples/sales.intent"]

    def graph(self, extra=()):
        return link([*self.roots, *extra])

    def targets(self, graph, fixed=True):
        return load_manifest(self.path / ("examples/targets.fixed.json" if fixed else "examples/targets.json"), graph)

    def edit(self, file, old, new):
        path = self.path / "examples" / file
        content = path.read_text()
        self.assertIn(old, content)
        path.write_text(content.replace(old, new))

    def extra(self, text, filename="extra.intent"):
        path = self.path / "examples" / filename
        path.write_text("INTENT 0.1\nDOMAIN Test\n" + text)
        return path

    def test_shared_identity_and_source_occurrences(self):
        """ID-01 GRAPH-01 LINK-01: two aliases share identity; properties remain distinct (acceptance 1, 2)."""
        graph = self.graph()
        calls = [x for x in graph["occurrences"] if x["kind"] == "call"]
        self.assertEqual({x["spelling"] for x in calls}, {"SUM", "TOTAL_OF"})
        self.assertEqual({x["target"] for x in calls}, {"arithmetic.sum"})
        self.assertTrue(all(x["source"]["line"] > 0 and x["source"]["column"] > 0 for x in calls))
        self.assertEqual(len([x for x in graph["nodes"] if x["id"] == "arithmetic.sum"]), 1)
        self.assertEqual(len([x for x in graph["nodes"] if x["kind"] == "derive"]), 2)

    def test_unknown_call_remains_unresolved(self):
        """LINK-02 PARTIAL-01 PLAN-01: no fuzzy synonym resolution (acceptance 3)."""
        graph = self.graph([self.path / "examples/incomplete.intent"])
        node = next(x for x in graph["nodes"] if x["id"] == "draft.invoice.net")
        self.assertEqual(node["meaning"], "unresolved")
        self.assertEqual([x["code"] for x in node["diagnostics"]], ["unknown_reference"])
        work = plan(analyze(graph, self.targets(graph)))
        self.assertTrue(any(x["kind"] == "clarify" and x["intent_id"] == node["id"] for x in work["tasks"]))
        self.assertEqual(verify(graph, self.targets(graph))["summary"], {"passing-examples": 18, "failing": 0, "blocked": 0})

    def test_unbound_capability_deduplicates_work(self):
        """BIND-01 PLAN-02: one bind packet per shared capability/target (acceptance 4)."""
        graph = self.graph()
        targets = self.targets(graph)
        targets[0]["bindings"].pop("arithmetic.sum")
        tasks = plan(analyze(graph, targets))["tasks"]
        bind = [x for x in tasks if x["kind"] == "bind"]
        self.assertEqual([(x["target_id"], x["intent_id"]) for x in bind], [("python", "arithmetic.sum")])
        evidence = verify(graph, targets)
        self.assertEqual(evidence["summary"]["blocked"], 8)
        self.assertEqual(evidence["summary"]["passing-examples"], 10)

    def test_cross_language_examples_and_injected_defect(self):
        """NUM-01 VERIFY-01 VERIFY-02 EVID-02: common oracle detects the empty defect (acceptance 5, 6, 7)."""
        graph = self.graph()
        baseline = verify(graph, self.targets(graph, False))
        self.assertEqual(baseline["summary"], {"passing-examples": 15, "failing": 3, "blocked": 0})
        failures = [r for r in baseline["records"] if r["outcome"] == "failing"]
        self.assertEqual({r["scenario_id"] for r in failures}, {"arithmetic.sum.empty", "billing.total.empty", "sales.total.empty"})
        self.assertTrue(all(r["target_id"] == "javascript" for r in failures))
        fixed = verify(graph, self.targets(graph))
        self.assertEqual(fixed["summary"], {"passing-examples": 18, "failing": 0, "blocked": 0})
        self.assertTrue(all(r["method"] == "examples" and r["calls"] for r in fixed["records"]))

    def test_extreme_precision_and_cancellation(self):
        """NUM-01 EXPR-01: numeric behavior is not restricted to machine precision."""
        graph = self.graph()
        huge = Decimal("1" + "0" * 80)
        vectors = [([huge, Decimal("0.00001"), huge.copy_negate()], Decimal("0.00001")),
                   ([Decimal("-0.01"), Decimal("0.001")], Decimal("-0.009"))]
        for target in self.targets(graph):
            for values, expected in vectors:
                with self.subTest(target=target["id"], values=values):
                    self.assertEqual(Runner(graph, target).invoke("arithmetic.sum", {"values": values}), expected)

    def test_contract_change_invalidates_only_dependents(self):
        """HASH-02 HASH-03: policy changes invalidate dependent evidence, not unrelated action (acceptance 8)."""
        before = self.graph()
        targets = self.targets(before)
        evidence = verify(before, targets)
        self.edit("core.intent", "ENSURES values != [] OR result = 0", "ENSURES values != [] OR result = NULL")
        after = self.graph()
        difference = impact(before, after)
        self.assertEqual(difference["changed"], ["arithmetic.sum"])
        self.assertIn("billing.invoice.total", difference["affected"])
        self.assertIn("sales.order.total", difference["affected"])
        self.assertIn("billing.invoice.finalize", difference["unchanged"])
        for row in analyze(after, targets, evidence)["rows"]:
            self.assertEqual(row["freshness"], "current" if row["intent_id"] == "billing.invoice.finalize" else "stale")

    def test_scenario_change_invalidates_callers(self):
        """HASH-02: evidence closure includes a dependency's authored scenarios."""
        before = self.graph()
        self.edit("core.intent", "EXPECT result = 0.3", "EXPECT result = 0.4")
        difference = impact(before, self.graph())
        self.assertEqual(difference["changed"], ["arithmetic.sum.decimals"])
        self.assertIn("billing.invoice.total", difference["affected"])

    def test_alias_label_comments_and_relocation_stability(self):
        """HASH-01: accepted name/format changes preserve semantics (acceptance 9)."""
        before = self.graph()
        self.edit("billing.intent", "ALIAS SUM = Core.Sum", "# spelling only\nALIAS ADD_ALL = Core.Sum")
        self.edit("billing.intent", "AS SUM(", "AS ADD_ALL(")
        self.edit("billing.intent", '"Three lines"', '"Three invoice amounts"')
        self.assertEqual(before["fingerprint"], self.graph()["fingerprint"])
        copied = self.path / "relocated"
        shutil.copytree(self.path / "examples", copied)
        moved = link([copied / "billing.intent", copied / "sales.intent"])
        self.assertEqual(before["fingerprint"], moved["fingerprint"])

    def test_explicit_alias_chain(self):
        """LINK-01: accepted alias chains are deterministic."""
        before = self.graph()
        self.edit("billing.intent", "ALIAS SUM = Core.Sum", "ALIAS BASE = Core.Sum\nALIAS SUM = BASE")
        self.assertEqual(before["fingerprint"], self.graph()["fingerprint"])

    def test_action_precondition_prevents_execution(self):
        """ACT-01 ACT-02: invalid pre-state never reaches an adapter (acceptance 10)."""
        graph = self.graph()
        for target in self.targets(graph):
            runner = Runner(graph, target)
            with self.assertRaises(IntentError) as error:
                runner.invoke("billing.invoice.finalize", {"invoice": {"status": "finalized", "lines": []}})
            self.assertEqual(error.exception.detail["code"], "precondition_not_met")
            self.assertEqual(runner.calls, [])

    def test_action_postcondition_detects_wrong_return(self):
        """ACT-01 VERIFY-01: returned state is checked against intent (acceptance 10)."""
        target = self.path / "adapters/python_target.py"
        target.write_text(target.read_text().replace('"status": "finalized"', '"status": "draft"'))
        graph = self.graph()
        evidence = verify(graph, self.targets(graph))
        failures = [r for r in evidence["records"] if r["outcome"] == "failing"]
        self.assertEqual(len(failures), 1)
        self.assertEqual(failures[0]["diagnostic"]["code"], "postcondition_failed")
        self.assertEqual(failures[0]["actual"]["status"], "draft")

    def test_malformed_source_and_unsupported_version(self):
        """PARSE-01 PARSE-02: invalid syntax has source diagnostics (acceptance 11)."""
        samples = ["INTENT 0.2\nDOMAIN X\n", 'INTENT 0.1\nDOMAIN X\nENTITY X ID "x"\nBOGUS x\nEND\n',
                   'INTENT 0.1\nDOMAIN X\nCAPABILITY C ID "c"\nRETURNS Decimal\nRETURNS Decimal\nEND\n',
                   'INTENT 0.1\nDOMAIN X\nCAPABILITY C ID "c"\nRETURNS Decimal\n']
        for text in samples:
            with self.subTest(text=text), self.assertRaises(IntentError) as error:
                Parser(text, self.path / "invalid.intent").document()
            self.assertGreaterEqual(error.exception.detail["source"]["line"], 1)
            self.assertGreaterEqual(error.exception.detail["source"]["column"], 1)

    def test_unknown_type_and_field(self):
        """PARTIAL-01: unknown fields and types block dependent meaning (acceptance 11)."""
        self.edit("billing.intent", "Invoice.lines.amount)", "Invoice.lines.unknown)")
        graph = self.graph()
        self.assertIn("unknown_field", {d["code"] for d in graph["diagnostics"]})
        self.edit("billing.intent", "FIELD amount: Decimal", "FIELD amount: Currency")
        self.assertIn("unknown_type", {d["code"] for d in self.graph()["diagnostics"]})

    def test_duplicate_identity_is_conflicting(self):
        """ID-01: duplicate identities never silently overwrite declarations (acceptance 11)."""
        extra = self.extra('ENTITY Duplicate ID "billing.invoice"\nEND\n')
        graph = self.graph([extra])
        self.assertIn("duplicate_id", {x["code"] for x in graph["diagnostics"]})
        self.assertEqual(next(x for x in graph["nodes"] if x["id"] == "billing.invoice")["meaning"], "conflicting")

    def test_import_alias_and_derived_cycles(self):
        """LINK-01 LINK-03: cycles terminate and are diagnosed (acceptance 11)."""
        first = self.extra('IMPORT "second.intent" AS Second\n', "first.intent")
        self.extra('IMPORT "first.intent" AS First\n', "second.intent")
        with self.assertRaises(IntentError) as error:
            link([first])
        self.assertEqual(error.exception.detail["code"], "import_cycle")
        self.assertEqual(error.exception.detail["source"]["line"], 3)
        self.edit("billing.intent", "ALIAS SUM = Core.Sum", "ALIAS SUM = AGAIN\nALIAS AGAIN = SUM")
        self.assertIn("alias_cycle", {x["code"] for x in self.graph()["diagnostics"]})
        cycle = self.extra('ENTITY E ID "e"\nEND\nDERIVE E.x ID "x"\nRETURNS Decimal\nAS E.y\nEND\nDERIVE E.y ID "y"\nRETURNS Decimal\nAS E.x\nEND\n')
        graph = link([cycle])
        self.assertEqual({x["id"] for x in graph["nodes"] if x["meaning"] == "conflicting"}, {"x", "y"})

    def test_recursive_entity_types_are_finite(self):
        """HASH-02: recursive record types terminate graph closure and value validation."""
        extra = self.extra('ENTITY Tree ID "tree"\nFIELD next: Tree?\nEND\n')
        graph = link([extra])
        node = graph["nodes"][0]
        self.assertEqual(node["closure"], ["tree"])
        self.assertEqual(node["meaning"], "resolved")

    def test_code_change_invalidates_evidence(self):
        """HASH-04: implementation bytes are part of freshness (acceptance 12)."""
        graph = self.graph()
        targets = self.targets(graph)
        evidence = verify(graph, targets)
        artifact = self.path / "adapters/javascript_target.mjs"
        artifact.write_text(artifact.read_text() + "\n// revised implementation artifact\n")
        report = analyze(graph, self.targets(graph), evidence)
        for row in report["rows"]:
            self.assertEqual(row["freshness"], "stale" if row["target_id"] == "javascript" else "current")

    def test_verifier_change_invalidates_evidence(self):
        """EVID-03: stale verifier results cannot count as current evidence."""
        graph = self.graph()
        targets = self.targets(graph)
        evidence = verify(graph, targets)
        evidence["verifier_fingerprint"] = "older-verifier"
        self.assertTrue(all(x["freshness"] == "stale" for x in analyze(graph, targets, evidence)["rows"]))

    def test_no_examples_never_pass_vacuously(self):
        """EVID-01 PLAN-01: empty example coverage stays explicit."""
        graph = self.graph([self.path / "examples/incomplete.intent"])
        targets = self.targets(graph)
        for target in targets:
            target["bindings"]["draft.cancel"] = "cancel"
        report = analyze(graph, targets, verify(graph, targets))
        rows = [r for r in report["rows"] if r["intent_id"] == "draft.cancel"]
        self.assertTrue(all(r["evidence"] == "none" for r in rows))
        self.assertTrue(all(t["kind"] == "specify-examples" for t in plan(report)["tasks"] if t["intent_id"] == "draft.cancel"))

    def test_invalid_inputs_are_blocked(self):
        """VERIFY-01: required fields, unexpected fields and Boolean/Decimal distinctions are enforced."""
        graph = self.graph()
        runner = Runner(graph, self.targets(graph)[0])
        samples = [("arithmetic.sum", {"values": [True]}), ("arithmetic.sum", {}),
                   ("billing.invoice.finalize", {"invoice": {"status": "draft"}}),
                   ("billing.invoice.finalize", {"invoice": {"status": "draft", "lines": [], "secret": "extra"}})]
        for identity, values in samples:
            with self.subTest(values=values), self.assertRaises(IntentError) as error:
                runner.invoke(identity, values)
            self.assertEqual(error.exception.detail["code"], "invalid_input")
        self.assertEqual(runner.calls, [])

    def test_expectations_do_not_treat_booleans_as_numbers(self):
        """EXPR-01: structured equality distinguishes Boolean and Decimal."""
        self.edit("billing.intent", "EXPECT result = 350", "EXPECT TRUE = 1")
        evidence = verify(self.graph(), self.targets(self.graph()))
        self.assertEqual(evidence["summary"]["failing"], 2)

    def test_assertion_precedence_and_short_circuit(self):
        """EXPR-01: predicates have deterministic precedence and short-circuit semantics."""
        self.edit("billing.intent", "EXPECT result = 350", "EXPECT NOT result = 0 AND 1 + 2 = 3 OR FALSE")
        graph = self.graph()
        self.assertEqual(verify(graph, self.targets(graph))["summary"]["failing"], 0)
        self.edit("billing.intent", "EXPECT NOT result = 0 AND 1 + 2 = 3 OR FALSE", "EXPECT TRUE OR NULL < 0")
        graph = self.graph()
        self.assertEqual(verify(graph, self.targets(graph))["summary"]["failing"], 0)

    def test_protocol_rejects_raw_numbers_and_invalid_decimal_tags(self):
        """RUN-01 NUM-01: transport cannot silently round raw JSON numbers."""
        for value in (1, 0.1, {"$decimal": "NaN"}, {"$decimal": "1e10"}, {"$decimal": "1", "extra": True}):
            with self.subTest(value=value), self.assertRaises(IntentError):
                decode(value)
        value = {"items": [Decimal("0.10"), None, True, "1"]}
        self.assertEqual(decode(encode(value)), value)

    def test_timeout_and_invalid_response_are_failures(self):
        """RUN-01 VERIFY-02: adapter timeout/protocol failures have structured diagnostics."""
        graph = self.graph()
        target = self.targets(graph)[0]
        runner = Runner(graph, target)
        with patch("intent.runtime.subprocess.run", side_effect=subprocess.TimeoutExpired("adapter", 5)):
            with self.assertRaises(IntentError) as error:
                runner.invoke("arithmetic.sum", {"values": []})
            self.assertEqual(error.exception.detail["code"], "timeout")
        completed = subprocess.CompletedProcess([], 0, '{"ok":true,"value":3}', '')
        with patch("intent.runtime.subprocess.run", return_value=completed):
            with self.assertRaises(IntentError) as error:
                runner.invoke("arithmetic.sum", {"values": []})
            self.assertEqual(error.exception.detail["code"], "protocol_error")

    def test_bad_manifests_and_missing_artifacts(self):
        """BIND-01 RUN-01: unknown binding IDs and missing artifacts stay visible."""
        graph = self.graph()
        path = self.path / "examples/targets.fixed.json"
        data = json.loads(path.read_text())
        data["targets"][0]["bindings"]["unknown.intent"] = "sum"
        path.write_text(json.dumps(data))
        with self.assertRaises(IntentError) as error:
            self.targets(graph)
        self.assertEqual(error.exception.detail["code"], "invalid_manifest")
        del data["targets"][0]["bindings"]["unknown.intent"]
        data["targets"][0]["artifacts"].append("missing.py")
        path.write_text(json.dumps(data))
        result = verify(graph, self.targets(graph))
        self.assertEqual(result["summary"]["blocked"], 9)

    def test_scenario_error_is_local(self):
        """PARTIAL-01 VERIFY-02: a malformed expected reference does not block other scenarios."""
        self.edit("billing.intent", "EXPECT result = 350", "EXPECT missing = 350")
        graph = self.graph()
        self.assertEqual(next(n for n in graph["nodes"] if n["id"] == "billing.invoice.total")["meaning"], "resolved")
        evidence = verify(graph, self.targets(graph))
        self.assertEqual(evidence["summary"], {"passing-examples": 16, "failing": 0, "blocked": 2})

    def test_evidence_roundtrip_including_unknown_subject(self):
        """EVID-02: blocked partial specifications retain readable evidence."""
        extra = self.extra('SCENARIO "Unknown" ID "unknown.example"\nFOR Unknown\nGIVEN value = 1\nEXPECT result = 1\nEND\n')
        graph = self.graph([extra])
        evidence = verify(graph, self.targets(graph))
        path = self.path / "evidence.json"
        write_json(path, evidence)
        self.assertEqual(load_evidence(path), evidence)

    def test_malformed_saved_analysis_is_rejected(self):
        """CLI-01 EVID-02: malformed saved evidence and graphs get structured input errors."""
        graph = self.graph()
        evidence = verify(graph, self.targets(graph))
        evidence["targets"]["python"] = "not metadata"
        path = self.path / "malformed-evidence.json"
        write_json(path, evidence)
        with self.assertRaises(IntentError) as error:
            load_evidence(path)
        self.assertEqual(error.exception.detail["code"], "invalid_evidence")
        with self.assertRaises(IntentError) as error:
            impact({}, graph)
        self.assertEqual(error.exception.detail["code"], "invalid_graph")

    def test_cli_exit_codes_and_input_immutability(self):
        """CLI-01 CLI-02: verification exit statuses and output protection are usable."""
        command = [sys.executable, "-m", "intent"]
        evidence = self.path / "cli-evidence.json"
        base = ["verify", *(str(x) for x in self.roots), "--manifest", str(self.path / "examples/targets.json"), "--output", str(evidence)]
        out = subprocess.run([*command, *base], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(out.returncode, 1, out.stderr)
        self.assertTrue(evidence.exists())
        base[-3] = str(self.path / "examples/targets.fixed.json")
        out = subprocess.run([*command, *base], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(out.returncode, 0, out.stderr)
        original = self.roots[0].read_bytes()
        out = subprocess.run([*command, "link", str(self.roots[0]), "--output", str(self.roots[0])], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(out.returncode, 2)
        self.assertEqual(self.roots[0].read_bytes(), original)

    def test_demo_is_reproducible_and_leaves_sources_unchanged(self):
        """CLI-02: complete demonstration checks acceptance 1–8 using copied inputs."""
        source = (ROOT / "examples/core.intent").read_bytes()
        output = self.path / "demo"
        first = run_demo(output)
        second = run_demo(output)
        self.assertTrue(all(first["checks"].values()))
        self.assertEqual(first["checks"], second["checks"])
        self.assertEqual(source, (ROOT / "examples/core.intent").read_bytes())
        self.assertTrue((output / "REPORT.md").exists())


if __name__ == "__main__":
    unittest.main()
