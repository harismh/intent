"""Test-only transport for the unchanged service tests; no Python intent imports.

This module owns serialization, Python object restoration, and fault injection only.
All service results and effects come from the selected native executable.
"""
from __future__ import annotations

import base64
import importlib.machinery
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import types


class IntentError(Exception):
    def __init__(self, code, message, source=None):
        super().__init__(message)
        self.detail = {"code": code, "message": message, "source": source}


class TransportError(RuntimeError):
    """A facade failure is never converted to a service rejection or passing test."""


FUNCTIONS = {
    "allium": "documents lower lower_commit normalize_ast tool run",
    "catalog": "read_json",
    "context_graph": "build check_context context trace validate node_id",
    "frontend": "to_linked validate",
    "git_registry": "adopt config_path configuration graph initialize load prepare review revision store_commit verify_candidate git",
    "graph": "digest",
    "registry": "load show",
    "retrieval": "compact read",
    "service": "analyze plan write_json",
    "verification": "load_manifest requirements validate_evidence verify verifier_hash",
    "workflow": "assess checkpoint ingest native prepare read_context runtime sealed validate_checkpoint validate_receipt validate_schema verify verifier_hash",
    "workspace": "discover load scaffold views",
    "__main__": "main analyze",
}

HOOK_PATHS = (
    "allium.run", "verification.verifier_hash", "verification.subprocess.run",
    "workflow.verify", "workflow.verifier_hash", "git_registry.git",
    "__main__.analyze", "subprocess.run",
)


def encode(value):
    if isinstance(value, Path):
        return str(value)
    if isinstance(value, bytes):
        return {"__intent_bytes__": base64.b64encode(value).decode("ascii")}
    if isinstance(value, subprocess.CompletedProcess):
        return {"args": encode(value.args), "returncode": value.returncode,
                "stdout": encode(value.stdout), "stderr": encode(value.stderr)}
    if isinstance(value, (list, tuple)):
        return [encode(item) for item in value]
    if isinstance(value, dict):
        if not all(isinstance(key, str) for key in value):
            raise TransportError("RPC dictionaries require string keys")
        return {key: encode(item) for key, item in value.items()}
    if value is None or type(value) in (bool, int, float, str):
        return value
    raise TransportError("Unsupported RPC value: " + type(value).__name__)


def decode(value):
    if isinstance(value, dict):
        if set(value) == {"__intent_bytes__"}:
            return base64.b64decode(value["__intent_bytes__"], validate=True)
        return {key: decode(item) for key, item in value.items()}
    if isinstance(value, list):
        return [decode(item) for item in value]
    return value


def native_file(path):
    path = Path(path).resolve(strict=True)
    magic = path.read_bytes()[:4]
    allowed = {b"\x7fELF", b"\xfe\xed\xfa\xce", b"\xce\xfa\xed\xfe",
               b"\xfe\xed\xfa\xcf", b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe",
               b"\xbe\xba\xfe\xca", b"\xca\xfe\xba\xbf", b"\xbf\xba\xfe\xca"}
    if magic not in allowed or not os.access(path, os.X_OK):
        raise TransportError("Conformance requires an executable ELF or Mach-O binary: " + str(path))
    return path


