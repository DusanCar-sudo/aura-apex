use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;

use crate::clipboard_ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VaultTier {
    Free,
    Frozen,
    PinVault,
}

impl Default for VaultTier {
    fn default() -> Self {
        VaultTier::Free
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Text,
    Image,
    Video,
    File,
}

impl Default for MediaKind {
    fn default() -> Self {
        MediaKind::Text
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipEntry {
    pub id: u64,
    pub title: String,
    pub tag: String,
    pub text: String,
    pub pinned: bool,
    pub timestamp: String,
    #[serde(default)]
    pub tier: VaultTier,
    #[serde(default)]
    pub media_kind: MediaKind,
    #[serde(default)]
    pub media_path: Option<String>,
    #[serde(default)]
    pub ocr_text: Option<String>,
}

enum PollResult {
    Text(String),
    Image { path: String, ocr: Option<String>, hash: u64 },
    None,
}

pub struct ClipboardVault {
    pub entries: Vec<ClipEntry>,
    pub active_tier: VaultTier,
    pub search: String,
    pub draft_title: String,
    pub draft_text: String,
    pub watch_system_clipboard: bool,
    pub pin_unlocked: bool,
    pub pin_input: String,
    pub pin_status: String,
    pin_hash: Option<u64>,
    last_seen_system: String,
    last_seen_img_hash: u64,
    next_id: u64,
    poll_rx: Option<mpsc::Receiver<PollResult>>,
}

impl Default for ClipboardVault {
    fn default() -> Self {
        let pin_hash = load_pin_hash();
        let mut v = Self {
            entries: Vec::new(),
            active_tier: VaultTier::Free,
            search: String::new(),
            draft_title: String::new(),
            draft_text: String::new(),
            watch_system_clipboard: true,
            pin_unlocked: false,
            pin_input: String::new(),
            pin_status: if pin_hash.is_some() {
                "PIN Vault locked — enter your PIN to view or copy secrets.".into()
            } else {
                "Set a 4+ digit PIN to protect your API keys and credentials.".into()
            },
            pin_hash,
            last_seen_system: String::new(),
            last_seen_img_hash: 0,
            next_id: 1,
            poll_rx: None,
        };
        v.load();
        if v.entries.is_empty() {
            v.add_entry(
                "Trip Battery Saver One-Liner",
                "Script",
                "sudo cpupower frequency-set -g powersave && brightnessctl set 45% && nmcli radio wifi on",
                true,
            );
        }
        v
    }
}

fn aura_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".aura")
}

fn vault_path() -> PathBuf {
    aura_dir().join("aura-cleaner-clipboard.json")
}

fn media_dir() -> PathBuf {
    aura_dir().join("vault-media")
}

fn pin_path() -> PathBuf {
    aura_dir().join("aura-vault-pin.json")
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    // FNV-1a 64-bit with domain salt
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in b"aura-apex-vault-v1:" {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn load_pin_hash() -> Option<u64> {
    fs::read_to_string(pin_path())
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn save_pin_hash(h: u64) {
    let p = pin_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&p, h.to_string());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
    }
}

fn classify_text_media(trimmed: &str) -> (MediaKind, &'static str, Option<String>) {
    let first = trimmed.lines().next().unwrap_or("").trim();
    let path_str = first.strip_prefix("file://").unwrap_or(first);
    let lower = path_str.to_lowercase();
    if lower.ends_with(".mp4") || lower.ends_with(".mkv") || lower.ends_with(".webm") || lower.ends_with(".mov") || lower.ends_with(".avi") {
        return (MediaKind::Video, "Video", Some(path_str.to_string()));
    }
    if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".webp") || lower.ends_with(".gif") {
        return (MediaKind::Image, "Image", Some(path_str.to_string()));
    }
    if first.starts_with("file://") || (first.starts_with('/') && !first.contains(' ') && PathBuf::from(first).exists()) {
        return (MediaKind::File, "File", Some(path_str.to_string()));
    }
    (MediaKind::Text, "Clipboard", None)
}

#[cfg(not(target_os = "windows"))]
fn poll_wayland_rich() -> PollResult {
    if let Ok(types_out) = Command::new("wl-paste").arg("--list-types").output() {
        if types_out.status.success() {
            let types = String::from_utf8_lossy(&types_out.stdout);
            if types.lines().any(|l| l.trim() == "image/png") {
                if let Ok(img_out) = Command::new("wl-paste").args(["--type", "image/png"]).output() {
                    if img_out.status.success() && !img_out.stdout.is_empty() {
                        let hash = hash_bytes(&img_out.stdout);
                        let dir = media_dir();
                        let _ = fs::create_dir_all(&dir);
                        let file = dir.join(format!("clip-{}.png", Local::now().format("%Y%m%d-%H%M%S")));
                        if fs::write(&file, &img_out.stdout).is_ok() {
                            // Optional OCR via tesseract if installed
                            let ocr = Command::new("tesseract")
                                .args([file.to_string_lossy().as_ref(), "stdout", "--psm", "6"])
                                .output()
                                .ok()
                                .filter(|o| o.status.success())
                                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                .filter(|s| !s.is_empty());
                            return PollResult::Image {
                                path: file.display().to_string(),
                                ocr,
                                hash,
                            };
                        }
                    }
                }
            }
        }
    }
    match clipboard_ui::paste_fast() {
        Some(t) if !t.trim().is_empty() => PollResult::Text(t),
        _ => PollResult::None,
    }
}

#[cfg(target_os = "windows")]
fn poll_wayland_rich() -> PollResult {
    match clipboard_ui::paste_fast() {
        Some(t) if !t.trim().is_empty() => PollResult::Text(t),
        _ => PollResult::None,
    }
}

impl ClipboardVault {
    pub fn has_pin(&self) -> bool {
        self.pin_hash.is_some()
    }

