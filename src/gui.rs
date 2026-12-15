//! The window: filters on the left, the list of matching resources on the right,
//! and the details of the chosen resource in a pane below the list.

use crate::parser::{self, is_changed_line, line_kind, Action, Counts, LineKind, Plan};
use eframe::egui::{
    self, text::LayoutJob, Align, Color32, FontId, Margin, RichText, Sense, Stroke, TextFormat,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const BG: Color32 = Color32::from_rgb(40, 42, 48);
const BG_DARK: Color32 = Color32::from_rgb(32, 34, 39);
const ROW_SEL: Color32 = Color32::from_rgb(45, 62, 92);
const ROW_HOVER: Color32 = Color32::from_rgb(50, 53, 60);
const FG: Color32 = Color32::from_rgb(214, 216, 222);
const DIM: Color32 = Color32::from_rgb(112, 116, 126);
const FAINT: Color32 = Color32::from_rgb(70, 73, 80);
const BLUE: Color32 = Color32::from_rgb(66, 135, 245);
const GREEN: Color32 = Color32::from_rgb(98, 200, 120);
const YELLOW: Color32 = Color32::from_rgb(229, 192, 92);
const RED: Color32 = Color32::from_rgb(238, 98, 98);
const MAGENTA: Color32 = Color32::from_rgb(198, 128, 232);
const CYAN: Color32 = Color32::from_rgb(86, 192, 210);
const WHITE: Color32 = Color32::from_rgb(240, 241, 244);

const FONT: f32 = 13.0;

fn action_color(a: Action) -> Color32 {
    match a {
        Action::Create => GREEN,
        Action::Update => YELLOW,
        Action::Destroy => RED,
        Action::Replace => MAGENTA,
        Action::Read => CYAN,
        Action::Other => FG,
    }
}

fn kind_color(k: LineKind) -> Color32 {
    match k {
        LineKind::Add => GREEN,
        LineKind::Remove => RED,
        LineKind::Change => YELLOW,
        LineKind::Replace => MAGENTA,
        LineKind::Read => CYAN,
        LineKind::Comment => DIM,
        LineKind::Plain => FG,
    }
}

fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

fn txt(s: impl Into<String>, c: Color32) -> RichText {
    RichText::new(s).font(mono(FONT)).color(c)
}

/// What the copy icon copied last: (resource, whole block?, time).
type Copied = Option<(usize, bool, f64)>;

pub struct ViewerApp {
    plan: Plan,
    source: String,
    path: Option<PathBuf>,
    error: Option<String>,
    show: [bool; 6],
    search: String,
    changes_only: bool,
    sel_module: Option<String>,
    sel_family: Option<String>,
    selected: Option<usize>,
    scroll_list_to_selected: bool,
    reset_detail_scroll: bool,
    copied: Copied,
    screenshot: Option<PathBuf>,
    frame: u32,
    shot_requested: bool,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
}

impl ViewerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        text: String,
        source: String,
        path: Option<PathBuf>,
        screenshot: Option<PathBuf>,
    ) -> Self {
        setup_style(&cc.egui_ctx);
        let mut app = Self {
            plan: Plan::default(),
            source: String::new(),
            path: None,
            error: None,
            show: [true; 6],
            search: String::new(),
            changes_only: false,
            sel_module: None,
            sel_family: None,
            selected: None,
            scroll_list_to_selected: false,
            reset_detail_scroll: false,
            copied: None,
            screenshot,
            frame: 0,
            shot_requested: false,
            shot: Arc::new(Mutex::new(None)),
        };
        app.set_text(&text, source, path);
        app
    }

    // ------------------------------------------------------------------ loading
    fn set_text(&mut self, text: &str, source: String, path: Option<PathBuf>) {
        self.plan = parser::parse(text);
        self.source = source;
        self.path = path;
        self.error = None;
        self.sel_module = None;
        self.sel_family = None;
        self.selected = self.visible().first().copied();
        self.reset_detail_scroll = true;
    }

    fn load_text(&mut self, text: &str, source: String) {
        let probe = parser::parse(text);
        if probe.changes.is_empty() && !probe.no_changes && probe.plan_line.is_none() {
            self.error = Some(
                "That text has no resource changes. Copy the output of `terraform plan` (from \"Terraform will perform...\" or the whole thing).".into(),
            );
            return;
        }
        self.set_text(text, source, None);
    }

    fn paste_from_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(t) if !t.trim().is_empty() => self.load_text(&t, "pasted from clipboard".into()),
            Ok(_) => self.error = Some("The clipboard is empty. Copy the terraform plan output first.".into()),
            Err(e) => self.error = Some(format!("Could not read the clipboard: {e}")),
        }
    }

    fn load_path(&mut self, p: PathBuf) {
        match std::fs::read(&p) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).to_string();
                self.set_text(&text, p.display().to_string(), Some(p));
                if self.plan.changes.is_empty() && !self.plan.no_changes {
                    self.error = Some("No resource changes found in this file. Is it the text output of `terraform plan`?".into());
                }
            }
            Err(e) => self.error = Some(format!("Could not read {}: {e}", p.display())),
        }
    }

    // ------------------------------------------------------------------ filtering
    fn passes(&self, c: &parser::Change) -> bool {
        if !self.sel_module.as_ref().is_none_or(|m| c.module_label() == m) {
            return false;
        }
        if !self.sel_family.as_ref().is_none_or(|f| &c.family() == f) {
            return false;
        }
        let idx = Action::ALL.iter().position(|a| *a == c.action).unwrap_or(5);
        if !self.show[idx] {
            return false;
        }
        let q = self.search.trim().to_lowercase();
        q.is_empty() || c.address.to_lowercase().contains(&q)
    }

    /// Indices of the resources in the list, in module -> family order.
    fn visible(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for g in self.plan.by_module() {
            for f in g.families {
                for c in f.changes {
                    if self.passes(c) {
                        if let Some(i) = self.plan.changes.iter().position(|x| std::ptr::eq(x, c)) {
                            out.push(i);
                        }
                    }
                }
            }
        }
        out
    }

    fn set_filter(&mut self, module: Option<String>, family: Option<String>) {
        self.sel_module = module;
        self.sel_family = family;
        self.after_filter_change();
    }

    /// Keep the chosen resource if it is still in the list, otherwise choose the first one.
    fn after_filter_change(&mut self) {
        let vis = self.visible();
        if !self.selected.is_some_and(|s| vis.contains(&s)) {
            self.selected = vis.first().copied();
            self.reset_detail_scroll = true;
        }
        self.scroll_list_to_selected = true;
    }

    fn choose(&mut self, idx: usize) {
        if self.selected != Some(idx) {
            self.selected = Some(idx);
            self.reset_detail_scroll = true;
        }
    }

    // ------------------------------------------------------------------ screenshot
    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame += 1;
        ctx.request_repaint();
        if self.frame >= 120 && !self.shot_requested {
            self.shot_requested = true;
            let slot = self.shot.clone();
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
                c2.request_repaint();
            });
        }
        let img = self.shot.lock().unwrap().take();
        if let Some(img) = img {
            let [w, h] = img.resolution();
            let mut bytes = Vec::with_capacity(w * h * 4);
            for c in img.pixels() {
                bytes.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                Some(buf) => {
                    if let Err(e) = buf.save(&path) {
                        eprintln!("could not save screenshot: {e}");
                    }
                }
                None => eprintln!("screenshot had an unexpected size"),
            }
            std::process::exit(0);
        }
        if self.frame > 900 {
            eprintln!("screenshot did not arrive");
            std::process::exit(1);
        }
    }

    // ------------------------------------------------------------------ top bar
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(txt("Terraform Plan Overview", WHITE).strong().size(14.0));
            ui.label(txt(concat!("v", env!("CARGO_PKG_VERSION")), DIM).size(11.0));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if self.path.is_some() && ui.button(txt("Reload", FG)).clicked() {
                    if let Some(p) = self.path.clone() {
                        self.load_path(p);
                    }
                }
                if ui
                    .button(txt("Paste plan", FG))
                    .on_hover_text("load the terraform plan output you copied (or press Cmd+V / Ctrl+V)")
                    .clicked()
                {
                    self.paste_from_clipboard();
                }
                if ui.button(txt("Open plan…", FG)).clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("Open terraform plan output")
                        .add_filter("Text", &["txt", "log", "out", "plan"])
                        .add_filter("All files", &["*"])
                        .pick_file()
                    {
                        self.load_path(p);
                    }
                }
            });
        });
        let src = if self.path.is_none() && self.source == "example" {
            "plan: built-in example  ·  paste terraform's plan output (Cmd+V), open a saved plan file, or drop one on this window".to_string()
        } else {
            format!("plan: {}", self.source)
        };
        ui.label(txt(src, DIM).italics());
        if let Some(e) = &self.error {
            ui.label(txt(e.clone(), RED));
        }
    }

    // ------------------------------------------------------------------ left: filters
    fn filters(&mut self, ui: &mut egui::Ui) {
        let mut pick: Option<(Option<String>, Option<String>)> = None;
        let total = self.plan.counts();
        let modules: Vec<(String, Counts)> =
            self.plan.by_module().into_iter().map(|g| (g.name, g.counts)).collect();

        let mut fams: std::collections::BTreeMap<String, Counts> = Default::default();
        let mut fam_total = Counts::default();
        for c in &self.plan.changes {
            if self.sel_module.as_ref().is_none_or(|m| c.module_label() == m) {
                fams.entry(c.family()).or_default().add(c.action);
                fam_total.add(c.action);
            }
        }

        ui.label(txt("1  MODULE", BLUE).strong());
        ui.add_space(2.0);
        if nav_row(ui, self.sel_module.is_none(), "All modules", Some(&total)).clicked() {
            pick = Some((None, self.sel_family.clone()));
        }
        for (name, c) in &modules {
            let sel = self.sel_module.as_deref() == Some(name.as_str());
            if nav_row(ui, sel, name, Some(c)).clicked() {
                let keep = self
                    .sel_family
                    .clone()
                    .filter(|f| self.plan.changes.iter().any(|x| x.module_label() == name && &x.family() == f));
                pick = Some((Some(name.clone()), keep));
            }
        }

        ui.add_space(14.0);
        ui.label(txt("2  RESOURCE FAMILY", BLUE).strong());
        ui.add_space(2.0);
        if nav_row(ui, self.sel_family.is_none(), "All families", Some(&fam_total)).clicked() {
            pick = Some((self.sel_module.clone(), None));
        }
        for (name, c) in &fams {
            let sel = self.sel_family.as_deref() == Some(name.as_str());
            if nav_row(ui, sel, name, Some(c)).clicked() {
                pick = Some((self.sel_module.clone(), Some(name.clone())));
            }
        }

        ui.add_space(14.0);
        ui.label(txt("3  ACTION", BLUE).strong());
        ui.add_space(2.0);
        let mut changed = false;
        for (i, a) in Action::ALL.iter().enumerate() {
            if total.get(*a) == 0 && !matches!(a, Action::Create | Action::Update | Action::Destroy) {
                continue;
            }
            let mut c = Counts::default();
            for _ in 0..total.get(*a) {
                c.add(*a);
            }
            let label = format!("{} {}", if self.show[i] { "[x]" } else { "[ ]" }, a.label());
            if nav_row(ui, false, &label, Some(&c)).on_hover_text("show / hide this kind of change").clicked() {
                self.show[i] = !self.show[i];
                changed = true;
            }
        }

        if let Some((m, f)) = pick {
            self.set_filter(m, f);
        } else if changed {
            self.after_filter_change();
        }
    }

    // ------------------------------------------------------------------ right top: list
    fn list(&mut self, ui: &mut egui::Ui) {
        let vis = self.visible();
        let mut scope = Counts::default();
        vis.iter().for_each(|i| scope.add(self.plan.changes[*i].action));

        // Header: what is filtered + search.
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(txt("RESOURCES", BLUE).strong());
            ui.add_space(6.0);
            let m = self.sel_module.clone().unwrap_or_else(|| "all modules".into());
            let f = self.sel_family.clone().unwrap_or_else(|| "all families".into());
            ui.label(txt(m, if self.sel_module.is_some() { WHITE } else { DIM }));
            ui.label(txt("›", DIM));
            ui.label(txt(f, if self.sel_family.is_some() { WHITE } else { DIM }));
            ui.add_space(8.0);
            ui.label(txt(format!("{} shown", vis.len()), DIM));
            badges(ui, &scope);
            if self.sel_module.is_some() || self.sel_family.is_some() || !self.search.is_empty() || self.show.iter().any(|s| !s) {
                ui.add_space(8.0);
                if ui.button(txt("clear filters", FG)).clicked() {
                    clear = true;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("find resource…")
                        .font(mono(FONT))
                        .desired_width(220.0),
                );
                if r.changed() {
                    self.scroll_list_to_selected = false;
                }
            });
        });
        if clear {
            self.search.clear();
            self.show = [true; 6];
            self.set_filter(None, None);
            return;
        }
        let vis = self.visible();
        if self.selected.is_some_and(|s| !vis.contains(&s)) || (self.selected.is_none() && !vis.is_empty()) {
            self.selected = vis.first().copied();
            self.reset_detail_scroll = true;
        }
        ui.add_space(4.0);

        // Up / down arrows move through the list.
        if !vis.is_empty() && !ui.ctx().egui_wants_keyboard_input() {
            let (down, up) = ui.ctx().input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp)));
            if down || up {
                let pos = self.selected.and_then(|s| vis.iter().position(|x| *x == s));
                let n = match (pos, down) {
                    (None, _) => 0,
                    (Some(p), true) => (p + 1).min(vis.len() - 1),
                    (Some(p), false) => p.saturating_sub(1),
                };
                self.choose(vis[n]);
                self.scroll_list_to_selected = true;
            }
        }

        let now = ui.ctx().input(|i| i.time);
        let mut chosen: Option<usize> = None;
        let mut copied_now: Copied = None;
        let scroll_to = std::mem::take(&mut self.scroll_list_to_selected);

        egui::ScrollArea::both().id_salt("list_scroll").auto_shrink([false, false]).show(ui, |ui| {
            if vis.is_empty() {
                ui.add_space(8.0);
                let msg = if self.plan.changes.is_empty() {
                    "No resource changes in this plan."
                } else {
                    "Nothing matches the current filter."
                };
                ui.label(txt(msg, DIM));
                return;
            }
            let mut last_group = String::new();
            for &idx in &vis {
                let c = &self.plan.changes[idx];
                let group = format!("{}  ›  {}", c.module_label(), c.family());
                if group != last_group {
                    if !last_group.is_empty() {
                        ui.add_space(6.0);
                    }
                    ui.horizontal(|ui| {
                        ui.label(txt("■", DIM));
                        ui.label(txt(c.module_label(), DIM));
                        ui.label(txt("›", FAINT));
                        ui.label(txt(c.family(), WHITE).strong());
                    });
                    last_group = group;
                }
                let selected = self.selected == Some(idx);
                let just_copied = matches!(self.copied, Some((i, _, t)) if i == idx && now - t < 1.6);
                let block_copied = matches!(self.copied, Some((_, true, _)));
                let row = resource_row(ui, c, selected, just_copied, block_copied);
                if row.clicked {
                    chosen = Some(idx);
                }
                if let Some(block) = row.copy {
                    let text = if block { c.raw.join("\n") } else { c.address.clone() };
                    ui.ctx().copy_text(text);
                    copied_now = Some((idx, block, now));
                }
                if just_copied {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
                if selected && scroll_to {
                    row.response.scroll_to_me(None);
                }
            }
        });

        if let Some(i) = chosen {
            self.choose(i);
        }
        if copied_now.is_some() {
            self.copied = copied_now;
        }
    }

    // ------------------------------------------------------------------ right bottom: details
    fn details(&mut self, ui: &mut egui::Ui) {
        let now = ui.ctx().input(|i| i.time);
        let Some(idx) = self.selected.filter(|i| *i < self.plan.changes.len()) else {
            ui.label(txt("DETAILS", BLUE).strong());
            ui.add_space(4.0);
            ui.label(txt("Click a resource in the list above to see its details here.", DIM));
            if !self.plan.output_changes.is_empty() {
                ui.add_space(12.0);
                ui.label(txt("CHANGES TO OUTPUTS", BLUE).strong());
                let mut job = LayoutJob::default();
                append_lines(&mut job, &self.plan.output_changes, "", false);
                ui.add(egui::Label::new(job).extend());
            }
            return;
        };
        let c = self.plan.changes[idx].clone();
        let mut copied_now: Copied = None;

        ui.horizontal(|ui| {
            ui.label(txt("DETAILS", BLUE).strong());
            ui.add_space(8.0);
            let col = action_color(c.action);
            ui.label(txt(c.action.symbol(), col).strong());
            ui.add(egui::Label::new(address_job(&c, col)).selectable(true));
            let just = matches!(self.copied, Some((i, _, t)) if i == idx && now - t < 1.6);
            let icon = copy_icon(ui, just).on_hover_text(format!(
                "copy \"{}\"\nright-click: copy the whole block as terraform printed it",
                c.address
            ));
            if icon.clicked() {
                ui.ctx().copy_text(c.address.clone());
                copied_now = Some((idx, false, now));
            }
            if icon.secondary_clicked() {
                ui.ctx().copy_text(c.raw.join("\n"));
                copied_now = Some((idx, true, now));
            }
            if just {
                let block = matches!(self.copied, Some((_, true, _)));
                ui.label(txt(if block { "block copied" } else { "copied" }, GREEN));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            ui.label(txt(c.action_text.clone(), DIM));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.button(txt("copy block", FG)).on_hover_text("copy the whole block as terraform printed it").clicked() {
                    ui.ctx().copy_text(c.raw.join("\n"));
                    copied_now = Some((idx, true, now));
                }
                ui.checkbox(&mut self.changes_only, txt("only changed lines", FG));
            });
        });
        if copied_now.is_some() {
            self.copied = copied_now;
        }
        ui.add_space(4.0);

        let mut job = LayoutJob::default();
        job.wrap.max_width = f32::INFINITY;
        for n in &c.notes {
            append_line(&mut job, n, DIM);
        }
        let hidden = append_lines(&mut job, &c.body, "", self.changes_only);
        if hidden > 0 {
            append_line(&mut job, &format!("… {hidden} unchanged lines not shown"), FAINT);
        }
        let mut area = egui::ScrollArea::both().id_salt("detail_scroll").auto_shrink([false, false]);
        if std::mem::take(&mut self.reset_detail_scroll) {
            area = area.scroll_offset(egui::Vec2::ZERO);
        }
        area.show(ui, |ui| {
            egui::Frame::new().fill(BG_DARK).inner_margin(Margin::symmetric(12, 8)).corner_radius(4.0).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(egui::Label::new(job).extend());
            });
        });
    }
}

