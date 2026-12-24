#!/usr/bin/env python3
"""Writes web/content/benchmarks.json, what the /benchmarks/ page shows.

    python web/scripts/benchmarks.py [history folder] [sid checkout]

The history folder holds Sid's runs as bench/leaderboard/history.py writes them (default: the sid checkout's
bench/history; no task text is in them). The published scores come from the sid checkout's bench/leaderboard/published.

For Sid's own runs the page shows the best result it has recorded on each test ("reviewed"): failed tasks run again,
wrong verdicts overturned, and tasks that could not be judged or that ended waiting for a person left out. A score
never goes down: when a later record scores lower than the one already in benchmarks.json, that one stays. It is always
shown with the number of tasks judged, and the page says it is not comparable with a full-set score.
"""
import datetime
import json
import sys
from pathlib import Path

WEB = Path(__file__).resolve().parents[1]
SID = Path(sys.argv[2]) if len(sys.argv) > 2 else WEB.parents[1] / "sid"
HISTORY = Path(sys.argv[1]) if len(sys.argv) > 1 else SID / "bench" / "history"
PUBLISHED = SID / "bench" / "leaderboard" / "published"

# id, the published file, the suite's name in history, what it is, how its score reads, where the table comes from
BOARDS = [
    ("webvoyager", "webvoyager", "webvoyager", "WebVoyager", 643, "success rate",
     "Errands on real websites, judged pass or fail. The test is close to its ceiling and several entries are self-reported.",
     "https://leaderboard.steel.dev/leaderboards/webvoyager/", "2026-12-15"),
    ("odysseys", "odysseys", "odysseys", "Odysseys", 200, "tasks done perfectly",
     "Long errands across many sites. Budgets and judges differ between entries.",
     "https://leaderboard.steel.dev/leaderboards/odysseys/", "2026-11-24"),
    ("odysseys2", "ody-agents", "odysseys2", "Odysseys 2", 100, "mean score",
     "Harder long errands, scored by rubric. The published entries all run in one harness, BrowserCode.",
     "https://odysseysbench.com/v2/", "2026-10"),
    ("browsecomp", "browsecomp", "browsecomp", "BrowseComp", 1266, "accuracy",
     "Finding well-hidden facts. It tests search and reasoning more than control of a browser, and most entries are models.",
     "https://leaderboard.steel.dev/leaderboards/browsecomp/", "2026-10-15"),
    ("gaia", "gaia", None, "GAIA", None, "score",
     "Assistant questions that need several tools. Most entries combine several models. Sid has not been run on it yet.",
     "https://leaderboard.steel.dev/leaderboards/gaia/", "2026-03-11"),
]
MODELS = {"~deepseek/deepseek-flash-latest": "DeepSeek Flash (latest)"}
JUDGES = {"openai/gpt-6-luna": "GPT-6 Luna", "openai/gpt-5.6-luna": "GPT-5.6 Luna"}


def rows(name):
    lines = (PUBLISHED / f"{name}.psv").read_text(encoding="utf-8").splitlines()
    head = lines[0].split("|")
    return [dict(zip(head, line.split("|"))) for line in lines[1:] if line.strip()]


# Tables whose rows are models (one harness repeats down the list): the model names the row.
BY_MODEL = {"ody-agents", "browsecomp"}


def published(name):
    found = []
    for row in rows(name):
        if row.get("unranked") or row.get("test") or not row.get("score"):
            continue
        model, harness, org = row.get("model", ""), row.get("harness", ""), row.get("org", "")
        who = model if name in BY_MODEL else (harness or model)
        other = harness if name in BY_MODEL else (model if harness else "")
        detail = ", ".join(part for part in (other, org) if part and part != who)
        found.append({"who": who, "detail": detail, "score": float(row["score"]), "self": row.get("self") == "S"})
    return sorted(found, key=lambda entry: -entry["score"])[:6]


