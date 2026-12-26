//! Values in the signed-in person's own part of the registry. Nothing system-wide.

use std::ffi::c_void;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ENUMERATE_SUB_KEYS, REG_ROUTINE_FLAGS, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegDeleteKeyValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::util::{from_wide, wide};

/// The value as it is stored, if it is of this kind and not longer than `N` elements.
fn read<T: Copy + Default, const N: usize>(key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<T>> {
    let (key, name) = (wide(key), wide(name));
    let mut buffer = [T::default(); N];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the strings are null-terminated; the buffer and its size in bytes are passed together. `T` is a plain number
    // (see the callers), for which any bytes will do.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            kind,
            None,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then(|| buffer[..(size as usize / size_of::<T>()).min(N)].to_vec())
}

pub fn read_string(key: &str, name: &str) -> Option<String> {
    read::<u16, 1024>(key, name, RRF_RT_REG_SZ).map(|text| from_wide(&text))
}

pub fn read_number(key: &str, name: &str) -> Option<u32> {
    read::<u32, 1>(key, name, RRF_RT_REG_DWORD)?.first().copied()
}

pub fn read_bytes(key: &str, name: &str) -> Option<Vec<u8>> {
    read::<u8, 2048>(key, name, RRF_RT_REG_BINARY)
}

pub fn write_string(key: &str, name: &str, value: &str) -> bool {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: the strings are null-terminated and the value's size in bytes is passed with it.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            REG_SZ.0,
            Some(value.as_ptr().cast::<c_void>()),
            (value.len() * 2) as u32,
        )
    };
    status == ERROR_SUCCESS
}

/// Removes a value. Already absent counts as removed.
pub fn delete_value(key: &str, name: &str) -> bool {
    let (wide_key, wide_name) = (wide(key), wide(name));
    // SAFETY: the strings are null-terminated.
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(wide_key.as_ptr()), PCWSTR(wide_name.as_ptr())) };
    status == ERROR_SUCCESS || read_string(key, name).is_none()
}

/// The names of the keys directly below this one. Empty when it is absent or cannot be read.
pub fn subkeys(key: &str) -> Vec<String> {
    let wide_key = wide(key);
    let mut open = HKEY::default();
    // SAFETY: the string is null-terminated, and `open` is where the handle goes.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(wide_key.as_ptr()), None, KEY_ENUMERATE_SUB_KEYS, &mut open) };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut names = Vec::new();
    // A key name is at most 255 characters long.
    let mut buffer = [0u16; 256];
    for index in 0.. {
        let mut size = buffer.len() as u32;
        // SAFETY: the handle is open; the buffer and its size in characters are passed together, and `size` says how much was written.
        let status = unsafe { RegEnumKeyExW(open, index, Some(PWSTR(buffer.as_mut_ptr())), &mut size, None, None, None, None) };
        if status != ERROR_SUCCESS {
            break;
        }
        names.push(from_wide(&buffer[..(size as usize).min(buffer.len())]));
    }
    // SAFETY: the handle was opened above and is not used again.
    let _ = unsafe { RegCloseKey(open) };
    names
}
