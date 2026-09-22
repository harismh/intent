#!/bin/sh
set -eu
case "$#:$*" in
  0:|1:--offline) ;;
  *) printf '%s\n' 'Usage: sh scripts/setup_native.sh [--offline]' >&2; exit 2 ;;
esac
intent_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
intent_target_dir="$intent_root/native/target"
intent_rustc_details=$("${RUSTC:-rustc}" -vV)
intent_host=$(printf '%s\n' "$intent_rustc_details" | sed -n 's/^host: //p')
case "$intent_host" in
  ''|*[!a-zA-Z0-9_-]*) printf '%s\n' 'Could not determine the Rust host target.' >&2; exit 2 ;;
esac
"${CARGO:-cargo}" build --locked --release --manifest-path "$intent_root/native/Cargo.toml" --target-dir "$intent_target_dir" --target "$intent_host" "$@"
install -d "$intent_root/.tools/intent/bin"
install -m 755 "$intent_target_dir/$intent_host/release/intent" "$intent_root/.tools/intent/bin/intent"
printf '%s\n' "$intent_root/.tools/intent/bin/intent"
sh "$intent_root/scripts/setup_allium.sh" "$@"
