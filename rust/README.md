# jmespath.py in Rust

Built with rust-anything. `MAP.md` lists every piece, `DECISIONS.md` why it is the way it is.

```sh
cargo build --release --manifest-path rust/app/Cargo.toml          # jp
cargo build --release --manifest-path rust/jp-tools/Cargo.toml     # perftest, jp-compliance, astrender,
                                                                   # abnfstress, bumpversion, release, sync-tests
cargo test --manifest-path rust/jmespath-rs/Cargo.toml             # the Python test suite, ported

echo '{"foo": {"bar": [1, 2]}}' | rust/app/target/release/jp 'foo.bar[1]'
```

Check the binaries against what the original recorded (needs `rust-anything` and, for recording
again, Python 3.12):

```sh
rust-anything app replay . --build "$PWD/rust/app/target/release/jp"
rust-anything app replay rust/tools/perftest --build "$PWD/rust/jp-tools/target/release/perftest"
rust-anything app replay rust/tools/jp-compliance --build "$PWD/rust/jp-tools/target/release/jp-compliance"
cd rust/tools/release-scripts &&
  rust-anything app replay . --build "sh $PWD/harness.sh $PWD/../../jp-tools/target/release"
```

The library is proven against its unit recording by `rust/check-library.sh`: the lift took the
Python bindings out of `rust/jmespath-rs`, so the script copies the crate, has `rust-anything
refresh` put them back, and runs `build`, `diff` and `gate` on the copy (whose `src/port/` is the
published code). It works with upstream rust-anything (`RUST_ANYTHING=/path/to/rust-anything`).

`rust/tools/abnf_diff.py ABNFGEN COUNT` draws COUNT expressions from `scripts/abnfstress`'s
grammar with [abnfgen](http://www.quut.com/abnfgen/) and compares `jp --ast` with the original
(stdout, exit code, last stderr line) on each.