    pub fn submit_pin(&mut self) {
        let pin = self.pin_input.trim().to_string();
        if pin.len() < 4 {
            self.pin_status = "PIN must be at least 4 characters.".into();
            return;
        }
        let h = hash_bytes(pin.as_bytes());
        match self.pin_hash {
            None => {
                save_pin_hash(h);
                self.pin_hash = Some(h);
                self.pin_unlocked = true;
                self.pin_input.clear();
                self.pin_status = "PIN set and PIN Vault unlocked.".into();
            }
            Some(expected) => {
                if h == expected {
                    self.pin_unlocked = true;
                    self.pin_input.clear();
                    self.pin_status = "PIN Vault unlocked.".into();
                } else {
                    self.pin_input.clear();
                    self.pin_status = "Incorrect PIN.".into();
                }
            }
        }
    }

    pub fn lock_pin(&mut self) {
        self.pin_unlocked = false;
        self.pin_input.clear();
        self.pin_status = "PIN Vault locked.".into();
    }

    pub fn set_tier(&mut self, id: u64, tier: VaultTier) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.tier = tier;
            if tier == VaultTier::Frozen {
                e.pinned = true;
            }
            self.save();
        }
    }

    /// Non-blocking clipboard watcher: captures text, images (+ OCR), videos, and files.
    pub fn poll_system(&mut self) {
        if let Some(rx) = &self.poll_rx {
            if let Ok(res) = rx.try_recv() {
                self.poll_rx = None;
                match res {
                    PollResult::Text(txt) => {
                        let trimmed = txt.trim().to_string();
                        if !trimmed.is_empty() && trimmed != self.last_seen_system {
                            self.last_seen_system = trimmed.clone();
                            if self.entries.first().map(|e| e.text.as_str()) != Some(trimmed.as_str()) {
                                let (kind, tag, media_path) = classify_text_media(&trimmed);
                                let first_line: String = trimmed.lines().next().unwrap_or("Clip").chars().take(42).collect();
                                self.add_rich_entry(&first_line, tag, &trimmed, false, VaultTier::Free, kind, media_path, None);
                            }
                        }
                    }
                    PollResult::Image { path, ocr, hash } => {
                        if hash != self.last_seen_img_hash {
                            self.last_seen_img_hash = hash;
                            let title = format!("Screenshot / Image ({})", Local::now().format("%H:%M:%S"));
                            let body = ocr.clone().unwrap_or_else(|| path.clone());
                            self.add_rich_entry(&title, "Image", &body, false, VaultTier::Free, MediaKind::Image, Some(path), ocr);
                        }
                    }
                    PollResult::None => {}
                }
            } else {
                return;
            }
        }
        if !self.watch_system_clipboard {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.poll_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(poll_wayland_rich());
        });
    }

    pub fn add_entry(&mut self, title: &str, tag: &str, text: &str, pinned: bool) {
        self.add_rich_entry(title, tag, text, pinned, VaultTier::Free, MediaKind::Text, None, None);
    }

    pub fn add_rich_entry(
        &mut self,
        title: &str,
        tag: &str,
        text: &str,
        pinned: bool,
        tier: VaultTier,
        media_kind: MediaKind,
        media_path: Option<String>,
        ocr_text: Option<String>,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        let item = ClipEntry {
            id,
            title: title.to_string(),
            tag: tag.to_string(),
            text: text.to_string(),
            pinned,
            timestamp: Local::now().format("%Y-%m-%d %H:%M").to_string(),
            tier,
            media_kind,
            media_path,
            ocr_text,
        };
        self.entries.insert(0, item);
        // Never prune Frozen or PinVault entries — only cap Free entries at 120
        let mut free_count = 0usize;
        self.entries.retain(|e| {
            if e.tier != VaultTier::Free || e.pinned {
                true
            } else {
                free_count += 1;
                free_count <= 120
            }
        });
        self.save();
    }

    pub fn copy_to_system(&mut self, text: &str) {
        self.last_seen_system = text.trim().to_string();
        let owned = text.to_string();
        std::thread::spawn(move || {
            #[cfg(target_os = "linux")]
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                if let Ok(mut child) = Command::new("wl-copy")
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                {
                    if let Some(mut stdin) = child.stdin.take() {
                        use std::io::Write;
                        let _ = stdin.write_all(owned.as_bytes());
                    }
                    let _ = child.wait();
                    return;
                }
            }
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(owned);
            }
        });
    }

    pub fn remove(&mut self, id: u64) {
        // Frozen items cannot be deleted!
        if self.entries.iter().any(|e| e.id == id && e.tier == VaultTier::Frozen) {
            return;
        }
        self.entries.retain(|e| e.id != id);
        self.save();
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.pinned = !e.pinned;
            self.save();
        }
    }

    pub fn load(&mut self) {
        if let Ok(raw) = fs::read_to_string(vault_path()) {
            if let Ok(items) = serde_json::from_str::<Vec<ClipEntry>>(&raw) {
                self.next_id = items.iter().map(|e| e.id).max().unwrap_or(0) + 1;
                self.entries = items;
            }
        }
    }

    pub fn save(&self) {
        let p = vault_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(body) = serde_json::to_string_pretty(&self.entries) {
            let _ = fs::write(&p, body);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
            }
        }
    }
}
