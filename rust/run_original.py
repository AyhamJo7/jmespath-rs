"""Run bin/jp.py as installed, with this checkout's jmespath package importable.

`app record` runs each case in its own folder, where `import jmespath` finds nothing.
"""
import os
import runpy
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, REPO)
SCRIPT = os.path.join(REPO, "bin", "jp.py")
sys.argv[0] = SCRIPT
runpy.run_path(SCRIPT, run_name="__main__")