// ---------------------------------------------------------------------- widgets

struct RowResult {
    response: egui::Response,
    clicked: bool,
    /// Some(false) = copy the address, Some(true) = copy the whole block.
    copy: Option<bool>,
}

/// The full address with the module/family part a little dimmer than the name.
fn address_job(c: &parser::Change, col: Color32) -> LayoutJob {
    let prefix = c.address.strip_suffix(c.name.as_str()).unwrap_or("");
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    job.append(prefix, 0.0, TextFormat::simple(mono(FONT), col.gamma_multiply(0.7)));
    job.append(if prefix.is_empty() { &c.address } else { &c.name }, 0.0, TextFormat::simple(mono(FONT), col));
    job
}

/// One line of the resource list: symbol, full address, copy icon, what happens.
fn resource_row(ui: &mut egui::Ui, c: &parser::Change, selected: bool, just_copied: bool, block_copied: bool) -> RowResult {
    let bg = ui.painter().add(egui::Shape::Noop);
    let col = action_color(c.action);
    let mut clicked = false;
    let mut copy = None;
    let inner = ui.horizontal(|ui| {
        let head = ui
            .horizontal(|ui| {
                ui.add_space(14.0);
                ui.label(txt(format!("{:>3}", c.action.symbol()), col).strong());
                ui.add(egui::Label::new(address_job(c, col)).selectable(false));
            })
            .response
            .interact(Sense::click());
        ui.add_space(2.0);
        let icon = copy_icon(ui, just_copied).on_hover_text(format!(
            "copy \"{}\"\nright-click: copy the whole block as terraform printed it",
            c.address
        ));
        if icon.clicked() {
            copy = Some(false);
        }
        if icon.secondary_clicked() {
            copy = Some(true);
        }
        if just_copied {
            ui.label(txt(if block_copied { "block copied" } else { "copied" }, GREEN));
        }
        ui.add_space(4.0);
        let tail = ui.horizontal(|ui| ui.label(txt(c.action_text.clone(), DIM))).response.interact(Sense::click());
        for r in [&head, &tail] {
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if r.clicked() {
                clicked = true;
            }
        }
    });
    let mut rect = inner.response.rect;
    rect.set_right(ui.max_rect().right().max(rect.right()));
    let hovered = ui.rect_contains_pointer(rect);
    let fill = if selected {
        ROW_SEL
    } else if hovered {
        ROW_HOVER
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().set(bg, egui::Shape::rect_filled(rect.expand2(egui::vec2(0.0, 1.0)), 3.0, fill));
    if selected {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        ui.painter().rect_filled(bar, 1.0, BLUE);
    }
    RowResult { response: inner.response, clicked, copy }
}

/// One selectable line of the filter list: chosen line blue with a bar.
fn nav_row(ui: &mut egui::Ui, selected: bool, name: &str, counts: Option<&Counts>) -> egui::Response {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let f = |c: Color32| TextFormat::simple(mono(FONT), c);
    job.append(if selected { "▌ " } else { "  " }, 0.0, f(BLUE));
    job.append(name, 0.0, f(if selected { BLUE } else { FG }));
    if let Some(c) = counts {
        job.append("  ", 0.0, f(FG));
        for (i, (a, t)) in summary_badge(c).into_iter().enumerate() {
            job.append(&t, if i == 0 { 0.0 } else { 6.0 }, f(action_color(a)));
        }
    }
    let r = ui.add(egui::Button::selectable(selected, job).frame_when_inactive(false));
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r
}

/// A small "two overlapping pages" copy icon.
fn copy_icon(ui: &mut egui::Ui, done: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::click());
    let col = if done {
        GREEN
    } else if r.hovered() {
        WHITE
    } else {
        DIM
    };
    let fill = if r.hovered() { Color32::from_rgb(58, 62, 70) } else { BG };
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(rect.expand(2.0), 3.0, fill);
    }
    let p = ui.painter();
    let stroke = Stroke::new(1.2, col);
    let back = egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 1.5), egui::vec2(8.0, 10.0));
    let front = egui::Rect::from_min_size(rect.min + egui::vec2(5.5, 4.5), egui::vec2(8.0, 10.0));
    p.rect_stroke(back, 1.5, stroke, egui::StrokeKind::Inside);
    p.rect_filled(front, 1.5, fill);
    p.rect_stroke(front, 1.5, stroke, egui::StrokeKind::Inside);
    r
}

