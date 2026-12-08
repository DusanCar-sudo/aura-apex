use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

use serde::{Deserialize, Serialize};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Debug)]
pub struct MouseDevice {
    pub name: String,
    pub transport: String, // "Bluetooth" | "USB / 2.4GHz" | "HID"
    pub battery_pct: Option<u8>,
    pub status: String, // "Connected" | "Active"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerStyle {
    Default,
    Large,
    ExtraLarge,
    Inverted,
}

impl PointerStyle {
    pub const ALL: [PointerStyle; 4] = [
        PointerStyle::Default,
        PointerStyle::Large,
        PointerStyle::ExtraLarge,
        PointerStyle::Inverted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PointerStyle::Default => "Standard (24px)",
            PointerStyle::Large => "Large (36px)",
            PointerStyle::ExtraLarge => "Extra Large (48px)",
            PointerStyle::Inverted => "Studio Giant (64px)",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PointerStyle::Default => "Crisp standard pointer",
            PointerStyle::Large => "Easier to track on 1440p/4K displays",
            PointerStyle::ExtraLarge => "High-visibility studio pointer",
            PointerStyle::Inverted => "Maximum visibility (Inverted on Windows / 64px on Sway)",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    /// 1..=20 (default 10)
    pub speed: i32,
    /// Enhance Pointer Precision (acceleration — false = flat/zero-lag)
    pub enhance_precision: bool,
    /// Wheel scroll lines per notch (1..=12, default 3)
    pub scroll_lines: i32,
    /// Swap primary/secondary buttons (left-handed mode)
    pub swap_buttons: bool,
    /// Active pointer style
    pub pointer_style: PointerStyle,
}

impl Default for MouseSettings {
    fn default() -> Self {
        Self {
            speed: 10,
            enhance_precision: false,
            scroll_lines: 3,
            swap_buttons: false,
            pointer_style: PointerStyle::Default,
        }
    }
}

fn config_path() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".aura").join("aura-mouse.json")
}

fn load_saved_settings() -> Option<MouseSettings> {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn save_settings(cfg: &MouseSettings) {
    let p = config_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(body) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, body);
    }
}

#[derive(Clone, Debug)]
pub struct MouseSnapshot {
    pub devices: Vec<MouseDevice>,
    pub settings: MouseSettings,
}

pub enum MouseMsg {
    Snapshot(MouseSnapshot),
    Applied(String, MouseSnapshot),
}

pub struct MouseState {
    pub devices: Vec<MouseDevice>,
    pub settings: MouseSettings,
    pub status_line: String,
    pub busy: bool,
    rx: Option<Receiver<MouseMsg>>,
}

impl Default for MouseState {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            settings: load_saved_settings().unwrap_or_default(),
            status_line: "Ready — click Scan Mice to read Bluetooth/HID battery & pointer settings.".into(),
            busy: false,
            rx: None,
        }
    }
}

impl MouseState {
    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut clear = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                MouseMsg::Snapshot(snap) => {
                    self.devices = snap.devices;
                    self.settings = snap.settings;
                    self.busy = false;
                    let with_batt = self.devices.iter().filter(|d| d.battery_pct.is_some()).count();
                    self.status_line = format!(
                        "Detected {} pointer device(s) · {} with live battery telemetry.",
                        self.devices.len(),
                        with_batt
                    );
                    clear = true;
                }
                MouseMsg::Applied(msg, snap) => {
                    self.devices = snap.devices;
                    self.settings = snap.settings;
                    self.status_line = msg;
                    self.busy = false;
                    clear = true;
                }
            }
        }
        if clear {
            self.rx = None;
        }
    }

    pub fn spawn_refresh(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status_line = "Scanning Bluetooth & HID mice for battery telemetry…".into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let snap = collect_snapshot();
            let _ = tx.send(MouseMsg::Snapshot(snap));
        });
    }

    pub fn spawn_apply(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status_line = "Applying mouse speed, flat accel, scroll & cursor size…".into();
        let cfg = self.settings.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            save_settings(&cfg);
            let res = apply_settings(&cfg);
            let snap = MouseSnapshot {
                devices: detect_mice(),
                settings: cfg,
            };
            let msg = match res {
                Ok(m) => m,
                Err(e) => format!("Apply error: {e}"),
            };
            let _ = tx.send(MouseMsg::Applied(msg, snap));
        });
    }
}

