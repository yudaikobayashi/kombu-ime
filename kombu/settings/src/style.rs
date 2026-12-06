// Look and shared widgets.

use eframe::egui;

pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 95, 184);
pub const RED: egui::Color32 = egui::Color32::from_rgb(180, 60, 50);

pub fn setup(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut names = Vec::new();
    for (name, path) in [
        ("segoe", r"C:\Windows\Fonts\segoeui.ttf"),
        ("meiryo", r"C:\Windows\Fonts\meiryo.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
            names.push(name.to_string());
        }
    }
    let list = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    for (i, n) in names.into_iter().enumerate() {
        list.insert(i, n);
    }
    let mut bold = Vec::new();
    for (name, path) in [
        ("segoe-bold", r"C:\Windows\Fonts\segoeuib.ttf"),
        ("meiryo-bold", r"C:\Windows\Fonts\meiryob.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
            bold.push(name.to_string());
        }
    }
    bold.extend(fonts.families[&egui::FontFamily::Proportional].iter().cloned());
    fonts.families.insert(egui::FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::light();
    let white = egui::Color32::WHITE;
    let border = egui::Stroke::new(1.0, egui::Color32::from_gray(170));
    let text = egui::Stroke::new(1.0, egui::Color32::from_gray(30));
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_fill = white;
        w.weak_bg_fill = white;
        w.bg_stroke = border;
        w.fg_stroke = text;
        w.corner_radius = egui::CornerRadius::same(4);
        w.expansion = 0.0;
    }
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_gray(246);
    v.widgets.hovered.bg_fill = egui::Color32::from_gray(246);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(140));
    v.widgets.active.weak_bg_fill = egui::Color32::from_gray(235);
    v.widgets.noninteractive.fg_stroke = text;
    v.selection.bg_fill = egui::Color32::from_rgb(204, 226, 250);
    v.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(30));
    v.extreme_bg_color = white;
    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.all_styles_mut(|s| {
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.button_padding = egui::vec2(6.0, 2.0);
        s.spacing.interact_size.y = 20.0;
        s.spacing.icon_spacing = 6.0;
    });
}

// A combo box over raw enum values.
pub fn choice(ui: &mut egui::Ui, id: &str, width: f32, value: &mut i32, items: &[(i32, &str)]) -> bool {
    let before = *value;
    let current = items
        .iter()
        .find(|(v, _)| *v == *value)
        .map(|(_, l)| *l)
        .unwrap_or("");
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .wrap_mode(egui::TextWrapMode::Truncate)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (v, l) in items {
                ui.selectable_value(value, *v, *l);
            }
        });
    *value != before
}

pub fn row(ui: &mut egui::Ui, width: f32, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(width, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(egui::vec2(width, 20.0));
                ui.label(label);
            },
        );
        add(ui);
    });
}

pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(text)
            .family(egui::FontFamily::Name("bold".into()))
            .size(16.0),
    );
    ui.add_space(2.0);
}

pub fn opt_bool(ui: &mut egui::Ui, field: &mut Option<bool>, default: bool, label: &str) {
    let mut v = field.unwrap_or(default);
    if ui.checkbox(&mut v, label).changed() {
        *field = Some(v);
    }
}

pub fn opt_enum(ui: &mut egui::Ui, id: &str, field: &mut Option<i32>, items: &[(i32, &str)]) {
    let mut v = field.unwrap_or(items[0].0);
    if choice(ui, id, 200.0, &mut v, items) {
        *field = Some(v);
    }
}

pub fn primary(ui: &mut egui::Ui, text: &str) -> bool {
    let b = egui::Button::new(egui::RichText::new(text).color(egui::Color32::WHITE))
        .fill(ACCENT)
        .stroke(egui::Stroke::new(1.0, ACCENT));
    ui.add_sized([96.0, 28.0], b).clicked()
}

pub fn secondary(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add_sized([96.0, 28.0], egui::Button::new(text)).clicked()
}

// --snapshot <n> <file.ppm>: draw off screen, save a picture and quit.
pub struct Snapshot {
    pub page: usize,
    path: String,
    frames: u32,
}

impl Snapshot {
    pub fn from_args() -> Option<Snapshot> {
        let args: Vec<String> = std::env::args().collect();
        let i = args.iter().position(|a| a == "--snapshot")?;
        Some(Snapshot {
            page: args.get(i + 1)?.parse().ok()?,
            path: args.get(i + 2)?.clone(),
            frames: 0,
        })
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        if self.frames == 5 {
            let path = self.path.clone();
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in img.pixels().iter() {
                    out.extend_from_slice(&[p.r(), p.g(), p.b()]);
                }
                let _ = std::fs::write(path.as_str(), out);
                c2.send_viewport_cmd(egui::ViewportCommand::Close);
                c2.request_repaint();
            });
        }
        ctx.request_repaint();
    }
}

pub fn viewport(title: &str, size: [f32; 2]) -> egui::ViewportBuilder {
    let snap = Snapshot::from_args().is_some();
    let b = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_min_inner_size([size[0] - 80.0, size[1] - 60.0])
        .with_active(!snap)
        .with_icon(std::sync::Arc::new(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/kombu_256.png")).unwrap_or_default(),
        ));
    if snap { b.with_position([-4000.0, -4000.0]) } else { b }
}
