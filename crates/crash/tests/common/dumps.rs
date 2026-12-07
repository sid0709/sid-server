//! Builders of small but real minidumps, and of dumps that are wrong on purpose.

use super::*;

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
