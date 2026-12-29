"""Where things are, for the scripts beside this one: ROOT, the main checkout, also from a worktree (its Logs and Work are there);
title(), the game's executable: in the folder LARP_GAME_DIR names, else in one beside the main checkout."""
import os
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _root():
    git = ["git", "-C", str(HERE), "rev-parse", "--path-format=absolute", "--git-common-dir"]
    try:
        return Path(subprocess.run(git, capture_output=True, text=True, check=True).stdout.strip()).parent
    except (OSError, subprocess.CalledProcessError):
        return HERE.parent


ROOT = _root()


def title():
    exe = "game_scarlett_master.exe"
    if os.environ.get("LARP_GAME_DIR"):
        return Path(os.environ["LARP_GAME_DIR"]) / exe
    return next(ROOT.parent.glob(f"*/{exe}"), Path(exe))
