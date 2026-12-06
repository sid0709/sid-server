//! Shared by the integration tests: a started service, a tiny HTTP client over a raw socket, a
//! multipart body builder and a builder of small but real minidumps.
#![allow(dead_code)]

use std::{net::SocketAddr, time::Duration};

use minidump::format as md;
use scroll::{LE, Pwrite, ctx::SizeWith};
use sid_crash::{Config, IngestKey};
use sid_svc::shutdown::Shutdown;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};

pub const KEY: &str = "sidmac-0123456789abcdef";
pub const WINDOWS_KEY: &str = "sidwin-fedcba9876543210";
pub const ADMIN: &str = "test-admin-token-0123456789";
pub const BOUNDARY: &str = "---MultipartBoundary-00112233445566778899aabbccddeeff---";

pub struct TestApp {
    pub addr: SocketAddr,
    pub dir: tempfile::TempDir,
    pub shutdown: Shutdown,
    handle: JoinHandle<Result<(), sid_crash::RunError>>,
}

impl TestApp {
    pub fn data_dir(&self) -> &std::path::Path {
        self.dir.path()
    }

    /// Stops the service and waits for it.
    pub async fn stop(self) -> tempfile::TempDir {
        self.shutdown.trigger();
        tokio::time::timeout(Duration::from_secs(10), self.handle)
            .await
            .expect("the service stops")
            .expect("the service task")
            .expect("the service ends well");
        self.dir
    }
}

pub fn base_config(dir: &std::path::Path) -> Config {
    let mut config = Config::new(
        dir.to_path_buf(),
        vec![
            IngestKey::new("macos", KEY).unwrap(),
            IngestKey::new("windows", WINDOWS_KEY).unwrap(),
        ],
    );
    config.admin_token = Some(ADMIN.to_owned());
    // Generous unless a test is about limits.
    config.rate_per_ip = 1000;
    config.rate_global = 100_000;
    config
}

pub async fn start() -> TestApp {
    start_with(|_| {}).await
}

pub async fn start_with(tweak: impl FnOnce(&mut Config)) -> TestApp {
    let dir = tempfile::tempdir().unwrap();
    start_in(dir, tweak).await
}

pub async fn start_in(dir: tempfile::TempDir, tweak: impl FnOnce(&mut Config)) -> TestApp {
    let mut config = base_config(dir.path());
    tweak(&mut config);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let shutdown = Shutdown::new();
    let handle = tokio::spawn(sid_crash::run(config, listener, shutdown.clone()));
    TestApp {
        addr,
        dir,
        shutdown,
        handle,
    }
}

// ---------------------------------------------------------------- HTTP

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|error| panic!("not JSON ({error}): {}", self.text()))
    }
}

/// One request, one answer, over a fresh connection.
pub async fn send(
    addr: SocketAddr,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut head =
        format!("{method} {target} HTTP/1.1\r\nHost: crash.test\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if method == "POST" || !body.is_empty() {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
    read_reply(&mut stream).await
}

/// Only the head of a request that announces `announced` bytes of body and sends none.
pub async fn send_head_only(
    addr: SocketAddr,
    target: &str,
    headers: &[(&str, &str)],
    announced: usize,
) -> Reply {
    let mut head = format!(
        "POST {target} HTTP/1.1\r\nHost: crash.test\r\nConnection: close\r\nContent-Length: {announced}\r\n"
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    read_reply(&mut stream).await
}

pub async fn read_reply(stream: &mut TcpStream) -> Reply {
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut raw))
        .await
        .expect("an answer in time")
        .expect("the answer can be read");
    parse_reply(&raw)
}

pub fn parse_reply(raw: &[u8]) -> Reply {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no complete answer: {:?}", String::from_utf8_lossy(raw)));
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .expect("a status line");
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        .collect();
    let mut body = raw[split + 4..].to_vec();
    if headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("transfer-encoding") && value.contains("chunked")
    }) {
        body = dechunk(&body);
    }
    Reply {
        status,
        headers,
        body,
    }
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(line_end) = data.windows(2).position(|window| window == b"\r\n") else {
            return out;
        };
        let size = usize::from_str_radix(String::from_utf8_lossy(&data[..line_end]).trim(), 16)
            .unwrap_or(0);
        data = &data[line_end + 2..];
        if size == 0 || data.len() < size {
            return out;
        }
        out.extend_from_slice(&data[..size]);
        data = data.get(size + 2..).unwrap_or_default();
    }
}

pub fn bearer() -> (&'static str, String) {
    ("Authorization", format!("Bearer {ADMIN}"))
}

