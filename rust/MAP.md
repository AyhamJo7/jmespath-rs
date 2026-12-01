# Map of the Rust port of jmespath.py

Goal: the whole repository in Rust, through rust-anything, with the Python kept as reference.
Decisions: `DECISIONS.md` (ADR-001 to ADR-010).

| Original | Rust | State | Proof |
| --- | --- | --- | --- |
| `jmespath/` (lexer, parser, ast, visitor, functions, exceptions, compat) | `rust/jmespath-rs` (`port/`) | done | `diff` 3441/3441, `gate` passed (before the lift) |
| `bin/jp.py` | `rust/app` (`jp`), lifted | done | `app replay` 1944/1944, fallback 0, with `jmespath/` and `bin/` moved away |
| `tests/test_*.py` | `rust/jmespath-rs/tests/{lexer,parser,functions,compliance}.rs` | done | `cargo test` |
| `extra/test_hypothesis.py` | `rust/jmespath-rs/tests/properties.rs` | done | `cargo test` (seeded draws) |
| `perf/perftest.py` | `perftest` binary | done | `app replay` 10/10 (`rust/tools/perftest`) |
| `bin/jp-compliance` | `jp-compliance` binary | done | `app replay` 14/14 (`rust/tools/jp-compliance`) and the patched-original check (ADR-007) |
| `scripts/astrender` | `astrender` binary | done | compared with fake `dot` (ADR-009) |
| `scripts/abnfstress` | `abnfstress` binary | done, unrun | no `abnfgen` here (ADR-009) |
| `scripts/release`, `bumpversion`, `sync-tests`, `setup.py`, `requirements.txt` | `Cargo.toml` | out of scope | ADR-009 |
