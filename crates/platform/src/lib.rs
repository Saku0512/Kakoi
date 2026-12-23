//! Small OS boundary shared by the compiler, interpreter and CLI.
//! File identity is needed to avoid replacing source files through hard links.
#![deny(unsafe_op_in_unsafe_fn)]
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileSnapshot {
    pub identity: (u64, u128),
    pub links: u64,
    pub mode: u32,
}

pub fn snapshot(path: &Path) -> io::Result<FileSnapshot> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(FileSnapshot {
            identity: (metadata.dev(), u128::from(metadata.ino())),
            links: metadata.nlink(),
            mode: metadata.mode(),
        })
    }
    #[cfg(windows)]
    {
        windows::snapshot(path)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "file identity is unsupported on this host",
        ))
    }
}

/// Fill every byte or report the OS failure. No weak fallback is permitted.
#[cfg(windows)]
pub fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
    windows::fill_random(bytes)
}

#[cfg(windows)]
mod windows {
    use super::FileSnapshot;
    use std::{ffi::c_void, fs::File, io, os::windows::io::AsRawHandle, path::Path};

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct FileInformation {
        attributes: u32,
        created: FileTime,
        accessed: FileTime,
        written: FileTime,
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct FileIdInfo {
        volume: u64,
        identifier: [u8; 16],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInformation) -> i32;
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut FileIdInfo,
            size: u32,
        ) -> i32;
    }

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: *mut c_void, output: *mut u8, length: u32, flags: u32)
        -> i32;
    }

    pub(super) fn snapshot(path: &Path) -> io::Result<FileSnapshot> {
        let file = File::open(path)?;
        let handle = file.as_raw_handle();
        let mut info = FileInformation::default();
        let mut id = FileIdInfo::default();
        // SAFETY: file keeps a valid handle live, both output structures have
        // the Windows ABI layout and are writable for the duration of calls.
        if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0
            || unsafe {
                GetFileInformationByHandleEx(
                    handle,
                    18, // FileIdInfo: 128-bit ID works on NTFS and ReFS.
                    &mut id,
                    std::mem::size_of::<FileIdInfo>() as u32,
                )
            } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(FileSnapshot {
            identity: (id.volume, u128::from_le_bytes(id.identifier)),
            links: u64::from(info.links),
            mode: info.attributes,
        })
    }

    pub(super) fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
        for chunk in bytes.chunks_mut(u32::MAX as usize) {
            // SAFETY: the slice provides exactly length writable bytes and no
            // provider handle is required with SYSTEM_PREFERRED_RNG (0x2).
            let status = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    0x2,
                )
            };
            if status < 0 {
                return Err(io::Error::other(format!(
                    "BCryptGenRandom failed with NTSTATUS 0x{:08x}",
                    status as u32
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_links_have_the_same_identity() {
        let root = (0..256)
            .map(|i| {
                std::env::temp_dir().join(format!("kakoi-platform-{}-{i}", std::process::id()))
            })
            .find(|path| match fs::create_dir(path) {
                Ok(()) => true,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
                Err(e) => panic!("cannot create test directory: {e}"),
            })
            .expect("cannot allocate test directory");
        let first = root.join("source file");
        let other = root.join("linked file");
        fs::write(&first, b"source").unwrap();
        fs::hard_link(&first, &other).unwrap();
        let a = snapshot(&first).unwrap();
        let b = snapshot(&other).unwrap();
        assert_eq!(a.identity, b.identity);
        assert_eq!(a.links, 2);
        assert_eq!(b.links, 2);
        fs::remove_dir_all(root).unwrap();
    }
}