# A task id's site, as the page names it (WebVoyager ids read "Allrecipes--32").
SITE_NAMES = {"Google Map": "Google Maps", "Huggingface": "Hugging Face", "BBC News": "BBC News"}


def middle(values):
    values = sorted(values)
    half = len(values) // 2
    return None if not values else (values[half] if len(values) % 2 else (values[half - 1] + values[half]) / 2)


def detail(results, kept):
    sites = {}
    for r in kept:
        name = r["task_id"].rsplit("--", 1)[0]
        if "--" in r["task_id"]:
            sites[SITE_NAMES.get(name, name)] = sites.get(SITE_NAMES.get(name, name), 0) + 1
    seconds = [r["seconds"] for r in results if r.get("seconds") is not None]
    costs = [r["cost"] for r in results if r.get("cost") is not None]
    bounds = [(0, 60), (60, 120), (120, 300), (300, float("inf"))]
    return {
        "sites": sorted(sites.items(), key=lambda item: (-item[1], item[0])),
        "times": [sum(1 for s in seconds if low <= s < high) for low, high in bounds],
        "medianSteps": middle([r["steps"] for r in results if r.get("steps") is not None]),
        "medianCost": round(middle(costs), 4) if costs else None,
        "maxCost": round(max(costs), 4) if costs else None,
    }


def sid(suite):
    if suite is None:
        return None
    runs = [json.loads(path.read_text(encoding="utf-8")) for path in sorted(HISTORY.glob("*.json"))]
    runs = [run for run in runs if run.get("suite") == suite]
    if not runs:
        return None
    run = runs[-1]
    results = run["results"]
    kept = [r for r in results if not r.get("ignored") and r.get("score") is not None]
    # A result that a re-run or a ruling changed was not a pass at the first try.
    first = [0 if (r.get("rerun") or r.get("corrected") or r.get("ignored")) else (r.get("score") or 0) for r in results]
    mean = suite == "odysseys2"
    share = lambda total, count: round(100 * total / count, 1) if count else None
    return {
        "ran": len(results),
        "firstTry": share(sum(first), len(first)),
        "firstPassed": None if mean else sum(1 for score in first if score == 1),
        "reviewed": share(sum(r["score"] for r in kept), len(kept)),
        "reviewedPassed": None if mean else sum(1 for r in kept if r["score"] == 1),
        "reviewedOf": len(kept),
        "reruns": sum(1 for r in results if r.get("rerun")),
        "overturned": sum(1 for r in results if r.get("corrected")),
        "leftOut": sum(1 for r in results if r.get("ignored")),
        "date": run["started"][:10],
        "version": run.get("app"),
        "model": MODELS.get(run.get("driving"), run.get("driving")),
        "judge": JUDGES.get(run.get("judge"), run.get("judge")),
        "costPerTask": run.get("cost_per_task"),
        "medianSeconds": run.get("median_seconds"),
        **detail(results, kept),
    }


def best(key, record, kept):
    """The higher of what the history holds now and what the page already shows."""
    old = kept.get(key)
    if old and (record is None or (old["reviewed"] or 0) > (record["reviewed"] or 0)):
        return old
    return record


def main():
    out = WEB / "content" / "benchmarks.json"
    kept = {}
    if out.is_file():
        kept = {b["id"]: b["sid"] for b in json.loads(out.read_text(encoding="utf-8"))["boards"]}
    boards = [
        {"id": key, "name": title, "tasks": tasks, "metric": metric, "about": about, "source": source,
         "updated": updated, "sid": best(key, sid(suite), kept), "published": published(table)}
        for key, table, suite, title, tasks, metric, about, source, updated in BOARDS
    ]
    record = {"generated": datetime.date.today().isoformat(), "boards": boards}
    out.write_text(json.dumps(record, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    for board in boards:
        own = board["sid"]
        print(board["id"], "Sid:", f"{own['firstTry']} first try, {own['reviewed']} after review, {own['ran']} run" if own else "not run")


if __name__ == "__main__":
    main()
