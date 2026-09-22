# Specification map

| Context | Owns | Start here |
| --- | --- | --- |
| Billing | Invoice creation and issuance lifecycle | [Invoice](billing/invoices.allium#billing.invoice) |
| Arithmetic | Exact collection totals | [Total](arithmetic/totals.allium#arithmetic.total) |
| Telemetry | Recording metrics | [Metric](telemetry/metrics.allium#telemetry.metric) |
| Shared | Deliberately shared money value | [Money](shared/money.allium#money.value) |

Billing imports the shared Money value. Arithmetic and Telemetry are independent contexts.
These folders express ownership conventions, not a claim that identical names have equal meaning.

Read each lifecycle with its rules and surface. The quality view finds the exact-total invariants
at their canonical declaration. Cross-context journeys belong in a process module when they
introduce coordination behavior; a reading guide can link existing steps without restating them.
[Current journey](processes/README.md). [Decisions](../decisions/README.md).
