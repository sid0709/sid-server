---
title: How Sid is benchmarked, and how to read the numbers
dek: What a run is, how a score is reached, and what is left to run.
category: Engineering
order: 1
date: 2026-12-24
---
Sid Bench measures the app itself on public web-agent benchmarks, not a separate harness standing in for it.

## What a run is

Each task starts Sid with a new, empty data folder. Sid types the task into its own agent panel, writes how it went and quits. Nobody is at the keyboard: a question that needs a yes is answered no, and a page handed over to a person is left as it is. No one's real profile or logins are used.

## How a score is reached

A score is the best result Sid has recorded on a test. A failed task may be run again, the judge's verdict is checked by hand against the pages, and a task that can no longer be done, or that ended waiting for a person, is left out. The [benchmarks page](/benchmarks/) shows each score beside the number of tasks judged.

> [!NOTE] Every run so far covers part of a test, so these scores are not directly comparable with full-set scores. A full run of one build is still to come.

## Tasks that no longer work

Some tasks name booking dates that have passed. They are reworded at run time, and results on reworded tasks do not compare with other published scores.
