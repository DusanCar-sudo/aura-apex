use std::process::Command;
use std::sync::mpsc::{self, Receiver};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Debug)]
pub struct RamTrimReport {
    pub processes_trimmed: usize,
    pub reclaimed_mb: f32,
    pub summary: String,
}

#[derive(Clone, Debug)]
pub struct StartupEntry {
    pub name: String,
    pub command: String,
    pub scope: String, // "HKCU" | "HKLM" | "User Autostart"
    pub enabled: bool,
    pub editable: bool,
}

#[derive(Clone, Debug)]
pub struct ServiceEntry {
    pub id: String,
    pub label: String,
    pub description: String,
    pub state: String, // "RUNNING" | "STOPPED" | "UNKNOWN"
}

#[derive(Clone, Debug)]
pub struct BoostSnapshot {
    pub startup: Vec<StartupEntry>,
    pub services: Vec<ServiceEntry>,
    pub power_plan: String,
}

pub enum BoostMsg {
    Snapshot(BoostSnapshot),
    TrimDone(RamTrimReport),
    ActionDone(String, BoostSnapshot),
}

pub struct BoostState {
    pub snapshot: BoostSnapshot,
    pub last_trim: Option<RamTrimReport>,
    pub status_line: String,
    pub busy: bool,
    pub trimming: bool,
    rx: Option<Receiver<BoostMsg>>,
}

impl Default for BoostState {
    fn default() -> Self {
        Self {
            snapshot: BoostSnapshot {
                startup: Vec::new(),
                services: Vec::new(),
                power_plan: "Detecting…".into(),
            },
            last_trim: None,
            status_line: "Ready — click Refresh to scan startup apps, services, and power plan.".into(),
            busy: false,
            trimming: false,
            rx: None,
        }
    }
}

impl BoostState {
    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut clear = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                BoostMsg::Snapshot(snap) => {
                    self.snapshot = snap;
                    self.busy = false;
                    self.status_line = format!(
                        "Loaded {} startup entries · {} services · Power: {}",
                        self.snapshot.startup.len(),
                        self.snapshot.services.len(),
                        self.snapshot.power_plan
                    );
                    clear = true;
                }
                BoostMsg::TrimDone(rep) => {
                    self.status_line = rep.summary.clone();
                    self.last_trim = Some(rep);
                    self.trimming = false;
                    clear = true;
                }
                BoostMsg::ActionDone(msg, snap) => {
                    self.snapshot = snap;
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
        self.status_line = "Scanning startup items, services, and power profile…".into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let snap = collect_snapshot();
            let _ = tx.send(BoostMsg::Snapshot(snap));
        });
    }

    pub fn spawn_ram_trim(&mut self) {
        if self.trimming {
            return;
        }
        self.trimming = true;
        self.status_line = "Trimming idle working sets safely (protected system processes skipped)…".into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let rep = run_ram_trim();
            let _ = tx.send(BoostMsg::TrimDone(rep));
        });
    }

    pub fn spawn_toggle_startup(&mut self, entry: StartupEntry) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status_line = format!(
            "{} startup item '{}'…",
            if entry.enabled { "Disabling" } else { "Enabling" },
            entry.name
        );
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let res = toggle_startup_entry(&entry);
            let snap = collect_snapshot();
            let msg = match res {
                Ok(m) => m,
                Err(e) => format!("Startup toggle error: {e}"),
            };
            let _ = tx.send(BoostMsg::ActionDone(msg, snap));
        });
    }

    pub fn spawn_toggle_service(&mut self, svc: ServiceEntry) {
        if self.busy {
            return;
        }
        self.busy = true;
        let stop = svc.state == "RUNNING";
        self.status_line = format!(
            "{} service '{}'…",
            if stop { "Stopping" } else { "Starting" },
            svc.id
        );
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let res = toggle_service(&svc.id, stop);
            let snap = collect_snapshot();
            let msg = match res {
                Ok(m) => m,
                Err(e) => format!("Service action failed (try Run as Administrator): {e}"),
            };
            let _ = tx.send(BoostMsg::ActionDone(msg, snap));
        });
    }

    pub fn spawn_set_power_plan(&mut self, plan: &'static str) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status_line = format!("Switching power profile to {plan}…");
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let res = set_power_plan(plan);
            let snap = collect_snapshot();
            let msg = match res {
                Ok(m) => m,
                Err(e) => format!("Power plan error: {e}"),
            };
            let _ = tx.send(BoostMsg::ActionDone(msg, snap));
        });
    }
}

