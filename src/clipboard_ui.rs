use std::sync::{Mutex, OnceLock};

use eframe::egui;

use crate::theme;

static ARBOARD_CACHE: OnceLock<Mutex<Option<arboard::Clipboard>>> = OnceLock::new();
static LAST_MIRRORED: OnceLock<Mutex<String>> = OnceLock::new();

fn with_arboard<R>(f: impl FnOnce(&mut arboard::Clipboard) -> R) -> Option<R> {
    let lock = ARBOARD_CACHE.get_or_init(|| Mutex::new(arboard::Clipboard::new().ok()));
    let mut guard = lock.lock().ok()?;
    if guard.is_none() {
        *guard = arboard::Clipboard::new().ok();
    }
    guard.as_mut().map(f)
}

#[cfg(target_os = "linux")]
fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Zero-lag clipboard write: updates egui immediately and writes to Wayland/X11/Windows
/// asynchronously so the UI thread NEVER stalls.
pub fn copy_fast(ctx: &egui::Context, text: &str) {
    if text.is_empty() {
        return;
    }
    ctx.copy_text(text.to_string());
    if let Ok(mut last) = LAST_MIRRORED.get_or_init(|| Mutex::new(String::new())).lock() {
        *last = text.to_string();
    }
    let owned = text.to_string();
    std::thread::spawn(move || {
        write_system_clipboard_blocking(&owned);
    });
}

pub fn write_system_clipboard_blocking(text: &str) {
    #[cfg(target_os = "linux")]
    {
        if is_wayland() {
            use std::io::Write;
            if let Ok(mut child) = std::process::Command::new("wl-copy")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                let _ = child.wait();
                return;
            }
        }
    }
    let _ = with_arboard(|cb| cb.set_text(text.to_string()));
}

/// Fast clipboard read (~4ms via native `wl-paste` on Wayland, cached `arboard` on Windows/X11).
pub fn paste_fast() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        if is_wayland() {
            if let Ok(out) = std::process::Command::new("wl-paste")
                .arg("--no-newline")
                .output()
            {
                if out.status.success() {
                    if let Ok(s) = String::from_utf8(out.stdout) {
                        if !s.is_empty() {
                            return Some(s);
                        }
                    }
                }
            }
        }
    }
    with_arboard(|cb| cb.get_text().ok())
        .flatten()
        .filter(|s| !s.is_empty())
}