fn collect_snapshot() -> MouseSnapshot {
    MouseSnapshot {
        devices: detect_mice(),
        settings: read_settings(),
    }
}

#[cfg(target_os = "windows")]
fn run_ps(script: &str) -> Result<String, String> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Err(stderr)
    } else {
        Err(format!("PowerShell exited with {}", out.status))
    }
}

#[cfg(target_os = "windows")]
fn detect_mice() -> Vec<MouseDevice> {
    let script = r#"
$seen = @{}
try {
    $btDevs = Get-PnpDevice -Class Bluetooth -Status OK -ErrorAction SilentlyContinue
    foreach ($d in $btDevs) {
        $prop = Get-PnpDeviceProperty -InstanceId $d.InstanceId -KeyName '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2' -ErrorAction SilentlyContinue
        if ($prop -and $null -ne $prop.Data) {
            $name = $d.FriendlyName
            if (-not $name) { $name = 'Bluetooth Device' }
            $batt = [int]$prop.Data
            $seen[$name] = $true
            Write-Output "Bluetooth|$batt|Connected|$name"
        }
    }
} catch {}
try {
    $mice = Get-PnpDevice -Class Mouse -Status OK -ErrorAction SilentlyContinue
    foreach ($m in $mice) {
        $name = $m.FriendlyName
        if (-not $name) { $name = 'HID Mouse' }
        if ($seen.ContainsKey($name)) { continue }
        $transport = if ($m.InstanceId -like 'BTH*' -or $m.InstanceId -like '*BTHENUM*') { 'Bluetooth' } else { 'USB / 2.4GHz' }
        $batt = ''
        try {
            $prop = Get-PnpDeviceProperty -InstanceId $m.InstanceId -KeyName '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2' -ErrorAction SilentlyContinue
            if ($prop -and $null -ne $prop.Data) { $batt = [int]$prop.Data }
        } catch {}
        $st = if ($batt -ne '') { 'Connected' } else { 'Active (2.4GHz dongle may not expose battery)' }
        Write-Output "$transport|$batt|$st|$name"
    }
} catch {}
"#;
    let mut out = Vec::new();
    if let Ok(txt) = run_ps(script) {
        for line in txt.lines() {
            let parts: Vec<&str> = line.splitn(4, '|').collect();
            if parts.len() == 4 {
                out.push(MouseDevice {
                    transport: parts[0].to_string(),
                    battery_pct: parts[1].trim().parse::<u8>().ok(),
                    status: parts[2].to_string(),
                    name: parts[3].to_string(),
                });
            }
        }
    }
    out
}