pub async fn admin_get(addr: SocketAddr, target: &str) -> Reply {
    let (name, value) = bearer();
    send(addr, "GET", target, &[(name, value.as_str())], b"").await
}

// ---------------------------------------------------------------- multipart

pub fn content_type() -> String {
    format!("multipart/form-data; boundary={BOUNDARY}")
}

/// A body like Crashpad's: annotations first, then the dump as a file part.
pub fn multipart(fields: &[(&str, &str)], dump: Option<&[u8]>) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some(dump) = dump {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_file_minidump\"; filename=\"0123abcd.dmp\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(dump);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// What Crashpad sends for the browser process of Sid on a Mac.
pub fn crashpad_fields() -> Vec<(&'static str, &'static str)> {
    vec![
        ("prod", "Sid"),
        ("ver", "2.0.0"),
        ("plat", "Mac OS X"),
        ("ptype", "browser"),
        ("channel", "stable"),
        ("guid", "e5f2c1d0-7b3a-4c1e-9d55-0a1b2c3d4e5f"),
        ("num-switches", "2"),
        ("switch-1", "--no-sandbox-is-not-here"),
        ("switch-2", "--lang=ko"),
    ]
}

/// A valid upload request for `target` (with the key in the query).
pub async fn upload(addr: SocketAddr, dump: &[u8], key: &str) -> Reply {
    let body = multipart(&crashpad_fields(), Some(dump));
    send(
        addr,
        "POST",
        &format!("/submit?key={key}"),
        &[("Content-Type", &content_type())],
        &body,
    )
    .await
}

// ---------------------------------------------------------------- minidumps

/// What to put in a small minidump: one system-info stream, one module, one exception with a
/// CPU context whose instruction pointer is `base + offset`.
pub struct DumpSpec<'a> {
    pub platform_id: u32,
    pub architecture: u16,
    pub exception_code: u32,
    pub exception_flags: u32,
    pub exception_information: &'a [u64],
    pub module_name: &'a str,
    pub module_base: u64,
    pub module_size: u32,
    pub instruction: u64,
}

impl DumpSpec<'_> {
    /// A Windows access violation (a read) inside `chrome_elf.dll` at `base + 0x1a2b3c`.
    pub fn windows_access_violation() -> DumpSpec<'static> {
        DumpSpec {
            platform_id: 2,
            architecture: 9,
            exception_code: 0xC000_0005,
            exception_flags: 0,
            exception_information: &[0, 0x10],
            module_name: "C:\\Program Files\\Sid\\chrome_elf.dll",
            module_base: 0x7ff6_0000_0000,
            module_size: 0x0100_0000,
            instruction: 0x7ff6_0000_0000 + 0x1a2b3c,
        }
    }

    /// A Mac bad access inside `libcef.dylib`.
    pub fn mac_bad_access() -> DumpSpec<'static> {
        DumpSpec {
            platform_id: 0x8101,
            architecture: 9,
            exception_code: 1,
            exception_flags: 1,
            exception_information: &[],
            module_name: "/Applications/Sid.app/Contents/Frameworks/libcef.dylib",
            module_base: 0x1_0000_0000,
            module_size: 0x0400_0000,
            instruction: 0x1_0000_0000 + 0x2468,
        }
    }
}

fn size_of<T: SizeWith<scroll::Endian>>() -> usize {
    T::size_with(&LE)
}