/// Call once per frame after rendering UI: mirrors any egui label selection copy (`Ctrl+C`)
/// directly to the system Wayland/Windows clipboard so selecting ANY text anywhere works!
pub fn mirror_egui_copied_text(ctx: &egui::Context) {
    let copied = ctx.output(|o| o.copied_text.clone());
    if copied.is_empty() {
        return;
    }
    let should_sync = {
        let mut guard = LAST_MIRRORED
            .get_or_init(|| Mutex::new(String::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *guard != copied {
            *guard = copied.clone();
            true
        } else {
            false
        }
    };
    if should_sync {
        std::thread::spawn(move || {
            write_system_clipboard_blocking(&copied);
        });
    }
}

/// Smoothly auto-scrolls the enclosing `ScrollArea` whenever the user is drag-selecting
/// text (started inside the viewport) and pulls the pointer near or past the top/bottom edge.
pub fn drag_select_autoscroll(ui: &mut egui::Ui) {
    if !ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    let viewport = ui.clip_rect();
    let Some(origin) = ui.input(|i| i.pointer.press_origin()) else {
        return;
    };
    // Only auto-scroll if the drag began inside this viewport (and not on the right scrollbar).
    if !viewport.contains(origin) || origin.x >= viewport.right() - 18.0 {
        return;
    }
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let edge = 36.0_f32;
    let dy = if pos.y > viewport.bottom() - edge {
        let over = (pos.y - (viewport.bottom() - edge)).clamp(0.0, 220.0);
        -(6.0 + over * 0.32)
    } else if pos.y < viewport.top() + edge {
        let over = ((viewport.top() + edge) - pos.y).clamp(0.0, 220.0);
        6.0 + over * 0.32
    } else {
        0.0
    };
    if dy != 0.0 {
        ui.scroll_with_delta(egui::vec2(0.0, dy));
        ui.ctx().request_repaint();
    }
}

pub struct EditSpec<'a> {
    pub multiline: bool,
    pub hint: &'a str,
    pub width: Option<f32>,
    pub rows: usize,
    pub password: bool,
    pub frame: bool,
    pub monospace: bool,
    pub font_size: Option<f32>,
    pub read_only: bool,
}

impl<'a> EditSpec<'a> {
    pub fn singleline() -> Self {
        Self {
            multiline: false,
            hint: "",
            width: None,
            rows: 1,
            password: false,
            frame: true,
            monospace: false,
            font_size: None,
            read_only: false,
        }
    }

    pub fn multiline(rows: usize) -> Self {
        Self {
            multiline: true,
            hint: "",
            width: Some(f32::INFINITY),
            rows,
            password: false,
            frame: true,
            monospace: false,
            font_size: None,
            read_only: false,
        }
    }

    pub fn hint(mut self, h: &'a str) -> Self {
        self.hint = h;
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn password(mut self, p: bool) -> Self {
        self.password = p;
        self
    }

    pub fn frame(mut self, f: bool) -> Self {
        self.frame = f;
        self
    }

    pub fn monospace(mut self, size: f32) -> Self {
        self.monospace = true;
        self.font_size = Some(size);
        self
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
}

enum ClipAct {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Full desktop text input / selectable viewer:
/// - Instant Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V (native Wayland / Windows / X11)
/// - Right-click context menu (Cut / Copy / Paste / Select All)
/// - Whisper-quiet low-opacity placeholder hint
pub fn text_edit(ui: &mut egui::Ui, text: &mut String, spec: EditSpec<'_>) -> egui::Response {
    // Detect whether egui itself received an OS Event::Paste this frame so we never double-paste.
    let egui_had_paste = ui.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, egui::Event::Paste(_)))
    });

    let mut read_buf = if spec.read_only { text.clone() } else { String::new() };
    let target: &mut String = if spec.read_only { &mut read_buf } else { text };

    let mut edit = if spec.multiline {
        egui::TextEdit::multiline(target)
    } else {
        egui::TextEdit::singleline(target)
    };
    if !spec.hint.is_empty() {
        edit = edit.hint_text(theme::hint(spec.hint));
    }
    if let Some(w) = spec.width {
        edit = edit.desired_width(w);
    }
    if spec.multiline {
        edit = edit.desired_rows(spec.rows);
    }
    if spec.password {
        edit = edit.password(true);
    }
    if spec.monospace {
        edit = edit.font(egui::FontId::monospace(spec.font_size.unwrap_or(11.8)));
    }
    edit = edit.frame(spec.frame);

    let output = edit.show(ui);
    // Keep read-only content immutable while still allowing caret/selection/copy!
    if spec.read_only {
        read_buf = text.clone();
    }
    let response = output.response;
    let id = response.id;
    let mut state = output.state;

    if response.secondary_clicked() {
        response.request_focus();
    }

    let mut action: Option<ClipAct> = None;

    if response.has_focus() {
        ui.input(|i| {
            if i.modifiers.command && i.key_pressed(egui::Key::A) {
                action = Some(ClipAct::SelectAll);
            } else if i.modifiers.command && i.key_pressed(egui::Key::C) {
                action = Some(ClipAct::Copy);
            } else if !spec.read_only && i.modifiers.command && i.key_pressed(egui::Key::X) {
                action = Some(ClipAct::Cut);
            } else if !spec.read_only && !egui_had_paste && i.modifiers.command && i.key_pressed(egui::Key::V) {
                action = Some(ClipAct::Paste);
            }
        });
    }

    response.context_menu(|ui| {
        ui.set_min_width(168.0);
        let has_sel = selection_range(&state).is_some();
        let has_txt = !text.is_empty();
        if !spec.read_only {
            if ui
                .add_enabled(has_sel, ctx_btn("Cut", "Ctrl+X"))
                .clicked()
            {
                action = Some(ClipAct::Cut);
                ui.close_menu();
            }
        }
        if ui
            .add_enabled(has_sel || has_txt, ctx_btn("Copy", "Ctrl+C"))
            .clicked()
        {
            action = Some(ClipAct::Copy);
            ui.close_menu();
        }
        if !spec.read_only {
            if ui.add(ctx_btn("Paste", "Ctrl+V")).clicked() {
                action = Some(ClipAct::Paste);
                ui.close_menu();
            }
        }
        ui.separator();
        if ui
            .add_enabled(has_txt, ctx_btn("Select All", "Ctrl+A"))
            .clicked()
        {
            action = Some(ClipAct::SelectAll);
            ui.close_menu();
        }
    });

    if let Some(act) = action {
        match act {
            ClipAct::SelectAll => {
                select_all(text, &mut state);
            }
            ClipAct::Copy => {
                let slice = if let Some((a, b)) = selection_range(&state) {
                    slice_chars(text, a, b)
                } else {
                    text.clone()
                };
                copy_fast(ui.ctx(), &slice);
            }
            ClipAct::Cut if !spec.read_only => {
                if let Some((a, b)) = selection_range(&state) {
                    copy_fast(ui.ctx(), &slice_chars(text, a, b));
                    let (ba, bb) = (byte_index(text, a), byte_index(text, b));
                    text.replace_range(ba..bb, "");
                    set_cursor(&mut state, a);
                }
            }
            ClipAct::Paste if !spec.read_only => {
                if let Some(pasted) = paste_fast() {
                    let clean = if spec.multiline {
                        pasted
                    } else {
                        pasted.replace(['\r', '\n'], "")
                    };
                    insert_text(text, &mut state, &clean);
                }
            }
            _ => {}
        }
        egui::TextEdit::store_state(ui.ctx(), id, state);
        response.request_focus();
        ui.ctx().request_repaint();
    }

    response
}

