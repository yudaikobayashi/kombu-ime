// Kombu settings read directly by the input method (not part of Config).

use windows_sys::Win32::System::Registry::*;

const KEY: &str = r"Software\Kombu Project\Kombu";

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn always_japanese() -> bool {
    let mut v: u32 = 1;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w("AlwaysJapanese").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut v as *mut u32 as *mut _,
            &mut size,
        )
    };
    r != 0 || v != 0
}

pub fn set_always_japanese(on: bool) -> Result<(), String> {
    let v: u32 = on as u32;
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w("AlwaysJapanese").as_ptr(),
            REG_DWORD,
            &v as *const u32 as *const _,
            4,
        )
    };
    if r == 0 { Ok(()) } else { Err(format!("registry error {r}")) }
}

pub fn get_string(name: &str) -> String {
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w(name).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    if r != 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)])
}

pub fn set_string(name: &str, value: &str) -> Result<(), String> {
    let v = w(value);
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w(name).as_ptr(),
            REG_SZ,
            v.as_ptr() as *const _,
            (v.len() * 2) as u32,
        )
    };
    if r == 0 { Ok(()) } else { Err(format!("registry error {r}")) }
}

pub fn get_dword(name: &str, default: u32) -> u32 {
    let mut v: u32 = default;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut v as *mut u32 as *mut _,
            &mut size,
        )
    };
    if r == 0 { v } else { default }
}

pub fn set_dword(name: &str, value: u32) -> Result<(), String> {
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w(name).as_ptr(),
            REG_DWORD,
            &value as *const u32 as *const _,
            4,
        )
    };
    if r == 0 { Ok(()) } else { Err(format!("registry error {r}")) }
}
