"""Checks the docs tree against the rules in docs/INDEX.md "Update rules".

python probes\\doccheck.py            # from anywhere in the repository; exit 1 on a problem

Checks:
- every file under docs/ is listed in docs/INDEX.md (as a link or a path);
- size budgets: INDEX.md 120 lines, status.md 150, decisions.md 250 (a decision 8 lines),
  topics/*.md 300, a history entry 10 lines with a `## YYYY-MM-DD <what>` header, newest first;
- no dated, handoff, prompt or plan file names outside docs/history/;
- every docs/... path cited in code, scripts, CI, hooks, README.md or CLAUDE.md exists;
- relative links inside the docs resolve;
- every docs/runs.md table row has the header's column count.

Standard library only.
"""

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DOCS = os.path.join(ROOT, "docs")

BUDGETS = {"INDEX.md": 120, "status.md": 150, "decisions.md": 250}
TOPIC_BUDGET = 300
HISTORY_ENTRY = 10
DECISION_ENTRY = 8

CODE_EXT = {".rs", ".py", ".ps1", ".psm1", ".bat", ".cmd", ".sh", ".toml", ".yml", ".yaml", ".json"}
SKIP_DIRS = {".git", ".claude", "node_modules", "__pycache__"}
DOC_PATH = re.compile(r"docs[/\\][A-Za-z0-9_.\-/\\]+\.md")
BAD_NAME = re.compile(r"(\d{4}-\d{2}-\d{2}|handoff|prompt|^plan[-_.])", re.I)
LINK = re.compile(r"\]\(([^)#\s]+)(?:#[^)]*)?\)")
DATED_H2 = re.compile(r"^## \d{4}-\d{2}-\d{2} \S")
DATED_H3 = re.compile(r"^### \d{4}-\d{2}-\d{2} \S")

problems = []


def rel(path):
    return os.path.relpath(path, ROOT).replace("\\", "/")


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read().replace("\r\n", "\n")


def lines_of(path):
    text = read(path)
    return text.split("\n")[:-1] if text.endswith("\n") else text.split("\n")


def git_tracked():
    """The files git tracks (staged ones included), or None without git: untracked files
    (the user's own scripts, backups, other sessions' notes) are not the repository's."""
    import subprocess

    try:
        out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    return {p.decode("utf-8", "replace") for p in out.split(b"\0") if p}


TRACKED = git_tracked()


def tracked(path):
    return TRACKED is None or rel(path) in TRACKED


def doc_files():
    for dirpath, dirnames, filenames in os.walk(DOCS):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for name in filenames:
            if tracked(os.path.join(dirpath, name)):
                yield rel(os.path.join(dirpath, name))


def check_index():
    index_path = os.path.join(DOCS, "INDEX.md")
    if not os.path.exists(index_path):
        problems.append("docs/INDEX.md is missing")
        return
    index = read(index_path)
    listed = set()
    for target in LINK.findall(index):
        listed.add(os.path.normpath(os.path.join("docs", target)).replace("\\", "/"))
    for m in DOC_PATH.findall(index):
        listed.add(m.replace("\\", "/"))
    for f in doc_files():
        if f == "docs/INDEX.md":
            continue
        if f not in listed:
            problems.append(f"{f}: not listed in docs/INDEX.md")


def entries(lines, header):
    """(header line number, header, body line count) for each entry the pattern starts."""
    out, start = [], None
    for i, line in enumerate(lines):
        if line.startswith("#") and start is not None and (header.match(line) or line.startswith("## ") or line.startswith("# ")):
            out.append((start, lines[start], sum(1 for l in lines[start + 1 : i] if l.strip())))
            start = None
        if header.match(line):
            start = i
    if start is not None:
        out.append((start, lines[start], sum(1 for l in lines[start + 1 :] if l.strip())))
    return out


