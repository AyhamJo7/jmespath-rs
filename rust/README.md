# jmespath.py in Rust

Built with rust-anything. `MAP.md` lists every piece, `DECISIONS.md` why it is the way it is.

```sh
cargo build --release --manifest-path rust/app/Cargo.toml          # jp
cargo build --release --manifest-path rust/jmespath-rs/Cargo.toml  # perftest, jp-compliance, astrender, abnfstress
cargo test --manifest-path rust/jmespath-rs/Cargo.toml             # the Python test suite, ported

echo '{"foo": {"bar": [1, 2]}}' | rust/app/target/release/jp 'foo.bar[1]'
```

Check the binaries against what the original recorded (needs `rust-anything` and, for recording
again, Python 3.12):

```sh
rust-anything app replay . --build "$PWD/rust/app/target/release/jp"
rust-anything app replay rust/tools/perftest --build "$PWD/rust/jmespath-rs/target/release/perftest"
rust-anything app replay rust/tools/jp-compliance --build "$PWD/rust/jmespath-rs/target/release/jp-compliance"
```
