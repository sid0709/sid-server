//! Grouping: the same crash found in many reports gets the same signature.
//!
//! Two ways to get one, both from the minidump alone:
//!
//! 1. **From the exception** (always, needs no symbols): what went wrong (`EXC_BAD_ACCESS /
//!    KERN_INVALID_ADDRESS`, `EXCEPTION_ACCESS_VIOLATION_READ`, `SIGSEGV`) and where: the
//!    crashing module and the offset of the crashing instruction inside it. The offset changes
//!    with every build, so this groups well within one build and not across builds.
//! 2. **From the top frames** (when `SID_CRASH_STACKWALK` names a `minidump-stackwalk` binary):
//!    the tool is run on the dump and the top three frames of the crashing thread give the
//!    signature. With symbol files that names functions, which survive from build to build.
//!
//! A signature is its readable text plus a 16-digit hash of it, the form reports are grouped by.

use std::{path::Path, process::Stdio, time::Duration};

use axum::body::Bytes;
use minidump::{
    Minidump, MinidumpException, MinidumpMiscInfo, MinidumpModuleList, MinidumpSystemInfo, Module,
};
use serde_json::Value;
use tokio::{io::AsyncReadExt as _, process::Command};

use crate::{
    prescan::{self, Reject},
    store::{sha256_hex, write_temp_copy},
};

/// How long `minidump-stackwalk` may run.
pub const STACKWALK_TIMEOUT: Duration = Duration::from_secs(30);
/// How much of its output is read.
pub const STACKWALK_MAX_OUTPUT: u64 = 8 * 1024 * 1024;
/// How many frames make a signature.
const FRAMES: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// 16 hex digits, or one of the words `unparsed` and `no-exception`.
    pub id: String,
    /// What a person reads.
    pub text: String,
}

impl Signature {
    pub fn from_text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            id: sha256_hex(text.as_bytes())[..16].to_owned(),
            text,
        }
    }

    /// The dump could not be read as a minidump.
    pub fn unparsed() -> Self {
        Self::word("unparsed")
    }

    /// The dump is structured like a minidump but goes past a bound of what is read (see
    /// [`crate::prescan`]). Same id as [`Signature::unparsed`], with the reason in the text.
    pub fn unparsed_because(reason: &str) -> Self {
        Self {
            id: "unparsed".to_owned(),
            text: format!("unparsed: {reason}"),
        }
    }

    /// A valid minidump without an exception (a dump taken on purpose, not a crash).
    pub fn no_exception() -> Self {
        Self::word("no-exception")
    }

    fn word(word: &str) -> Self {
        Self {
            id: word.to_owned(),
            text: word.to_owned(),
        }
    }
}

/// How long reading a dump's exception may take before the dump is called unparsed.
pub const PARSE_TIMEOUT: Duration = Duration::from_secs(20);

/// [`from_dump`] on a blocking thread, with a time limit and with a panic in the parser
/// (it reads a stranger's bytes) turned into `unparsed`.
pub async fn tier1(dump: Bytes) -> Signature {
    let work = tokio::task::spawn_blocking(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| from_dump(&dump)))
    });
    match tokio::time::timeout(PARSE_TIMEOUT, work).await {
        Ok(Ok(Ok(signature))) => signature,
        _ => Signature::unparsed(),
    }
}

