// The settings window, including the dictionary editor.

use crate::dict;
use crate::i18n;
use crate::ipc;
use crate::reg;
use crate::proto::commands::input::CommandType;
use crate::proto::config::Config;
use crate::proto::user_dictionary::{UserDictionaryStorage, user_dictionary::Entry};
use crate::style::{self, Snapshot};
use eframe::egui;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Input,
    Display,
    Suggestions,
    Ai,
    Dictionary,
    Keys,
    About,
}

const PAGES: [(Page, &str); 7] = [
    (Page::Input, "Input"),
    (Page::Display, "Display"),
    (Page::Suggestions, "Suggestions"),
    (Page::Ai, "AI"),
    (Page::Dictionary, "Dictionary"),
    (Page::Keys, "Keys"),
    (Page::About, "About"),
];

// Every setting outside the dictionary, as last saved.
#[derive(Clone, PartialEq)]
struct Saved {
    config: Option<Config>,
    always_ja: bool,
    mode: [i32; 5],
    ai_model: String,
    ai_cpu: bool,
}

const MODE_KEYS: [&str; 5] = [
    "ModeIndicator",
    "ModeIndicatorTime",
    "ModeIndicatorOpacity",
    "ModeIndicatorColor",
    "ModeIndicatorHidden",
];

struct Naming {
    rename: bool,
    text: String,
}

pub struct App {
    snapshot: Option<Snapshot>,
    page: Page,
    config: Option<Config>,
    error: Option<String>,
    status: Option<String>,
    model_running: bool,
    dicts: UserDictionaryStorage,
    dict_sel: usize,
    dict_dirty: bool,
    naming: Option<Naming>,
    title_ja: Option<bool>,
    always_ja: bool,
    mode_indicator: i32,
    mode_time: i32,
    mode_opacity: i32,
    mode_color: i32,
    mode_hidden: i32,
    inline_prediction: i32,
    candidate_columns: i32,
    // What was last written, to save only when something changed.
    saved: Option<Saved>,
    changed_at: Option<std::time::Instant>,
    show_license_text: bool,
    ai_model: String,
    ai_cpu: bool,
}

fn model_running() -> bool {
    [8765u16, 8766].iter().all(|p| {
        let addr = SocketAddr::from(([127, 0, 0, 1], *p));
        TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok()
    })
}

const LABEL_W: f32 = 200.0;

// Character form rules, as in Mozc's default config (config_handler.cc).
const FORM_GROUPS: [&str; 13] = [
    "ア", "A", "0", "(){}[]", ".,", "。、", "・「」", "\"'", ":;", "#%&@$^_|`\\", "~",
    "<>=+-/*", "?!",
];
// Letters, digits and symbols: switched together with the space width.
const WIDTH_GROUPS: [&str; 10] = ["A", "0", "(){}[]", ".,", "\"'", ":;", "#%&@$^_|`\\", "~", "<>=+-/*", "?!"];

fn half_width(c: &Config) -> bool {
    use crate::proto::config::config::CharacterForm;
    let half = CharacterForm::HalfWidth as i32;
    WIDTH_GROUPS.iter().all(|g| {
        c.character_form_rules
            .iter()
            .any(|r| r.group.as_deref() == Some(*g) && r.preedit_character_form == Some(half))
    })
}

