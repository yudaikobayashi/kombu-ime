// Runs the local language models for Kombu IME and keeps them running.
//
//   port 8765: zenz (kana-kanji conversion)
//   port 8766: a small general model (continuation), Sarashina2.2 0.5B by
//              default, or a GGUF file the user picked in the settings.
//
// Files live next to this program:
//   ai\llama\llama-server.exe (+ backends: Vulkan, CPU)
//   ai\models\*.gguf
// The settings window writes AiModel / AiDevice under
// HKCU\Software\Kombu Project\Kombu; changes are picked up within seconds.
// The device actually used is written to LocalLow\Kombu\ai_status.txt.
#![windows_subsystem = "windows"]

use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const KEY: &str = r"Software\Kombu Project\Kombu";
const ZENZ: &str = "zenz-v3.2-small-Q5_K_M.gguf";
const DEFAULT_LM: &str = "sarashina2.2-0.5b.Q4_K_M.gguf";

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn reg_string(name: &str) -> String {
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
    let n = (size as usize / 2).saturating_sub(1);
    String::from_utf16_lossy(&buf[..n])
}

fn profile_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    PathBuf::from(home).join(r"AppData\LocalLow\Kombu")
}

fn log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(profile_dir().join("ai.log"))
    {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "{t} {msg}");
    }
}

/// The GPU to use, or None for CPU. Prefers CUDA, then Vulkan.
fn pick_device(server: &Path) -> Option<(String, String)> {
    let out = Command::new(server)
        .arg("--list-devices")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let devices: Vec<(String, String)> = text
        .lines()
        .filter_map(|l| {
            let (id, desc) = l.trim().split_once(": ")?;
            let id = id.trim();
            (id.starts_with("CUDA") || id.starts_with("Vulkan")).then(|| (id.to_string(), desc.to_string()))
        })
        .collect();
    log(&format!("devices: {devices:?}"));
    // A discrete GPU over the integrated one (which reports shared memory as
    // its own, so memory size does not tell them apart).
    let score = |d: &(String, String)| {
        let s = d.1.to_lowercase();
        if d.0.starts_with("CUDA") || s.contains("nvidia") {
            3
        } else if s.contains("radeon rx") || s.contains("radeon pro") || s.contains("arc") {
            2
        } else {
            1
        }
    };
    devices.iter().rev().max_by_key(|d| score(d)).cloned()
}

#[derive(PartialEq)]
struct Settings {
    model: PathBuf,
    cpu_only: bool,
}

fn read_settings(models: &Path) -> Settings {
    let m = reg_string("AiModel");
    let model = if !m.is_empty() && Path::new(&m).is_file() { PathBuf::from(m) } else { models.join(DEFAULT_LM) };
    Settings { model, cpu_only: reg_string("AiDevice") == "cpu" }
}

struct Server {
    port: u16,
    child: Option<Child>,
    started: Instant,
    backoff: Duration,
    next_start: Instant,
}

impl Server {
    fn new(port: u16) -> Self {
        Server { port, child: None, started: Instant::now(), backoff: Duration::from_secs(2), next_start: Instant::now() }
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.next_start = Instant::now();
    }
}

fn start(server: &Path, job: HANDLE, s: &mut Server, model: &Path, extra: &[&str], device: &Option<(String, String)>) {
    let err = std::fs::File::create(profile_dir().join(format!("ai_{}.log", s.port)))
        .map(Stdio::from)
        .unwrap_or(Stdio::null());
    let mut cmd = Command::new(server);
    cmd.arg("-m").arg(model).args(extra);
    cmd.args(["--port", &s.port.to_string(), "-t", "2", "-np", "1"]);
    match device {
        Some((id, _)) => cmd.args(["-ngl", "99", "--device", id]),
        None => cmd.args(["-ngl", "0"]),
    };
    cmd.creation_flags(CREATE_NO_WINDOW | HIGH_PRIORITY_CLASS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err);
    match cmd.spawn() {
        Ok(c) => {
            unsafe { AssignProcessToJobObject(job, c.as_raw_handle() as HANDLE) };
            log(&format!("started port {} model {}", s.port, model.display()));
            s.child = Some(c);
            s.started = Instant::now();
        }
        Err(e) => log(&format!("could not start port {}: {e}", s.port)),
    }
}

fn main() {
    // One instance per user session.
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, w(r"Local\Kombu.ai").as_ptr()) };
    if mutex.is_null() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return;
    }
    let _ = std::fs::create_dir_all(profile_dir());

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let ai = std::env::var("KOMBU_AI_DIR").map(PathBuf::from).unwrap_or_else(|_| exe_dir.join("ai"));
    let server = ai.join(r"llama\llama-server.exe");
    let models = ai.join("models");
    if !server.is_file() {
        log(&format!("not found: {}", server.display()));
        return;
    }

    // Children die with this process.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    unsafe {
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of_val(&info) as u32,
        );
    }

    let gpu = pick_device(&server);
    let device_for = |cpu_only: bool| if cpu_only { None } else { gpu.clone() };
    let write_status = |s: &Settings| {
        let d = match device_for(s.cpu_only) {
            Some((id, desc)) => format!("gpu\t{id}\t{desc}"),
            None => "cpu".to_string(),
        };
        let _ = std::fs::write(profile_dir().join("ai_status.txt"), format!("{d}\n{}\n", s.model.display()));
    };
    let mut settings = read_settings(&models);
    write_status(&settings);

    let zenz_extra = ["-c", "512", "--override-kv", "tokenizer.ggml.pre=str:default"];
    let lm_extra = ["-c", "1024"];
    let mut zenz = Server::new(8765);
    let mut lm = Server::new(8766);
    let mut last_check = Instant::now();
    loop {
        // Settings changed: restart what depends on them.
        if last_check.elapsed() > Duration::from_secs(2) {
            last_check = Instant::now();
            let s = read_settings(&models);
            if s != settings {
                if s.cpu_only != settings.cpu_only {
                    zenz.stop();
                }
                lm.stop();
                write_status(&s);
                log("settings changed");
                settings = s;
            }
        }
        let device = device_for(settings.cpu_only);
        for (s, model, extra) in [
            (&mut zenz, models.join(ZENZ), &zenz_extra[..]),
            (&mut lm, settings.model.clone(), &lm_extra[..]),
        ] {
            // Exited: start again, waiting longer each time it fails quickly.
            if let Some(c) = &mut s.child {
                if let Ok(Some(status)) = c.try_wait() {
                    log(&format!("port {} exited: {status}", s.port));
                    s.child = None;
                    s.backoff = if s.started.elapsed() > Duration::from_secs(300) {
                        Duration::from_secs(2)
                    } else {
                        (s.backoff * 2).min(Duration::from_secs(60))
                    };
                    s.next_start = Instant::now() + s.backoff;
                }
            }
            if s.child.is_none() && Instant::now() >= s.next_start {
                start(&server, job, s, &model, extra, &device);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
