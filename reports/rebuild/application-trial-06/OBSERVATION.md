# Attempt 6: final delivery setup reused an authority-wide attempt ID

This attempt used unchanged reviewed runner `8e7560487ac21cacb5156cce00bce349fe7f2bdd256fd26695a47ba1a728cf04`
and binary `d2da6014f8757630c8f82b6832c35ce729e67b4488c464594b5988f0820df21a`.
The binary remained unchanged. Currency, decision, supported finding resolution,
actual host interruption/resume, and the requirement-change rejection all passed.
The required third continuation was rejected without a third host capture.

The final delivery setup then tried to launch attempt `first` for work `delivery`,
after the earlier work `interrupted` had already consumed that attempt ID. Public
invocation 80 returned structured exit 2, `invalid_codex_host`, explaining that
attempt IDs must be unique in the authority. This follows the retained
`LaunchWork` and `ResumeWork` source precondition
`fresh_attempt_id(attempt_id, authority)` and the existing duplicate-attempt
controls. It is a fixture namespace collision, not an adoption result or a product
failure.

A narrow fixture amendment names the final attempt `delivery-first`. The handoff
and completion helpers already select that work's current attempt, so no explicit
references or assertions need changing. This attempt remains failed, with all
80 command receipts, exact bodies, source pins, and disposable archive retained.
No final adoption or task completion success is claimed here.