fn set_half_width(c: &mut Config, half: bool) {
    use crate::proto::config::config::{CharacterForm, CharacterFormRule};
    let (full, last) = (CharacterForm::FullWidth as i32, CharacterForm::LastForm as i32);
    if c.character_form_rules.is_empty() {
        // Without rules Mozc converts nothing, so start from its defaults.
        c.character_form_rules = FORM_GROUPS
            .iter()
            .map(|g| {
                let conv = if matches!(*g, "ア" | "。、" | "・「」") { full } else { last };
                CharacterFormRule {
                    group: Some(g.to_string()),
                    preedit_character_form: Some(full),
                    conversion_character_form: Some(conv),
                }
            })
            .collect();
    }
    let form = if half { CharacterForm::HalfWidth as i32 } else { full };
    for g in WIDTH_GROUPS {
        match c.character_form_rules.iter_mut().find(|r| r.group.as_deref() == Some(g)) {
            Some(r) => r.preedit_character_form = Some(form),
            None => c.character_form_rules.push(CharacterFormRule {
                group: Some(g.to_string()),
                preedit_character_form: Some(form),
                conversion_character_form: Some(last),
            }),
        }
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, page: Page) -> Self {
        style::setup(&cc.egui_ctx);
        let (config, error) = match ipc::get_config() {
            Ok(c) => (Some(c), None),
            Err(e) => (None, Some(e)),
        };
        let snapshot = Snapshot::from_args();
        let page = snapshot
            .as_ref()
            .map(|s| PAGES[s.page.min(PAGES.len() - 1)].0)
            .unwrap_or(page);
        let mut app = App {
            snapshot,
            page,
            config,
            error,
            status: None,
            model_running: model_running(),
            dicts: dict::load(),
            dict_sel: 0,
            dict_dirty: false,
            naming: None,
            title_ja: None,
            always_ja: reg::always_japanese(),
            mode_indicator: reg::get_dword("ModeIndicator", 0) as i32,
            mode_time: (reg::get_dword("ModeIndicatorTime", 2000).min(2000) as i32 + 50) / 100 * 100,
            mode_opacity: reg::get_dword("ModeIndicatorOpacity", 100) as i32,
            mode_color: reg::get_dword("ModeIndicatorColor", 0) as i32,
            mode_hidden: reg::get_dword("ModeIndicatorHidden", 0) as i32,
            inline_prediction: reg::get_dword("InlinePrediction", 1) as i32,
            candidate_columns: reg::get_dword("CandidateColumns", 1) as i32,
            saved: None,
            changed_at: None,
            show_license_text: false,
            ai_model: reg::get_string("AiModel"),
            ai_cpu: reg::get_string("AiDevice") == "cpu",
        };
        app.saved = Some(app.current());
        app
    }

    fn current(&self) -> Saved {
        Saved {
            config: self.config.clone(),
            always_ja: self.always_ja,
            mode: self.mode_values(),
            ai_model: self.ai_model.clone(),
            ai_cpu: self.ai_cpu,
        }
    }

    // Settings take effect as they are chosen. Typing in the dictionary is
    // saved after a short pause.
    fn autosave(&mut self, ctx: &egui::Context, now: bool) {
        let pending = self.dict_dirty || self.saved.as_ref() != Some(&self.current());
        if !pending {
            self.changed_at = None;
            return;
        }
        let since = *self.changed_at.get_or_insert_with(std::time::Instant::now);
        let wait = Duration::from_millis(if self.dict_dirty { 500 } else { 0 });
        if !now && since.elapsed() < wait {
            ctx.request_repaint_after(wait - since.elapsed());
            return;
        }
        self.changed_at = None;
        match self.save() {
            Ok(()) => {
                self.saved = Some(self.current());
                self.error = None;
            }
            Err(e) => {
                self.saved = Some(self.current());
                self.error = Some(e);
            }
        }
    }

    fn mode_values(&self) -> [i32; 5] {
        [
            self.mode_indicator,
            self.mode_time,
            self.mode_opacity,
            self.mode_color,
            self.mode_hidden,
        ]
    }

    // The mark settings take effect as soon as they change.
    fn write_mode_mark(&self) {
        let v = self.mode_values();
        for (name, value) in MODE_KEYS.iter().zip(v) {
            let _ = reg::set_dword(name, value as u32);
        }
    }

    fn ja(&self) -> bool {
        i18n::is_japanese(self.config.as_ref())
    }

    fn input(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        let ja = i18n::is_japanese(Some(c));
        let t = |s| i18n::t(ja, s);
        style::heading(ui, t("Input"));
        ui.checkbox(&mut self.always_ja, t("Always start in Japanese"));
        style::row(ui, LABEL_W, t("Input method"), |ui| {
            style::opt_enum(ui, "preedit", &mut c.preedit_method, &[(0, t("Romaji")), (1, t("Kana"))]);
        });
        style::row(ui, LABEL_W, t("Punctuation"), |ui| {
            style::opt_enum(
                ui,
                "punct",
                &mut c.punctuation_method,
                &[(0, "、。"), (1, "，．"), (2, "、．"), (3, "，。")],
            );
        });
        style::row(ui, LABEL_W, t("Symbols"), |ui| {
            style::opt_enum(
                ui,
                "symbol",
                &mut c.symbol_method,
                &[(0, "「」・"), (1, "[]／"), (2, "「」／"), (3, "[]・")],
            );
        });
        // One switch for letters, digits, symbols and space: follow the input mode, or always
        // half width (space_character_form 0 = input mode, 2 = half width).
        style::row(ui, LABEL_W, t("Letter, symbol and space width"), |ui| {
            let mut v = half_width(c) as i32;
            let items = [(0, t("Follow input mode")), (1, t("Half width"))];
            if style::choice(ui, "symbol_width", 200.0, &mut v, &items) {
                set_half_width(c, v == 1);
                c.space_character_form = Some(if v == 1 { 2 } else { 0 });
            }
        });
        style::opt_bool(ui, &mut c.use_auto_conversion, false, t("Convert at punctuation"));
    }

    fn display(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        let ja = i18n::is_japanese(Some(c));
        let t = |s| i18n::t(ja, s);
        style::heading(ui, t("Display"));
        style::row(ui, LABEL_W, t("Language"), |ui| {
            style::opt_enum(
                ui,
                "lang",
                &mut c.kombu_ui_language,
                &[(0, t("Follow Windows")), (1, "日本語"), (2, "English")],
            );
        });
        style::row(ui, LABEL_W, t("Candidate list"), |ui| {
            let items = [(1, t("More columns when needed")), (0, t("One column"))];
            if style::choice(ui, "cand_columns", 200.0, &mut self.candidate_columns, &items) {
                let _ = reg::set_dword("CandidateColumns", self.candidate_columns as u32);
            }
        });
        style::row(ui, LABEL_W, t("Input mode indicator"), |ui| {
            let items = [(0, t("Off")), (1, t("Text")), (2, t("Icon"))];
            if style::choice(ui, "mode_mark", 200.0, &mut self.mode_indicator, &items) {
                    self.write_mode_mark();
                }
        });
        if self.mode_indicator != 0 {
            style::row(ui, LABEL_W, "", |ui| {
                ui.vertical(|ui| {
                    for (bit, label) in [(1, t("Show in Japanese")), (2, t("Show in English"))] {
                        let mut shown = self.mode_hidden & bit == 0;
                        if ui.checkbox(&mut shown, label).changed() {
                            self.mode_hidden ^= bit;
                            self.write_mode_mark();
                        }
                    }
                });
            });
            style::row(ui, LABEL_W, t("Display time"), |ui| {
                // 100 to 2000 ms in 100 ms steps, then always.
                let mut labels: Vec<(i32, String)> =
                    (1..=20).map(|d| (d * 100, format!("{} ms", d * 100))).collect();
                labels.push((0, t("Always").to_string()));
                let items: Vec<(i32, &str)> = labels.iter().map(|(v, l)| (*v, l.as_str())).collect();
                if style::choice(ui, "mode_time", 200.0, &mut self.mode_time, &items) {
                    self.write_mode_mark();
                }
            });
            style::row(ui, LABEL_W, t("Opacity"), |ui| {
                let labels: Vec<(i32, String)> =
                    (1..=10).rev().map(|d| (d * 10, format!("{}%", d * 10))).collect();
                let items: Vec<(i32, &str)> = labels.iter().map(|(v, l)| (*v, l.as_str())).collect();
                if style::choice(ui, "mode_opacity", 200.0, &mut self.mode_opacity, &items) {
                    self.write_mode_mark();
                }
            });
            style::row(ui, LABEL_W, t("Color"), |ui| {
                let items = [
                    (0, t("Automatic")),
                    (1, t("Black")),
                    (2, t("Gray")),
                    (3, t("Blue")),
                    (4, t("Green")),
                    (5, t("Orange")),
                ];
                if style::choice(ui, "mode_color", 200.0, &mut self.mode_color, &items) {
                    self.write_mode_mark();
                }
            });
        }
    }

    fn suggestions(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        let ja = i18n::is_japanese(Some(c));
        let t = |s| i18n::t(ja, s);
        style::heading(ui, t("Suggestions"));
        style::row(ui, LABEL_W, t("Number of suggestions"), |ui| {
            let mut n = c.suggestions_size.unwrap_or(3) as i32;
            let items: Vec<(i32, String)> = (1..=9).map(|i| (i, i.to_string())).collect();
            let refs: Vec<(i32, &str)> = items.iter().map(|(i, s)| (*i, s.as_str())).collect();
            if style::choice(ui, "size", 200.0, &mut n, &refs) {
                c.suggestions_size = Some(n as u32);
            }
        });
        let mut preview = self.inline_prediction != 0;
        if ui.checkbox(&mut preview, t("Preview the top suggestion")).changed() {
            self.inline_prediction = preview as i32;
            let _ = reg::set_dword("InlinePrediction", self.inline_prediction as u32);
        }
        style::opt_bool(ui, &mut c.kombu_suggest_from_first_char, true, t("Suggest from the first character"));
        style::opt_bool(ui, &mut c.use_history_suggest, true, t("Learn from what I type"));
        style::opt_bool(ui, &mut c.use_dictionary_suggest, true, t("Suggest words from the dictionary"));
        // Candidate window layout (kombu_candidate_layout): hidden until the
        // horizontal window is implemented.
        ui.horizontal(|ui| {
            if ui.button(t("Clear history")).clicked() {
                self.status = Some(match ipc::command(CommandType::ClearUserHistory) {
                    Ok(()) => t("History cleared.").into(),
                    Err(e) => e,
                });
            }
            if ui.button(t("Clear suggestion data")).clicked() {
                self.status = Some(match ipc::command(CommandType::ClearUserPrediction) {
                    Ok(()) => t("Suggestion data cleared.").into(),
                    Err(e) => e,
                });
            }
            if let Some(s) = &self.status {
                ui.label(s);
            }
        });
    }

    fn ai(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        let ja = i18n::is_japanese(Some(c));
        let t = |s| i18n::t(ja, s);
        style::heading(ui, t("AI"));
        style::opt_bool(ui, &mut c.kombu_use_language_model, true, t("Use the language model"));
        ui.add_enabled_ui(c.kombu_use_language_model.unwrap_or(true), |ui| {
            style::opt_bool(ui, &mut c.kombu_use_context, true, t("Use text before the cursor as context"));
        });
        ui.add_space(8.0);
        style::row(ui, LABEL_W, t("Model"), |ui| {
            let mut custom = !self.ai_model.is_empty();
            if ui.radio_value(&mut custom, false, t("Built-in (Sarashina2.2 0.5B)")).clicked() {
                self.ai_model.clear();
            }
        });
        style::row(ui, LABEL_W, "", |ui| {
            let custom = !self.ai_model.is_empty();
            let name = std::path::Path::new(&self.ai_model)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let label = if custom { name } else { t("Choose a GGUF file…").to_string() };
            if ui.radio(custom, label).on_hover_text(&self.ai_model).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("GGUF", &["gguf"]).pick_file() {
                    self.ai_model = p.display().to_string();
                }
            }
        });
        style::row(ui, LABEL_W, t("Device"), |ui| {
            ui.checkbox(&mut self.ai_cpu, t("Use the CPU only"));
        });
        let running = self.model_running;
        let status = std::fs::read_to_string(ipc::profile_dir().join("ai_status.txt")).unwrap_or_default();
        style::row(ui, LABEL_W, t("Model status"), |ui| {
            if !running {
                ui.colored_label(style::RED, format!("● {}", t("Stopped")));
                return;
            }
            let first = status.lines().next().unwrap_or("");
            let device = match first.split('\t').collect::<Vec<_>>().as_slice() {
                ["gpu", _, desc] => format!("GPU: {}", desc.split(" (").next().unwrap_or(desc)),
                _ => "CPU".to_string(),
            };
            ui.colored_label(egui::Color32::from_rgb(40, 140, 60), format!("● {} ({device})", t("Running")));
        });
    }

    fn dictionary(&mut self, ui: &mut egui::Ui) {
        let ja = self.ja();
        let t = |s| i18n::t(ja, s);
        if self.dict_sel >= self.dicts.dictionaries.len() {
            self.dict_sel = self.dicts.dictionaries.len().saturating_sub(1);
        }

        style::heading(ui, t("Dictionary"));
        // Toolbar: dictionary, New, More.
        ui.horizontal(|ui| {
            if !self.dicts.dictionaries.is_empty() {
                let names: Vec<(i32, String)> = self
                    .dicts
                    .dictionaries
                    .iter()
                    .enumerate()
                    .map(|(i, d)| (i as i32, d.name().to_string()))
                    .collect();
                let refs: Vec<(i32, &str)> = names.iter().map(|(i, s)| (*i, s.as_str())).collect();
                let mut sel = self.dict_sel as i32;
                if style::choice(ui, "dict", 200.0, &mut sel, &refs) {
                    self.dict_sel = sel as usize;
                }
            }
            if ui.button(t("New")).clicked() {
                self.naming = Some(Naming { rename: false, text: String::new() });
            }
            let has = !self.dicts.dictionaries.is_empty();
            ui.menu_button(t("More"), |ui| {
                if ui.add_enabled(has, egui::Button::new(t("Rename"))).clicked() {
                    let name = self.dicts.dictionaries[self.dict_sel].name().to_string();
                    self.naming = Some(Naming { rename: true, text: name });
                    ui.close();
                }
                if ui.add_enabled(has, egui::Button::new(t("Delete dictionary"))).clicked() {
                    self.dicts.dictionaries.remove(self.dict_sel);
                    self.dict_dirty = true;
                    ui.close();
                }
                ui.separator();
                if ui.button(t("Import")).clicked() {
                    ui.close();
                    self.import(ja);
                }
                if ui.add_enabled(has, egui::Button::new(t("Export"))).clicked() {
                    ui.close();
                    let d = &self.dicts.dictionaries[self.dict_sel];
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name(format!("{}.txt", d.name()))
                        .add_filter("Text", &["txt"])
                        .save_file()
                    {
                        self.status = dict::export(&path, d).err();
                    }
                }
            });
        });

        // Name entry for New / Rename.
        let mut close_naming = false;
        if let Some(n) = &mut self.naming {
            ui.horizontal(|ui| {
                ui.label(t("Name"));
                ui.add(egui::TextEdit::singleline(&mut n.text).desired_width(200.0));
                if ui.button(t("OK")).clicked() && !n.text.trim().is_empty() {
                    let name = n.text.trim().to_string();
                    if n.rename {
                        self.dicts.dictionaries[self.dict_sel].name = Some(name);
                    } else {
                        self.dicts.dictionaries.push(dict::new_dictionary(&name));
                        self.dict_sel = self.dicts.dictionaries.len() - 1;
                    }
                    self.dict_dirty = true;
                    close_naming = true;
                }
                if ui.button(t("Cancel")).clicked() {
                    close_naming = true;
                }
            });
        }
        if close_naming {
            self.naming = None;
        }
        if let Some(s) = &self.status {
            ui.label(s);
        }

        if self.dicts.dictionaries.is_empty() {
            ui.add_space(8.0);
            ui.label(t("No dictionary yet."));
            if ui.button(t("Add word")).clicked() {
                self.dicts.dictionaries.push(dict::new_dictionary(t("My words")));
                self.dicts.dictionaries[0].entries.push(Entry { pos: Some(1), ..Default::default() });
                self.dict_dirty = true;
            }
            return;
        }

        // Word table.
        let widths = [130.0, 130.0, 150.0, 90.0];
        let gray = egui::Color32::from_gray(100);
        let d = &mut self.dicts.dictionaries[self.dict_sel];
        let mut remove = None;
        let mut dirty = false;
        let pos_items: Vec<(i32, &str)> =
            dict::POS.iter().map(|p| (p.0, if ja { p.1 } else { p.2 })).collect();
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 44.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("words")
                    .num_columns(5)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["Reading", "Word", "Part of speech", "Comment"] {
                            ui.label(egui::RichText::new(t(h)).color(gray).size(12.0));
                        }
                        ui.end_row();
                        for (i, e) in d.entries.iter_mut().enumerate() {
                            for (w, field) in [(widths[0], &mut e.key), (widths[1], &mut e.value)] {
                                let s = field.get_or_insert_with(String::new);
                                dirty |= ui
                                    .add_sized([w, 20.0], egui::TextEdit::singleline(s))
                                    .changed();
                            }
                            let mut pos = e.pos.unwrap_or(1);
                            ui.allocate_ui_with_layout(
                                egui::vec2(widths[2], 20.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    if style::choice(ui, &format!("pos{i}"), widths[2] - 16.0, &mut pos, &pos_items) {
                                        e.pos = Some(pos);
                                        dirty = true;
                                    }
                                },
                            );
                            let s = e.comment.get_or_insert_with(String::new);
                            dirty |= ui
                                .add_sized([widths[3], 20.0], egui::TextEdit::singleline(s))
                                .changed();
                            if ui.small_button("×").on_hover_text(t("Delete")).clicked() {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(i) = remove {
            d.entries.remove(i);
            dirty = true;
        }
        ui.add_space(4.0);
        if ui.button(t("Add word")).clicked() {
            d.entries.push(Entry { pos: Some(1), ..Default::default() });
            dirty = true;
        }
        self.dict_dirty |= dirty;
    }

    fn import(&mut self, ja: bool) {
        let Some(path) = rfd::FileDialog::new().add_filter("Text", &["txt", "csv"]).pick_file() else {
            return;
        };
        match dict::import(&path) {
            Ok(entries) => {
                if self.dicts.dictionaries.is_empty() {
                    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported");
                    self.dicts.dictionaries.push(dict::new_dictionary(name));
                    self.dict_sel = 0;
                }
                let n = entries.len();
                self.dicts.dictionaries[self.dict_sel].entries.extend(entries);
                self.dict_dirty = true;
                self.status = Some(if ja {
                    format!("{n} {}", i18n::t(ja, "Imported"))
                } else {
                    format!("Imported {n} words.")
                });
            }
            Err(e) => self.status = Some(e),
        }
    }

    fn keys(&mut self, ui: &mut egui::Ui, c: &mut Config) {
        let ja = i18n::is_japanese(Some(c));
        let t = |s| i18n::t(ja, s);
        style::heading(ui, t("Keys"));
        style::row(ui, LABEL_W, t("Key style"), |ui| {
            let raw = c.session_keymap.unwrap_or(2);
            let mut v = if matches!(raw, 1 | 2 | 3) { raw } else { 2 };
            if style::choice(ui, "keymap", 200.0, &mut v, &[(2, "MS-IME"), (1, "ATOK"), (3, "Kotoeri")]) {
                c.session_keymap = Some(v);
            }
        });
        // Mozc's overlay keymap OVERLAY_HENKAN_MUHENKAN_TO_IME_ON_OFF.
        const HENKAN_OVERLAY: i32 = 100;
        let mut on = c.overlay_keymaps.contains(&HENKAN_OVERLAY);
        if ui.checkbox(&mut on, t("Henkan turns Japanese on, Muhenkan turns it off")).changed() {
            c.overlay_keymaps.retain(|k| *k != HENKAN_OVERLAY);
            if on {
                c.overlay_keymaps.push(HENKAN_OVERLAY);
            }
        }
    }

    fn about(&mut self, ui: &mut egui::Ui) {
        let ja = self.ja();
        let t = |s| i18n::t(ja, s);
        style::heading(ui, "Kombu IME");
        // From kombu/VERSION (see build.rs).
        ui.label(format!("{} {} ({})", t("Version"), env!("KOMBU_VERSION"), env!("KOMBU_BUILD")));
        ui.add_space(8.0);
        style::heading(ui, t("Licenses"));
        let gray = egui::Color32::from_gray(100);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for s in licenses().iter().filter(|s| !s.name.starts_with("Crate license")) {
                    ui.horizontal(|ui| {
                        if s.url.is_empty() {
                            ui.label(s.name);
                        } else {
                            ui.hyperlink_to(s.name, s.url);
                        }
                        ui.label(egui::RichText::new(s.license).color(gray));
                    });
                }
                ui.add_space(6.0);
                let label = if self.show_license_text { t("Hide full text") } else { t("Show full text") };
                if ui.button(label).clicked() {
                    self.show_license_text = !self.show_license_text;
                }
                if self.show_license_text {
                    for s in licenses() {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(s.name).strong());
                        ui.label(egui::RichText::new(s.text).monospace().size(11.0));
                    }
                }
            });
    }

    fn save(&mut self) -> Result<(), String> {
        if self.dict_dirty {
            // Rows left empty are not saved.
            let mut dicts = self.dicts.clone();
            for d in &mut dicts.dictionaries {
                d.entries.retain(|e| !e.key().trim().is_empty() && !e.value().trim().is_empty());
                for e in &mut d.entries {
                    if e.comment().is_empty() {
                        e.comment = None;
                    }
                }
            }
            dict::save(&dicts)?;
            self.dict_dirty = false;
        }
        reg::set_always_japanese(self.always_ja)?;
        reg::set_dword("ModeIndicator", self.mode_indicator as u32)?;
        reg::set_dword("ModeIndicatorTime", self.mode_time as u32)?;
        reg::set_dword("ModeIndicatorOpacity", self.mode_opacity as u32)?;
        reg::set_dword("ModeIndicatorColor", self.mode_color as u32)?;
        reg::set_dword("ModeIndicatorHidden", self.mode_hidden as u32)?;
        reg::set_string("AiModel", &self.ai_model)?;
        reg::set_string("AiDevice", if self.ai_cpu { "cpu" } else { "auto" })?;
        if let Some(c) = &self.config {
            ipc::set_config(c)?;
        }
        Ok(())
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(s) = &mut self.snapshot {
            s.tick(&ctx);
        }
        let ja = self.ja();
        let t = |s| i18n::t(ja, s);
        if self.title_ja != Some(ja) {
            self.title_ja = Some(ja);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t("Kombu IME Settings").into()));
        }

        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(150.0)
            .frame(egui::Frame::new().fill(egui::Color32::from_gray(248)).inner_margin(8.0))
            .show(ui, |ui| {
                ui.add_space(8.0);
                for (p, name) in PAGES {
                    let selected = self.page == p;
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(134.0, 30.0), egui::Sense::click());
                    let painter = ui.painter();
                    if selected {
                        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(229, 239, 250));
                        let bar = egui::Rect::from_min_size(
                            rect.min + egui::vec2(0.0, 7.0),
                            egui::vec2(3.0, 16.0),
                        );
                        painter.rect_filled(bar, 1.5, style::ACCENT);
                    } else if resp.hovered() {
                        painter.rect_filled(rect, 4.0, egui::Color32::from_gray(238));
                    }
                    painter.text(
                        rect.left_center() + egui::vec2(14.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        t(name),
                        egui::FontId::proportional(14.0),
                        egui::Color32::from_gray(30),
                    );
                    if resp.clicked() {
                        self.page = p;
                        self.status = None;
                        self.naming = None;
                    }
                    ui.add_space(-6.0);
                }
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(egui::Color32::WHITE).inner_margin(20.0))
            .show(ui, |ui| {
                if let Some(e) = &self.error {
                    ui.colored_label(style::RED, e);
                }
                match self.page {
                    Page::Dictionary => return self.dictionary(ui),
                    Page::About => return self.about(ui),
                    _ => {}
                }
                let Some(mut c) = self.config.take() else {
                    return;
                };
                match self.page {
                    Page::Input => self.input(ui, &mut c),
                    Page::Display => self.display(ui, &mut c),
                    Page::Suggestions => self.suggestions(ui, &mut c),
                    Page::Ai => self.ai(ui, &mut c),
                    Page::Keys => self.keys(ui, &mut c),
                    _ => {}
                }
                self.config = Some(c);
            });

        let closing = ctx.input(|i| i.viewport().close_requested());
        self.autosave(&ctx, closing);
    }
}

pub fn run(page: Page) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: style::viewport("Kombu IME", [780.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("Kombu IME Settings", options, Box::new(move |cc| Ok(Box::new(App::new(cc, page)))))
}

pub struct License {
    pub name: &'static str,
    pub license: &'static str,
    pub url: &'static str,
    pub text: &'static str,
}

/// Third-party notices (generated by tools/gen_licenses.py).
fn licenses() -> &'static [License] {
    static L: std::sync::OnceLock<Vec<License>> = std::sync::OnceLock::new();
    L.get_or_init(|| {
        include_str!("../assets/licenses.txt")
            .split("### ")
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (head, text) = s.split_once('\n').unwrap_or((s, ""));
                let mut f = head.split('\t');
                License {
                    name: f.next().unwrap_or(""),
                    license: f.next().unwrap_or(""),
                    url: f.next().unwrap_or(""),
                    text: text.trim(),
                }
            })
            .collect()
    })
}
