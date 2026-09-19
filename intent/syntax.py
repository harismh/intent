"""Deterministic lexer and recursive-descent parser. No host-language eval."""
import json
import re
from pathlib import Path


class IntentError(Exception):
    def __init__(self, code, message, source=None):
        super().__init__(message)
        self.detail = {"code": code, "message": message, "source": source}


TOKEN = re.compile(
    r'(?P<SPACE>[ \t\r]+)|(?P<COMMENT>\#[^\n]*)|(?P<NL>\n)|'
    r'(?P<STRING>"(?:[^"\\\n]|\\[^\n])*")|'
    r'(?P<NUMBER>\d+(?:\.\d+)?)|(?P<NAME>[A-Za-z_][A-Za-z_0-9]*)|'
    r'(?P<OP>!=|<=|>=|[=<>+\-.,:{}()\[\]?])'
)


def lex(text, path):
    tokens, pos, line, column = [], 0, 1, 1
    while pos < len(text):
        match = TOKEN.match(text, pos)
        at = {"file": str(path), "line": line, "column": column}
        if not match:
            raise IntentError("syntax_error", f"Unexpected character {text[pos]!r}", at)
        kind, raw = match.lastgroup, match.group()
        if kind not in ("SPACE", "COMMENT"):
            tokens.append({"kind": kind, "text": raw, "source": at})
        if kind == "NL":
            line, column = line + 1, 1
        else:
            column += len(raw)
        pos = match.end()
    tokens.append({"kind": "EOF", "text": "", "source": {"file": str(path), "line": line, "column": column}})
    return tokens


