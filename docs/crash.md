# Crash reports (`sid-crash`)

The crash-report service receives the crash dumps (minidumps) that Sid's browser engine writes when a
process crashes, keeps them for 90 days, groups them by what crashed, and lets the operator (and nobody
else) read and delete them. It is one binary, `sid-crash`, with its own SQLite database and a directory of
dump files. It needs no account: Sid also crashes while nobody is signed in, so an upload carries only a
public ingest key.

Nothing here sends anything by itself. Whether a report is ever uploaded is decided in the browser, by the
person, as described under "Consent". The server's job is to be a careful place to put what they agreed to
send.

## What the browser sends

Sid's engine is CEF (Chromium). Chromium's crash reporter is Crashpad. When a process crashes, Crashpad's
handler writes a minidump and, if CEF is configured with a `ServerURL`, uploads it. The upload is one
HTTP `POST` with `multipart/form-data`:

| Part | Content |
|---|---|
| `upload_file_minidump` | the minidump (file part; its first four bytes are `MDMP`) |
| `prod`, `ver` | `ProductName` and `ProductVersion` of `crash_reporter.cfg` (for Sid: `Sid` and its version) |
| `ptype` | the process that crashed: `browser`, `renderer`, `gpu-process`, ... |
| `guid` | an id of this installation (Crashpad's client id) |
| `plat`, `channel`, `num-switches`, `switch-N`, ... | what Chromium adds; the set depends on the Chromium version |
| your own keys | the `[CrashKeys]` of `crash_reporter.cfg`, set with `CefSetCrashKeyValue` (each cut to 64, 256 or 1024 bytes by its size class) |

Crashpad's handler normally compresses the whole request body with gzip (`Content-Encoding: gzip`; its
`--no-upload-gzip` option turns that off). The server accepts both forms. The answer's body is kept by Crashpad as the report's id on the server, so
the server answers `200` with the new id (16 hex digits) as plain text.

These field names come from `include/cef_crash_util.h` of CEF 156 (the configuration keys) and from how
Crashpad's `HTTPMultipartBuilder` writes a request. No real upload from a running Sid has been captured
yet (the app is not run in the build sessions): the form parser is tested against bodies written the way
Crashpad writes them, with `\r\n` line ends, a boundary of the form `---MultipartBoundary-<hex>---`, a
file part with `filename` and `Content-Type: application/octet-stream`, and gzip around the whole.

## `crash_reporter.cfg`

CEF reads `crash_reporter.cfg` at start-up: next to the executable on Windows and Linux, in
`<app>.app/Contents/Resources` on macOS. Keys (all optional; from CEF's own header):

```ini
[Config]
ProductName=Sid
ProductVersion=2.0.0
# Setting ServerURL makes Crashpad upload every crash by itself. Leaving it out keeps the dumps on
# the computer ("reports will only be stored locally on disk").
ServerURL=https://crash.example.com/submit?key=<public ingest key>
RateLimitEnabled=true
MaxUploadsPerDay=5
MaxDatabaseSizeInMb=20
MaxDatabaseAgeInDays=5
[CrashKeys]
# name=small|medium|large  (64, 256 or 1024 bytes)
```

Notes for whoever writes the client:

- The ingest key goes in the URL's query (`?key=`) because that is the one thing `crash_reporter.cfg` can
  vary. The server also takes it from an `X-Sid-Key` header or a form field named `sid_key`, for an app that
  uploads by itself.
- The key is public: it ships inside the app. It only tells builds apart (the label is stored with each
  report), keeps scanners out, and can be switched off by removing it from the list. Use one key per
  product build (`macos`, `windows`, `linux`, ...).
- With `RateLimitEnabled`, Crashpad backs off after a failure by up to 24 hours. The server's own answers
  (429, 503) are meant to be waited out in that way.

## The upload endpoint

`POST /submit` (also `POST /` and `POST /submit/`).

| Status | Code | When |
|---|---|---|
| 200 | | stored; the body is the report id |
| 400 | `bad_multipart`, `no_minidump`, `not_a_minidump`, `bad_encoding`, `bad_body` | the form is damaged, has no `upload_file_minidump`, the part does not start with `MDMP` or is under 32 bytes, the gzip data is damaged |
| 401 | `unauthorized` | no ingest key, or an unknown one (the same answer, byte for byte, either way) |
| 408 | `timeout` | the upload paused for 30 seconds, took more than `SID_CRASH_UPLOAD_TIMEOUT` (120 s), or after its first 10 seconds came slower than `SID_CRASH_MIN_UPLOAD_RATE` (10 KiB a second) |
| 413 | `too_large` | more than `SID_CRASH_MAX_DUMP` (plus 1 MiB for the other fields), as sent or once unpacked |
| 415 | `unsupported_media_type`, `unsupported_encoding` | not `multipart/form-data` with a boundary; a content encoding other than gzip |
| 429 | `rate_limited` | too many uploads from this client or in all (`Retry-After` says when), or this client already has its share of uploads running |
| 503 | `busy`, `storage_full`, `reports_full` | all places for uploads are taken (`Retry-After: 30`), or what is stored reached `SID_CRASH_MAX_STORAGE` or the number of reports reached `SID_CRASH_MAX_REPORTS` (`Retry-After: 3600`) |

Errors are JSON: `{"error": {"code": "...", "message": "..."}}`.

What the server checks, in this order, before it reads a byte of the body: the client's rate (a keyed hash
of its address, see "Privacy"), how many uploads that client has running, the ingest key if it is in the URL
or a header, the global rate, the room left (bytes and number of reports), a free place. A refused upload's body is then read and dropped
(for at most a minute) so that the client sees the answer instead of a reset connection; an announcement
of more than the limit, or `Expect: 100-continue`, is answered at once.

