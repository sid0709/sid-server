#!/usr/bin/env python3
"""Checks a published Sid changelog before deploy/release/publish-mac.sh commits it as web/content/changelog.json.

    python3 deploy/release/check_changelog.py FILE [--newest X.Y.Z]

The website reads that file when it is built (web/lib/changelog.ts), so a file it cannot read would stop every deploy
of the site. The file comes from sid's `packaging/changelog.py publish`, which copies the changelog.json people write
in the sid repository (sid's docs/changelog.md says what goes in it) and adds each release's date. This checks the
shape the website needs, not the words; sid's check enforces the writing rules.

Only the Python standard library.
"""
from __future__ import annotations

import argparse
import datetime
import json
import re
import sys

VERSION = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
KINDS = ("new", "improved", "fix")
RELEASE_KEYS = ("version", "date", "summary", "changes")
CHANGE_KEYS = ("kind", "area", "title", "body")


def text(where, value, required):
    if value is None:
        return [f"{where} is missing"] if required else []
    if not isinstance(value, str) or not value.strip():
        return [f"{where} must be a non-empty string"]
    return []


def release_problems(where, release):
    if not isinstance(release, dict):
        return [f"{where} must be an object"]
    problems = [f"{where}: unknown field `{key}`" for key in release if key not in RELEASE_KEYS]
    version = release.get("version")
    if not isinstance(version, str) or not VERSION.match(version):
        problems.append(f"{where}.version must be a version like 2.0.0")
    try:
        datetime.date.fromisoformat(release.get("date"))
    except (TypeError, ValueError):
        problems.append(f"{where}.date must be a date like 2026-12-21")
    problems += text(f"{where}.summary", release.get("summary"), False)
    changes = release.get("changes")
    if not isinstance(changes, list) or not changes:
        return problems + [f"{where}.changes must be a list with at least one change"]
    for index, change in enumerate(changes):
        place = f"{where}.changes[{index}]"
        if not isinstance(change, dict):
            problems.append(f"{place} must be an object")
            continue
        problems += [f"{place}: unknown field `{key}`" for key in change if key not in CHANGE_KEYS]
        if change.get("kind") not in KINDS:
            problems.append(f"{place}.kind must be one of {', '.join(KINDS)}")
        problems += text(f"{place}.title", change.get("title"), True)
        problems += text(f"{place}.area", change.get("area"), False)
        problems += text(f"{place}.body", change.get("body"), False)
    return problems


def problems_of(data, newest=None):
    if not isinstance(data, dict) or not isinstance(data.get("releases"), list):
        return ["the file must be a JSON object with a `releases` list"]
    problems = [f"unknown top-level field `{key}`" for key in data if key != "releases"]
    releases = data["releases"]
    for index, release in enumerate(releases):
        problems += release_problems(f"releases[{index}]", release)
    if problems:
        return problems
    versions = [tuple(int(part) for part in release["version"].split(".")) for release in releases]
    if any(newer <= older for newer, older in zip(versions, versions[1:])):
        problems.append("the releases must be newest first, each version once")
    if newest is not None and (not releases or releases[0]["version"] != newest):
        problems.append(f"the newest release must be {newest}, not {releases[0]['version'] if releases else 'none'}")
    return problems


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("file")
    parser.add_argument("--newest", metavar="X.Y.Z", help="the version the newest release must be")
    args = parser.parse_args(argv)
    try:
        with open(args.file, encoding="utf-8") as handle:
            data = json.load(handle)
    except (OSError, ValueError) as error:
        print(f"error: {args.file} cannot be read as JSON: {error}", file=sys.stderr)
        return 1
    problems = problems_of(data, args.newest)
    if problems:
        print(f"error: {args.file} is not a changelog the website can show:\n- " + "\n- ".join(problems), file=sys.stderr)
        return 1
    count = len(data["releases"])
    print(f"the changelog holds {count} release{'' if count == 1 else 's'}" + (f", newest {args.newest}" if args.newest else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())