fn ctx_btn(label: &str, shortcut: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(format!("{label:<13}{shortcut}")).size(12.0))
        .min_size(egui::vec2(152.0, 24.0))
}

fn selection_range(state: &egui::widgets::text_edit::TextEditState) -> Option<(usize, usize)> {
    let r = state.cursor.char_range()?;
    let a = r.primary.index.min(r.secondary.index);
    let b = r.primary.index.max(r.secondary.index);
    (a != b).then_some((a, b))
}

fn set_cursor(state: &mut egui::widgets::text_edit::TextEditState, idx: usize) {
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(idx))));
}

fn select_all(text: &str, state: &mut egui::widgets::text_edit::TextEditState) {
    let len = text.chars().count();
    state.cursor.set_char_range(Some(egui::text::CCursorRange {
        primary: egui::text::CCursor::new(len),
        secondary: egui::text::CCursor::new(0),
    }));
}

fn slice_chars(text: &str, a: usize, b: usize) -> String {
    text.chars().skip(a).take(b.saturating_sub(a)).collect()
}

fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn insert_text(text: &mut String, state: &mut egui::widgets::text_edit::TextEditState, insert: &str) {
    let (a, b) = selection_range(state).unwrap_or_else(|| {
        let caret = state
            .cursor
            .char_range()
            .map(|r| r.primary.index)
            .unwrap_or_else(|| text.chars().count());
        (caret, caret)
    });
    let (ba, bb) = (byte_index(text, a), byte_index(text, b));
    text.replace_range(ba..bb, insert);
    set_cursor(state, a + insert.chars().count());
}
