# Question classification and projection

Allium owns question classification. The harness must preserve that judgment and
its provenance rather than infer it from question wording or weaken an execution
gate to produce a complete projection.

## What the pinned upstream provides

[Driving the loop §5](../vendor/allium/skills/allium/references/driving-the-loop.md)
defines a question as blocking when the next unit of work depends on its answer;
peripheral questions can be parked. Its routing table explicitly requires the
host to classify nonempty phase question lists. The same document defines a tick
as an iteration and calls for a trace entry after its phases.

The [phase schemas](../vendor/allium/skills/allium/references/schemas/)
carry `open_questions` as strings. Descriptions sometimes call these questions
“parked”, but they contain no per-question disposition, scope, or deciding actor.
That wording is insufficient to override the loop's classification step.
The [native trace schema](../vendor/allium/skills/allium/references/schemas/trace-entry.schema.json)
provides aggregate `open_questions.blocking` and `open_questions.parked` counts.
The [ledger schema](../vendor/allium/skills/allium/references/schemas/ledger.schema.json)
describes its question list as parked, non-blocking questions.

## Current harness behavior

The existing phase admission API validates and retains actual phase results.
Projection preserves their question strings and remains incomplete when their
classification is unknown. Its diagnostic points to Allium's classification
step. A question prefixed with “parked” does not become a recorded disposition.
No new daily command, phase schema, or semantic classifier is introduced.

Native trace counts are useful upstream output, but cannot establish *which*
questions were classified, for which selected work, or whether a blocking question
was silently downgraded. This investigation therefore does not import aggregate
counts as authority. Nor does it treat standalone test logs as retained core
observations. A complete projection would still not grant adoption.

## Reuse boundary for a future admission change

Reuse the native trace for the host's per-tick reported counts, tied to its exact
run, tick, subject, target and source revision. Retain the original artifact and
submitted provenance. Before using those counts in a complete projection, require
an inspectable association to the exact current question set and the host's
classification rationale; reject missing, stale, conflicting or mismatched scope.
Seek that association from Allium's loop artifacts or an upstream extension first.
An independent witness must still check that no blocking question was silently
parked. These are requirements for a future change, not capabilities claimed here.

This boundary follows the [Allium-first design rule](../design/ALLIUM_FIRST.md).
It addresses the Datalevin trial's missing classification without inventing a
second question resolver or assuming that every string means non-blocking.