class Parser:
    def __init__(self, text, path):
        self.path = str(Path(path).resolve())
        self.tokens = lex(text, self.path)
        self.i = 0

    @property
    def token(self):
        return self.tokens[self.i]

    def take(self, value=None, kind=None):
        tok = self.token
        if (value is not None and tok["text"] != value) or (kind is not None and tok["kind"] != kind):
            self.error(f"Expected {value or kind}, found {tok['text']!r}")
        self.i += 1
        return tok

    def accept(self, value):
        if self.token["text"] == value:
            return self.take()
        return None

    def error(self, message):
        raise IntentError("syntax_error", message, self.token["source"])

    def endline(self):
        if self.token["kind"] not in ("NL", "EOF"):
            self.error("Expected end of line")
        self.blanks()

    def blanks(self):
        while self.token["kind"] == "NL":
            self.i += 1

    def name(self):
        return self.take(kind="NAME")["text"]

    def qualified(self):
        parts = [self.name()]
        while self.accept("."):
            parts.append(self.name())
        return ".".join(parts)

    def string(self):
        tok = self.take(kind="STRING")
        try:
            return json.loads(tok["text"])
        except ValueError as exc:
            raise IntentError("syntax_error", str(exc), tok["source"]) from exc

    def type(self):
        name = self.qualified()
        out = {"name": name}
        if self.accept("<"):
            if name != "List":
                self.error("Only List<T> accepts a type argument")
            out["item"] = self.type()
            self.take(">")
        elif name == "List":
            self.error("List requires an element type")
        out["optional"] = bool(self.accept("?"))
        return out

    def expression(self, min_precedence=0):
        tok = self.token
        raw = tok["text"]
        if raw in ("NOT", "-"):
            self.take()
            left = {"kind": "unary", "op": raw, "value": self.expression(3 if raw == "NOT" else 6), "source": tok["source"]}
        elif raw == "(":
            self.take()
            left = self.expression()
            self.take(")")
        elif raw in ("[", "{"):
            self.take()
            items, keys = [], set()
            closer = "]" if raw == "[" else "}"
            if self.token["text"] != closer:
                while True:
                    if raw == "{":
                        key = self.name()
                        if key in keys or key == "$decimal":
                            self.error("Duplicate or reserved object field")
                        keys.add(key)
                        self.take(":")
                        items.append([key, self.expression()])
                    else:
                        items.append(self.expression())
                    if not self.accept(","):
                        break
            self.take(closer)
            left = {"kind": "list" if raw == "[" else "object", "items": items, "source": tok["source"]}
        elif tok["kind"] == "NUMBER":
            self.take()
            left = {"kind": "decimal", "value": raw, "source": tok["source"]}
        elif tok["kind"] == "STRING":
            left = {"kind": "literal", "value": self.string(), "source": tok["source"]}
        elif raw in ("TRUE", "FALSE", "NULL"):
            self.take()
            left = {"kind": "literal", "value": {"TRUE": True, "FALSE": False, "NULL": None}[raw], "source": tok["source"]}
        elif tok["kind"] == "NAME":
            left = {"kind": "ref", "name": self.name(), "source": tok["source"]}
        else:
            self.error("Expected an expression")
        while True:
            if self.accept("."):
                left = {"kind": "get", "value": left, "field": self.name(), "source": tok["source"]}
            elif self.accept("("):
                args = []
                if self.token["text"] != ")":
                    while True:
                        args.append(self.expression())
                        if not self.accept(","):
                            break
                self.take(")")
                left = {"kind": "call", "callee": left, "args": args, "source": tok["source"]}
            else:
                break
        precedence = {"OR": 1, "AND": 2, "=": 3, "!=": 3, "<": 3, "<=": 3, ">": 3, ">=": 3, "+": 4, "-": 4}
        compared = False
        while self.token["text"] in precedence and precedence[self.token["text"]] >= min_precedence:
            op = self.take()["text"]
            level = precedence[op]
            if level == 3:
                if compared:
                    self.error("Comparisons cannot be chained")
                compared = True
            right = self.expression(level + 1)
            left = {"kind": "binary", "op": op, "left": left, "right": right, "source": tok["source"]}
        return left

    def document(self):
        self.blanks()
        self.take("INTENT")
        version = self.take(kind="NUMBER")
        if version["text"] != "0.1":
            raise IntentError("unsupported_version", "Supported version is 0.1", version["source"])
        self.endline()
        self.take("DOMAIN")
        domain = self.name()
        self.endline()
        imports, aliases, declarations = [], [], []
        while self.token["kind"] != "EOF":
            start = self.take(kind="NAME")
            keyword = start["text"]
            if keyword == "IMPORT":
                path = self.string()
                self.take("AS")
                imports.append({"path": path, "name": self.name(), "source": start["source"]})
            elif keyword == "ALIAS":
                name = self.name()
                self.take("=")
                aliases.append({"name": name, "target": self.qualified(), "source": start["source"]})
            elif keyword in ("ENTITY", "CAPABILITY", "DERIVE", "ACTION", "SCENARIO"):
                name = self.string() if keyword == "SCENARIO" else self.qualified()
                if keyword not in ("DERIVE", "SCENARIO") and "." in name:
                    self.error("Only derived properties use dotted declaration names")
                self.take("ID")
                identity = self.string()
                if not identity:
                    self.error("ID must not be empty")
                revision = "1"
                if self.accept("REVISION"):
                    revision = self.take(kind="NUMBER")["text"]
                    if not revision.isdigit() or int(revision) < 1:
                        self.error("REVISION must be a positive integer")
                self.endline()
                decl = {"kind": keyword.lower(), "id": identity, "name": name, "revision": int(revision), "source": start["source"], "document": self.path,
                        "inputs": [], "fields": [], "requires": [], "ensures": [], "expects": [], "givens": {}, "questions": []}
                seen = set()
                allowed = {
                    "ENTITY": {"FIELD", "QUESTION"},
                    "CAPABILITY": {"INPUT", "RETURNS", "MEANING", "REQUIRES", "ENSURES", "QUESTION"},
                    "ACTION": {"INPUT", "RETURNS", "MEANING", "REQUIRES", "ENSURES", "QUESTION"},
                    "DERIVE": {"RETURNS", "AS", "MEANING", "QUESTION"},
                    "SCENARIO": {"FOR", "GIVEN", "EXPECT"},
                }[keyword]
                while self.token["text"] != "END":
                    clause = self.take(kind="NAME")["text"]
                    if clause not in allowed:
                        self.error(f"Clause {clause} is not valid in {keyword}")
                    if clause in ("RETURNS", "AS", "FOR", "MEANING"):
                        if clause in seen:
                            self.error(f"Duplicate {clause}")
                        seen.add(clause)
                    if clause in ("INPUT", "FIELD"):
                        key = self.name()
                        group = "inputs" if clause == "INPUT" else "fields"
                        if key == "result" and group == "inputs":
                            self.error("result is reserved")
                        if any(x["name"] == key for x in decl[group]):
                            self.error(f"Duplicate {clause} {key}")
                        self.take(":")
                        decl[group].append({"name": key, "type": self.type()})
                    elif clause == "RETURNS":
                        decl["returns"] = self.type()
                    elif clause in ("MEANING", "QUESTION"):
                        value = self.string()
                        if clause == "QUESTION":
                            decl["questions"].append(value)
                        else:
                            decl["meaning_text"] = value
                    elif clause == "FOR":
                        decl["for"] = self.qualified()
                    elif clause == "GIVEN":
                        key = self.name()
                        if key in decl["givens"]:
                            self.error(f"Duplicate GIVEN {key}")
                        self.take("=")
                        value = self.expression()
                        if not is_literal(value):
                            self.error("GIVEN accepts literal values only")
                        decl["givens"][key] = value
                    else:
                        value = self.expression()
                        key = {"AS": "expression", "REQUIRES": "requires", "ENSURES": "ensures", "EXPECT": "expects"}[clause]
                        if clause == "AS":
                            decl[key] = value
                        else:
                            decl[key].append(value)
                    self.endline()
                self.take("END")
                required = {"CAPABILITY": {"RETURNS"}, "ACTION": {"RETURNS"}, "DERIVE": {"RETURNS", "AS"}, "SCENARIO": {"FOR"}, "ENTITY": set()}[keyword]
                if not required <= seen or (keyword == "SCENARIO" and not decl["expects"]):
                    self.error(f"Missing required clauses in {keyword}")
                declarations.append(decl)
            else:
                self.error(f"Unknown statement {keyword}")
            self.endline()
        return {"path": self.path, "version": "0.1", "domain": domain, "imports": imports, "aliases": aliases, "declarations": declarations, "tokens": self.tokens}


def is_literal(expr):
    if expr["kind"] in ("literal", "decimal"):
        return True
    if expr["kind"] == "unary":
        return expr["op"] == "-" and expr["value"]["kind"] == "decimal"
    if expr["kind"] == "list":
        return all(is_literal(x) for x in expr["items"])
    if expr["kind"] == "object":
        return all(is_literal(x[1]) for x in expr["items"])
    return False


def parse(path):
    path = Path(path).resolve()
    return Parser(path.read_text(encoding="utf-8"), path).document()