fn collect_snapshot() -> BoostSnapshot {
    BoostSnapshot {
        startup: list_startup_entries(),
        services: list_services(),
        power_plan: get_power_plan(),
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
fn run_ram_trim() -> RamTrimReport {
    let script = r#"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class AuraApexMem {
    [DllImport("psapi.dll")]
    public static extern bool EmptyWorkingSet(IntPtr hProcess);
}
"@
$skip = @('System','Idle','csrss','lsass','dwm','wininit','smss','services','svchost','Registry','Memory Compression','AURA-APEX')
$before = 0L; $after = 0L; $count = 0
foreach ($p in Get-Process) {
    if ($skip -contains $p.ProcessName) { continue }
    try {
        if ($p.Handle -ne [IntPtr]::Zero) {
            $b = $p.WorkingSet64
            if ([AuraApexMem]::EmptyWorkingSet($p.Handle)) {
                $p.Refresh()
                $a = $p.WorkingSet64
                if ($b -gt $a) {
                    $before += $b
                    $after += $a
                    $count++
                }
            }
        }
    } catch {}
}
$mb = [math]::Round(($before - $after) / 1MB, 1)
Write-Output "$count|$mb"
"#;
    match run_ps(script) {
        Ok(out) => {
            let line = out.lines().last().unwrap_or("0|0");
            let mut parts = line.split('|');
            let count = parts.next().and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(0);
            let mb = parts.next().and_then(|s| s.trim().parse::<f32>().ok()).unwrap_or(0.0);
            RamTrimReport {
                processes_trimmed: count,
                reclaimed_mb: mb,
                summary: format!("Trimmed {count} user processes — reclaimed ~{mb:.1} MB working set."),
            }
        }
        Err(e) => RamTrimReport {
            processes_trimmed: 0,
            reclaimed_mb: 0.0,
            summary: format!("RAM trim failed: {e}"),
        },
    }
}

#[cfg(not(target_os = "windows"))]
fn run_ram_trim() -> RamTrimReport {
    let raw = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut cached_kb = 0u64;
    let mut reclaim_kb = 0u64;
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let key = it.next().unwrap_or("");
        let val = it.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        if key == "Cached:" {
            cached_kb = val;
        } else if key == "SReclaimable:" {
            reclaim_kb = val;
        }
    }
    let mb = (cached_kb + reclaim_kb) as f32 / 1024.0;
    RamTrimReport {
        processes_trimmed: 0,
        reclaimed_mb: mb,
        summary: format!(
            "Linux page cache & slab reclaimable: ~{mb:.0} MB (kernel manages automatically; drop manually via `sudo sh -c 'sync; echo 3 > /proc/sys/vm/drop_caches'`)."
        ),
    }
}

#[cfg(target_os = "windows")]
fn list_startup_entries() -> Vec<StartupEntry> {
    let mut entries = Vec::new();
    let script = r#"
$active = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$disabled = 'HKCU:\Software\AuraApex\DisabledRun'
$hklm = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run'
function Dump-Key($path, $scope, $enabled, $editable) {
    if (Test-Path $path) {
        $props = Get-ItemProperty -Path $path
        foreach ($p in $props.PSObject.Properties) {
            if ($p.Name -notlike 'PS*') {
                $v = ($p.Value -replace "`r|`n",' ')
                Write-Output "$scope|$enabled|$editable|$($p.Name)|$v"
            }
        }
    }
}
Dump-Key $active 'HKCU' '1' '1'
Dump-Key $disabled 'HKCU' '0' '1'
Dump-Key $hklm 'HKLM' '1' '0'
"#;
    if let Ok(out) = run_ps(script) {
        for line in out.lines() {
            let parts: Vec<&str> = line.splitn(5, '|').collect();
            if parts.len() == 5 {
                entries.push(StartupEntry {
                    scope: parts[0].to_string(),
                    enabled: parts[1] == "1",
                    editable: parts[2] == "1",
                    name: parts[3].to_string(),
                    command: parts[4].to_string(),
                });
            }
        }
    }
    entries
}