Annotations: every text part with a name of up to 64 characters from `A-Za-z0-9_.-` is kept, values cut at
4 KiB, at most 200 parts and at most 16 KiB of JSON per report, **measured as stored** (a control character
is one byte in the form and six in JSON, so a value of 4096 of them does not fit and is left out, the next
smaller one still gets its chance). Other file parts, parts with other names and parts beyond the 200th are
left out (not an error: a report is worth more than a strange annotation). `guid` is not kept (see below),
`sid_key` is not kept.

## Settings

All settings are environment variables. A variable `NAME_FILE=/path` stands for `NAME` with the file's
contents (for Docker and Kubernetes secrets). A wrong setting stops the program at start with a message that
names the variable and never prints its value.

| Variable | Default | Meaning |
|---|---|---|
| `SID_CRASH_BIND` | `127.0.0.1:8082` | listen address |
| `SID_CRASH_DATA_DIR` | `./data` | holds `crash.db`, `dumps/` and `tmp/` (mode 0700; files 0600) |
| `SID_CRASH_INGEST_KEYS` | (required) | `label:key,label2:key2`; a label is `[A-Za-z0-9_.-]` up to 64 characters, a key is 16 to 128 characters of `[A-Za-z0-9_.~-]` |
| `SID_CRASH_ADMIN_TOKEN` | unset | at least 24 characters; without it `/admin` answers 404 |
| `SID_CRASH_MAX_DUMP` | `20MiB` | largest dump |
| `SID_CRASH_RATE_PER_IP` | `10` | uploads per client address per window |
| `SID_CRASH_RATE_GLOBAL` | `2000` | uploads from everybody per window |
| `SID_CRASH_RATE_WINDOW` | `1h` | the window of both limits |
| `SID_CRASH_MAX_UPLOADS_PER_CLIENT` | `2` | uploads one client may have running at once |
| `SID_CRASH_MAX_CONCURRENT_UPLOADS` | `8` | uploads received at once, all clients |
| `SID_CRASH_TRUST_PROXY_HOPS` | `0` | reverse proxies in front (`1` behind Caddy): the client is that many entries from the right of `X-Forwarded-For` |
| `SID_CRASH_RETENTION` | `90d` | reports older than this are deleted |
| `SID_CRASH_MAX_STORAGE` | `5GiB` | over this many bytes stored, uploads get 503. Counted: each distinct dump once, and for every report its annotations (as JSON), its other text and 512 bytes for the row, so that many small reports with large annotations fill it too |
| `SID_CRASH_MAX_REPORTS` | `500000` | over this many reports, uploads get 503 |
| `SID_CRASH_UPLOAD_TIMEOUT` | `120s` | the longest one upload may take, however steadily it trickles in |
| `SID_CRASH_MIN_UPLOAD_RATE` | `10KiB` | after its first 10 seconds an upload slower than this many bytes a second is cut (`0` turns it off) |
| `SID_CRASH_STACKWALK` | unset | path of a `minidump-stackwalk` program (see "Grouping") |
| `SID_LOG`, `SID_LOG_FORMAT` | `info`, text | log filter; `json` for one JSON object per line |

Sizes are `20MiB`, `5GiB`, `512K` (all powers of 1024); durations are `90d`, `1h`, `30s`.

## What a minidump contains

