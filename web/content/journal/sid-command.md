---
title: Drive Sid from a script
dek: One command for tests, CI and agents, and no other browser to download.
category: Developers
order: 4
date: 2026-12-24
---
The `sid` command is a front end to Sid for scripts, tests, CI jobs and AI agents. Sid is the only browser that ever runs: the command never looks for Chrome or Chromium and never downloads one.

## A browser of its own

`sid launch` starts a new Sid in an empty, temporary folder and deletes it when Sid quits. The exit code is your command's.

```sh
sid launch -- ./run-my-tests.sh
```

## Read and click

```sh
sid read
sid map
sid click "More information"
sid shot --out page.png
sid quit
```

## Your own Sid

To help in the browser you already use, turn on Settings > Command Line > Let other programs use Sid. Sid asks once for each program.

> [!NOTE] --cdp is off by default for a reason: anything on the machine can drive the browser through that port without a password.

## Install

On the Mac, open Settings > Command Line > Install command… to put `sid` on your PATH. The command runs on macOS and Linux; Windows is not supported yet.
