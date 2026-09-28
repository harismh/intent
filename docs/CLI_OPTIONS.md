# Generated daily command options

Generated from the same option definitions as the parser and command help.
Regenerate with `cargo run --locked --manifest-path native/Cargo.toml --example cli_reference > docs/CLI_OPTIONS.md`.

## setup

```text
Discover Allium sources and configure a workspace or native target.

Usage: intent setup [options]

Examples:
  intent setup
  intent setup --target native --command RUNNER --arg=--test \
    --artifact src --artifact tests --adapter intent_json

Options:
  New targets require --target, --command, --adapter and --artifact.

  --adapter VALUE
      NAME — intent_json, unittest, cargo or exit_status
  --arg VALUE
      VALUE — repeat in argv order; use --arg=--flag for dash values (repeatable)
  --artifact VALUE
      PATH — declared implementation, test or helper input (repeatable)
  --command VALUE
      PROGRAM — native runner executable
  --json
      One JSON result on stdout; structured errors on stderr
  --manifest VALUE
      FILE — configured implementation targets
  --namespace VALUE
      NAME — explicit workspace identity
  --output FILE
      FILE — also save the complete JSON result
  --project VALUE
      FILE — configured Allium project entry points
  --quiet
      Suppress progress messages; preserve results and errors
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --spec VALUE
      FILE — authored Allium entry; repeat for multiple entries (repeatable)
  --target VALUE
      TARGET — configured native implementation
  --timeout-ms VALUE
      MILLISECONDS — target time limit (default 10000)
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## select

```text
Record an explicit selection of authored behavior.

Usage: intent select [options]

Examples:
  intent select --source SOURCE --by NAME --kind agent --reason TEXT

Options:
  --by VALUE (required)
      NAME — contributor identity; reviewer must differ from test author
  --json
      One JSON result on stdout; structured errors on stderr
  --kind VALUE (required)
      human|agent — actual contributor kind, never impersonated
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --reason VALUE (required)
      TEXT — rationale retained with the action
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --source VALUE (required)
      SOURCE — authored file#selector (or exact linked identity)
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## alternatives

```text
Relate candidate behaviors without selecting a winner.

Usage: intent alternatives [options]

Examples:
  intent alternatives --intent SOURCE --candidate A --candidate B \
    --by NAME --kind agent --reason TEXT

Options:
  --by VALUE (required)
      NAME — contributor identity; reviewer must differ from test author
  --candidate VALUE (required)
      SOURCE — authored file#selector (or exact linked identity) (repeatable)
  --intent VALUE (required)
      SOURCE — authored file#selector (or exact linked identity)
  --json
      One JSON result on stdout; structured errors on stderr
  --kind VALUE (required)
      human|agent — actual contributor kind, never impersonated
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --reason VALUE (required)
      TEXT — rationale retained with the action
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## choose

```text
Record a reviewed interpretation choice.

Usage: intent choose [options]

Examples:
  intent choose --intent SOURCE --candidate SOURCE \
    --by NAME --kind agent --reason TEXT

Options:
  --by VALUE (required)
      NAME — contributor identity; reviewer must differ from test author
  --candidate VALUE (required)
      SOURCE — authored file#selector (or exact linked identity)
  --intent VALUE (required)
      SOURCE — authored file#selector (or exact linked identity)
  --json
      One JSON result on stdout; structured errors on stderr
  --kind VALUE (required)
      human|agent — actual contributor kind, never impersonated
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --reason VALUE (required)
      TEXT — rationale retained with the action
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## tests

```text
Map actual native cases to Allium obligations; this does not approve tests.

Usage: intent tests [options]

Examples:
  intent tests --candidate SOURCE --target TARGET --test FILE \
    --case CASE --covers behavior=CASE --by AUTHOR --kind agent --reason TEXT

Options:
  --by VALUE (required)
      NAME — contributor identity; reviewer must differ from test author
  --candidate VALUE (required)
      SOURCE — authored file#selector (or exact linked identity)
  --case VALUE (required)
      CASE — actual native case identity, not an assertion count (repeatable)
  --covers VALUE
      OBLIGATION=CASE — explicit reviewed coverage mapping (repeatable)
  --helper VALUE
      FILE — actual source to include in the review basis (repeatable)
  --json
      One JSON result on stdout; structured errors on stderr
  --kind VALUE (required)
      human|agent — actual contributor kind, never impersonated
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --reason VALUE (required)
      TEXT — rationale retained with the action
  --reconciliation VALUE
      FILE — exact intent-reconciliation/1 propagation links
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --target VALUE (required)
      TARGET — configured native implementation
  --test VALUE (required)
      FILE — actual source to include in the review basis (repeatable)
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## review

```text
Inspect the exact test basis, then record an independent verdict.

