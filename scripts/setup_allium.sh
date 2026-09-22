#!/bin/sh
set -eu
intent_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
intent_offline=''
for intent_argument in "$@"; do
  if [ "$intent_argument" = '--offline' ]; then intent_offline='--offline'; fi
done
intent_rustc_details=$("${RUSTC:-rustc}" -vV)
intent_host=$(printf '%s\n' "$intent_rustc_details" | sed -n 's/^host: //p')
case "$intent_host" in
  ''|*[!a-zA-Z0-9_-]*) printf '%s\n' 'Could not determine the Rust host target.' >&2; exit 2 ;;
esac
"${CARGO:-cargo}" build --quiet --locked \
  --manifest-path "$intent_root/tools/bootstrap/Cargo.toml" \
  --target-dir "$intent_root/.tools/bootstrap/target" --target "$intent_host" \
  ${intent_offline:+"$intent_offline"}
exec "$intent_root/.tools/bootstrap/target/$intent_host/debug/intent-bootstrap" \
  --root "$intent_root" "$@"