#[cfg(not(target_os = "windows"))]
fn detect_mice() -> Vec<MouseDevice> {
    let mut out: Vec<MouseDevice> = Vec::new();

    // 1. Bluetooth connected devices via bluetoothctl (catches Xiaomi Mi Mouse3C & BLE mice!)
    if let Ok(o) = Command::new("bluetoothctl").args(["devices", "Connected"]).output() {
        let txt = String::from_utf8_lossy(&o.stdout);
        for line in txt.lines() {
            // Format: "Device D2:02:66:6B:8C:1E Mi Mouse3C"
            let mut parts = line.splitn(3, ' ');
            let _dev = parts.next();
            let Some(mac) = parts.next() else { continue };
            let name = parts.next().unwrap_or("Bluetooth Device").trim().to_string();
            let lower = name.to_lowercase();
            let looks_like_mouse = lower.contains("mouse")
                || lower.contains("trackpad")
                || lower.contains("mx master")
                || lower.contains("mx anywhere")
                || lower.contains("logi")
                || lower.contains("xiaomi")
                || lower.contains("mi ");

            if let Ok(info) = Command::new("bluetoothctl").args(["info", mac]).output() {
                let itxt = String::from_utf8_lossy(&info.stdout);
                let is_hid_mouse = looks_like_mouse || itxt.to_lowercase().contains("icon: input-mouse");
                if !is_hid_mouse {
                    continue;
                }
                let mut batt: Option<u8> = None;
                for iline in itxt.lines() {
                    let t = iline.trim();
                    // "Battery Percentage: 0x64 (100)"
                    if t.starts_with("Battery Percentage:") {
                        if let (Some(a), Some(b)) = (t.find('('), t.rfind(')')) {
                            if b > a {
                                batt = t[a + 1..b].trim().parse::<u8>().ok();
                            }
                        }
                    }
                }
                out.push(MouseDevice {
                    name,
                    transport: "Bluetooth LE".into(),
                    battery_pct: batt,
                    status: if batt.is_some() {
                        "Connected · Live Battery".into()
                    } else {
                        "Connected".into()
                    },
                });
            }
        }
    }

    // 2. Active Sway pointer devices (catches USB / 2.4GHz mice like SINOWEALTH Game Mouse)
    if let Ok(o) = Command::new("swaymsg").args(["-t", "get_inputs"]).output() {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
            if let Some(arr) = val.as_array() {
                for item in arr {
                    if item.get("type").and_then(|v| v.as_str()) != Some("pointer") {
                        continue;
                    }
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let lower = name.to_lowercase();
                    if name.is_empty()
                        || lower.contains("virtual")
                        || lower.contains("ydotool")
                        || lower.contains("keyd")
                    {
                        continue;
                    }
                    // Skip if already listed from Bluetooth (e.g., "Mi Mouse3C" vs "Mi Mouse3C Mouse")
                    let already = out.iter().any(|d| {
                        let dl = d.name.to_lowercase();
                        lower.contains(&dl) || dl.contains(&lower)
                    });
                    if already {
                        continue;
                    }
                    out.push(MouseDevice {
                        name: name.to_string(),
                        transport: "USB / 2.4GHz".into(),
                        battery_pct: None,
                        status: "Active in Sway (dongle does not report battery)".into(),
                    });
                }
            }
        }
    }

    out
}

#[cfg(target_os = "windows")]
fn read_settings() -> MouseSettings {
    if let Some(saved) = load_saved_settings() {
        return saved;
    }
    let script = r#"
$m = Get-ItemProperty 'HKCU:\Control Panel\Mouse' -ErrorAction SilentlyContinue
$d = Get-ItemProperty 'HKCU:\Control Panel\Desktop' -ErrorAction SilentlyContinue
$c = Get-ItemProperty 'HKCU:\Control Panel\Cursors' -ErrorAction SilentlyContinue
$spd = if ($m.MouseSensitivity) { [int]$m.MouseSensitivity } else { 10 }
$acc = if ($m.MouseSpeed -eq '1') { 1 } else { 0 }
$swp = if ($m.SwapMouseButtons -eq '1') { 1 } else { 0 }
$scr = if ($d.WheelScrollLines) { [int]$d.WheelScrollLines } else { 3 }
$csz = if ($c.CursorBaseSize) { [int]$c.CursorBaseSize } else { 32 }
$inv = if ($c.'(default)' -like '*Inverted*') { 1 } else { 0 }
Write-Output "$spd|$acc|$scr|$swp|$csz|$inv"
"#;
    if let Ok(out) = run_ps(script) {
        let parts: Vec<&str> = out.lines().last().unwrap_or("").split('|').collect();
        if parts.len() == 6 {
            let speed = parts[0].trim().parse::<i32>().unwrap_or(10).clamp(1, 20);
            let enhance_precision = parts[1].trim() == "1";
            let scroll_lines = parts[2].trim().parse::<i32>().unwrap_or(3).clamp(1, 12);
            let swap_buttons = parts[3].trim() == "1";
            let csz = parts[4].trim().parse::<i32>().unwrap_or(32);
            let inv = parts[5].trim() == "1";
            let pointer_style = if inv {
                PointerStyle::Inverted
            } else if csz >= 60 {
                PointerStyle::ExtraLarge
            } else if csz >= 44 {
                PointerStyle::Large
            } else {
                PointerStyle::Default
            };
            return MouseSettings {
                speed,
                enhance_precision,
                scroll_lines,
                swap_buttons,
                pointer_style,
            };
        }
    }
    MouseSettings::default()
}

