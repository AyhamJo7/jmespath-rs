# Decisions for the Rust port of jmespath.py

Taken on 2026-12-01 with the plan's recommended answers: the owner asked for the whole
repository in Rust, using rust-anything only, without stopping for questions. Each can be
reversed by a later ADR.

## ADR-001: Port every runtime piece, to pure Rust
Status: accepted (2026-12-01)
Context: `analyze --whole-app` finds a CLI (`bin/jp.py`), a library (`jmespath/`, the public API
`compile`, `search`, `Options`, `functions.Functions` for custom functions) and two tools
(`perf/perftest.py`, `bin/jp-compliance`).
Decision: all four become Rust: a library crate with the public API, the `jp.py` binary, and
Rust versions of the perf and compliance runners. Nothing stays in Python after the lift.
Consequences: the Python package is kept only as the reference the recordings come from.

## ADR-002: Byte-for-byte equivalence of the CLI
Status: accepted (2026-12-01)
Context: `jp.py` prints `json.dumps(result, indent=4, ensure_ascii=False)`, `pformat(ast)` for
`--ast`, argparse's usage and help text, and four error kinds with exit code 1.
Decision: stdout, stderr and exit code match the original exactly, Python's float repr, big
integers, `NaN`/`Infinity`, key order and argparse wording included.
Consequences: the port carries a Python-compatible JSON reader and writer and a `pprint`
formatter for the AST; no serde_json formatting shortcuts.

## ADR-003: Python tracebacks are not part of the contract, the exception line is
Status: accepted (2026-12-01)
Context: uncaught errors (bad JSON, a missing `-f` file, `--ast` on a bad expression) print a
traceback whose frames name absolute paths and Python's own source lines.
Decision: the recording normalizes `Traceback (most recent call last):` and its indented frame
lines to a wildcard (`--normalize traceback=...`); the final `Type: message` line and the exit
code must match.
Consequences: the port prints a traceback header and the same final line, with Python's
messages (`json.decoder.JSONDecodeError: Expecting value: line 1 column 1 (char 0)`, ...).

## ADR-004: The original runs through `rust/run_original.py`
Status: accepted (2026-12-01)
Context: `app record` runs each case in its own folder, where `import jmespath` fails, and the
package is not installed.
Decision: a launcher puts the checkout on `sys.path` and runs `bin/jp.py` as `__main__` with
`sys.argv[0]` unchanged, so argparse still says `jp.py`.

## ADR-005: Proof
Status: accepted (2026-12-01)
Decision: the CLI is proven by `app replay` (the 917 compliance cases through `jp.py`, one
`--ast` case per distinct valid expression, file, error and argparse paths, and rust-anything's
traps); the library by the unit recordings (`record`, `diff`, `gate`). The lift is done when
`app replay` passes with the Python files moved aside.
