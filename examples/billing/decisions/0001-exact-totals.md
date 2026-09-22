# 0001: Keep exact totals at the behavioral boundary

Status: documented prototype decision

## Context

The same collection-total behavior has Python and JavaScript representations. Large amounts
and decimal fractions can expose representation differences.

## Decision

Keep the contract in [Total](../specs/arithmetic/totals.allium#arithmetic.total) and
[TotalValues](../specs/arithmetic/totals.allium#arithmetic.sum). Implementations choose their
arithmetic representation and test the same declared obligations.

## Consequences

Targets need explicit decimal handling and reviewed tests. Internal representations can
differ. This rationale adds no behavioral clause and grants no adoption authority.
