"""Bounded expression evaluator and language-neutral implementation adapters."""
import copy
import hashlib
import json
import re
import shutil
import subprocess
from decimal import Decimal, localcontext
from pathlib import Path
from .graph import decimal_text, digest
from .syntax import IntentError


NUMBER = re.compile(r"-?\d+(?:\.\d+)?\Z")


def encode(value):
    if isinstance(value, Decimal):
        return {"$decimal": decimal_text(value)}
    if isinstance(value, list):
        return [encode(x) for x in value]
    if isinstance(value, dict):
        return {k: encode(v) for k, v in value.items()}
    return value


def decode(value):
    if value is None or isinstance(value, (str, bool)):
        return value
    if isinstance(value, (int, float)):
        raise IntentError("protocol_error", "Raw JSON numbers are forbidden; use $decimal")
    if isinstance(value, list):
        return [decode(x) for x in value]
    if isinstance(value, dict):
        if "$decimal" in value:
            number = value["$decimal"]
            if set(value) != {"$decimal"} or not isinstance(number, str) or not NUMBER.fullmatch(number):
                raise IntentError("protocol_error", "Invalid decimal tag")
            return Decimal(number)
        return {k: decode(v) for k, v in value.items()}
    raise IntentError("protocol_error", "Unsupported JSON value")


def exact_add(left, right):
    if not isinstance(left, Decimal) or not isinstance(right, Decimal):
        raise IntentError("evaluation_error", "Arithmetic requires Decimal operands")
    with localcontext() as context:
        context.prec = max(1, max(left.adjusted(), right.adjusted()) - min(left.as_tuple().exponent, right.as_tuple().exponent) + 3)
        return left + right


def equal(left, right):
    if type(left) is not type(right):
        return False
    if isinstance(left, dict):
        return left.keys() == right.keys() and all(equal(left[k], right[k]) for k in left)
    if isinstance(left, list):
        return len(left) == len(right) and all(equal(a, b) for a, b in zip(left, right))
    return left == right


def boolean(value):
    if not isinstance(value, bool):
        raise IntentError("evaluation_error", "Predicate must return Boolean")
    return value


def verifier_hash():
    return digest({p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(Path(__file__).parent.glob("*.py"))})


def load_manifest(path, graph):
    path = Path(path).resolve()
    data = json.loads(path.read_text())
    if not isinstance(data, dict) or data.get("protocol") != "intent-json/1" or not isinstance(data.get("targets"), list) or not data["targets"]:
        raise IntentError("invalid_manifest", "Expected intent-json/1 and a nonempty targets array")
    nodes, result, identities = {n["id"]: n for n in graph["nodes"]}, [], set()
    for original in data["targets"]:
        target = copy.deepcopy(original)
        if not isinstance(target, dict):
            raise IntentError("invalid_manifest", "Target must be an object")
        identity = target.get("id")
        if not isinstance(identity, str) or not identity or identity in identities:
            raise IntentError("invalid_manifest", "Target IDs must be unique nonempty strings")
        identities.add(identity)
        for key in ("command", "artifacts"):
            if not isinstance(target.get(key), list) or not target[key] or not all(isinstance(x, str) and x for x in target[key]):
                raise IntentError("invalid_manifest", f"{key} must be a nonempty string array")
        bindings = target.get("bindings")
        if not isinstance(bindings, dict) or not all(isinstance(k, str) and isinstance(v, str) and v for k, v in bindings.items()):
            raise IntentError("invalid_manifest", "bindings must map intent IDs to operation strings")
        for identity in bindings:
            if identity not in nodes or nodes[identity]["kind"] not in ("capability", "action"):
                raise IntentError("invalid_manifest", f"Binding refers to unknown operation {identity}")
        artifacts, missing = {}, []
        for name in target["artifacts"]:
            file = path.parent / name
            if not file.is_file():
                missing.append(name)
                artifacts[name] = None
            else:
                artifacts[name] = hashlib.sha256(file.read_bytes()).hexdigest()
        target["fingerprint"] = digest({"command": target["command"], "bindings": bindings, "artifacts": artifacts, "protocol": data["protocol"]})
        target["missing_artifacts"] = missing
        target["cwd"] = str(path.parent)
        result.append(target)
    return result