Usage: intent review [options]

Examples:
  intent review --candidate SOURCE --target TARGET --by REVIEWER --kind agent
  intent review --candidate SOURCE --target TARGET --by REVIEWER --kind agent \
    --verdict approved --summary TEXT --expectations TEXT --coverage TEXT \
    --observation TEXT --judgment TEXT

Options:
  --by VALUE (required)
      NAME — contributor identity; reviewer must differ from test author
  --candidate VALUE (required)
      SOURCE — authored file#selector (or exact linked identity)
  --coverage VALUE
      TEXT — explain case adequacy and limits; required for a verdict
  --expectations VALUE
      TEXT — explain expected behavior; required for a verdict
  --json
      One JSON result on stdout; structured errors on stderr
  --judgment VALUE
      TEXT — independent review rationale; required for a verdict
  --kind VALUE (required)
      human|agent — actual contributor kind, never impersonated
  --observation VALUE
      TEXT — explain how tests observe behavior; required for a verdict
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --summary VALUE
      TEXT — verdict summary; required when recording a verdict
  --target VALUE (required)
      TARGET — configured native implementation
  --verbose
      Show complete provenance and dependency details
  --verdict VALUE
      approved|changes-requested|human-decision-required

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## prepare

```text
Write a pinned Allium host handoff. This does not launch a skill or tests.

Usage: intent prepare [options]

Examples:
  intent prepare --goal GOAL --output handoff.json
  intent prepare --goal GOAL --phase propagate --focus INTENT_ID --target TARGET

Options:
  --focus VALUE
      INTENT_ID — selected graph subject; may be repeated (repeatable)
  --goal VALUE (required)
      TEXT — desired outcome (required for prepare)
  --json
      One JSON result on stdout; structured errors on stderr
  --output FILE
      FILE — also save the complete JSON result
  --phase VALUE
      elicit|propagate|review|implementation — host work phase (default implementation)
  --quiet
      Suppress progress messages; preserve results and errors
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --slug VALUE
      NAME — stable host run label
  --target VALUE
      TARGET — configured native implementation (repeatable)
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## run

```text
Run the reviewed target and retain observations. This does not adopt work.

Usage: intent run [options]

Examples:
  intent run
  intent run --candidate SOURCE --target TARGET --json

Options:
  --candidate VALUE
      SOURCE — authored file#selector (or exact linked identity)
  --json
      One JSON result on stdout; structured errors on stderr
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --target VALUE
      TARGET — configured native implementation
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## status

```text
Read current choices, reviews, observations, blockers and next actions.

Usage: intent status [options]

Examples:
  intent status
  intent status --target TARGET --verbose
  intent status --json

Options:
  --candidate VALUE
      SOURCE — authored file#selector (or exact linked identity)
  --history
      Include retained decisions and observation history
  --intent VALUE
      SOURCE — authored file#selector (or exact linked identity)
  --json
      One JSON result on stdout; structured errors on stderr
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --target VALUE
      TARGET — configured native implementation
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

## accept

```text
Explicitly adopt an exact reviewed Git commit when policy permits.

Usage: intent accept [options]

Examples:
  intent accept --commit COMMIT --reason TEXT

Options:
  --commit VALUE (required)
      COMMIT — exact source Git commit to adopt
  --json
      One JSON result on stdout; structured errors on stderr
  --loop-receipt VALUE
      FILE — retained loop receipt if required by policy
  --output FILE
      FILE — also save the complete JSON result
  --quiet
      Suppress progress messages; preserve results and errors
  --reason VALUE (required)
      TEXT — rationale retained with the action
  --root DIR
      DIR — nearest configured ancestor, otherwise current directory
  --verbose
      Show complete provenance and dependency details

Exit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.
Interrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.
Status returns 0 when the query succeeds, even if work is blocked.
Use --json for scripts; progress and errors go to stderr.
```

Graph explorer: `intent explore --help`. Lower-level options: `intent advanced COMMAND --help`.

