"""Write `record --inputs` calls for the jmespath unit from the compliance suite.

Run from the repository root: python3 rust/inputs/make_unit_inputs.py > rust/inputs/unit.jsonl
"""
import glob
import json
import sys

FILES = sorted(glob.glob("tests/compliance/*.json")) + ["tests/legacy/literal.json"]


def main():
    seen = set()
    for path in FILES:
        with open(path, encoding="utf-8") as f:
            suites = json.load(f)
        for suite in suites:
            for case in suite["cases"]:
                for call in (
                    {"fn": "search", "args": [case["expression"], suite["given"]]},
                    {"fn": "compile", "args": [case["expression"]]},
                ):
                    line = json.dumps(call, ensure_ascii=False, sort_keys=False)
                    if line not in seen:
                        seen.add(line)
                        sys.stdout.write(line + "\n")


if __name__ == "__main__":
    main()