pub fn summary_badge(c: &Counts) -> Vec<(Action, String)> {
    Action::ALL
        .into_iter()
        .filter(|a| c.get(*a) > 0)
        .map(|a| (a, format!("{}{}", a.symbol(), c.get(a))))
        .collect()
}

/// Does what we found add up to terraform's own "Plan:" line?
pub fn verdict(plan: &Plan) -> (bool, String) {
    let (a, c, d) = plan.computed_triplet();
    match plan.declared {
        Some(decl) if decl == (a, c, d) => (
            true,
            format!("{} resource changes found, counts match terraform's Plan line", plan.changes.len()),
        ),
        Some((da, dc, dd)) => (
            false,
            format!("counted {a} to add, {c} to change, {d} to destroy but terraform says {da}/{dc}/{dd}"),
        ),
        None if plan.no_changes => (true, "No changes. Your infrastructure matches the configuration.".into()),
        None => (
            false,
            format!("{} resource changes found (no \"Plan:\" line in the text)", plan.changes.len()),
        ),
    }
}

fn badges(ui: &mut egui::Ui, c: &Counts) {
    ui.add_space(4.0);
    for (a, t) in summary_badge(c) {
        ui.label(txt(t, action_color(a)));
    }
}

fn append_line(job: &mut LayoutJob, line: &str, color: Color32) {
    if !job.text.is_empty() {
        job.append("\n", 0.0, TextFormat::simple(mono(FONT), color));
    }
    job.append(line, 0.0, TextFormat::simple(mono(FONT), color));
}

