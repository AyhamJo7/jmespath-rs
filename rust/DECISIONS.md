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

## ADR-006: The library's Rust API
Status: accepted (2026-12-01)
Context: Python callers use `jmespath.compile`, `search`, `Options(dict_cls, custom_functions)`,
`Parser` (with a 512-entry cache, `purge`), `ParsedResult` (`search`, `_render_dot_file`, `repr`),
`Lexer().tokenize` and `Functions` subclasses registered with `@signature`.
Decision: `jmespath_rs::port::api` offers each: `compile`, `search`, `Parser` (cache per thread,
`purge`, `MAX_SIZE`), `ParsedResult`, `tokenize` (tokens with `start`/`end` as the original
computes them), `Options { custom_functions }` with a `Functions` registry whose entries carry a
signature checked like a built-in's, `render_dot` (GraphvizVisitor, including its failure on
a slice node), and `Value::Foreign` for the non-JSON objects Python callers may pass (ADR-010).
`dict_cls` has no counterpart: every object keeps insertion order, as
`OrderedDict` does.
Consequences: the cache is per thread instead of shared; Python's test of it only checks that
concurrent parsing raises nothing.

## ADR-007: `bin/jp-compliance` runs the tests it means to run
Status: accepted (2026-12-01)
Context: on Python 3 the original crashes on the first test it runs: it writes a `str` to the
child's binary stdin (`TypeError: a bytes-like object is required, not 'str'`). `-l`, `-h`, the
argument errors and an empty selection work.
Decision: the Rust `jp-compliance` sends the JSON as text and reads the child's output as text,
which is what the script does on the Python 2 it was written for; everything else is ported as
written (the `KeyError: 'error'` on a benchmark case without a result included).
Consequences: `app record` covers the paths that work on Python 3 (14 cases in
`rust/tools/jp-compliance/`). The run path is checked against the original with only those two
lines fixed (`jp-compliance-patched.py`): same stdout, last stderr line and exit code, against the
Rust `jp` and the original `jp.py`.

## ADR-008: `perf/perftest.py`
Status: accepted (2026-12-01)
Decision: ported as the `perftest` binary with the same loops, output format and errors. Its
recording (`rust/tools/perftest/`) normalizes the timings (`\s*[0-9]+\.[0-9]{5}us`) and the
traceback frames.

## ADR-009: The scripts
Status: accepted (2026-12-01)
Decision: `scripts/astrender` and `scripts/abnfstress` are the `astrender` and `abnfstress`
binaries. `astrender` looks for `dot` on `PATH` (the original runs a `type` program, which Linux
does not have, so it fails there before doing anything); `abnfstress` prints the error and the
expression and exits 1 where the original stops in `pdb`. Not ported: `scripts/release`,
`scripts/bumpversion` and `scripts/sync-tests` version, tag and publish the Python package and
copy a git submodule; a Rust crate is versioned and published with cargo.
Update (2026-12-01): the three release scripts are ported after all (ADR-011).
Consequences: `astrender` was checked against the original with fake `type`, `dot` and
`xdg-open` programs (same saved file, same errors), then with Graphviz 14.1.2 from conda-forge:
three expressions rendered to byte-identical PNGs. `abnfstress` ran against `abnfgen` 0.21 built
from source; the original stopped on the first expression that was not UTF-8 (a
`UnicodeDecodeError`), which the Rust one now raises too, and with a scripted `abnfgen` both print
the same counts and the same error.

## ADR-010: Python's semantics the port keeps
Status: accepted (2026-12-01)
Decision: unbounded ints, int/float comparisons exact, CPython 3.12's `sum` (Neumaier
compensation), `float.__repr__`, `str.isprintable`, `json` with CPython's messages, `pprint` at
width 80, argparse 3.12. `str.isprintable` reads the tables of `unicode-general-category`
pinned to 0.6.0, built from Unicode 15.0.0 like Python 3.12's `unicodedata` (1.x is Unicode 16
and escaped characters assigned since).
Python text: a `str` is any sequence of code points, lone surrogates (U+D800..U+DFFF) included,
which come from a `\uD800` JSON escape or an argument byte that is not UTF-8 (`surrogateescape`).
A Rust `String` cannot hold them, so the port keeps Python text in a prefix code
(`port/surrogate.rs`): a lone surrogate is U+10FFFF followed by U+10F000 + its offset, U+10FFFF
itself is written twice, every other code point is itself. U+10FFFF is a permanent noncharacter,
so plain text is already in this form unless it holds one; the CLI escapes what it reads from
standard input and files. Everything that counts, orders, reverses, searches, prints or writes
characters reads the code points back (`length`, `reverse`, `contains`, `starts_with`,
`ends_with`, string order, `repr`, `json.dumps`, the lexer and JSON scanner positions, stdout's
`UnicodeEncodeError`, stderr's `\udxxx`, file names back to bytes). The encoding is injective,
so every code point sequence Python can hold round-trips (a unit test checks all 1,114,112).
Checked: the recorded `surrogate-*` and `band-*` cases, and `abnfgen` expressions from
`scripts/abnfstress`'s grammar through `jp --ast` against the original (README).
Python objects with no JSON form (`datetime`, `Decimal`, a caller's class) are
`Value::Foreign(Rc<dyn Foreign>)`: the trait answers what Python's jmespath asks such an object
(`type(x).__name__`, `str`, `repr`, `==`, ordering when it is a `numbers.Number`, truth,
`int()`/`float()` for `to_number`), with a plain Python object's answers as defaults. JSON
output refuses it as `json.dumps` does; `to_string` writes its `str()` (`default=str`).
`test_can_max_datetimes` and `test_can_handle_decimals_as_numeric_type` are ported with
`datetime` and `Decimal` stand-ins, and a further test pins what the original answered for them
(`type`, `to_number`, comparisons, the type errors).
`extra/test_hypothesis.py` is `tests/properties.rs` with a seeded generator instead of
hypothesis (not installed here).

## ADR-011: The tools crate and the release scripts
Status: accepted (2026-12-01)
Decision: the command-line tools live in `rust/jp-tools`, a crate of its own that depends on
`jmespath-rs`: inside the library crate, `rust-anything gate` counted them as the library's size,
runtime and spawns. `scripts/bumpversion`, `scripts/release` and `scripts/sync-tests` are its
`bumpversion`, `release` and `sync-tests` binaries, run as the originals are, from a checkout.
Two deviations: `bumpversion` finds the project at the git top level of the current directory,
since a compiled program has no script path to start from; `release` runs the `bumpversion` next
to it instead of `scripts/bumpversion`. What `release` prints comes after what its commands
print, as Python's buffered stdout does when it is a pipe.
Consequences: `rust/tools/release-scripts` records the originals in a throwaway git repository
per case (`harness.sh`: fixed author and dates, so commit hashes agree), with yes, no and end of
input at the prompt, the wrong branch, pending changes, a failed signed tag, and a missing
submodule; the Rust binaries replay all 14 cases.
