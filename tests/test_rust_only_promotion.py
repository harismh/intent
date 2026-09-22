"""Public retirement/launcher/bridge checks; no Python harness implementation imports.

The preservation seed is an independently captured byte/mode oracle, never code to
execute. The shell probe checks launcher transport only. All harness answers and
bridge comparison contexts come from the selected real Rust executable.
"""
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import unittest
import zipfile


ROOT = Path(__file__).resolve().parents[1]
DESIGN = ROOT / "reports/rust-only-promotion/propagate-v1"
BRIDGE = ROOT / "trials/portable-retrieval/host_bridge.py"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


class RustOnlyPromotion(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="intent-rust-only-")
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name).resolve()
        self.binary = Path(os.environ["INTENT_PROMOTION_TEST_BINARY"]).resolve(strict=True)
        self.env = dict(os.environ)
        for key in ("INTENT_NATIVE_BINARY", "INTENT_HOME", "PYTHONPATH"):
            self.env.pop(key, None)
        self.env.update(INTENT_HOME=str(ROOT), PYTHONDONTWRITEBYTECODE="1")
        self.commands = []

    def observe(self, argv, *, env=None, data=None):
        result = subprocess.run(list(map(str, argv)), cwd=self.directory,
                                env=self.env if env is None else env,
                                input=data, capture_output=True, timeout=120)
        self.commands.append({"argv": list(map(str, argv)), "exit_code": result.returncode,
                              **{name: {"sha256": sha(raw), "bytes": len(raw),
                                        "preview": raw[:2048].decode("utf-8", "replace")}
                                 for name, raw in (("stdout", result.stdout), ("stderr", result.stderr))}})
        return result

    def traps(self):
        directory = self.directory / "forbidden tools"
        directory.mkdir()
        marker = self.directory / "forbidden-tool-called"
        for name in ("python", "python3", "cargo", "curl", "wget"):
            path = directory / name
            path.write_text('#!/bin/sh\nprintf called >> "$INTENT_PROMOTION_TRAP"\nexit 97\n')
            path.chmod(0o755)
        return {**self.env, "PATH": str(directory) + ":/usr/bin:/bin",
                "INTENT_PROMOTION_TRAP": str(marker)}, marker

    def test_native_entry_from_outside_without_python(self):
        """RP-01: the actual native default and explicit selection work without Python."""
        env, marker = self.traps()
        env.pop("INTENT_HOME", None)
        direct = self.observe([self.binary, "--help"], env=env)
        self.assertEqual(direct.returncode, 0, direct.stderr)
        for selected in (None, str(self.binary)):
            with self.subTest(selected=selected):
                invocation = dict(env)
                if selected is not None:
                    invocation["INTENT_NATIVE_BINARY"] = selected
                result = self.observe([ROOT / "bin/intent", "--help"], env=invocation)
                self.assertEqual((result.returncode, result.stdout, result.stderr),
                                 (direct.returncode, direct.stdout, direct.stderr))
        self.assertFalse(marker.exists(), "Native entry invoked forbidden Python/build/download tooling")

    def test_launcher_preserves_arguments_streams_status_and_home(self):
        """RP-01: a transport-only executable probe observes exact argv, bytes, root and exit."""
        probe = self.directory / "native transport ; $(unexecuted).sh"
        probe.write_text('#!/bin/sh\nprintf \'%s\\0\' "$INTENT_HOME" "$@" >&2\n/bin/cat\nexit 7\n')
        probe.chmod(0o755)
        arguments = ["space separated", "", "a'b", '"double"', "$(unexecuted)", "日本語"]
        data = b"stdin\x00with\xffbytes\n"
        for home in (None, str(self.directory / "explicit resources")):
            with self.subTest(home=home):
                env = {**self.env, "INTENT_NATIVE_BINARY": str(probe)}
                if home is None:
                    env.pop("INTENT_HOME", None)
                else:
                    env["INTENT_HOME"] = home
                expected = ((home or str(ROOT)) + "\0" + "\0".join(arguments) + "\0").encode()
                completions = [self.observe([ROOT / "bin/intent", *arguments], env=env, data=data)
                               for _ in range(2)]
                for result in completions:
                    self.assertEqual((result.stdout, result.stderr, result.returncode), (data, expected, 7))
                self.assertEqual((completions[0].stdout, completions[0].stderr, completions[0].returncode),
                                 (completions[1].stdout, completions[1].stderr, completions[1].returncode))

    def test_missing_or_nonexecutable_native_fails_without_fallback(self):
        """RP-01: selected native absence is an explicit setup failure without fallback."""
        env, marker = self.traps()
        missing = self.directory / "missing native"
        not_executable = self.directory / "not executable"
        not_executable.write_text("not an executable\n")
        not_executable.chmod(0o644)
        for selected in (missing, not_executable):
            with self.subTest(selected=selected):
                result = self.observe([ROOT / "bin/intent", "--help"],
                                      env={**env, "INTENT_NATIVE_BINARY": str(selected)})
                self.assertEqual(result.returncode, 2)
                self.assertEqual(result.stdout, b"")
                self.assertIn(b"setup_native.sh", result.stderr)
        self.assertFalse(marker.exists(), "Missing native triggered Python/build/download fallback")

    def test_active_python_harness_is_retired(self):
        """RP-02: physical retirement cannot be hidden by the in-memory test facade."""
        expected = json.loads((DESIGN / "archive-expectations.json").read_text())
        present = [path for path, entry in expected["files"].items()
                   if entry["role"] == "retired-runtime" and (ROOT / path).exists()]
        result = self.observe([sys.executable, "-I", "-c",
                               "import importlib.machinery,json,sys; print(json.dumps("
                               "importlib.machinery.PathFinder.find_spec('intent',[sys.argv[1]]) is not None))",
                               ROOT])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.observation = {"retired_paths_still_present": present,
                            "repository_package_importable": json.loads(result.stdout)}
        self.assertEqual(present, [], "Authored Python runtime files remain active")
        self.assertFalse(self.observation["repository_package_importable"])

    def test_archive_preserves_exact_inventory_bytes_modes(self):
        """RP-02: the actual production archive restores every original byte and mode."""
        expected = json.loads((DESIGN / "archive-expectations.json").read_text())
        archive = ROOT / "archive/python-harness-pre-rust-only.zip"
        manifest = ROOT / "archive/python-harness-pre-rust-only.manifest.json"
        self.assertTrue(archive.is_file(), "Required production retirement archive is absent")
        self.assertTrue(manifest.is_file(), "Required retirement manifest is absent")
        self.assertEqual(json.loads(manifest.read_text()), expected)
        with zipfile.ZipFile(archive) as actual, zipfile.ZipFile(DESIGN / "preservation-seed.zip") as seed:
            self.assertEqual(sorted(actual.namelist()), sorted(expected["files"]))
            self.assertEqual(len(actual.namelist()), len(set(actual.namelist())))
            restored = self.directory / "recovered-history"
            for path, entry in expected["files"].items():
                with self.subTest(path=path):
                    info = actual.getinfo(entry["member"])
                    self.assertEqual(info.create_system, 3)
                    self.assertTrue(stat.S_ISREG(info.external_attr >> 16))
                    self.assertEqual((info.external_attr >> 16) & 0o7777, entry["mode"])
                    raw = actual.read(info)
                    self.assertEqual(sha(raw), entry["sha256"])
                    self.assertEqual(raw, seed.read(path))
                    target = restored / path
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(raw)
                    target.chmod(entry["mode"])
                    self.assertEqual(target.read_bytes(), raw)
                    self.assertEqual(stat.S_IMODE(target.stat().st_mode), entry["mode"])
        self.observation = {"restored_paths": len(expected["files"]), "executed_archive_code": False}

    def graph(self):
        path = self.directory / "graph ; literal $.json"
        result = self.observe([self.binary, "graph", "--project", ROOT / "examples/billing/project.json",
                               "--manifest", ROOT / "examples/billing/targets.json", "--output", path])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(path.is_file())
        return path

    def context_arguments(self, graph, limit=None):
        result = ["context", "--graph", graph, "--focus", "billing.issue", "--purpose", "implementation",
                  "--format", "full"]
        if limit is not None:
            result.extend(["--max-definitions", str(limit)])
        return result

    def audited_bridge(self, graph, *, limit=None, binary=None):
        audit = self.directory / "native-invocations"
        probe = self.directory / "native forwarding probe.sh"
        probe.write_text('#!/bin/sh\nprintf \'%s\\0\' "$@" >> "$INTENT_PROMOTION_AUDIT"\n'
                         'exec "$INTENT_PROMOTION_REAL_BINARY" "$@"\n')
        probe.chmod(0o755)
        output = self.directory / "selected-context.json"
        argv = [sys.executable, "-I", BRIDGE, "--host", ROOT, "--graph", graph, "--focus", "billing.issue",
                "--purpose", "implementation", "--output", output]
        if limit is not None:
            argv.extend(["--max-definitions", str(limit)])
        result = self.observe(argv, env={**self.env, "INTENT_NATIVE_BINARY": str(binary or probe),
                                       "INTENT_PROMOTION_AUDIT": str(audit),
                                       "INTENT_PROMOTION_REAL_BINARY": str(self.binary)})
        return result, output, audit

    def assert_native_routing(self, audit):
        self.assertTrue(audit.is_file(), "Bridge did not invoke the configured native entry point")
        arguments = audit.read_bytes().split(b"\0")[:-1]
        self.assertEqual(arguments[0], b"context")
        self.assertEqual(arguments[arguments.index(b"--format") + 1], b"full")
        self.assertEqual(arguments[arguments.index(b"--focus") + 1], b"billing.issue")

    def projected_context(self, limit):
        graph = self.graph()
        native = self.observe([self.binary, *self.context_arguments(graph, limit)])
        self.assertEqual(native.returncode, 0, native.stderr)
        packet = json.loads(native.stdout)
        expected = {"schema": "intent-selected-context/1",
                    **{key: packet[key] for key in ("graph_fingerprint", "basis_id", "purpose", "focus",
                                                   "max_definitions", "scope")},
                    **{key: packet["graph"][key] for key in ("nodes", "edges", "complete", "frontier")}}
        expected["id"] = sha(json.dumps(expected, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode())
        bridge, output, audit = self.audited_bridge(graph, limit=limit)
        self.assertEqual(bridge.returncode, 0, bridge.stderr)
        self.assertTrue(output.is_file(), "Bridge omitted the successful selection")
        self.assertEqual(json.loads(output.read_text()), expected)
        self.assert_native_routing(audit)
        self.assertEqual(expected["complete"], limit is None)
        self.assertEqual(bool(expected["frontier"]), limit is not None)
        self.observation = {"graph_fingerprint": expected["graph_fingerprint"], "limit": limit,
                            "complete": expected["complete"], "frontier_count": len(expected["frontier"])}

    def test_bridge_projects_complete_native_context(self):
        """RP-04: the actual bridge preserves a complete actual native selection."""
        self.projected_context(None)

    def test_bridge_projects_limited_native_context(self):
        """RP-04: limits preserve native omissions and frontier instead of inventing closure."""
        self.projected_context(1)

    def test_bridge_propagates_native_failure(self):
        """RP-04: graph rejection stays a native failure with no successful output."""
        graph = self.graph()
        invalid = json.loads(graph.read_text())
        invalid["fingerprint"] = "0" * 64
        graph.write_text(json.dumps(invalid))
        native = self.observe([self.binary, *self.context_arguments(graph)])
        self.assertNotEqual(native.returncode, 0)
        bridge, output, audit = self.audited_bridge(graph)
        self.assertNotEqual(bridge.returncode, 0)
        self.assertFalse(output.exists(), "Native rejection became a successful selection")
        self.assert_native_routing(audit)
        self.assertTrue(bridge.stderr, "Bridge omitted the native failure diagnostic")

    def test_bridge_has_no_unavailable_native_fallback(self):
        """RP-04: an unavailable selected native executable cannot use the old Python engine."""
        graph = self.graph()
        result, output, _ = self.audited_bridge(graph, binary=self.directory / "missing native")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(output.exists(), "Bridge silently fell back after native unavailability")
        self.assertIn(b"setup_native.sh", result.stderr)