/// A minidump with a system-info, a module-list and an exception stream, padded to at least
/// `min_size` bytes at the end (the padding is not a stream: parsers ignore it).
pub fn crash_dump(spec: &DumpSpec<'_>, min_size: usize) -> Vec<u8> {
    let header = 32;
    let directory = 3 * 12;
    let system_at = header + directory;
    let system_size = size_of::<md::MINIDUMP_SYSTEM_INFO>();
    let modules_at = system_at + system_size;
    let modules_size = 4 + size_of::<md::MINIDUMP_MODULE>();
    let name_at = modules_at + modules_size;
    let name: Vec<u16> = spec.module_name.encode_utf16().collect();
    let name_size = 4 + name.len() * 2 + 2;
    let exception_at = name_at + name_size;
    let exception_size = size_of::<md::MINIDUMP_EXCEPTION_STREAM>();
    let context_at = exception_at + exception_size;
    let context_size = size_of::<md::CONTEXT_AMD64>();
    let total = (context_at + context_size).max(min_size);
    let mut buffer = vec![0u8; total];

    buffer
        .pwrite_with(
            md::MINIDUMP_HEADER {
                signature: md::MINIDUMP_SIGNATURE,
                version: md::MINIDUMP_VERSION,
                stream_count: 3,
                stream_directory_rva: header as u32,
                checksum: 0,
                time_date_stamp: 1_800_000_000,
                flags: 0,
            },
            0,
            LE,
        )
        .unwrap();
    let entries = [
        (
            md::MINIDUMP_STREAM_TYPE::SystemInfoStream as u32,
            system_at,
            system_size,
        ),
        (
            md::MINIDUMP_STREAM_TYPE::ModuleListStream as u32,
            modules_at,
            modules_size,
        ),
        (
            md::MINIDUMP_STREAM_TYPE::ExceptionStream as u32,
            exception_at,
            exception_size,
        ),
    ];
    for (index, (kind, at, size)) in entries.into_iter().enumerate() {
        buffer
            .pwrite_with(
                md::MINIDUMP_DIRECTORY {
                    stream_type: kind,
                    location: md::MINIDUMP_LOCATION_DESCRIPTOR {
                        data_size: size as u32,
                        rva: at as u32,
                    },
                },
                header + index * 12,
                LE,
            )
            .unwrap();
    }

    buffer
        .pwrite_with(
            md::MINIDUMP_SYSTEM_INFO {
                processor_architecture: spec.architecture,
                processor_level: 6,
                processor_revision: 0,
                number_of_processors: 8,
                product_type: 1,
                major_version: 10,
                minor_version: 0,
                build_number: 22631,
                platform_id: spec.platform_id,
                csd_version_rva: 0,
                suite_mask: 0,
                reserved2: 0,
                cpu: md::CPU_INFORMATION { data: [0; 24] },
            },
            system_at,
            LE,
        )
        .unwrap();

    buffer.pwrite_with(1u32, modules_at, LE).unwrap();
    buffer
        .pwrite_with(
            md::MINIDUMP_MODULE {
                base_of_image: spec.module_base,
                size_of_image: spec.module_size,
                module_name_rva: name_at as u32,
                ..Default::default()
            },
            modules_at + 4,
            LE,
        )
        .unwrap();
    buffer
        .pwrite_with((name.len() * 2) as u32, name_at, LE)
        .unwrap();
    for (index, unit) in name.iter().enumerate() {
        buffer
            .pwrite_with(*unit, name_at + 4 + index * 2, LE)
            .unwrap();
    }

    let mut information = [0u64; 15];
    information[..spec.exception_information.len()].copy_from_slice(spec.exception_information);
    buffer
        .pwrite_with(
            md::MINIDUMP_EXCEPTION_STREAM {
                thread_id: 1,
                __align: 0,
                exception_record: md::MINIDUMP_EXCEPTION {
                    exception_code: spec.exception_code,
                    exception_flags: spec.exception_flags,
                    exception_record: 0,
                    exception_address: spec.instruction,
                    number_parameters: spec.exception_information.len() as u32,
                    __align: 0,
                    exception_information: information,
                },
                thread_context: md::MINIDUMP_LOCATION_DESCRIPTOR {
                    data_size: context_size as u32,
                    rva: context_at as u32,
                },
            },
            exception_at,
            LE,
        )
        .unwrap();
    buffer
        .pwrite_with(
            md::CONTEXT_AMD64 {
                context_flags: 0x0010_0003,
                rip: spec.instruction,
                rsp: 0x7ff0_0000,
                ..Default::default()
            },
            context_at,
            LE,
        )
        .unwrap();
    buffer
}

/// Just the 32-byte header: a valid minidump with no streams.
pub fn header_only_dump() -> Vec<u8> {
    let mut header = vec![0u8; 32];
    header
        .pwrite_with(
            md::MINIDUMP_HEADER {
                signature: md::MINIDUMP_SIGNATURE,
                version: md::MINIDUMP_VERSION,
                stream_count: 0,
                stream_directory_rva: 32,
                checksum: 0,
                time_date_stamp: 0,
                flags: 0,
            },
            0,
            LE,
        )
        .unwrap();
    header
}

/// Starts like a minidump and is not one.
pub fn bogus_dump() -> Vec<u8> {
    let mut dump = b"MDMP".to_vec();
    dump.extend(std::iter::repeat_n(0xAB, 200));
    dump
}

