# Runtime reading paths

The current billing journey follows [CreateInvoice](../billing/invoices.allium#billing.create)
then [IssueInvoice](../billing/invoices.allium#billing.issue). The lifecycle and rejection
conditions are defined at those links.

When a journey adds cross-context coordination, author a `.allium` module here with explicit
imports. Include failure and recovery behavior there. Do not copy the imported domain rules.
