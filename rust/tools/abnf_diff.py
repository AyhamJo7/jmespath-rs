"""Compare `jp --ast` with the original on expressions `abnfgen` draws from abnfstress's grammar.

Usage: python3 rust/tools/abnf_diff.py ABNFGEN COUNT
Seeds 1..COUNT; each expression goes to `rust/run_original.py --ast` and to the Rust `jp --ast`
as raw bytes (not UTF-8 ones included), comparing stdout, exit code and the last stderr line.
Prints the first differences and a summary; exits 1 when any differ.
"""

import ast
import pathlib
import subprocess
import sys
import tempfile

RUST = pathlib.Path(__file__).resolve().parents[1]
REPO = RUST.parent
JP = RUST / "app/target/release/jp"
SHOWN = 5


def grammar() -> str:
    tree = ast.parse((REPO / "scripts/abnfstress").read_text())
    for node in tree.body:
        if (
            isinstance(node, ast.Assign)
            and getattr(node.targets[0], "id", "") == "GRAMMAR"
        ):
            return node.value.value
    raise SystemExit("no GRAMMAR in scripts/abnfstress")


def last_line(stderr: bytes) -> str:
    lines = stderr.decode("utf-8", "replace").strip().splitlines()
    return lines[-1] if lines else ""


def main(abnfgen: str, count: int) -> int:
    with tempfile.TemporaryDirectory() as tmp:
        gfile = pathlib.Path(tmp) / "stress.abnf"
        gfile.write_text(grammar())
        same = differ = skipped = 0
        for seed in range(1, count + 1):
            expr = subprocess.check_output([abnfgen, "-r", str(seed), str(gfile)])
            if b"\x00" in expr:  # an argument cannot hold NUL
                skipped += 1
                continue
            py = subprocess.run(
                [sys.executable, str(RUST / "run_original.py"), "--ast", expr],
                capture_output=True,
            )
            rs = subprocess.run([str(JP), "--ast", expr], capture_output=True)
            if (py.stdout, py.returncode, last_line(py.stderr)) == (
                rs.stdout,
                rs.returncode,
                last_line(rs.stderr),
            ):
                same += 1
                continue
            differ += 1
            if differ <= SHOWN:
                print(
                    f"seed {seed}: {expr[:100]!r} exit {py.returncode}/{rs.returncode}"
                )
    print(f"compared={same + differ} same={same} differ={differ} skipped_nul={skipped}")
    return 1 if differ else 0


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    sys.exit(main(sys.argv[1], int(sys.argv[2])))
