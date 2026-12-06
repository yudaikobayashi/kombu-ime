#![windows_subsystem = "windows"]

// Kombu's tools: settings, dictionary, add word, about and error messages.
// Installed as kombu_tool.exe and started with --mode=<tool>.

mod dict;
mod i18n;
mod ipc;
mod reg;
mod settings;
mod style;
mod word;

pub mod proto {
    include!(concat!(env!("OUT_DIR"), "/mozc.rs"));
    pub mod commands {
        include!(concat!(env!("OUT_DIR"), "/mozc.commands.rs"));
    }
    pub mod config {
        include!(concat!(env!("OUT_DIR"), "/mozc.config.rs"));
    }
    pub mod ipc {
        include!(concat!(env!("OUT_DIR"), "/mozc.ipc.rs"));
    }
    pub mod user_dictionary {
        include!(concat!(env!("OUT_DIR"), "/mozc.user_dictionary.rs"));
    }
}

fn arg_value(name: &str) -> Option<String> {
    let prefix = format!("--{name}=");
    std::env::args().find_map(|a| a.strip_prefix(&prefix).map(str::to_string))
}

fn error_message(error_type: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let message = match error_type {
        "server_timeout" => "Conversion engine is not responding. Please restart this application.",
        "server_broken_message" => {
            "Connecting to an incompatible conversion engine. Please restart your computer."
        }
        "server_version_mismatch" => {
            "Conversion engine has been upgraded. Please restart this application."
        }
        "server_shutdown" => "Conversion engine stopped unexpectedly. Restarting the engine...",
        "server_fatal" => "Cannot start conversion engine. Please restart your computer.",
        "renderer_version_mismatch" => {
            "Candidate window has been upgraded. Please restart this application."
        }
        "renderer_fatal" => "Cannot start candidate window. Please restart your computer.",
        _ => return,
    };
    let ja = i18n::os_is_japanese();
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let text = wide(i18n::t(ja, message));
    let title = wide(&format!("Kombu IME {}", i18n::t(ja, "Error")));
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--print-config") {
        let text = match ipc::get_config() {
            Ok(c) => format!("{c:#?}"),
            Err(e) => format!("error: {e}"),
        };
        let _ = std::fs::write("config-dump.txt", text);
        return Ok(());
    }
    // Test helper: build a dictionary file from a word list.
    if let Some(path) = arg_value("test-import") {
        let entries = dict::import(std::path::Path::new(&path)).unwrap_or_default();
        let mut d = dict::new_dictionary("My words");
        d.entries = entries;
        let s = proto::user_dictionary::UserDictionaryStorage {
            dictionaries: vec![d],
            ..Default::default()
        };
        let _ = dict::save(&s);
        return Ok(());
    }
    let mode = arg_value("mode").unwrap_or_else(|| "config_dialog".into());
    match mode.as_str() {
        "config_dialog" => settings::run(settings::Page::General),
        "dictionary_tool" => settings::run(settings::Page::Dictionary),
        "about_dialog" => settings::run(settings::Page::About),
        "word_register_dialog" => word::run(),
        "error_message_dialog" => {
            error_message(&arg_value("error_type").unwrap_or_default());
            Ok(())
        }
        // post_install_dialog, administration_dialog: not used by Kombu.
        _ => Ok(()),
    }
}