/// A dump of the shape that made the minidump crate allocate `modules` times `filler` bytes: a
/// module list of `modules` entries whose CodeView record all point at one `filler`-byte region
/// at the end of the file. The dump itself is only about `filler` bytes long.
pub fn bomb_dump(modules: usize, filler: usize, image_size: u32) -> Vec<u8> {
    let header = 32;
    let system_at = header + 3 * 12;
    let system_size = size_of::<md::MINIDUMP_SYSTEM_INFO>();
    let modules_at = system_at + system_size;
    let module_size = size_of::<md::MINIDUMP_MODULE>();
    let modules_len = 4 + modules * module_size;
    let name_at = modules_at + modules_len;
    let name: Vec<u16> = "libcef.dylib".encode_utf16().collect();
    let exception_at = name_at + 4 + name.len() * 2 + 2;
    let exception_size = size_of::<md::MINIDUMP_EXCEPTION_STREAM>();
    let context_at = exception_at + exception_size;
    let filler_at = context_at + size_of::<md::CONTEXT_AMD64>();
    let mut buffer = vec![0u8; filler_at + filler];

    buffer
        .pwrite_with(
            md::MINIDUMP_HEADER {
                signature: md::MINIDUMP_SIGNATURE,
                version: md::MINIDUMP_VERSION,
                stream_count: 3,
                stream_directory_rva: header as u32,
                checksum: 0,
                time_date_stamp: 1_800_000_000,
                flags: 0,
            },
            0,
            LE,
        )
        .unwrap();
    let entries = [
        (
            md::MINIDUMP_STREAM_TYPE::SystemInfoStream as u32,
            system_at,
            system_size,
        ),
        (
            md::MINIDUMP_STREAM_TYPE::ModuleListStream as u32,
            modules_at,
            modules_len,
        ),
        (
            md::MINIDUMP_STREAM_TYPE::ExceptionStream as u32,
            exception_at,
            exception_size,
        ),
    ];
    for (index, (kind, at, size)) in entries.into_iter().enumerate() {
        buffer
            .pwrite_with(
                md::MINIDUMP_DIRECTORY {
                    stream_type: kind,
                    location: md::MINIDUMP_LOCATION_DESCRIPTOR {
                        data_size: size as u32,
                        rva: at as u32,
                    },
                },
                header + index * 12,
                LE,
            )
            .unwrap();
    }
    buffer
        .pwrite_with(
            md::MINIDUMP_SYSTEM_INFO {
                processor_architecture: 9,
                processor_level: 6,
                processor_revision: 0,
                number_of_processors: 8,
                product_type: 1,
                major_version: 10,
                minor_version: 0,
                build_number: 22631,
                platform_id: 2,
                csd_version_rva: 0,
                suite_mask: 0,
                reserved2: 0,
                cpu: md::CPU_INFORMATION { data: [0; 24] },
            },
            system_at,
            LE,
        )
        .unwrap();
    buffer.pwrite_with(modules as u32, modules_at, LE).unwrap();
    for index in 0..modules {
        buffer
            .pwrite_with(
                md::MINIDUMP_MODULE {
                    base_of_image: 0x1_0000_0000 + (index as u64) * 0x1000,
                    size_of_image: image_size,
                    module_name_rva: name_at as u32,
                    cv_record: md::MINIDUMP_LOCATION_DESCRIPTOR {
                        data_size: filler as u32,
                        rva: filler_at as u32,
                    },
                    ..Default::default()
                },
                modules_at + 4 + index * module_size,
                LE,
            )
            .unwrap();
    }
    buffer
        .pwrite_with((name.len() * 2) as u32, name_at, LE)
        .unwrap();
    for (index, unit) in name.iter().enumerate() {
        buffer
            .pwrite_with(*unit, name_at + 4 + index * 2, LE)
            .unwrap();
    }
    let mut information = [0u64; 15];
    information[0] = 0;
    buffer
        .pwrite_with(
            md::MINIDUMP_EXCEPTION_STREAM {
                thread_id: 1,
                __align: 0,
                exception_record: md::MINIDUMP_EXCEPTION {
                    exception_code: 0xC000_0005,
                    exception_flags: 0,
                    exception_record: 0,
                    exception_address: 0x1_0000_0100,
                    number_parameters: 1,
                    __align: 0,
                    exception_information: information,
                },
                thread_context: md::MINIDUMP_LOCATION_DESCRIPTOR {
                    data_size: size_of::<md::CONTEXT_AMD64>() as u32,
                    rva: context_at as u32,
                },
            },
            exception_at,
            LE,
        )
        .unwrap();
    buffer
        .pwrite_with(
            md::CONTEXT_AMD64 {
                context_flags: 0x0010_0003,
                rip: 0x1_0000_0100,
                rsp: 0x7ff0_0000,
                ..Default::default()
            },
            context_at,
            LE,
        )
        .unwrap();
    buffer
}
