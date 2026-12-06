// Talks to the running conversion server over its named pipe.
// One request per connection, as the Mozc client does.

use crate::proto::{commands, config::Config, ipc::IpcPathInfo};
use commands::input::CommandType;
use prost::Message;
use std::path::PathBuf;
use std::ptr::null;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_PIPE_BUSY, GENERIC_READ, GENERIC_WRITE, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, OPEN_EXISTING, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    WriteFile,
};
use windows_sys::Win32::System::Pipes::{
    PIPE_READMODE_MESSAGE, SetNamedPipeHandleState, WaitNamedPipeW,
};

pub fn profile_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    PathBuf::from(home).join("AppData").join("LocalLow").join("Kombu")
}

fn pipe_name() -> Result<String, String> {
    let bytes = std::fs::read(profile_dir().join("session.ipc"))
        .map_err(|e| format!("session.ipc: {e}"))?;
    let info = IpcPathInfo::decode(bytes.as_slice()).map_err(|e| e.to_string())?;
    let key = info.key.ok_or("no key")?;
    Ok(format!(r"\\.\pipe\kombu.{key}.session"))
}

struct Pipe(HANDLE);
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn open() -> Result<Pipe, String> {
    let name = wide(&pipe_name()?);
    for _ in 0..5 {
        let h = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        if h != INVALID_HANDLE_VALUE {
            let mode = PIPE_READMODE_MESSAGE;
            unsafe { SetNamedPipeHandleState(h, &mode, null(), null()) };
            return Ok(Pipe(h));
        }
        let err = unsafe { GetLastError() };
        if err != ERROR_PIPE_BUSY {
            return Err(format!("server not running ({err})"));
        }
        unsafe { WaitNamedPipeW(name.as_ptr(), 1000) };
    }
    Err("server busy".into())
}

fn call(input: &commands::Input) -> Result<commands::Output, String> {
    let pipe = open()?;
    let req = input.encode_to_vec();
    let mut written = 0u32;
    let ok = unsafe {
        WriteFile(pipe.0, req.as_ptr(), req.len() as u32, &mut written, std::ptr::null_mut())
    };
    if ok == 0 {
        return Err(format!("write failed ({})", unsafe { GetLastError() }));
    }
    let mut resp = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(pipe.0, buf.as_mut_ptr(), buf.len() as u32, &mut read, std::ptr::null_mut())
        };
        resp.extend_from_slice(&buf[..read as usize]);
        if ok != 0 {
            break;
        }
        let err = unsafe { GetLastError() };
        if err != ERROR_MORE_DATA {
            return Err(format!("read failed ({err})"));
        }
    }
    commands::Output::decode(resp.as_slice()).map_err(|e| e.to_string())
}

fn simple(t: CommandType) -> commands::Input {
    commands::Input { r#type: t as i32, ..Default::default() }
}

// The server only runs when started by the IME (sandboxed), so when it is
// not running the settings are read from and written to the file directly.
// The file is rewritten in place to keep its permissions.
fn config_file() -> PathBuf {
    profile_dir().join("config1.db")
}

pub fn get_config() -> Result<Config, String> {
    if let Ok(out) = call(&simple(CommandType::GetConfig)) {
        return out.config.ok_or_else(|| "no config in reply".into());
    }
    match std::fs::read(config_file()) {
        Ok(bytes) => Config::decode(bytes.as_slice()).map_err(|e| e.to_string()),
        Err(_) => Ok(Config::default()),
    }
}

pub fn set_config(config: &Config) -> Result<(), String> {
    let mut input = simple(CommandType::SetConfig);
    input.config = Some(config.clone());
    if call(&input).is_ok() {
        return Ok(());
    }
    std::fs::write(config_file(), config.encode_to_vec()).map_err(|e| e.to_string())
}

pub fn command(t: CommandType) -> Result<(), String> {
    call(&simple(t)).map(|_| ())
}

// Guesses the reading of a word with the engine's reverse conversion, as the
// old tool did. Uses a short-lived session.
pub fn reading_of(word: &str) -> Option<String> {
    use commands::{KeyEvent, SessionCommand, key_event::SpecialKey, session_command};
    let out = call(&simple(CommandType::CreateSession)).ok()?;
    let id = out.id?;
    let with_id = |mut i: commands::Input| {
        i.id = Some(id);
        i
    };
    let mut on = simple(CommandType::SendKey);
    on.key = Some(KeyEvent { special_key: Some(SpecialKey::On as i32), ..Default::default() });
    let _ = call(&with_id(on));
    let mut rev = simple(CommandType::SendCommand);
    rev.command = Some(SessionCommand {
        r#type: session_command::CommandType::ConvertReverse as i32,
        text: Some(word.to_string()),
        ..Default::default()
    });
    let result = call(&with_id(rev)).ok();
    let mut revert = simple(CommandType::SendCommand);
    revert.command = Some(SessionCommand {
        r#type: session_command::CommandType::Revert as i32,
        ..Default::default()
    });
    let _ = call(&with_id(revert));
    let _ = call(&with_id(simple(CommandType::DeleteSession)));
    let reading: String = result?
        .preedit?
        .segment
        .iter()
        .map(|s| s.key().to_string())
        .collect();
    (!reading.is_empty()).then_some(reading)
}
