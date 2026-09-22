#!/bin/sh
{ printf '%s\0' "$@"; printf '\0'; } >> "$BOOTSTRAP_CARGO_TRACE"
exec "$BOOTSTRAP_REAL_CARGO" "$@"