#[cfg(not(target_os = "windows"))]
fn read_settings() -> MouseSettings {
    load_saved_settings().unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn apply_settings(cfg: &MouseSettings) -> Result<String, String> {
    let spd = cfg.speed.clamp(1, 20);
    let acc = if cfg.enhance_precision { 1 } else { 0 };
    let swp = if cfg.swap_buttons { 1 } else { 0 };
    let scr = cfg.scroll_lines.clamp(1, 12);
    let (base_size, scheme_name) = match cfg.pointer_style {
        PointerStyle::Default => (32, "Windows Default"),
        PointerStyle::Large => (48, "Windows Default (large)"),
        PointerStyle::ExtraLarge => (64, "Windows Default (extra large)"),
        PointerStyle::Inverted => (48, "Windows Inverted (large)"),
    };

    let script = format!(
        r#"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class AuraMouseApi {{
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, IntPtr pvParam, uint fWinIni);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool SwapMouseButton(bool fSwap);
}}
"@
Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseSensitivity' -Value '{spd}'
Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseSpeed' -Value '{acc}'
Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'SwapMouseButtons' -Value '{swp}'
Set-ItemProperty -Path 'HKCU:\Control Panel\Desktop' -Name 'WheelScrollLines' -Value '{scr}'
Set-ItemProperty -Path 'HKCU:\Control Panel\Cursors' -Name 'CursorBaseSize' -Value {base_size} -Type DWord
Set-ItemProperty -Path 'HKCU:\Control Panel\Cursors' -Name '(default)' -Value '{scheme_name}'
[AuraMouseApi]::SystemParametersInfo(0x0071, 0, [IntPtr]{spd}, 3) | Out-Null
[AuraMouseApi]::SystemParametersInfo(0x0069, {scr}, [IntPtr]::Zero, 3) | Out-Null
[AuraMouseApi]::SwapMouseButton($({swp} -eq 1)) | Out-Null
[AuraMouseApi]::SystemParametersInfo(0x0057, 0, [IntPtr]::Zero, 3) | Out-Null
"#
    );
    run_ps(&script)?;
    Ok(format!(
        "Applied: Speed {spd}/20 · Scroll {scr} lines · Pointer: {} · Accel: {}",
        cfg.pointer_style.label(),
        if cfg.enhance_precision { "On" } else { "Flat (Off)" }
    ))
}

#[cfg(not(target_os = "windows"))]
fn apply_settings(cfg: &MouseSettings) -> Result<String, String> {
    // Live Sway / libinput apply!
    let accel = ((cfg.speed.clamp(1, 20) - 10) as f32 / 10.0).clamp(-0.9, 1.0);
    let profile = if cfg.enhance_precision { "adaptive" } else { "flat" };
    let scroll = (cfg.scroll_lines.clamp(1, 12) as f32 / 3.0).clamp(0.3, 4.0);
    let left_handed = if cfg.swap_buttons { "enabled" } else { "disabled" };
    let cursor_px = match cfg.pointer_style {
        PointerStyle::Default => 24,
        PointerStyle::Large => 36,
        PointerStyle::ExtraLarge => 48,
        PointerStyle::Inverted => 64,
    };

    let cmds = [
        format!("input type:pointer pointer_accel {accel:.2}"),
        format!("input type:pointer accel_profile {profile}"),
        format!("input type:pointer scroll_factor {scroll:.2}"),
        format!("input type:pointer left_handed {left_handed}"),
        format!("seat seat0 xcursor_theme default {cursor_px}"),
    ];
    for c in &cmds {
        let out = Command::new("swaymsg")
            .arg(c)
            .output()
            .map_err(|e| format!("swaymsg failed: {e}"))?;
        if !out.status.success() {
            return Err(format!("swaymsg `{c}` failed"));
        }
    }
    Ok(format!(
        "Applied live to Sway: Speed {}/20 (accel {accel:+.2}, {profile}) · Scroll {scroll:.1}x · Cursor {cursor_px}px",
        cfg.speed
    ))
}

