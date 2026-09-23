# Finding the behavioral authority

Allium modules own behavior. `authority.json` is a checked navigation map, not a
second specification, an implementation receipt, or a completeness certificate.
The behavioral owner is `CanonicalAuthorityAndTrial.ExplicitBehaviorOwnership`
in `specs/harness/rebuild/core.allium`. This document defines its transport.

`intent advanced authority --root DIR` reads the map and reports currentness. Adding
`--check` returns exit 1 for drift and exit 0 when current. Malformed input may
return exit 2 with a JSON diagnostic. The command never writes or repairs files.

The map has exactly these fields:

```json
{
  "schema": "intent-authority/1",
  "behaviors": [{"path":"specs/service.allium", "scope":"service"}],
  "interfaces": [{"path":"INTERFACE.md", "owner":"specs/service.allium"}],
  "generated": [{"path":"SPEC.md", "source":"specs/service.allium"}]
}
```

Paths are relative to the chosen root. They cannot escape it, address `.git`, or
traverse symlinks. Each listed source/interface/generated path must be a regular
file. Behavior paths and their scope names are unique; interface paths and
generated paths are each unique. An interface owner or generation source must
be a listed behavioral source. A generated document may also be an interface
of that same source. A behavioral source cannot also be a generated document.
Duplicate entries are rejected even if byte-identical. Missing paths and invalid
ownership appear as diagnostics rather than invented source support.

For each generated document, the exact expected UTF-8 bytes are:

1. `<!-- Generated from SOURCE; edit the Allium source. -->` plus two newlines.
2. For every source line whose leading whitespace is followed by `-- | `, the
   remaining text, in source order, joined by newlines, with one trailing newline.

At least one projection line is required. The marker is a regular Allium comment:
its space after `--` preserves the official parser's annotation-body semantics.
Allium parsing/checking remains owned by the pinned official tools. This command
checks authority and projection integrity, not the truth of an invariant.

The report is `intent-authority-report/1` with `status` equal to `current` or
`drift`, the `behaviors`, `interfaces`, and `generated` inventories, and a
`diagnostics` array. Each diagnostic identifies the affected path and reason.
No-check inventory returns exit 0 even when reporting drift; structural failures
still reject explicitly. All authored/generated inputs remain unchanged.