#[cfg(not(target_os = "windows"))]
fn list_startup_entries() -> Vec<StartupEntry> {
    let mut entries = Vec::new();
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let dir = std::path::PathBuf::from(home).join(".config/autostart");
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for ent in rd.flatten() {
            let path = ent.path();
            if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(txt) = std::fs::read_to_string(&path) else { continue };
            let mut name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("app").to_string();
            let mut exec = String::new();
            let mut hidden = false;
            for line in txt.lines() {
                if let Some(v) = line.strip_prefix("Name=") {
                    if name == path.file_stem().and_then(|s| s.to_str()).unwrap_or("") {
                        name = v.trim().to_string();
                    }
                } else if let Some(v) = line.strip_prefix("Exec=") {
                    exec = v.trim().to_string();
                } else if line.trim() == "Hidden=true" {
                    hidden = true;
                }
            }
            entries.push(StartupEntry {
                name,
                command: if exec.is_empty() { path.display().to_string() } else { exec },
                scope: path.display().to_string(),
                enabled: !hidden,
                editable: true,
            });
        }
    }
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    entries
}

#[cfg(target_os = "windows")]
fn toggle_startup_entry(entry: &StartupEntry) -> Result<String, String> {
    if !entry.editable {
        return Err("HKLM system startup entries are read-only for safety.".into());
    }
    let safe_name = entry.name.replace('\'', "''");
    let script = if entry.enabled {
        format!(
            "$src='HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'; \
             $dst='HKCU:\\Software\\AuraApex\\DisabledRun'; \
             if (!(Test-Path $dst)) {{ New-Item -Path $dst -Force | Out-Null }}; \
             $val=(Get-ItemProperty -Path $src -Name '{safe_name}').'{safe_name}'; \
             Set-ItemProperty -Path $dst -Name '{safe_name}' -Value $val; \
             Remove-ItemProperty -Path $src -Name '{safe_name}'"
        )
    } else {
        format!(
            "$src='HKCU:\\Software\\AuraApex\\DisabledRun'; \
             $dst='HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'; \
             $val=(Get-ItemProperty -Path $src -Name '{safe_name}').'{safe_name}'; \
             Set-ItemProperty -Path $dst -Name '{safe_name}' -Value $val; \
             Remove-ItemProperty -Path $src -Name '{safe_name}'"
        )
    };
    run_ps(&script)?;
    Ok(format!(
        "{} '{}' (reversible).",
        if entry.enabled { "Disabled" } else { "Re-enabled" },
        entry.name
    ))
}

#[cfg(not(target_os = "windows"))]
fn toggle_startup_entry(entry: &StartupEntry) -> Result<String, String> {
    let path = std::path::PathBuf::from(&entry.scope);
    let txt = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = txt
        .lines()
        .filter(|l| !l.trim().starts_with("Hidden="))
        .map(|l| l.to_string())
        .collect();
    if entry.enabled {
        lines.push("Hidden=true".into());
    }
    std::fs::write(&path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(format!(
        "{} '{}'.",
        if entry.enabled { "Disabled" } else { "Enabled" },
        entry.name
    ))
}

#[cfg(target_os = "windows")]
fn list_services() -> Vec<ServiceEntry> {
    let curated = [
        ("SysMain", "SysMain (Superfetch)", "Background RAM prefetcher; can spike disk/RAM on SSDs."),
        ("DiagTrack", "Connected User Telemetry", "Windows diagnostic telemetry & feedback collector."),
        ("WSearch", "Windows Search Indexer", "Background file indexing service."),
        ("Spooler", "Print Spooler", "Printer queue manager (safe to stop if no printer)."),
        ("MapsBroker", "Downloaded Maps Manager", "Offline map background updater."),
        ("WerSvc", "Windows Error Reporting", "Crash report uploader service."),
    ];
    curated
        .into_iter()
        .map(|(id, label, desc)| {
            let state = Command::new("sc")
                .args(["query", id])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .ok()
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout);
                    if s.contains("RUNNING") {
                        "RUNNING".to_string()
                    } else if s.contains("STOPPED") {
                        "STOPPED".to_string()
                    } else {
                        "UNKNOWN".to_string()
                    }
                })
                .unwrap_or_else(|| "UNKNOWN".to_string());
            ServiceEntry {
                id: id.into(),
                label: label.into(),
                description: desc.into(),
                state,
            }
        })
        .collect()
}

