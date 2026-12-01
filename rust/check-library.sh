#!/bin/sh
# Prove the lifted library against its unit recording: the lift took the Python bindings out of
# rust/jmespath-rs, so this copies the crate, lets `rust-anything refresh` put them back, then
# runs `build`, `diff` and `gate` on the copy. src/port/ is the published code, byte for byte.
# Needs rust-anything on PATH (or RUST_ANYTHING=/path/to/it) and Python 3.12. Run from anywhere.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ra=${RUST_ANYTHING:-rust-anything}
copy="$here/jmespath-rs-check"
trap 'rm -rf "$copy"' EXIT
rm -rf "$copy"
cp -r "$here/jmespath-rs" "$copy"
rm -rf "$copy/target"
cmp -s "$here/jmespath-rs/src/port.rs" "$copy/src/port.rs"
"$ra" refresh "$copy"
# rust-anything up to e38671a's `refresh` leaves the crate type the lift removed out (the fix is
# rust-anything#1150): add the cdylib the bindings load from.
if ! grep -q cdylib "$copy/Cargo.toml"; then
    sed -i 's/^\[dependencies\]$/[lib]\ncrate-type = ["cdylib", "rlib"]\n\n[dependencies]/' "$copy/Cargo.toml"
fi
"$ra" build "$copy"
"$ra" diff "$copy"
"$ra" gate "$copy"
