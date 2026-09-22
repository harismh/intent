# Billing

Owns the [Invoice lifecycle](invoices.allium#billing.invoice), [creation](invoices.allium#billing.create),
[issuance](invoices.allium#billing.issue), and [Billing surface](invoices.allium#billing.surface).

Invoice means the issued customer billing record in this context. The [Money value](../shared/money.allium#money.value)
is imported explicitly. Additional domain contexts may use different invoice models; do not
merge them by name. Keep errors, invariants and external triggers with this lifecycle.
