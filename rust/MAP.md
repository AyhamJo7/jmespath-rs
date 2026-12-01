# Map of the Rust port of jmespath.py

Goal: the whole repository in Rust, through rust-anything, with the Python kept as reference.
Decisions: `DECISIONS.md` (ADR-001 to ADR-011).

| Original | Rust | State | Proof |
| --- | --- | --- | --- |
| `jmespath/` (lexer, parser, ast, visitor, functions, exceptions, compat) | `rust/jmespath-rs` (`port/`) | done | `rust/check-library.sh`: `diff` 3441/3441, `gate` passed |
| `bin/jp.py` | `rust/app` (`jp`), lifted | done | `app replay` 1954/1954; `abnfgen` expressions through `--ast` identical to the original (ADR-010) |
| `tests/test_*.py` | `rust/jmespath-rs/tests/{lexer,parser,functions,compliance}.rs` | done, every test | `cargo test` (the `datetime` and `Decimal` tests with `Value::Foreign` stand-ins, ADR-010) |
| `extra/test_hypothesis.py` | `rust/jmespath-rs/tests/properties.rs` | done | `cargo test` (seeded draws) |
| `perf/perftest.py` | `rust/jp-tools` `perftest` | done | `app replay` 10/10 (`rust/tools/perftest`) |
| `bin/jp-compliance` | `rust/jp-tools` `jp-compliance` | done | `app replay` 14/14 (`rust/tools/jp-compliance`) and the patched-original check (ADR-007) |
| `scripts/astrender` | `rust/jp-tools` `astrender` | done | same PNG bytes as the original with Graphviz 14.1.2 (ADR-009) |
| `scripts/abnfstress` | `rust/jp-tools` `abnfstress` | done | ran with `abnfgen` 0.21; same output and error as the original with a scripted `abnfgen` (ADR-009) |
| `scripts/bumpversion`, `scripts/release`, `scripts/sync-tests` | `rust/jp-tools` binaries | done | `app replay` 14/14 in git fixtures (`rust/tools/release-scripts`, ADR-011) |
| `setup.py`, `requirements.txt` | `Cargo.toml` files | replaced | packaging is cargo's (ADR-001) |