Read this before turning the upload on. A minidump is a small snapshot of a crashed process, and a
snapshot can hold anything the process had in memory. Crashpad's dumps contain:

- the exception (what went wrong and where), the registers of every thread, the list of loaded libraries
  with their file paths and versions, the operating system and CPU;
- **the memory of every thread's stack**, and **memory that registers and stacks point to** (how much
  depends on how the build was configured);
- the annotations (crash keys: product, version, process type, the command-line switches, an install id).

Stacks and pointed-to memory are where ordinary data turns up: page text, URLs, form fields, cookies,
parts of a response, a password while it was being typed, file names. The **renderer** dumps are the most
likely to hold page content (a renderer is a page), the **browser process** dump can hold URLs, history
and typed text of any window, **including private windows**, because one process serves all windows. A dump
is not a log with a few fields; the owner and anyone who gets access to the data directory has to treat each
file as possibly personal data.

What the server does about that:

- Dumps are only readable through the admin token (and on the server's disk, mode 0600). There is no
  public listing and no account that could ask for "my reports".
- They are kept 90 days (`SID_CRASH_RETENTION`) and then deleted, with their files, by a sweep at start and
  every hour.
- No client address is kept: not in the database, not in a file, not in the logs. The rate limits count
  with a keyed hash of the address (the key exists only in the memory of the running process and the
  table is swept after two windows). Logs name events and counts only.
- The install id (`guid`) is not stored. Only `first 16 hex of SHA-256(salt || guid)` is, where the salt is
  a random value kept in the database. It lets the admin see "this crash happened to 3 installs", and
  nothing more. Whoever holds the database cannot turn it back into the id.
- The ingest key itself is never stored, only the label of the key that was used.
- Nothing is sent anywhere else. The server calls no outside service (`minidump-stackwalk`, if used, runs
  with an empty environment on a copy of the file).

What it cannot do: look inside a dump and remove the personal data (the format is a memory image), or
let a person delete their own report: a report has no account, and the server keeps no address or id that
could find it again. A person who asks to have a report deleted can only be helped by the operator, who
deletes by report id (the id was the body of the answer; a client that keeps it can show it).

## Consent: what the client must do

This is the rule for the code that will upload (the desktop and mobile apps are written later by other
agents). It follows from the section above.

1. **Off until the person says yes.** Do not ship a `crash_reporter.cfg` with a `ServerURL` that uploads by
   itself: it is read at start-up, lives inside the signed app, and cannot be switched off later. Ship the
   file without `ServerURL` (CEF then only stores the dumps on the computer, under the cache root, and
   `MaxDatabaseSizeInMb` / `MaxDatabaseAgeInDays` keep that folder small) and let Sid itself upload what the
   person agrees to, with a plain HTTPS `POST` to `/submit`. The same server contract serves both.
2. **Ask at the first crash** (at the next start, in the app, never in a system dialog the page could
   imitate): "Sid closed unexpectedly. Send a crash report?" with **Send once**, **Always send** and
   **Never**. The default of the window is the safe one (Never). A switch in Settings shows the choice and
   changes it.
3. **Say what is sent.** Show the product, the version, the platform and the size of the dump, and say in
   words that a dump can contain parts of the pages that were open, even of private windows. Offer to show
   the details (the annotations) before sending.
4. **No upload without a choice, no upload for "Never", no upload while a prompt is open.** Dumps of a
   person who chose Never are deleted, not kept for later.
5. **Being signed out is not a reason to skip the upload**, and being signed in is not a reason to attach
   the account: the upload carries no account token and no account id, only the ingest key.
6. **Handle the answers**: `200` means done (delete the local dump); `429`, `503` and `408` mean try later,
   with a back-off; `4xx` other than those means the dump will never be accepted (too large, not a dump):
   delete it. A dump over 20 MiB should not be sent at all. `Content-Encoding: gzip` on the whole body
   saves bandwidth; minidumps compress well.
7. If the app reads annotations out of a stored dump, the `minidump` crate can read the Crashpad stream of
   the dump (`MinidumpCrashpadInfo`); otherwise send `prod`, `ver`, `plat` and `ptype` the app knows.

## Grouping

Reports are grouped by a signature: a readable text and a 16-digit hash of it. Two ways to get one.

1. **From the exception** (always; needs no symbol files). The `minidump` crate reads the dump and the
   signature is the crash reason and the place: `EXC_BAD_ACCESS / KERN_INVALID_ADDRESS | libcef.dylib+0x2468`,
   `EXCEPTION_ACCESS_VIOLATION_READ | chrome_elf.dll+0x1a2b3c`. The number is the offset of the crashing
   instruction inside its library, so a different load address (ASLR) gives the same signature, and a
   different build does not. A valid dump without an exception (a deliberate dump) is `no-exception`; one
   that cannot be read is `unparsed`, and so is one that goes past a bound of what the server reads
   (below), with the reason after it: `unparsed: a module record is larger than expected`. A group shows the
   plainest text of its reports, so the group `unparsed` is just that and each report lists its own reason.
2. **From the top frames** (when `SID_CRASH_STACKWALK` is set). The server runs
   `<tool> --json <copy of the dump>` (30 seconds at most, at most 8 MiB of output, an empty environment,
   the copy removed afterwards) and signs the top three frames of the crashing thread:
   `<reason> | module!function > module!function > module+0xoffset`. With symbol files the frames are
   function names, which stay the same from build to build. When the tool fails or says nothing usable, the
   signature of the first way is used. The tool is only started for a dump the first way could read.

**What is checked before a dump is read.** A minidump is a stranger's file, and the library that reads it
(`minidump`) allocates what the file says, once for each record that says it: a thousand module records that
all name the same 2 MiB region take two gigabytes, and a 20 MiB upload can ask for hundreds. Nothing reaches
the library until the server has walked the raw bytes itself (`src/prescan.rs`): the header, at most 1024
streams in the directory, and for the streams it reads (system info, exception, miscellaneous info, module
list) their sizes (at most 4 KiB each, a CPU context at most 64 KiB) and, for the module list, at most 4096
modules, each CodeView and miscellaneous record at most 8 KiB, each name at most 8 KiB, and all of them
together at most 2 MiB. A real dump is far inside this (a browser with 1500 libraries is a few hundred
kilobytes of module records). Past a bound the dump is not read at all: its signature is `unparsed` with the
reason, **and the report is still stored**. The library is then asked for those streams only.

`minidump-stackwalk` is Mozilla's `rust-minidump` tool (`cargo install minidump-stackwalk`). The server
passes no symbol path, so wrap the tool in a script to tell it where the symbols are (Breakpad `.sym`
files, which the Sid build would have to produce):

```sh
#!/bin/sh
# The tool reads every stream of the dump, which the checks above do not cover: cap what it may use.
ulimit -v 2000000
exec /usr/local/bin/minidump-stackwalk --symbols-path /srv/sid-symbols "$@"
```

and set `SID_CRASH_STACKWALK` to the script. The JSON that the server reads is the tool's `crash_info.type`
and the `frames` (`module`, `function`, `module_offset`) of `crashing_thread`, or of `threads[N]` when only
the thread's number is given. That shape was written down from the tool's documented output; it was not
run against the real tool here, so check one report after turning the hook on (the group's text shows what
was read).

## The admin

Everything under `/admin` needs `Authorization: Bearer <SID_CRASH_ADMIN_TOKEN>`, or HTTP Basic with the
token as the password (any user name), so that a browser can open the page. Wrong tokens are counted per
client and answered `429` after 20 in 15 minutes; the right token is never locked out. Without a configured
token the whole area is `404`.

| Request | Answer |
|---|---|
| `GET /admin` | a read-only HTML page: groups and the latest 100 reports (no script, no external resource; everything a client sent is escaped; `Content-Security-Policy: default-src 'none'`) |
| `GET /admin/reports?limit=&before=&signature=&product=&version=&platform=` | newest first, at most 200; `next_before` is the cursor for the next page |
| `GET /admin/reports/{id}` | one report with its annotations and the SHA-256 of its dump |
| `GET /admin/reports/{id}/minidump` | the dump, as a download |
| `DELETE /admin/reports/{id}` | `204`; the dump file goes too unless another report has the same dump |
| `GET /admin/groups` | per signature: count, distinct installs, first and last seen, versions |
| `GET /admin/stats` | reports and their cap, stored bytes (as counted for the cap) and their cap, what was accepted and refused since the start (`refused_storage` counts both caps) |
| `GET /healthz` | `200 ok`, no token |

Keep `/admin` off the open internet if you can (see the Caddy example). Dumps are opened with
`minidump-stackwalk`, `lldb`, WinDbg or Sentry-style tools; treat them as untrusted input there too.

## Running it

Data directory (back it up only if you want the reports; nothing else is in it that cannot be made again):

```
data/crash.db                       the rows (WAL mode: crash.db-wal and crash.db-shm sit next to it)
data/dumps/ab/cd/<sha256>.dmp       one file per distinct dump
data/tmp/                           short-lived copies for the stack-walking tool
```

- **Disk**: `SID_CRASH_MAX_STORAGE` caps what is stored: the dumps (each distinct one once) and, for every
  report, its annotations as JSON, its other text and 512 bytes for the row. The files on disk weigh about
  a quarter more than that (page rounding), plus up to 1 MiB of write-ahead log. CEF's own header puts a
  Windows dump at about 600 KB; expect a few hundred kilobytes to a few megabytes. When a cap is reached
  (`SID_CRASH_MAX_STORAGE`, or `SID_CRASH_MAX_REPORTS` reports) every upload gets `503` with
  `Retry-After: 3600` until reports expire or are deleted; the count is in `/admin/stats` and in the hourly
  log line. Uploads running at that moment can each pass the check, so the cap can be overshot by what
  they bring.
- **Upload places**: an upload holds one of `SID_CRASH_MAX_CONCURRENT_UPLOADS` places (and one of its
  client's `SID_CRASH_MAX_UPLOADS_PER_CLIENT`) from its first byte to its answer, at most
  `SID_CRASH_UPLOAD_TIMEOUT`, and only while it keeps up with `SID_CRASH_MIN_UPLOAD_RATE`. A client that
  sends a byte now and then does not keep a place. Raise the time (and lower the rate) if reports from
  slow links are cut: a 20 MiB dump needs 3 minutes at 100 KB/s.
- **Housekeeping**: the hourly sweep works in steps (500 reports, 200 files) and lets go of the database
  between them, so an upload waits for at most one step; the admin's lists and groups use a second database
  connection and never wait for an upload.
- **Memory**: one upload is held in memory while it is read (up to `SID_CRASH_MAX_DUMP + 1 MiB`, twice
  when gzipped). With the defaults the worst case is about 8 x 2 x 21 MiB; on a small machine lower
  `SID_CRASH_MAX_CONCURRENT_UPLOADS` to 4.
- **Behind Caddy**: set `SID_CRASH_TRUST_PROXY_HOPS=1`. Without a proxy leave it `0`; with a wrong value a
  client could choose its own address and walk around the limits.
- **Health check**: `GET /healthz`, or `sid-crash --healthcheck` (reads `SID_CRASH_BIND`, asks loopback,
  exits 0 or 1) for an image without `curl`.
- **Stop**: SIGTERM stops accepting, lets running uploads finish for 20 seconds, then leaves.
- **Keys**: to retire a build's key, remove it from `SID_CRASH_INGEST_KEYS` and restart; to add one, add it.

A Caddy site that keeps the admin to one address range and bounds the body:

```caddyfile
crash.example.com {
	request_body {
		max_size 22MB
	}
	@admin path /admin /admin/*
	@admin_denied {
		path /admin /admin/*
		not remote_ip 203.0.113.0/24
	}
	respond @admin_denied 404
	reverse_proxy 127.0.0.1:8082
}
```

Abuse and limits, honestly: the ingest key is public, so anyone can upload anything that starts with `MDMP`.
What stands in the way is the per-client rate, the global rate, the per-client share of places, the time
and speed an upload must keep to, the size caps, the checks before a dump is read, and the two caps on what
is kept (bytes, which count annotations and rows and not only dumps, and number of reports). A determined
attacker with many addresses can still fill a cap, and then real reports get `503` until the operator
deletes junk (`DELETE /admin/reports/{id}`), lowers `SID_CRASH_MAX_DUMP`, changes the key (the next app
build carries the new one) or filters at Caddy. Crash
collection failing is a nuisance, never a reason for the browser to misbehave: the client must treat every
non-`200` answer as "try later or give up".

## Limits of what was checked

- The multipart parser, the gzip limits, the rate limits, the storage, the retention sweep and the admin are
  covered by unit tests and by integration tests that run the whole service in process. Dumps in the tests
  are small minidumps built byte by byte with the structures of the `minidump` crate; a real Crashpad dump
  from Sid has not been read yet.
- The memory bomb (many module records naming one big region) is reproduced in `tests/memory.rs`, which
  measures the process: reading it with the library grew the process by 200 MiB, and now the dump is
  refused before the library sees it. The raw checks are tested bound by bound and with mutated dumps.
- The stack-walking hook is tested with stand-in programs and a written-down copy of the tool's JSON,
  not with `minidump-stackwalk` itself.
- Nothing was run against a real CEF upload, through Caddy, or on Windows or Linux (the service is portable
  Rust; file modes are only set on Unix).