class NativeFacade:
    def __init__(self, binary, root, timeout=120):
        self.binary = native_file(binary)
        self.root = Path(root).resolve()
        self.timeout = timeout
        self.modules = {}
        self.hook_defaults = {}
        self.operations = []
        self.requests = []
        self.callback_events = []
        self.cli_events = []

    def _module(self, name, package=False):
        full_name = "intent" + ("." + name if name else "")
        module = types.ModuleType(full_name)
        module.__file__ = str(Path(__file__).resolve())
        module.__package__ = "intent" if name else "intent"
        module.__spec__ = importlib.machinery.ModuleSpec(full_name, loader=None, is_package=package)
        if package:
            module.__path__ = []
        sys.modules[full_name] = module
        self.modules[name] = module
        if name:
            setattr(self.modules[""], name, module)
        return module

    def install(self):
        if any(name == "intent" or name.startswith("intent.") for name in sys.modules):
            raise TransportError("Install the Rust facade before importing any intent module")
        self._module("", package=True)
        self._module("errors").IntentError = IntentError
        for module_name, names in FUNCTIONS.items():
            module = self._module(module_name)
            for name in names.split():
                setattr(module, name, self._proxy(module_name, name))
        # A separate namespace avoids unintentionally patching the transport's subprocess module.
        self.modules["verification"].subprocess = types.SimpleNamespace(run=subprocess.run)
        self.modules["workspace"].CONFIG = "allium-workspace.json"
        for hook in HOOK_PATHS:
            self.hook_defaults[hook] = self._hook(hook)
        return self

    def _hook(self, name):
        if name == "subprocess.run":
            return subprocess.run
        module_name, *parts = name.split(".")
        value = self.modules[module_name]
        for part in parts:
            value = getattr(value, part)
        return value

    def _proxy(self, module, function):
        def invoke(*args, **kwargs):
            return self.call(module, function, args, kwargs)
        invoke.__name__ = function
        invoke.__module__ = "intent." + module
        return invoke

    @staticmethod
    def _write(stream, frame):
        stream.write(json.dumps(encode(frame), ensure_ascii=False, allow_nan=False) + "\n")
        stream.flush()

    def _callback(self, frame, callbacks):
        name = frame.get("callback")
        if name not in callbacks or "id" not in frame:
            raise TransportError("Unexpected native callback: " + repr(frame))
        self.callback_events.append(name)
        try:
            result = callbacks[name](*decode(frame.get("args", [])), **decode(frame.get("kwargs", {})))
            return {"callback_result": frame["id"], "ok": True, "result": encode(result)}
        except subprocess.TimeoutExpired as exc:
            return {"callback_result": frame["id"], "ok": False, "error": {
                "type": "TimeoutExpired", "message": str(exc), "cmd": encode(exc.cmd),
                "timeout": exc.timeout, "output": encode(exc.output), "stderr": encode(exc.stderr)}}
        except IntentError as exc:
            return {"callback_result": frame["id"], "ok": False,
                    "error": {"type": "IntentError", **exc.detail}}
        # AssertionError and unexpected exceptions deliberately propagate immediately.

    def call(self, module, function, args=(), kwargs=None):
        kwargs = kwargs or {}
        direct = module + "." + function
        callbacks = {name: self._hook(name) for name, original in self.hook_defaults.items()
                     if self._hook(name) is not original and name != direct}
        request = {"module": module, "function": function, "args": encode(args),
                   "kwargs": encode(kwargs), "callbacks": sorted(callbacks)}
        self.operations.append(direct)
        self.requests.append({"operation": direct, "callbacks": sorted(callbacks)})
        with tempfile.TemporaryFile(mode="w+t", encoding="utf-8") as errors:
            process = subprocess.Popen([str(self.binary), "__rpc"], cwd=self.root,
                                       stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                       stderr=errors, text=True, encoding="utf-8")
            expired = threading.Event()
            def expire():
                expired.set()
                process.kill()
            timer = threading.Timer(self.timeout, expire)
            timer.start()
            try:
                self._write(process.stdin, request)
                final = None
                for line in process.stdout:
                    try:
                        frame = json.loads(line)
                    except ValueError as exc:
                        raise TransportError("Native RPC wrote invalid JSON: " + line[:200]) from exc
                    if not isinstance(frame, dict):
                        raise TransportError("Native RPC frame must be an object")
                    if "callback" in frame:
                        self._write(process.stdin, self._callback(frame, callbacks))
                    else:
                        final = frame
                        break
                process.stdin.close()
                tail = process.stdout.read()
                status = process.wait()
                errors.seek(0)
                diagnostic = errors.read()
                if expired.is_set():
                    raise TransportError("Native RPC exceeded the conformance timeout: " + direct)
                if status != 0 or final is None or tail.strip():
                    raise TransportError(f"Native RPC failed ({status}), extra output={tail[:120]!r}: {diagnostic[:500]}")
                if final.get("ok") is False:
                    error = final.get("error", {})
                    if not {"code", "message"} <= error.keys():
                        raise TransportError("Malformed native service error")
                    raise IntentError(error["code"], error["message"], error.get("source"))
                if final.get("ok") is not True or "result" not in final:
                    raise TransportError("Malformed native RPC result")
                self._updates(direct, args, kwargs, decode(final.get("updates", {})))
                if final.get("stdout"):
                    sys.stdout.write(final["stdout"])
                if final.get("stderr"):
                    sys.stderr.write(final["stderr"])
                return self._restore(direct, decode(final["result"]))
            finally:
                timer.cancel()
                if process.poll() is None:
                    process.kill()
                process.wait()
                if not process.stdin.closed:
                    process.stdin.close()
                process.stdout.close()

    @staticmethod
    def _updates(direct, args, kwargs, updates):
        if direct != "allium.normalize_ast":
            if updates:
                raise TransportError("Unexpected mutation in RPC result: " + direct)
            return
        destination = args[1] if len(args) > 1 else kwargs.get("spans")
        if destination is None:
            if updates:
                raise TransportError("normalize_ast returned an update without a supplied spans dictionary")
            return
        source = updates.get("args", {}).get("1") if len(args) > 1 else updates.get("kwargs", {}).get("spans")
        if not isinstance(destination, dict) or not isinstance(source, dict):
            raise TransportError("normalize_ast must return its spans mutation")
        destination.clear()
        destination.update(source)

    @staticmethod
    def _restore(direct, result):
        if direct in ("allium.tool", "workflow.runtime"):
            if not isinstance(result, list) or len(result) != 2:
                raise TransportError("Expected a path/metadata pair from " + direct)
            return Path(result[0]), result[1]
        if direct == "git_registry.config_path":
            return Path(result)
        if direct == "git_registry.git" and not isinstance(result, bytes):
            raise TransportError("git_registry.git must return tagged bytes")
        if direct == "allium.run":
            return subprocess.CompletedProcess(**result)
        return result

    def cli(self, case, *args, code=0):
        command = [str(self.binary), *map(str, args)]
        self.cli_events.append(list(map(str, args)))
        process = subprocess.Popen(command, cwd=self.root,
                                   env={**os.environ, "INTENT_ALLIUM": str(case.binary)},
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   text=True, encoding="utf-8")
        try:
            stdout, stderr = process.communicate(timeout=self.timeout)
        except BaseException:
            process.kill()
            process.communicate()
            raise
        result = subprocess.CompletedProcess(command, process.returncode, stdout, stderr)
        case.assertEqual(result.returncode, code, result.stderr + result.stdout[:1000])
        return result

    def bind_cli_helpers(self, fixture, allium_case):
        facade = self
        def cli(case, *args, code=0):
            return facade.cli(case, *args, code=code)
        fixture.cli = cli
        allium_case.cli = cli
