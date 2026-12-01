"""Run bin/jp-compliance with this checkout's tests (see ../../run_original.py)."""
import os
import runpy
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, REPO)
SCRIPT = os.path.join(REPO, "bin", "jp-compliance")
sys.argv[0] = SCRIPT
runpy.run_path(SCRIPT, run_name="__main__")
