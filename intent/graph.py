"""Semantic linking, identity, dependency closure, and change impact."""
import hashlib
import json
from decimal import Decimal
from pathlib import Path
from .syntax import IntentError, parse


def decimal_text(value):
    text = format(Decimal(value), "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if Decimal(text) == 0 else text


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()).hexdigest()


def qualified_expr(expr):
    if expr["kind"] == "ref":
        return expr["name"]
    if expr["kind"] == "get":
        base = qualified_expr(expr["value"])
        return base + "." + expr["field"] if base else None
    return None


def canonical(expr):
    kind = expr["kind"]
    if kind == "decimal":
        return {"decimal": decimal_text(expr["value"])}
    if kind == "literal":
        return {"literal": expr["value"]}
    if kind == "ref":
        return {"ref": expr.get("canonical_name", expr["name"])}
    if kind == "get":
        return {"get": expr.get("derived", expr["field"]), "value": canonical(expr["value"])}
    if kind == "call":
        return {"call": expr.get("target", qualified_expr(expr["callee"])), "args": [canonical(x) for x in expr["args"]]}
    if kind == "list":
        return {"list": [canonical(x) for x in expr["items"]]}
    if kind == "object":
        return {"object": {k: canonical(v) for k, v in expr["items"]}}
    if kind == "unary":
        return {"op": expr["op"], "value": canonical(expr["value"])}
    return {"op": expr["op"], "left": canonical(expr["left"]), "right": canonical(expr["right"])}


