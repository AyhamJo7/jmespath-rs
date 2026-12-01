"""Write app-record inputs for bin/jp.py from the compliance suite plus CLI paths.

Run from the repository root: python3 rust/inputs/make_inputs.py > rust/inputs/jp.jsonl
"""
import glob
import json
import os
import sys

FILES = sorted(glob.glob("tests/compliance/*.json")) + ["tests/legacy/literal.json"]


def emit(name, args, stdin=None, files=None):
    case = {"name": name, "args": args}
    if stdin is not None:
        case["stdin"] = stdin
    if files:
        case["files"] = files
    sys.stdout.write(json.dumps(case, ensure_ascii=False) + "\n")


def main():
    seen_ast = set()
    for path in FILES:
        stem = os.path.splitext(os.path.basename(path))[0]
        group = "legacy-" + stem if "legacy" in path else stem
        with open(path, encoding="utf-8") as f:
            suites = json.load(f)
        for s, suite in enumerate(suites):
            given = json.dumps(suite["given"], ensure_ascii=False)
            for c, case in enumerate(suite["cases"]):
                expr = case["expression"]
                emit(f"{group}-{s}-{c}", [expr], stdin=given)
                if "error" not in case and expr not in seen_ast:
                    seen_ast.add(expr)
                    emit(f"ast-{group}-{s}-{c}", ["--ast", expr])
    data = json.dumps({"a": {"b": [1, 2, {"c": "é\U0001f600"}]}, "n": 1.5e300})
    emit("file-arg", ["-f", "data.json", "a.b[2].c"], files={"data.json": data})
    emit("file-arg-long", ["--filename", "data.json", "n"], files={"data.json": data})
    emit("file-missing", ["-f", "nope.json", "a"])
    emit("stdin-bad-json", ["a"], stdin="{not json")
    emit("stdin-empty", ["a"], stdin="")
    emit("stdin-trailing-data", ["a"], stdin='{"a": 1} 2')
    emit("stdin-nan", ["a"], stdin='{"a": NaN}')
    emit("stdin-infinity", ["[a, b]"], stdin='{"a": Infinity, "b": -Infinity}')
    emit("stdin-big-int", ["a"], stdin='{"a": 123456789012345678901234567890}')
    emit("stdin-dup-keys", ["a"], stdin='{"a": 1, "a": 2}')
    emit("stdin-floats", ["[a, b, c, d]"], stdin='{"a": 1.0, "b": 1e100, "c": 0.1, "d": -0.0}')
    emit("no-args", [])
    emit("help", ["--help"])
    emit("help-short", ["-h"])
    emit("unknown-option", ["--nope", "a"])
    emit("two-expressions", ["a", "b"], stdin="{}")
    emit("ast-syntax-error", ["--ast", "a.["])
    emit("ast-empty", ["--ast", ""])
    emit("empty-expression", [""], stdin="{}")
    emit("unknown-function", ["nope(@)"], stdin="{}")
    emit("arity", ["length(@, @)"], stdin="{}")
    emit("invalid-type", ["length(`1`)"], stdin="{}")
    emit("invalid-value-slice", ["[::0]"], stdin="[1]")
    emit("unicode-escape", ['"\\u00e9"'], stdin='{"é": 1}')
    # Lone surrogates (a \ud800 escape): Python keeps them; stdout refuses them, repr escapes them.
    emit("surrogate-out", ["a"], stdin='{"a": "x\\ud800y"}')
    emit("surrogate-to-string", ["to_string(a)"], stdin='{"a": "x\\ud800y"}')
    emit("surrogate-ast", ["--ast", '"\\udd0e"'])
    emit("surrogate-sort", ["[sort(@)[0], sort(@)[2], length(sort(@)[1])]"],
         stdin='["\\ue000", "\\ud800", "\\ud7ff"]')
    # U+10FFFF and the last private use band are plain characters next to lone surrogates.
    emit("band-raw-out", ["[@, length(@), reverse(@)]"], stdin='"a\U0010ffff\U0010f7ffb"')
    emit("band-ends-with", ["[ends_with(a, b), contains(a, b), starts_with(a, c), length(a)]"],
         stdin='{"a": "x\\udfff", "b": "\U0010f7ff", "c": "x\U0010ffff"}')
    emit("band-sort", ["sort(@)"], stdin='["\U0010f800", "\\udbff", "\U0010ffff", "\\ud800"]')
    emit("band-to-string", ["to_string(@)"], stdin='["\U0010ffff", "\\udfff"]')
    emit("band-ast", ["--ast", "'\U0010ffff\U0010f000' == `\"\\udc00\"`"])
    emit("band-unknown-token", ["a \U0010ffff"], stdin='{}')


if __name__ == "__main__":
    main()