/// The signature from the exception alone. Never panics and never fails: what cannot be read
/// gives [`Signature::unparsed`].
///
/// The bytes are checked by [`prescan::scan`] before the `minidump` crate is let near them, and
/// the crate is only asked for the streams that check passed.
pub fn from_dump(bytes: &[u8]) -> Signature {
    let scan = match prescan::scan(bytes) {
        Ok(scan) => scan,
        Err(Reject::NotADump) => return Signature::unparsed(),
        Err(Reject::OverLimit(reason)) => return Signature::unparsed_because(reason),
    };
    let Ok(dump) = Minidump::read(bytes) else {
        return Signature::unparsed();
    };
    if !scan.exception {
        return Signature::no_exception();
    }
    let exception = match dump.get_stream::<MinidumpException>() {
        Ok(exception) => exception,
        Err(minidump::Error::StreamNotFound) => return Signature::no_exception(),
        Err(_) => return Signature::unparsed(),
    };
    let system = scan
        .system_info
        .then(|| dump.get_stream::<MinidumpSystemInfo>().ok())
        .flatten();
    let Some(system) = system else {
        let code = exception.raw.exception_record.exception_code;
        return Signature::from_text(format!("exception {code:#x} | unknown module"));
    };
    let reason = reason_head(
        &exception
            .get_crash_reason(system.os, system.cpu)
            .to_string(),
    );
    let misc = scan
        .misc_info
        .then(|| dump.get_stream::<MinidumpMiscInfo>().ok())
        .flatten();
    let instruction = exception
        .context(&system, misc.as_ref())
        .map(|context| context.get_instruction_pointer());
    let modules = scan
        .modules
        .then(|| dump.get_stream::<MinidumpModuleList>().ok())
        .flatten();
    let place = match (instruction, modules) {
        (Some(address), Some(modules)) => modules.module_at_address(address).map(|module| {
            let offset = address - module.base_address();
            format!("{}+{offset:#x}", file_name(&module.code_file()))
        }),
        _ => None,
    };
    Signature::from_text(format!(
        "{reason} | {}",
        place.as_deref().unwrap_or("unknown module")
    ))
}

/// The signature from the output of `minidump-stackwalk --json`: the crash type and the top
/// frames of the crashing thread (a frame is `module!function`, or `module+offset` without a
/// function; frames with neither are skipped). `None` when the text has no usable frame.
pub fn from_stackwalk_json(text: &str) -> Option<Signature> {
    let json: Value = serde_json::from_str(text).ok()?;
    let frames = json
        .pointer("/crashing_thread/frames")
        .and_then(Value::as_array)
        .or_else(|| {
            let index = json.pointer("/crash_info/crashing_thread")?.as_u64()?;
            json.pointer("/threads")?
                .as_array()?
                .get(usize::try_from(index).ok()?)?
                .get("frames")?
                .as_array()
        })?;
    let top: Vec<String> = frames.iter().filter_map(frame_text).take(FRAMES).collect();
    if top.is_empty() {
        return None;
    }
    let reason = json
        .pointer("/crash_info/type")
        .and_then(Value::as_str)
        .map(reason_head)
        .filter(|reason| !reason.is_empty());
    let frames = top.join(" > ");
    Some(Signature::from_text(match reason {
        Some(reason) => format!("{reason} | {frames}"),
        None => frames,
    }))
}

fn frame_text(frame: &Value) -> Option<String> {
    let text = |key: &str| {
        frame
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    match (text("module"), text("function"), text("module_offset")) {
        (Some(module), Some(function), _) => Some(format!("{}!{function}", file_name(module))),
        (Some(module), None, Some(offset)) => Some(format!("{}+{offset}", file_name(module))),
        (None, Some(function), _) => Some(function.to_owned()),
        _ => None,
    }
}

/// Runs `minidump-stackwalk --json` on a copy of the dump. `None` when the tool fails, takes
/// too long, prints too much or prints nothing usable.
pub async fn stackwalk(tool: &Path, tmp_dir: &Path, dump: &Bytes) -> Option<Signature> {
    stackwalk_with(tool, tmp_dir, dump, STACKWALK_TIMEOUT, STACKWALK_MAX_OUTPUT).await
}

pub async fn stackwalk_with(
    tool: &Path,
    tmp_dir: &Path,
    dump: &Bytes,
    timeout: Duration,
    max_output: u64,
) -> Option<Signature> {
    let (dir, copy) = (tmp_dir.to_owned(), dump.clone());
    let path = tokio::task::spawn_blocking(move || write_temp_copy(&dir, &copy))
        .await
        .ok()?
        .ok()?;
    let output = run_tool(tool, &path, timeout, max_output).await;
    let _ = tokio::fs::remove_file(&path).await;
    from_stackwalk_json(&output?)
}

async fn run_tool(tool: &Path, dump: &Path, timeout: Duration, max_output: u64) -> Option<String> {
    let mut child = Command::new(tool)
        .arg("--json")
        .arg(dump)
        // The tool reads an attacker's file: it gets no secrets from this process's environment.
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let read = async {
        let mut output = Vec::new();
        (&mut stdout)
            .take(max_output + 1)
            .read_to_end(&mut output)
            .await
            .ok()?;
        (output.len() as u64 <= max_output).then_some(output)
    };
    let output = match tokio::time::timeout(timeout, read).await {
        Ok(Some(output)) => output,
        _ => {
            let _ = child.kill().await;
            return None;
        }
    };
    let status = match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
        Ok(Ok(status)) => status,
        _ => {
            let _ = child.kill().await;
            return None;
        }
    };
    if !status.success() {
        return None;
    }
    String::from_utf8(output).ok()
}