#[cfg(not(target_os = "windows"))]
fn list_services() -> Vec<ServiceEntry> {
    let curated = [
        ("bluetooth.service", "Bluetooth Stack", "BlueZ Bluetooth daemon."),
        ("cups.service", "CUPS Print Service", "Local printing spooler."),
        ("avahi-daemon.service", "Avahi mDNS", "Local network .local discovery."),
    ];
    curated
        .into_iter()
        .map(|(id, label, desc)| {
            let state = Command::new("systemctl")
                .args(["is-active", id])
                .output()
                .ok()
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if s == "active" { "RUNNING".into() } else { "STOPPED".into() }
                })
                .unwrap_or_else(|| "UNKNOWN".into());
            ServiceEntry {
                id: id.into(),
                label: label.into(),
                description: desc.into(),
                state,
            }
        })
        .collect()
}

#[cfg(target_os = "windows")]
fn toggle_service(id: &str, stop: bool) -> Result<String, String> {
    let verb = if stop { "stop" } else { "start" };
    let out = Command::new("sc")
        .args([verb, id])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(format!("Service '{id}' {} requested.", if stop { "stop" } else { "start" }))
    } else {
        let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(if msg.is_empty() { format!("sc {verb} failed") } else { msg })
    }
}

#[cfg(not(target_os = "windows"))]
fn toggle_service(id: &str, stop: bool) -> Result<String, String> {
    Err(format!(
        "Run in Terminal: `sudo systemctl {} {}`",
        if stop { "stop" } else { "start" },
        id
    ))
}

#[cfg(target_os = "windows")]
fn get_power_plan() -> String {
    Command::new("powercfg")
        .args(["/getactivescheme"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            if let (Some(a), Some(b)) = (s.find('('), s.rfind(')')) {
                if b > a {
                    return s[a + 1..b].trim().to_string();
                }
            }
            "Balanced".into()
        })
        .unwrap_or_else(|| "Unknown".into())
}

#[cfg(not(target_os = "windows"))]
fn get_power_plan() -> String {
    std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
        .map(|s| format!("Governor: {}", s.trim()))
        .unwrap_or_else(|_| "Default".into())
}

#[cfg(target_os = "windows")]
fn set_power_plan(plan: &str) -> Result<String, String> {
    let guid = match plan {
        "Balanced" => "381b4222-f694-41f0-9685-ff5bb260df2e",
        "High Performance" => "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
        "Ultimate Performance" => {
            let _ = Command::new("powercfg")
                .args(["-duplicatescheme", "e9a42b02-d5df-448d-aa00-03f14749eb61"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            "e9a42b02-d5df-448d-aa00-03f14749eb61"
        }
        _ => return Err("Unknown power plan".into()),
    };
    let out = Command::new("powercfg")
        .args(["/setactive", guid])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(format!("Activated Windows power plan: {plan}"))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(not(target_os = "windows"))]
fn set_power_plan(plan: &str) -> Result<String, String> {
    let gov = if plan == "Balanced" { "schedutil" } else { "performance" };
    Err(format!(
        "Run in Terminal: `sudo cpupower frequency-set -g {gov}`"
    ))
}