/// Append coloured plan lines; returns how many were hidden by `changes_only`.
fn append_lines(job: &mut LayoutJob, lines: &[String], indent: &str, changes_only: bool) -> usize {
    let mut hidden = 0;
    for l in lines {
        if changes_only && !is_changed_line(l) {
            if !l.trim().is_empty() {
                hidden += 1;
            }
            continue;
        }
        append_line(job, &format!("{indent}{l}"), kind_color(line_kind(l)));
    }
    hidden
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Some(m) = fonts.families.get(&egui::FontFamily::Monospace).cloned() {
        fonts.families.insert(egui::FontFamily::Proportional, m);
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = BG_DARK;
    v.faint_bg_color = BG_DARK;
    v.override_text_color = None;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, FG);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, FAINT);
    v.widgets.inactive.bg_fill = Color32::from_rgb(52, 55, 62);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(52, 55, 62);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(64, 68, 77);
    v.selection.bg_fill = Color32::from_rgb(45, 70, 115);
    v.selection.stroke = Stroke::new(1.0, BLUE);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 3.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        for (_, f) in s.text_styles.iter_mut() {
            f.family = egui::FontFamily::Monospace;
        }
    });
}

impl eframe::App for ViewerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_screenshot(&ctx);

        let dropped: Option<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| !p.as_os_str().is_empty())
        });
        if let Some(p) = dropped {
            self.load_path(p);
        }
        // Cmd+V / Ctrl+V anywhere outside the search box loads the copied plan text.
        if !ctx.egui_wants_keyboard_input() {
            let pasted: Option<String> = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(t) => Some(t.clone()),
                    _ => None,
                })
            });
            if let Some(t) = pasted.filter(|t| !t.trim().is_empty()) {
                self.load_text(&t, "pasted from clipboard".into());
            }
        }

        egui::Panel::top("top")
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 8 }))
            .show_separator_line(true)
            .show(ui, |ui| self.top_bar(ui));

        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(BG_DARK).inner_margin(Margin::symmetric(14, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(l) = &self.plan.plan_line {
                        ui.label(txt(l.clone(), WHITE).strong());
                        ui.add_space(16.0);
                    }
                    let (ok, v) = verdict(&self.plan);
                    ui.label(txt(v, if ok { GREEN } else { YELLOW }));
                    if let Some(s) = &self.plan.saved_to {
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(txt(format!("saved plan: {s}"), DIM));
                        });
                    }
                });
            });

        egui::Panel::left("filters")
            .resizable(true)
            .default_size(330.0)
            .min_size(200.0)
            .frame(egui::Frame::new().fill(BG_DARK).inner_margin(Margin { left: 8, right: 8, top: 10, bottom: 6 }))
            .show(ui, |ui| {
                egui::ScrollArea::both().id_salt("filter_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    self.filters(ui);
                });
            });

        egui::CentralPanel::no_frame().show(ui, |ui| {
            let h = ui.available_height();
            egui::Panel::bottom("details")
                .resizable(true)
                .default_size((h * 0.45).max(160.0))
                .min_size(120.0)
                .max_size((h - 120.0).max(160.0))
                .show_separator_line(true)
                .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 14, right: 14, top: 8, bottom: 6 }))
                .show(ui, |ui| self.details(ui));

            egui::CentralPanel::no_frame().show(ui, |ui| {
                egui::Frame::new().fill(BG).inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 4 }).show(ui, |ui| {
                    self.list(ui);
                });
            });
        });
    }
}
