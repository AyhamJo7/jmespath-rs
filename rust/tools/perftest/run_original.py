"""Run perf/perftest.py with this checkout's jmespath package importable (see ../../run_original.py)."""
import os
import runpy
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path.insert(0, REPO)
SCRIPT = os.path.join(REPO, "perf", "perftest.py")
sys.argv[0] = SCRIPT
runpy.run_path(SCRIPT, run_name="__main__")