def runtime_identity(target):
    executable = target["command"][0]
    resolved = str((Path(target["cwd"]) / executable).resolve()) if "/" in executable else shutil.which(executable)
    try:
        out = subprocess.run([executable, "--version"], cwd=target["cwd"], capture_output=True, text=True, timeout=5)
        version = (out.stdout or out.stderr).strip()[:1000]
    except (OSError, subprocess.TimeoutExpired) as exc:
        version = str(exc)
    return {"executable": resolved, "version": version}


class Runner:
    def __init__(self, graph, target):
        self.nodes = {n["id"]: n for n in graph["nodes"]}
        self.target = target
        self.stack = []
        self.calls = []

    def validate(self, value, typ, location, code):
        if value is None and typ.get("optional"):
            return
        name = typ["name"]
        valid = {"Decimal": isinstance(value, Decimal), "String": isinstance(value, str), "Boolean": isinstance(value, bool)}
        if name in valid:
            if not valid[name]:
                raise IntentError(code, f"{location} must be {name}")
            return
        if name == "List":
            if not isinstance(value, list):
                raise IntentError(code, f"{location} must be a list")
            for index, item in enumerate(value):
                self.validate(item, typ["item"], f"{location}[{index}]", code)
            return
        entity = self.nodes.get(name)
        if not entity or entity["kind"] != "entity":
            raise IntentError("unknown_type", "Unknown type " + name)
        if not isinstance(value, dict):
            raise IntentError(code, f"{location} must be a {entity['name']} record")
        fields = {x["name"]: x["linked_type"] for x in entity["fields"]}
        extras = value.keys() - fields.keys()
        if extras:
            raise IntentError(code, f"Unexpected fields at {location}: {sorted(extras)}")
        for key, field_type in fields.items():
            if key not in value and not field_type.get("optional"):
                raise IntentError(code, f"Missing required field {location}.{key}")
            self.validate(value.get(key), field_type, f"{location}.{key}", code)

    def adapter(self, identity, inputs):
        operation = self.target["bindings"].get(identity)
        if not operation:
            raise IntentError("unbound", f"{identity} has no {self.target['id']} binding")
        if self.target["missing_artifacts"]:
            raise IntentError("unbound", "Missing artifacts: " + ", ".join(self.target["missing_artifacts"]))
        payload = {"protocol": "intent-json/1", "operation": operation, "inputs": encode(inputs)}
        self.calls.append({"intent_id": identity, "operation": operation})
        try:
            completed = subprocess.run(self.target["command"], input=json.dumps(payload), cwd=self.target["cwd"], capture_output=True, text=True, timeout=5)
        except subprocess.TimeoutExpired as exc:
            raise IntentError("timeout", "Adapter exceeded 5 seconds") from exc
        except OSError as exc:
            raise IntentError("adapter_error", str(exc)) from exc
        if completed.returncode:
            raise IntentError("adapter_error", f"Adapter exited {completed.returncode}: {completed.stderr[:2000]}")
        try:
            response = json.loads(completed.stdout)
        except ValueError as exc:
            raise IntentError("protocol_error", "Adapter stdout was not one JSON response") from exc
        if not isinstance(response, dict) or not isinstance(response.get("ok"), bool):
            raise IntentError("protocol_error", "Response must contain Boolean ok")
        if not response["ok"]:
            raise IntentError("adapter_error", str(response.get("error", "Unspecified adapter error")))
        if "value" not in response:
            raise IntentError("protocol_error", "Successful response omitted value")
        return decode(response["value"])

    def invoke(self, identity, inputs):
        node = self.nodes[identity]
        if node["meaning"] != "resolved":
            raise IntentError("unresolved", f"{identity} has {node['meaning']} meaning", node["source"])
        if identity in self.stack:
            raise IntentError("derived_cycle", "Recursive invocation " + identity)
        if node["kind"] == "derive":
            expected = {node["owner_name"]: {"name": node["owner"], "optional": False}}
        else:
            expected = {x["name"]: x["linked_type"] for x in node["inputs"]}
        if inputs.keys() != expected.keys():
            raise IntentError("invalid_input", f"{identity} expects inputs {sorted(expected)}, received {sorted(inputs)}", node["source"])
        for key, typ in expected.items():
            self.validate(inputs[key], typ, key, "invalid_input")
        self.stack.append(identity)
        try:
            for condition in node["requires"]:
                if not boolean(self.evaluate(condition, inputs)):
                    raise IntentError("precondition_not_met", f"Precondition of {identity} is false", condition["source"])
            result = self.evaluate(node["expression"], inputs) if node["kind"] == "derive" else self.adapter(identity, inputs)
            self.validate(result, node["linked_returns"], "result", "return_type")
            after = {**inputs, "result": result}
            for condition in node["ensures"]:
                if not boolean(self.evaluate(condition, after)):
                    error = IntentError("postcondition_failed", f"Postcondition of {identity} is false", condition["source"])
                    error.actual = result
                    raise error
            return result
        finally:
            self.stack.pop()

    def navigate(self, value, expr):
        if isinstance(value, list):
            if expr["field"] == "count":
                return Decimal(len(value))
            return [self.navigate(x, expr) for x in value]
        if expr.get("derived"):
            node = self.nodes[expr["derived"]]
            return self.invoke(node["id"], {node["owner_name"]: value})
        if not isinstance(value, dict):
            raise IntentError("evaluation_error", f"Cannot navigate {expr['field']} on a non-record", expr["source"])
        return value.get(expr["field"])

    def evaluate(self, expr, scope):
        kind = expr["kind"]
        if kind == "decimal":
            return Decimal(expr["value"])
        if kind == "literal":
            return expr["value"]
        if kind == "list":
            return [self.evaluate(x, scope) for x in expr["items"]]
        if kind == "object":
            return {k: self.evaluate(v, scope) for k, v in expr["items"]}
        if kind == "ref":
            if expr["name"] not in scope:
                raise IntentError("unknown_reference", "Unknown input " + expr["name"])
            return scope[expr["name"]]
        if kind == "get":
            return self.navigate(self.evaluate(expr["value"], scope), expr)
        if kind == "call":
            if "target" not in expr:
                raise IntentError("unresolved", "Call has no accepted meaning", expr["source"])
            target = self.nodes[expr["target"]]
            args = [self.evaluate(x, scope) for x in expr["args"]]
            return self.invoke(target["id"], {entry["name"]: value for entry, value in zip(target["inputs"], args)})
        if kind == "unary":
            value = self.evaluate(expr["value"], scope)
            if expr["op"] == "NOT":
                return not boolean(value)
            if not isinstance(value, Decimal):
                raise IntentError("evaluation_error", "Unary minus requires Decimal")
            return value.copy_negate()
        left, op = self.evaluate(expr["left"], scope), expr["op"]
        if op == "AND":
            return boolean(left) and boolean(self.evaluate(expr["right"], scope))
        if op == "OR":
            return boolean(left) or boolean(self.evaluate(expr["right"], scope))
        right = self.evaluate(expr["right"], scope)
        if op in ("+", "-"):
            if not isinstance(right, Decimal):
                raise IntentError("evaluation_error", "Arithmetic requires Decimal")
            return exact_add(left, right if op == "+" else right.copy_negate())
        if op == "=":
            return equal(left, right)
        if op == "!=":
            return not equal(left, right)
        if type(left) is not type(right) or not isinstance(left, (Decimal, str)):
            raise IntentError("evaluation_error", "Ordering requires two decimals or two strings")
        return {"<": lambda: left < right, "<=": lambda: left <= right, ">": lambda: left > right, ">=": lambda: left >= right}[op]()
