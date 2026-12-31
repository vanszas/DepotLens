use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH, FindClose,
    FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMeta {
    pub size: u64,
    pub last_write_ft: u64,
}

#[derive(Debug, Clone)]
pub struct DirChild {
    pub name: String,
    pub name_lower: String,
    pub is_dir: bool,
    pub meta: FileMeta,
}

struct FindHandle(HANDLE);

impl Drop for FindHandle {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.is_null() {
            unsafe {
                FindClose(self.0);
            }
        }
    }
}

#[inline]
fn is_dot_or_dotdot(name: &[u16]) -> bool {
    (name.len() == 1 && name[0] == b'.' as u16)
        || (name.len() == 2 && name[0] == b'.' as u16 && name[1] == b'.' as u16)
}

#[inline]
fn wide_eq_ignore_ascii_case(wide: &[u16], ascii: &str) -> bool {
    let bytes = ascii.as_bytes();
    if wide.len() != bytes.len() {
        return false;
    }
    wide.iter()
        .zip(bytes.iter())
        .all(|(&w, &b)| w <= 0x7F && (w as u8).eq_ignore_ascii_case(&b))
}

fn build_search_pattern(dir: &Path) -> Vec<u16> {
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if !matches!(wide.last().copied(), Some(b) if b == b'\\' as u16 || b == b'/' as u16) {
        wide.push(b'\\' as u16);
    }
    wide.push(b'*' as u16);
    wide.push(0);
    wide
}

/// Fast single-directory enumeration using Win32 FindFirstFileExW:
/// - FindExInfoBasic (skips 8.3 short names)
/// - FIND_FIRST_EX_LARGE_FETCH (bigger kernel fetch buffer)
/// - Skips reparse points/junctions and ignored directories before recursion
/// - Returns children sorted case-insensitively by name_lower for O(N) lockstep merge
pub fn read_dir_sorted(dir: &Path, ignores: &[&str]) -> Vec<DirChild> {
    let pattern = build_search_pattern(dir);
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };

    let raw_handle = unsafe {
        FindFirstFileExW(
            pattern.as_ptr(),
            FindExInfoBasic,
            (&mut data as *mut WIN32_FIND_DATAW).cast(),
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };

    if raw_handle == INVALID_HANDLE_VALUE {
        let err = unsafe { GetLastError() };
        if err == ERROR_FILE_NOT_FOUND || err == ERROR_NO_MORE_FILES {
            return Vec::new();
        }
        return Vec::new();
    }

    let handle = FindHandle(raw_handle);
    let mut out = Vec::with_capacity(32);

    loop {
        let len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name_wide = &data.cFileName[..len];

        if !is_dot_or_dotdot(name_wide) {
            let attrs = data.dwFileAttributes;
            let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
            let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;

            if !is_reparse {
                if is_dir && ignores.iter().any(|ig| wide_eq_ignore_ascii_case(name_wide, ig)) {
                    // skip ignored build/noise dir completely
                } else {
                    let name = OsString::from_wide(name_wide)
                        .to_string_lossy()
                        .into_owned();
                    let name_lower = name.to_ascii_lowercase();
                    let size =
                        (u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow);
                    let last_write_ft = (u64::from(data.ftLastWriteTime.dwHighDateTime) << 32)
                        | u64::from(data.ftLastWriteTime.dwLowDateTime);
                    out.push(DirChild {
                        name,
                        name_lower,
                        is_dir,
                        meta: FileMeta {
                            size,
                            last_write_ft,
                        },
                    });
                }
            }
        }

        if unsafe { FindNextFileW(handle.0, &mut data) == 0 } {
            break;
        }
    }
    drop(handle);

    out.sort_unstable_by(|a, b| a.name_lower.cmp(&b.name_lower));
    out
}
