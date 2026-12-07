// The Add Word window opened from the IME menu.

use crate::dict;
use crate::i18n;
use crate::proto::user_dictionary::{UserDictionaryStorage, user_dictionary::Entry};
use crate::style::{self, Snapshot};
use eframe::egui;

pub struct App {
    snapshot: Option<Snapshot>,
    ja: bool,
    word: String,
    reading: String,
    pos: i32,
    dicts: UserDictionaryStorage,
    dict_sel: usize,
    error: Option<String>,
    focused: bool,
}

// The word to start with: given by the IME, or the text selected in the
// application (copied to the clipboard as the Qt tool did).
fn default_entry() -> (String, String) {
    let clean = |s: String| s.trim().replace(['\r', '\n'], "");
    if let Ok(word) = std::env::var("default_entry_of_word_register") {
        let word = clean(word);
        if !word.is_empty() {
            let reading = std::env::var("default_reading_entry_of_word_register")
                .map(clean)
                .unwrap_or_default();
            return (word, reading);
        }
    }
    copy_selection();
    let word = arboard::Clipboard::new()
        .and_then(|mut c| c.get_text())
        .map(clean)
        .unwrap_or_default();
    // Long text is not a word.
    if word.chars().count() > 30 {
        return (String::new(), String::new());
    }
    (word, String::new())
}

fn copy_selection() {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SMTO_NORMAL, SendMessageTimeoutW, WM_COPY,
    };
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return;
        }
        let thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
        if AttachThreadInput(GetCurrentThreadId(), thread, 1) == 0 {
            return;
        }
        let focus = GetFocus();
        AttachThreadInput(GetCurrentThreadId(), thread, 0);
        if focus.is_null() {
            return;
        }
        let mut result = 0usize;
        SendMessageTimeoutW(focus, WM_COPY, 0, 0, SMTO_NORMAL, 2000, &mut result);
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, word: String, reading: String) -> Self {
        style::setup(&cc.egui_ctx);
        let config = crate::ipc::get_config().ok();
        let reading = if !reading.is_empty() || word.is_empty() {
            reading
        } else if dict::is_kana(&word) {
            dict::hiragana(&word)
        } else {
            crate::ipc::reading_of(&word).unwrap_or_default()
        };
        App {
            snapshot: Snapshot::from_args(),
            ja: i18n::is_japanese(config.as_ref()),
            word,
            reading,
            pos: 1,
            dicts: dict::load(),
            dict_sel: 0,
            error: None,
            focused: false,
        }
    }

    fn add(&mut self) -> Result<(), String> {
        let word = self.word.trim();
        let reading = dict::hiragana(self.reading.trim());
        if word.is_empty() || reading.is_empty() {
            return Err(i18n::t(self.ja, "Enter the word and its reading.").into());
        }
        if self.dicts.dictionaries.is_empty() {
            self.dicts
                .dictionaries
                .push(dict::new_dictionary(i18n::t(self.ja, "My words")));
            self.dict_sel = 0;
        }
        self.dicts.dictionaries[self.dict_sel].entries.push(Entry {
            key: Some(reading),
            value: Some(word.to_string()),
            pos: Some(self.pos),
            ..Default::default()
        });
        dict::save(&self.dicts)
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(s) = &mut self.snapshot {
            s.tick(&ctx);
        }
        let ja = self.ja;
        let t = |s| i18n::t(ja, s);

        egui::Panel::bottom("buttons")
            .frame(egui::Frame::new().fill(egui::Color32::WHITE).inner_margin(12.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let link = egui::Label::new(egui::RichText::new(t("Edit dictionary")).color(style::ACCENT))
                        .sense(egui::Sense::click());
                    if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = std::process::Command::new(exe).arg("--mode=dictionary_tool").spawn();
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if style::secondary(ui, t("Cancel")) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if style::primary(ui, t("Add")) {
                            match self.add() {
                                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                Err(e) => self.error = Some(e),
                            }
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(egui::Color32::WHITE).inner_margin(20.0))
            .show(ui, |ui| {
                let w = 250.0;
                style::row(ui, 120.0, t("Word"), |ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.word).desired_width(w));
                    if !self.focused {
                        r.request_focus();
                        self.focused = true;
                    }
                });
                style::row(ui, 120.0, t("Reading"), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.reading).desired_width(w));
                });
                let pos_items: Vec<(i32, &str)> =
                    dict::POS.iter().map(|p| (p.0, if ja { p.1 } else { p.2 })).collect();
                style::row(ui, 120.0, t("Part of speech"), |ui| {
                    style::choice(ui, "pos", w - 14.0, &mut self.pos, &pos_items);
                });
                if self.dicts.dictionaries.len() > 1 {
                    let names: Vec<(i32, String)> = self
                        .dicts
                        .dictionaries
                        .iter()
                        .enumerate()
                        .map(|(i, d)| (i as i32, d.name().to_string()))
                        .collect();
                    let refs: Vec<(i32, &str)> = names.iter().map(|(i, s)| (*i, s.as_str())).collect();
                    style::row(ui, 120.0, t("Dictionary"), |ui| {
                        let mut sel = self.dict_sel as i32;
                        if style::choice(ui, "dict", w - 14.0, &mut sel, &refs) {
                            self.dict_sel = sel as usize;
                        }
                    });
                }
                if let Some(e) = &self.error {
                    ui.colored_label(style::RED, e);
                }
            });
    }
}

pub fn run() -> eframe::Result {
    let (word, reading) = default_entry();
    let config = crate::ipc::get_config().ok();
    let title = i18n::t(i18n::is_japanese(config.as_ref()), "Add Word");
    let options = eframe::NativeOptions {
        viewport: style::viewport(title, [460.0, 290.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("Kombu IME Add Word", options, Box::new(move |cc| Ok(Box::new(App::new(cc, word, reading)))))
}