class Linker:
    def __init__(self):
        self.docs, self.nodes, self.symbols, self.aliases, self.imports = {}, {}, {}, {}, {}
        self.diagnostics, self.occurrences, self.edges = [], [], []
        self.properties = {}

    def load(self, path, stack=(), origin=None):
        path = str(Path(path).resolve())
        if path in stack:
            raise IntentError("import_cycle", "Import cycle: " + " -> ".join((*stack, path)), origin)
        if path in self.docs:
            return
        doc = parse(path)
        self.docs[path] = doc
        for imp in doc["imports"]:
            if "://" in imp["path"]:
                raise IntentError("syntax_error", "Only local imports are supported", imp["source"])
            imp["resolved"] = str((Path(path).parent / imp["path"]).resolve())
            self.load(imp["resolved"], (*stack, path), imp["source"])

    def issue(self, node, code, message, source=None, conflicting=False):
        item = {"code": code, "message": message, "source": source or node["source"], "intent_id": node["id"], "severity": "conflicting" if conflicting else "unresolved"}
        if item not in self.diagnostics:
            self.diagnostics.append(item)
            node["diagnostics"].append(item)

    def dep(self, node, identity, relation):
        if identity not in node["dependencies"]:
            node["dependencies"].append(identity)
        edge = {"from": node["id"], "to": identity, "relation": relation}
        if edge not in self.edges:
            self.edges.append(edge)

    def resolve(self, doc, name, seen=()):
        pair = (doc, name)
        if pair in seen:
            raise IntentError("alias_cycle", "Alias cycle involving " + name)
        if name in self.symbols[doc]:
            return self.symbols[doc][name]
        if name in self.aliases[doc]:
            return self.resolve(doc, self.aliases[doc][name]["target"], (*seen, pair))
        first, sep, rest = name.partition(".")
        if sep and first in self.imports[doc]:
            return self.resolve(self.imports[doc][first], rest, (*seen, pair))
        return None

    def resolved(self, node, name, source=None):
        try:
            target = self.resolve(node["document"], name)
        except IntentError as exc:
            self.issue(node, exc.detail["code"], str(exc), source, True)
            return None
        if target is None:
            self.issue(node, "unknown_reference", f"No accepted definition for {name}", source)
        return target

    def type(self, node, value):
        out = {"name": value["name"], "optional": value.get("optional", False)}
        name = value["name"]
        if name == "List":
            out["item"] = self.type(node, value["item"])
        elif name not in ("Decimal", "String", "Boolean"):
            target = self.resolved(node, name)
            if target and self.nodes[target]["kind"] == "entity":
                out["name"] = target
                self.dep(node, target, "typed-by")
            else:
                self.issue(node, "unknown_type", f"Unknown entity type {name}")
        return out

    def field_type(self, node, value, field, expr):
        if not value:
            return None
        if value["name"] == "List":
            if field == "count":
                return {"name": "Decimal", "optional": False}
            item = self.field_type(node, value["item"], field, expr)
            return {"name": "List", "item": item, "optional": False} if item else None
        entity = self.nodes.get(value["name"])
        if entity and entity["kind"] == "entity":
            for entry in entity["fields"]:
                if entry["name"] == field:
                    return entry["linked_type"]
            identity = self.properties.get((entity["id"], field))
            if identity:
                expr["derived"] = identity
                self.dep(node, identity, "derived-from")
                return self.nodes[identity]["linked_returns"]
        self.issue(node, "unknown_field", f"No field {field} on {value['name']}", expr["source"])
        return None

    def expression(self, node, expr, scope):
        kind = expr["kind"]
        if kind == "ref":
            if expr["name"] not in scope:
                self.issue(node, "unknown_reference", f"Unknown input {expr['name']}", expr["source"])
                return None
            typ, canonical_name = scope[expr["name"]]
            expr["canonical_name"] = canonical_name
            return typ
        if kind == "get":
            return self.field_type(node, self.expression(node, expr["value"], scope), expr["field"], expr)
        if kind == "call":
            spelling = qualified_expr(expr["callee"])
            target = self.resolved(node, spelling or "<non-name call>", expr["source"])
            for arg in expr["args"]:
                self.expression(node, arg, scope)
            self.occurrences.append({"kind": "call", "spelling": spelling, "target": target, "intent_id": node["id"], "source": expr["source"]})
            if target:
                called = self.nodes[target]
                expr["target"] = target
                self.dep(node, target, "calls")
                if called["kind"] != "capability":
                    self.issue(node, "illegal_action_call", "Expressions may call capabilities only", expr["source"])
                elif len(expr["args"]) != len(called["inputs"]):
                    self.issue(node, "arity_mismatch", f"{spelling} expects {len(called['inputs'])} arguments", expr["source"])
                return called.get("linked_returns")
            return None
        if kind == "decimal":
            return {"name": "Decimal", "optional": False}
        if kind == "literal":
            value = expr["value"]
            return {"name": "Boolean" if isinstance(value, bool) else "String" if isinstance(value, str) else "Null", "optional": value is None}
        if kind == "list":
            types = [self.expression(node, x, scope) for x in expr["items"]]
            return {"name": "List", "item": types[0] if types else {"name": "Unknown"}, "optional": False}
        if kind == "object":
            for _, value in expr["items"]:
                self.expression(node, value, scope)
            return None
        if kind == "unary":
            return self.expression(node, expr["value"], scope)
        self.expression(node, expr["left"], scope)
        self.expression(node, expr["right"], scope)
        return {"name": "Decimal" if expr["op"] in ("+", "-") else "Boolean", "optional": False}

    def scope(self, node, include_result=True):
        if node["kind"] == "derive":
            scope = {node["owner_name"]: ({"name": node.get("owner", "Unknown"), "optional": False}, "$owner")}
        else:
            scope = {x["name"]: (x["linked_type"], x["name"]) for x in node["inputs"]}
        if include_result and "linked_returns" in node:
            scope["result"] = (node["linked_returns"], "result")
        return scope

    def link(self, roots):
        for root in roots:
            self.load(root)
        for path, doc in sorted(self.docs.items()):
            symbols, aliases, imports = {}, {}, {}
            self.symbols[path], self.aliases[path], self.imports[path] = symbols, aliases, imports
            names = set()
            for item, kind in [(x, "import") for x in doc["imports"]] + [(x, "alias") for x in doc["aliases"]] + [(x, "decl") for x in doc["declarations"] if x["kind"] != "scenario"]:
                name = item["name"]
                if name in names:
                    raise IntentError("name_collision", f"Duplicate local name {name}", item["source"])
                names.add(name)
                if kind == "import":
                    imports[name] = item["resolved"]
                elif kind == "alias":
                    aliases[name] = item
                else:
                    symbols[name] = item["id"]
            for node in doc["declarations"]:
                node.update(dependencies=[], diagnostics=[])
                if node["id"] in self.nodes:
                    self.issue(self.nodes[node["id"]], "duplicate_id", f"Duplicate ID {node['id']}", node["source"], True)
                else:
                    self.nodes[node["id"]] = node
        for path, aliases in self.aliases.items():
            for name, alias in aliases.items():
                try:
                    target = self.resolve(path, name)
                    if target and self.nodes[target]["kind"] not in ("capability", "action"):
                        raise IntentError("name_collision", "Alias target must be an operation", alias["source"])
                    self.occurrences.append({"kind": "alias", "spelling": name, "target": target, "source": alias["source"]})
                    if not target:
                        self.diagnostics.append({"code": "unknown_reference", "message": f"Unresolved alias {name}", "source": alias["source"], "intent_id": None, "severity": "unresolved"})
                except IntentError as exc:
                    self.diagnostics.append({**exc.detail, "source": alias["source"], "intent_id": None, "severity": "conflicting"})
        for node in self.nodes.values():
            for entry in node["inputs"] + node["fields"]:
                entry["linked_type"] = self.type(node, entry["type"])
            if "returns" in node:
                node["linked_returns"] = self.type(node, node["returns"])
            for question in node["questions"]:
                self.issue(node, "open_question", question)
            if node["kind"] == "derive":
                owner, sep, field = node["name"].rpartition(".")
                node["owner_name"] = owner.rsplit(".", 1)[-1]
                target = self.resolved(node, owner)
                if not sep or not target or self.nodes[target]["kind"] != "entity":
                    self.issue(node, "unknown_type", "Derived property requires an entity owner")
                else:
                    node["owner"] = target
                    self.dep(node, target, "property-of")
                    if any(x["name"] == field for x in self.nodes[target]["fields"]):
                        self.issue(node, "name_collision", "Property duplicates an entity field", conflicting=True)
                    key = (target, field)
                    if key in self.properties:
                        self.issue(node, "name_collision", "Derived property already declared", conflicting=True)
                    self.properties[key] = node["id"]
        for node in self.nodes.values():
            kind = node["kind"]
            if kind == "scenario":
                target = self.resolved(node, node["for"])
                if target and self.nodes[target]["kind"] in ("capability", "action", "derive"):
                    node["subject"] = target
                    self.dep(node, target, "exercises")
                    scope = self.scope(self.nodes[target])
                else:
                    self.issue(node, "unknown_reference", "Scenario FOR requires an obligation")
                    scope = {}
                for expr in node["expects"]:
                    self.expression(node, expr, scope)
            else:
                for expr in node["requires"]:
                    self.expression(node, expr, self.scope(node, False))
                for expr in node["ensures"]:
                    self.expression(node, expr, self.scope(node))
                if kind == "derive":
                    self.expression(node, node["expression"], self.scope(node, False))
        # All executable dependency cycles are rejected, including calls in contracts.
        active, done = [], set()
        def visit(identity):
            if identity in active:
                for member in active[active.index(identity):]:
                    self.issue(self.nodes[member], "derived_cycle", "Recursive executable dependency", conflicting=True)
                return
            if identity in done:
                return
            active.append(identity)
            for dep in self.nodes[identity]["dependencies"]:
                if self.nodes[dep]["kind"] in ("derive", "capability", "action"):
                    visit(dep)
            active.pop()
            done.add(identity)
        for identity, node in self.nodes.items():
            if node["kind"] in ("derive", "capability", "action"):
                visit(identity)
        ranks = {"resolved": 0, "unresolved": 1, "conflicting": 2}
        for node in self.nodes.values():
            node["meaning"] = max((x["severity"] for x in node["diagnostics"]), key=ranks.get, default="resolved")
        changed = True
        while changed:
            changed = False
            for node in self.nodes.values():
                state = max([node["meaning"], *(self.nodes[x]["meaning"] for x in node["dependencies"])], key=ranks.get)
                if state != node["meaning"]:
                    node["meaning"], changed = state, True
        scenarios = {}
        for node in self.nodes.values():
            if node["kind"] == "scenario" and node.get("subject"):
                scenarios.setdefault(node["subject"], []).append(node["id"])
        for node in self.nodes.values():
            body = {"id": node["id"], "kind": node["kind"], "revision": node["revision"], "meaning": node.get("meaning_text"), "questions": node["questions"]}
            for group in ("fields", "inputs"):
                values = [{"name": x["name"], "type": x["linked_type"]} for x in node[group]]
                body[group] = sorted(values, key=lambda x: x["name"]) if group == "fields" else values
            body["returns"] = node.get("linked_returns")
            for group in ("requires", "ensures", "expects"):
                body[group] = [canonical(x) for x in node[group]]
            if node["kind"] == "derive":
                body.update(owner=node.get("owner"), expression=canonical(node["expression"]))
            if node["kind"] == "scenario":
                subject = self.nodes.get(node.get("subject"), {})
                body["subject"] = node.get("subject", node["for"])
                body["givens"] = {"$owner" if subject.get("kind") == "derive" and key == subject["owner_name"] else key: canonical(value) for key, value in node["givens"].items()}
            node["own_hash"] = digest(body)
            node["dependencies"].sort()
        for node in self.nodes.values():
            visited, pending = set(), [node["id"]]
            while pending:
                current = pending.pop()
                if current in visited:
                    continue
                visited.add(current)
                pending.extend(self.nodes[current]["dependencies"])
                pending.extend(scenarios.get(current, []))
            node["closure"] = sorted(visited)
            node["closure_hash"] = digest({x: self.nodes[x]["own_hash"] for x in sorted(visited)})
        nodes = sorted(self.nodes.values(), key=lambda x: x["id"])
        return {"schema": "intent-graph/1", "nodes": nodes, "edges": sorted(self.edges, key=lambda x: (x["from"], x["relation"], x["to"])), "occurrences": self.occurrences,
                "diagnostics": self.diagnostics, "documents": sorted(self.docs), "fingerprint": digest({x["id"]: x["own_hash"] for x in nodes})}


def link(roots):
    return Linker().link(roots)


def impact(before, after):
    for graph in (before, after):
        if not isinstance(graph, dict) or graph.get("schema") != "intent-graph/1" or not isinstance(graph.get("nodes"), list):
            raise IntentError("invalid_graph", "Expected an intent-graph/1 snapshot")
        if not all(isinstance(node, dict) and all(isinstance(node.get(key), str) for key in ("id", "own_hash", "closure_hash")) for node in graph["nodes"]):
            raise IntentError("invalid_graph", "Snapshot contains malformed nodes")
    old = {x["id"]: x for x in before["nodes"]}
    new = {x["id"]: x for x in after["nodes"]}
    common = old.keys() & new.keys()
    direct = sorted(x for x in common if old[x]["own_hash"] != new[x]["own_hash"])
    affected = sorted(x for x in common if old[x]["closure_hash"] != new[x]["closure_hash"])
    return {"added": sorted(new.keys() - old.keys()), "removed": sorted(old.keys() - new.keys()), "changed": direct,
            "affected": affected, "unchanged": sorted(common - set(affected))}