/// The reason without its details: `EXC_BAD_ACCESS / KERN_INVALID_ADDRESS` stays,
/// `EXC_RESOURCE / RESOURCE_TYPE_CPU / interval: 3s CPU limit: 50%` keeps two parts, so that
/// numbers that differ from crash to crash do not split a group.
pub fn reason_head(reason: &str) -> String {
    reason
        .split(" / ")
        .take(2)
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" / ")
}

/// The last component of a path written with `/` or `\`.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `minidump-stackwalk --json` prints, cut down to the parts the grouping reads.
    const STACKWALK_JSON: &str = r#"{
        "status": "OK",
        "crash_info": {"type": "EXCEPTION_ACCESS_VIOLATION_READ", "address": "0x0", "crashing_thread": 1},
        "crashing_thread": {"thread_index": 1, "frames": [
            {"frame": 0, "module": "libcef.dylib", "function": "net::HttpCache::Transaction::DoLoop", "module_offset": "0x1a2b3c", "offset": "0x10a2b3c", "trust": "context"},
            {"frame": 1, "module": "C:\\app\\chrome_elf.dll", "function": null, "module_offset": "0x44", "offset": "0x7ff044"},
            {"frame": 2, "module": null, "function": null, "offset": "0x7fff0000"},
            {"frame": 3, "module": null, "function": "base::OnceCallback::Run", "offset": "0x1"},
            {"frame": 4, "module": "sid", "function": "main", "offset": "0x2"}
        ]},
        "threads": []
    }"#;

    #[test]
    fn a_signature_is_its_text_and_a_hash_of_it() {
        let one = Signature::from_text("A | b+0x1");
        assert_eq!(one.id.len(), 16);
        assert!(one.id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(one, Signature::from_text("A | b+0x1"));
        assert_ne!(one.id, Signature::from_text("A | b+0x2").id);
        assert_eq!(Signature::unparsed().id, "unparsed");
        assert_eq!(Signature::no_exception().text, "no-exception");
    }

    #[test]
    fn reasons_keep_two_parts_and_paths_keep_their_last_name() {
        assert_eq!(
            reason_head("EXC_BAD_ACCESS / KERN_INVALID_ADDRESS"),
            "EXC_BAD_ACCESS / KERN_INVALID_ADDRESS"
        );
        assert_eq!(
            reason_head("EXC_RESOURCE / RESOURCE_TYPE_CPU / FLAVOR interval: 3s CPU limit: 50%"),
            "EXC_RESOURCE / RESOURCE_TYPE_CPU"
        );
        assert_eq!(reason_head("SIGSEGV"), "SIGSEGV");
        assert_eq!(
            file_name("/Applications/Sid.app/Contents/Frameworks/libcef.dylib"),
            "libcef.dylib"
        );
        assert_eq!(
            file_name("C:\\Program Files\\Sid\\chrome_elf.dll"),
            "chrome_elf.dll"
        );
        assert_eq!(file_name("sid"), "sid");
    }

    #[test]
    fn stackwalk_output_gives_the_top_three_usable_frames() {
        let signature = from_stackwalk_json(STACKWALK_JSON).unwrap();
        assert_eq!(
            signature.text,
            "EXCEPTION_ACCESS_VIOLATION_READ | libcef.dylib!net::HttpCache::Transaction::DoLoop > chrome_elf.dll+0x44 > base::OnceCallback::Run"
        );
        assert_eq!(signature.id.len(), 16);
    }

    #[test]
    fn stackwalk_output_may_name_the_thread_by_index() {
        let json = r#"{"crash_info": {"crashing_thread": 1},
            "threads": [{"frames": [{"module": "a", "function": "wrong"}]},
                        {"frames": [{"module": "b", "function": "right"}]}]}"#;
        assert_eq!(from_stackwalk_json(json).unwrap().text, "b!right");
    }

    #[test]
    fn stackwalk_output_without_frames_or_not_json_is_no_signature() {
        assert!(from_stackwalk_json("").is_none());
        assert!(from_stackwalk_json("not json").is_none());
        assert!(from_stackwalk_json("{}").is_none());
        assert!(from_stackwalk_json(r#"{"crashing_thread": {"frames": []}}"#).is_none());
        assert!(
            from_stackwalk_json(r#"{"crashing_thread": {"frames": [{"offset": "0x1"}]}}"#)
                .is_none()
        );
        assert!(
            from_stackwalk_json(r#"{"crash_info": {"crashing_thread": 9}, "threads": []}"#)
                .is_none()
        );
    }

    #[test]
    fn what_is_not_a_minidump_is_unparsed_and_a_dump_without_exception_says_so() {
        assert_eq!(from_dump(b""), Signature::unparsed());
        assert_eq!(from_dump(b"MDMP"), Signature::unparsed());
        assert_eq!(from_dump(&[0xff; 4096]), Signature::unparsed());
        // A header with no streams.
        let mut header = Vec::new();
        header.extend_from_slice(b"MDMP");
        header.extend_from_slice(&0xa793u32.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes()); // stream count
        header.extend_from_slice(&32u32.to_le_bytes()); // directory rva
        header.extend_from_slice(&[0; 12]); // checksum, time, flags (lower half)
        header.extend_from_slice(&[0; 4]);
        assert_eq!(header.len(), 32);
        assert_eq!(from_dump(&header), Signature::no_exception());
    }

    #[cfg(unix)]
    mod tool {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        /// A script that was just written must not be executed while another thread forks
        /// (Linux answers "text file busy"): these tests take turns.
        static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

        fn script(dir: &Path, body: &str) -> std::path::PathBuf {
            let path = dir.join("fake-stackwalk");
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        #[tokio::test]
        async fn a_working_tool_gives_a_signature_and_leaves_no_copy() {
            let _turn = TURN.lock().await;
            let dir = tempfile::tempdir().unwrap();
            let tmp = dir.path().join("tmp");
            std::fs::create_dir(&tmp).unwrap();
            std::fs::write(dir.path().join("out.json"), STACKWALK_JSON).unwrap();
            // The tool gets `--json <dump>` (a non-empty file) and the environment is empty: a
            // test process always has HOME, so seeing it here would mean the clearing failed.
            let tool = script(
                dir.path(),
                &format!(
                    "[ \"$1\" = \"--json\" ] && [ -s \"$2\" ] && [ -z \"$HOME\" ] && cat {}/out.json",
                    dir.path().display()
                ),
            );
            let dump = Bytes::from_static(b"MDMP-not-a-real-dump-just-bytes");
            let signature = stackwalk(&tool, &tmp, &dump).await.unwrap();
            assert!(
                signature
                    .text
                    .starts_with("EXCEPTION_ACCESS_VIOLATION_READ | libcef.dylib!")
            );
            assert_eq!(
                std::fs::read_dir(&tmp).unwrap().count(),
                0,
                "the copy is removed"
            );
        }

        #[tokio::test]
        async fn a_failing_slow_or_chatty_tool_gives_nothing() {
            let _turn = TURN.lock().await;
            let dir = tempfile::tempdir().unwrap();
            let tmp = dir.path().join("tmp");
            std::fs::create_dir(&tmp).unwrap();
            let dump = Bytes::from_static(b"MDMP-not-a-real-dump-just-bytes");
            let quick = Duration::from_secs(10);

            let failing = script(dir.path(), "echo '{}' ; exit 1");
            assert!(
                stackwalk_with(&failing, &tmp, &dump, quick, 1 << 20)
                    .await
                    .is_none()
            );

            let missing = dir.path().join("does-not-exist");
            assert!(
                stackwalk_with(&missing, &tmp, &dump, quick, 1 << 20)
                    .await
                    .is_none()
            );

            let slow = script(dir.path(), "sleep 30");
            let started = std::time::Instant::now();
            assert!(
                stackwalk_with(&slow, &tmp, &dump, Duration::from_millis(300), 1 << 20)
                    .await
                    .is_none()
            );
            assert!(started.elapsed() < Duration::from_secs(10));

            let chatty = script(dir.path(), "yes '{\"padding\": 1}' | head -c 5000000");
            assert!(
                stackwalk_with(&chatty, &tmp, &dump, quick, 1000)
                    .await
                    .is_none()
            );
            assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);
        }
    }
}
