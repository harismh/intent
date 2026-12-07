#!/bin/sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
DEFAULT_HARNESS_ROOT="$(CDPATH= cd -- "$SCRIPT_DIR/../.." && pwd)"

ROOT="."
SLUG=""
ACTOR="${INTENT_ACTOR:-allium-loop}"
KIND="${INTENT_ACTOR_KIND:-agent}"
HARNESS_ROOT="${INTENT_HOME:-$DEFAULT_HARNESS_ROOT}"
SUBJECTS=""
TARGETS=""

usage() {
    cat <<'EOF'
Usage: post-allium-loop.sh [--root DIR] [--slug SLUG] [--by ACTOR] [--kind agent|human]
                           [--subject ID ...] [--target TARGET ...] [--harness-root DIR]

Ingests .allium-loop/<slug>.{json,witness.json,trace.jsonl} into the Intent store
via `intent ingest` and prints current workspace readiness (`intent status --json`).
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        -h|--help)
            usage
            exit 0
            ;;
        --root)
            ROOT="${2:?missing value for --root}"
            shift 2
            ;;
        --slug)
            SLUG="${2:?missing value for --slug}"
            shift 2
            ;;
        --by)
            ACTOR="${2:?missing value for --by}"
            shift 2
            ;;
        --kind)
            KIND="${2:?missing value for --kind}"
            shift 2
            ;;
        --harness-root)
            HARNESS_ROOT="${2:?missing value for --harness-root}"
            shift 2
            ;;
        --subject)
            SUBJECTS="$SUBJECTS ${2:?missing value for --subject}"
            shift 2
            ;;
        --target)
            TARGETS="$TARGETS ${2:?missing value for --target}"
            shift 2
            ;;
        -*)
            echo "error: unknown flag $1" >&2
            usage >&2
            exit 2
            ;;
        *)
            if [ -z "$SLUG" ]; then
                SLUG="$1"
                shift
            else
                echo "error: unexpected argument $1" >&2
                exit 2
            fi
            ;;
    esac
done

if [ -n "${INTENT_BIN:-}" ]; then
    BIN="$INTENT_BIN"
elif [ -x "$DEFAULT_HARNESS_ROOT/bin/intent" ]; then
    BIN="$DEFAULT_HARNESS_ROOT/bin/intent"
else
    BIN="intent"
fi

if [ -z "$SLUG" ]; then
    LATEST="$(ls -t "$ROOT/.allium-loop/"*.witness.json 2>/dev/null | head -n 1 || true)"
    if [ -z "$LATEST" ]; then
        echo "error: no --slug given and no .allium-loop/*.witness.json found under $ROOT" >&2
        exit 2
    fi
    BASE="$(basename -- "$LATEST")"
    SLUG="${BASE%.witness.json}"
fi

set -- --root "$ROOT" ingest --slug "$SLUG" --harness-root "$HARNESS_ROOT" --by "$ACTOR" --kind "$KIND" --json
for s in $SUBJECTS; do
    set -- "$@" --subject "$s"
done
for t in $TARGETS; do
    set -- "$@" --target "$t"
done

INGEST_RC=0
"$BIN" "$@" || INGEST_RC=$?

"$BIN" --root "$ROOT" status --json
exit "$INGEST_RC"
