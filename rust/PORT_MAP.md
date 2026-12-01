# Port map: jmespath.py

1 of 9 units have a Rust port; no original changed since it was recorded.

## Ports

| Unit | Crate | In Rust | Kept in the original | Cases | Last diff | Original | Last change |
| --- | --- | --- | --- | ---: | ---: | --- | --- |
| `jmespath/` | `rust/jmespath-rs` | `compile`, `search`, `comparator`, `current_node`, `expref`, `function_expression`, `field`, `filter_projection`, `flatten`, `identity`, `index`, `index_expression`, `key_val_pair`, `literal`, `multi_select_dict`, `multi_select_list`, `or_expression`, `and_expression`, `not_expression`, `pipe`, `projection`, `subexpression`, `slice`, `value_projection`, `with_str_method`, `with_repr_method` | `get_methods`, `JMESPathError`, `ParseError`, `IncompleteExpressionError`, `LexerError`, `ArityError`, `VariadictArityError`, `JMESPathTypeError`, `EmptyExpressionError`, `UnknownFunctionError`, `signature`, `FunctionRegistry`, `Functions`, `Lexer`, `Parser`, `ParsedResult`, `Options`, `Visitor`, `TreeInterpreter`, `GraphvizVisitor` | 3441 | 3441/3441 | unchanged | 2026-12-01: lifted to pure Rust (1 unit), replay 1944/1944 |

## Whole app

| Glue | Runs |
| --- | --- |
| `rust/app/src/units/jmespath.rs` | Rust only |

## Not ported yet

In the order `analyze` suggests.

| Unit | Status | Lines | Exports | Readiness |
| --- | --- | ---: | ---: | ---: |
| `rust/inputs/` | ready | 93 | 3 | 93 |
| `perf/` | ready | 137 | 3 | 88 |
| `rust/tools/` | ready | 131 | 6 | 76 |
| `bin/` | caution | 46 | 1 | 97 |
| `rust/` | ready | 11 | 0 | 100 |
| `rust/tools/jp-compliance/` | ready | 10 | 0 | 100 |
| `rust/tools/perftest/` | ready | 10 | 0 | 100 |
| `rust/tools/release-scripts/jmespath/` | ready | 7 | 2 | 97 |

Regenerate with `rust-anything map --write`. Commit this file: when the original changes upstream, the next map marks every port whose recording it outdated.
