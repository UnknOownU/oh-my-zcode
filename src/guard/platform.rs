//! Bounded OS-specific FFI for stdin inspection and Windows user `PATH` registry access.
#![allow(
    unsafe_code,
    reason = "Bounded Win32 stdin/registry/broadcast FFI behind safe APIs; Unix needs none"
)]

#[cfg(windows)]
use std::io;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType};
#[cfg(windows)]
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

/// Return true when standard input is a pipe or a regular file (decision H3(c)).
#[cfg(windows)]
pub(super) fn stdin_is_pipe_or_file() -> bool {
    let stdin = io::stdin();
    // SAFETY: `stdin` owns a valid live standard handle for this synchronous read-only query.
    let kind = unsafe { GetFileType(stdin.as_raw_handle()) };
    matches!(kind, FILE_TYPE_PIPE | FILE_TYPE_DISK)
}

/// Return true when standard input is a FIFO pipe or a regular file (decision H9).
#[cfg(unix)]
pub(super) fn stdin_is_pipe_or_file() -> bool {
    use std::fs::File;
    use std::os::fd::AsFd;
    use std::os::unix::fs::FileTypeExt;

    let Ok(duplicate) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return false;
    };
    let Ok(meta) = File::from(duplicate).metadata() else {
        return false;
    };
    let kind = meta.file_type();
    kind.is_fifo() || kind.is_file()
}

/// Registry value type of `HKCU\Environment\Path`.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum PathKind {
    ExpandSz,
    Sz,
}

#[cfg(windows)]
impl PathKind {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::ExpandSz => "REG_EXPAND_SZ",
            Self::Sz => "REG_SZ",
        }
    }

    const fn raw(self) -> REG_VALUE_TYPE {
        match self {
            Self::ExpandSz => REG_EXPAND_SZ,
            Self::Sz => REG_SZ,
        }
    }
}

/// Raw `HKCU\Environment\Path` value and its preserved registry kind.
#[cfg(windows)]
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct UserPath {
    pub kind: PathKind,
    pub raw: String,
}

/// Where `guard install` / `guard uninstall` read and write the user `PATH` value.
#[cfg(windows)]
pub trait PathStore {
    /// Read the raw value, or `None` when it does not exist.
    fn read(&mut self) -> io::Result<Option<UserPath>>;
    /// Write the raw value with its kind.
    fn write(&mut self, value: &UserPath) -> io::Result<()>;
}

/// The real store: `HKCU\Environment\Path`, announced to new processes after each write.
#[cfg(windows)]
#[derive(Debug)]
pub struct RegistryPath;

#[cfg(windows)]
impl PathStore for RegistryPath {
    fn read(&mut self) -> io::Result<Option<UserPath>> {
        read_user_path()
    }

    fn write(&mut self, value: &UserPath) -> io::Result<()> {
        write_user_path(value)?;
        broadcast_environment_change();
        Ok(())
    }
}

#[cfg(windows)]
struct RegKey(HKEY);

#[cfg(windows)]
impl RegKey {
    fn open_environment(access: u32) -> io::Result<Self> {
        let subkey = wide("Environment");
        let mut handle: HKEY = std::ptr::null_mut();
        // SAFETY: `subkey` is NUL-terminated UTF-16; `handle` receives a valid key on success.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                access,
                &raw mut handle,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(win32_error(status));
        }
        Ok(Self(handle))
    }
}

#[cfg(windows)]
impl Drop for RegKey {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `RegOpenKeyExW` and is closed exactly once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Read `HKCU\Environment\Path` without expanding `%VAR%` references, preserving its kind.
#[cfg(windows)]
pub(super) fn read_user_path() -> io::Result<Option<UserPath>> {
    let key = RegKey::open_environment(KEY_READ)?;
    let name = wide("Path");
    let Some(bytes) = query_path_size(&key, &name)? else {
        return Ok(None);
    };
    let mut kind: REG_VALUE_TYPE = 0;
    let mut units = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut cap = u32::try_from(units.len() * 2).map_err(io::Error::other)?;
    // SAFETY: `units` holds `cap` writable bytes aligned for UTF-16LE registry string data.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &raw mut kind,
            units.as_mut_ptr().cast(),
            &raw mut cap,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(win32_error(status));
    }
    let raw = decode_utf16(&units, cap as usize)?;
    Ok(Some(UserPath {
        kind: decode_kind(kind)?,
        raw,
    }))
}

#[cfg(windows)]
fn query_path_size(key: &RegKey, name: &[u16]) -> io::Result<Option<u32>> {
    let mut kind: REG_VALUE_TYPE = 0;
    let mut bytes: u32 = 0;
    // SAFETY: size query with null data pointer is explicitly documented by `RegQueryValueExW`.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &raw mut kind,
            std::ptr::null_mut(),
            &raw mut bytes,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(win32_error(status));
    }
    Ok(Some(bytes))
}

#[cfg(windows)]
fn decode_utf16(units: &[u16], bytes: usize) -> io::Result<String> {
    let valid_units = bytes / 2;
    let slice = units.get(..valid_units).unwrap_or(units);
    let trimmed = slice
        .iter()
        .rposition(|&unit| unit != 0)
        .map_or(&[][..], |last| slice.get(..=last).unwrap_or(slice));
    String::from_utf16(trimmed).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "HKCU\\Environment\\Path contains invalid UTF-16",
        )
    })
}

/// Write `HKCU\Environment\Path` preserving its exact registry value kind (`REG_EXPAND_SZ`/`REG_SZ`).
#[cfg(windows)]
fn write_user_path(value: &UserPath) -> io::Result<()> {
    let key = RegKey::open_environment(KEY_SET_VALUE)?;
    let name = wide("Path");
    let encoded = wide(&value.raw);
    let byte_len = u32::try_from(encoded.len() * 2).map_err(io::Error::other)?;
    // SAFETY: `name` and `encoded` are NUL-terminated UTF-16 buffers valid for this call.
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            value.kind.raw(),
            encoded.as_ptr().cast(),
            byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(win32_error(status));
    }
    Ok(())
}

/// Broadcast `WM_SETTINGCHANGE` for `"Environment"` so newly started Windows processes pick it up.
#[cfg(windows)]
fn broadcast_environment_change() {
    let label = wide("Environment");
    let mut result: usize = 0;
    // SAFETY: `label` is a live NUL-terminated UTF-16 string for the duration of the call.
    let _ = unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            label.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            5000,
            &raw mut result,
        )
    };
}

#[cfg(windows)]
fn decode_kind(kind: REG_VALUE_TYPE) -> io::Result<PathKind> {
    match kind {
        REG_EXPAND_SZ => Ok(PathKind::ExpandSz),
        REG_SZ => Ok(PathKind::Sz),
        other => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unexpected HKCU\\Environment\\Path registry kind {other}"),
        )),
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn win32_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(i32::try_from(code).unwrap_or(1))
}