def check_budgets():
    for name, budget in BUDGETS.items():
        path = os.path.join(DOCS, name)
        if os.path.exists(path):
            n = len(lines_of(path))
            if n > budget:
                problems.append(f"docs/{name}: {n} lines, budget {budget}")
    decisions = os.path.join(DOCS, "decisions.md")
    if os.path.exists(decisions):
        lines = lines_of(decisions)
        for i, line in enumerate(lines):
            if line.startswith("### ") and not DATED_H3.match(line):
                problems.append(f"docs/decisions.md:{i + 1}: a decision header needs a date: {line[:60]}")
        for i, head, n in entries(lines, DATED_H3):
            if n > DECISION_ENTRY:
                problems.append(f"docs/decisions.md:{i + 1}: {n} lines, budget {DECISION_ENTRY}: {head[:60]}")
    topics = os.path.join(DOCS, "topics")
    if os.path.isdir(topics):
        for name in sorted(os.listdir(topics)):
            if name.endswith(".md"):
                n = len(lines_of(os.path.join(topics, name)))
                if n > TOPIC_BUDGET:
                    problems.append(f"docs/topics/{name}: {n} lines, budget {TOPIC_BUDGET}")
    history = os.path.join(DOCS, "history")
    if os.path.isdir(history):
        for name in sorted(os.listdir(history)):
            if not name.endswith(".md"):
                continue
            lines = lines_of(os.path.join(history, name))
            dates = []
            for i, line in enumerate(lines):
                if line.startswith("## "):
                    if not DATED_H2.match(line):
                        problems.append(f"docs/history/{name}:{i + 1}: header is not `## YYYY-MM-DD <what>`")
                    else:
                        dates.append((line[3:13], i + 1))
            for (a, _), (b, line_no) in zip(dates, dates[1:]):
                if b > a:
                    problems.append(f"docs/history/{name}:{line_no}: {b} after {a} (newest first)")
            for i, head, n in entries(lines, DATED_H2):
                if n > HISTORY_ENTRY:
                    problems.append(f"docs/history/{name}:{i + 1}: {n} lines, budget {HISTORY_ENTRY}")


def check_names():
    for f in doc_files():
        if f.startswith("docs/history/"):
            continue
        if BAD_NAME.search(os.path.basename(f)):
            problems.append(f"{f}: dated, handoff, prompt or plan name outside docs/history/")


def cited_files():
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS and not d.startswith("target")]
        r = rel(dirpath)
        if r == "docs" or r.startswith("docs/"):
            continue
        for name in filenames:
            ext = os.path.splitext(name)[1].lower()
            if not tracked(os.path.join(dirpath, name)):
                continue
            if name in ("README.md", "CLAUDE.md") or ext in CODE_EXT or r.startswith(".githooks") or r.startswith(".github"):
                yield os.path.join(dirpath, name)


def check_citations():
    for path in cited_files():
        try:
            text = read(path)
        except OSError:
            continue
        for m in set(DOC_PATH.findall(text)):
            cited = m.replace("\\", "/")
            here = os.path.dirname(path)
            candidates = [os.path.join(ROOT, cited), os.path.join(here, cited)]
            # a nested project's own docs/ (Addons/zrox/game/docs/...) cited from inside that project
            parts = rel(path).split("/")
            for k in range(1, len(parts)):
                candidates.append(os.path.join(ROOT, *parts[:k], cited))
            if not any(os.path.exists(c) for c in candidates):
                problems.append(f"{rel(path)}: cites {cited}, which does not exist")


def check_links():
    for f in doc_files():
        if not f.endswith(".md"):
            continue
        path = os.path.join(ROOT, f)
        for target in LINK.findall(re.sub(r"`[^`\n]*`", "", read(path))):
            if re.match(r"^[a-z]+:", target):
                continue
            if not os.path.exists(os.path.normpath(os.path.join(os.path.dirname(path), target))):
                problems.append(f"{f}: link to {target} does not resolve")


def check_runs():
    path = os.path.join(DOCS, "runs.md")
    if not os.path.exists(path):
        problems.append("docs/runs.md is missing")
        return
    header = None
    for i, line in enumerate(lines_of(path)):
        if not line.startswith("|"):
            continue
        cells = line.count("|") - line.count("\\|")
        if header is None:
            header = cells
        elif cells != header:
            problems.append(f"docs/runs.md:{i + 1}: {cells - 1} columns, header has {header - 1}")


def main():
    check_index()
    check_budgets()
    check_names()
    check_citations()
    check_links()
    check_runs()
    for p in problems:
        print("doccheck:", p)
    if problems:
        print(f"doccheck: {len(problems)} problem(s)")
        return 1
    print("doccheck: clean")
    return 0


if __name__ == "__main__":
    sys.exit(main())
