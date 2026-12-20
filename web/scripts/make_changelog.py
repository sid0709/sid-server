#!/usr/bin/env python3
"""Writes web/lib/changelog-data.ts from the commit history of the Sid app (the `sid` repository, a sibling folder).

    python3 web/scripts/make_changelog.py [--repo ../sid]

A change is a commit of type feat, fix or perf; its title is the commit's subject without the type and the version
in brackets at its end, its area is the commit's scope, and its note is the first paragraph of the commit message
(what the change did for the person using Sid). Docs, build, test and refactor commits are left out: they change
nothing a person sees. The result is committed, so the site builds without the app's repository.
"""
import argparse
import json
import re
import subprocess
from pathlib import Path

SUBJECT = re.compile(r"^(feat|fix|perf)(?:\(([^)]+)\))?!?: (.+?)(?: \((\d+\.\d+\.\d+)\))?$")
KINDS = {"feat": "new", "fix": "fix", "perf": "faster"}

# What the site says about a few commits is not what their message says. Both tables are keyed by the first eight
# characters of the commit's hash, so they never repeat the words they replace. A commit in LEFT_OUT is not listed
# (the change is gone from the app); one in NOTES gets that note instead of its message's first paragraph.
LEFT_OUT = {"f7f526cb"}
NOTES = {
    "0805d62f": "The phone could not make an account on Sid's hosted server: that server asks for an invite code and "
                "the iPhone form had no field for it (the Mac's has one since 1.27.1). Now:",
}


def history(repo):
    out = subprocess.run(
        ["git", "log", "--no-merges", "--date=short", "--format=%x1e%H%x1f%ad%x1f%s%x1f%b"],
        cwd=repo, check=True, capture_output=True, text=True).stdout
    for record in out.split("\x1e")[1:]:
        sha, date, subject, body = record.split("\x1f", 3)
        yield sha, date, subject.strip(), body.strip()


def first_paragraph(body):
    lines = []
    for line in body.splitlines():
        if not line.strip():
            if lines:
                break
            continue
        if line.startswith("Co-Authored-By") or line.startswith("- "):
            break
        lines.append(line.strip())
    text = " ".join(lines)
    return text if len(text) >= 40 else ""


def sentence(text):
    return text[:1].upper() + text[1:]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", default=str(Path(__file__).resolve().parents[3] / "sid"))
    args = parser.parse_args()
    changes = []
    for sha, date, subject, body in history(args.repo):
        found = SUBJECT.match(subject)
        if not found or sha[:8] in LEFT_OUT:
            continue
        kind, scope, title, version = found.groups()
        changes.append({
            "date": date,
            "version": version or "",
            "kind": KINDS[kind],
            "area": scope or "",
            "title": sentence(title),
            "note": NOTES.get(sha[:8]) or first_paragraph(body),
        })
    target = Path(__file__).resolve().parents[1] / "lib" / "changelog-data.ts"
    target.write_text(
        "// Made by scripts/make_changelog.py from the Sid app's commit history: edit that, not this.\n"
        "// Newest first. `kind` is new, fix or faster; `note` is what the change did, in a few sentences.\n\n"
        "export type Change = {\n  date: string;\n  version: string;\n  kind: \"new\" | \"fix\" | \"faster\";\n"
        "  area: string;\n  title: string;\n  note: string;\n};\n\n"
        "export const changes: Change[] = " + json.dumps(changes, indent=1, ensure_ascii=False) + ";\n")
    print(f"{len(changes)} changes written to {target}")


main()