/// Shared Aura Mouse UI panel — used both inside AURA-APEX and in the standalone AURA-MOUSE app.
pub fn show_mouse_ui(ui: &mut eframe::egui::Ui, state: &mut MouseState) {
    use eframe::egui;
    let p = crate::theme::palette();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // 1. Connected Mice & Live Battery Card
        crate::theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                crate::theme::section_eyebrow(ui, "WIRELESS BATTERY & CONNECTED POINTERS");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lbl = if state.busy { "Scanning…" } else { "Scan Mice" };
                    if ui.add_enabled(!state.busy, crate::theme::btn_teal(lbl)).clicked() {
                        state.spawn_refresh();
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(egui::RichText::new(&state.status_line).size(11.0).color(p.text_sec));
            ui.add_space(8.0);

            if state.devices.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "No wireless mice detected yet — click 'Scan Mice' above.",
                    )
                    .size(11.5)
                    .color(p.dim),
                );
            } else {
                for dev in &state.devices {
                    ui.horizontal(|ui| {
                        let (batt_txt, batt_col) = match dev.battery_pct {
                            Some(pct) if pct >= 50 => (format!("{pct}%"), p.teal),
                            Some(pct) if pct >= 20 => (format!("{pct}%"), p.gold),
                            Some(pct) => (format!("{pct}% LOW"), p.coral),
                            None => ("USB".into(), p.dim),
                        };
                        crate::theme::pill_badge(ui, &batt_txt, batt_col);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&dev.name).size(12.5).strong().color(p.text));
                            ui.label(
                                egui::RichText::new(format!("{} · {}", dev.transport, dev.status))
                                    .size(10.5)
                                    .color(p.text_sec),
                            );
                        });
                    });
                    if let Some(pct) = dev.battery_pct {
                        ui.add_space(4.0);
                        let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
                        let bar = egui::ProgressBar::new(frac)
                            .desired_height(6.0)
                            .fill(if pct >= 50 { p.teal } else if pct >= 20 { p.gold } else { p.coral });
                        ui.add(bar);
                    }
                    ui.add_space(8.0);
                }
            }
        });

        ui.add_space(12.0);

        // 2. Speed, Scroll & Customizations Card
        crate::theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            crate::theme::section_eyebrow(ui, "SPEED, PRECISION & CUSTOMIZATIONS");
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Pointer Speed (1–20):").size(12.0).strong().color(p.text));
                ui.add(egui::Slider::new(&mut state.settings.speed, 1..=20));
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Wheel Scroll Speed:").size(12.0).strong().color(p.text));
                ui.add(egui::Slider::new(&mut state.settings.scroll_lines, 1..=12));
            });
            ui.add_space(8.0);

            ui.checkbox(
                &mut state.settings.enhance_precision,
                "Pointer Acceleration (Uncheck for Flat / Zero-Lag 1:1 tracking)",
            );
            ui.checkbox(
                &mut state.settings.swap_buttons,
                "Swap Primary / Secondary Buttons (left-handed mode)",
            );
        });

        ui.add_space(12.0);

        // 3. Pointer Types & Styles Card
        crate::theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            crate::theme::section_eyebrow(ui, "POINTER SIZE & STYLE");
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                for style in PointerStyle::ALL {
                    let active = state.settings.pointer_style == style;
                    let btn = if active {
                        crate::theme::btn_teal(style.label())
                    } else {
                        crate::theme::btn_secondary(style.label())
                    };
                    if ui.add(btn).on_hover_text(style.description()).clicked() {
                        state.settings.pointer_style = style;
                    }
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!state.busy, crate::theme::btn_primary("Apply Mouse Settings"))
                    .clicked()
                {
                    state.spawn_apply();
                }
                if ui
                    .add_enabled(!state.busy, crate::theme::btn_secondary("Reset Defaults"))
                    .clicked()
                {
                    state.settings = MouseSettings::default();
                    state.spawn_apply();
                }
            });
        });
    });
}
