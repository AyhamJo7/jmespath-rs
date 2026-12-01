"""Run every recorded unit case through the original package and the Rust module, and group
the cases where they differ, beyond the exception-class name the bridge cannot raise yet.

Run from the repository root: python3 rust/tools/compare_unit.py
"""
import collections
import json
import math
import sys

sys.path.insert(0, ".")
sys.path.insert(0, "rust/jmespath-rs/python")
import jmespath  # noqa: E402
import jmespath_rs  # noqa: E402

RUST_OF = {name: getattr(jmespath_rs, name) for name in ("search", "compile")}


def decode(v):
    if isinstance(v, dict) and len(v) == 1:
        (k, x), = v.items()
        if k == "$num":
            return {"NaN": math.nan, "Infinity": math.inf, "-Infinity": -math.inf, "-0": -0.0}[x]
        if k == "$int":
            return int(x)
        if k == "$float":
            return float(x)
        if k == "$undefined":
            return None
    if isinstance(v, dict):
        return {k: decode(x) for k, x in v.items()}
    if isinstance(v, list):
        return [decode(x) for x in v]
    return v


def run(fn, args):
    try:
        r = fn(*args)
        if hasattr(r, "parsed"):
            r = ("ParsedResult", r.expression, r.parsed)
        elif isinstance(r, dict) and r.get("$object") == "ParsedResult":
            r = ("ParsedResult", r["attrs"]["expression"], decode(r["attrs"]["parsed"]))
        return ("ok", r)
    except Exception as e:  # noqa: BLE001 - every failure is a result to compare
        text = str(e)
        if type(e).__name__ == "ValueError" and ": " in text:
            kind = text.split(": ", 1)[0]
            if kind.isidentifier() and kind != "ValueError":
                return ("error", kind, text.split(": ", 1)[1])
        return ("error", type(e).__name__, text)


def same(a, b):
    try:
        return json.dumps(a, sort_keys=True, default=repr) == json.dumps(b, sort_keys=True, default=repr)
    except Exception:  # noqa: BLE001
        return repr(a) == repr(b)


groups = collections.defaultdict(list)
total = 0
for line in open("rust/jmespath-rs/cases.jsonl", encoding="utf-8"):
    case = json.loads(line)
    if case["fn"] not in RUST_OF:
        continue
    total += 1
    args = [decode(a) for a in case["args"]]
    if case["fn"] == "search" and len(args) == 3 and args[2] is not None and not isinstance(args[2], jmespath.Options):
        pass
    want = run(getattr(jmespath, case["fn"]), args)
    got = run(RUST_OF[case["fn"]], args)
    if not same(want, got):
        key = want[0] + ":" + (want[1] if want[0] == "error" else type(want[1]).__name__)
        groups[key].append((case["fn"], args, want, got))
print("cases compared:", total)
for key, items in sorted(groups.items(), key=lambda kv: -len(kv[1])):
    print(f"== {key}: {len(items)}")
    for fn, args, want, got in items[:4]:
        print("  ", fn, json.dumps(args, default=repr)[:160])
        print("     want", repr(want)[:300])
        print("     got ", repr(got)[:300])
