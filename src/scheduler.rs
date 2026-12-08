use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;

use chrono::Local;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

use crate::bench::{self, AuditMsg};
use crate::cleaner::{self, CleanTier};
use crate::clipboard_vault::ClipboardVault;
use crate::optimizer::{self, OptimizerConfig};
use crate::telemetry::TelemetryCollector;
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cadence {
    Every6Hours,
    Every12Hours,
    Daily,
    Weekly,
}

impl Default for Cadence {
    fn default() -> Self {
        Cadence::Daily
    }
}

impl Cadence {
    pub const ALL: [Cadence; 4] = [
        Cadence::Every6Hours,
        Cadence::Every12Hours,
        Cadence::Daily,
        Cadence::Weekly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Cadence::Every6Hours => "Every 6 hours",
            Cadence::Every12Hours => "Every 12 hours",
            Cadence::Daily => "Daily (03:00 / 09:00)",
            Cadence::Weekly => "Weekly",
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn systemd_on_calendar(self, is_agent: bool) -> &'static str {
        match (self, is_agent) {
            (Cadence::Every6Hours, _) => "*-*-* 00/6:00:00",
            (Cadence::Every12Hours, _) => "*-*-* 00/12:00:00",
            (Cadence::Daily, false) => "*-*-* 03:00:00",
            (Cadence::Daily, true) => "*-*-* 09:00:00",
            (Cadence::Weekly, false) => "Sun *-*-* 03:00:00",
            (Cadence::Weekly, true) => "Mon *-*-* 09:00:00",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ScheduleConfig {
    pub safe_clean_enabled: bool,
    pub safe_clean_cadence: Cadence,
    pub agent_enabled: bool,
    pub agent_cadence: Cadence,
    pub agent_goal: String,
    pub agent_auto_pin: bool,
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        Self {
            safe_clean_enabled: false,
            safe_clean_cadence: Cadence::Daily,
            agent_enabled: false,
            agent_cadence: Cadence::Daily,
            agent_goal: "Audit measured weak points (thermals, RAM/swap, storage headroom, CPU governor, failed services) and produce a safe, reversible maintenance script.".into(),
            agent_auto_pin: true,
        }
    }
}

fn aura_dir() -> PathBuf {
    let home = PathBuf::from(
        std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into()),
    );
    home.join(".aura")
}

impl ScheduleConfig {
    pub fn path() -> PathBuf {
        aura_dir().join("aura-cleaner-schedules.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&p, body).map_err(|e| e.to_string())
    }
}

pub fn log_path() -> PathBuf {
    aura_dir().join("aura-cleaner-schedule.log")
}

pub fn latest_agent_report_path() -> PathBuf {
    aura_dir().join("aura-cleaner-agent-reports").join("latest.md")
}

pub fn append_log(entry: &str) {
    let p = log_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "[{ts}] {entry}");
    }
}

pub fn read_recent_logs(max_lines: usize) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(log_path()) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = raw.lines().map(|s| s.to_string()).collect();
    lines.reverse();
    lines.truncate(max_lines);
    lines
}

pub fn read_latest_agent_report() -> Option<String> {
    fs::read_to_string(latest_agent_report_path()).ok().filter(|s| !s.trim().is_empty())
}

#[derive(Clone, Debug, Default)]
pub struct TimerStatus {
    pub safe_active: bool,
    pub safe_next: String,
    pub agent_active: bool,
    pub agent_next: String,
}

pub fn query_timer_status() -> TimerStatus {
    #[cfg(not(target_os = "windows"))]
    {
        let (safe_active, safe_next) = query_systemd_timer("aura-cleaner-safe.timer");
        let (agent_active, agent_next) = query_systemd_timer("aura-cleaner-agent.timer");
        TimerStatus {
            safe_active,
            safe_next,
            agent_active,
            agent_next,
        }
    }
    #[cfg(target_os = "windows")]
    {
        let (safe_active, safe_next) = query_windows_task("AuraCleanerSafeSweep");
        let (agent_active, agent_next) = query_windows_task("AuraCleanerAgentAudit");
        TimerStatus {
            safe_active,
            safe_next,
            agent_active,
            agent_next,
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn query_systemd_timer(unit: &str) -> (bool, String) {
    let active = Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "active")
        .unwrap_or(false);
    if !active {
        return (false, "Not scheduled".into());
    }
    let next = Command::new("systemctl")
        .args(["--user", "show", unit, "-p", "NextElapseUSecRealtime", "--value"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Scheduled".into());
    (true, next)
}

#[cfg(target_os = "windows")]
fn query_windows_task(name: &str) -> (bool, String) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let out = Command::new("schtasks")
        .args(["/Query", "/TN", name, "/FO", "LIST"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    if let Ok(o) = out {
        if o.status.success() {
            let txt = String::from_utf8_lossy(&o.stdout);
            for line in txt.lines() {
                if line.to_lowercase().contains("next run time") {
                    return (true, line.split_once(':').map(|(_, v)| v.trim().to_string()).unwrap_or_else(|| "Scheduled".into()));
                }
            }
            return (true, "Scheduled".into());
        }
    }
    (false, "Not scheduled".into())
}

/// Install or disable OS-level schedules for both the low-level safe cleaner and the scheduled agent.
pub fn apply_schedules(cfg: &ScheduleConfig) -> Result<String, String> {
    cfg.save()?;
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate executable: {e}"))?;
    let exe_str = exe.display().to_string();

    #[cfg(not(target_os = "windows"))]
    {
        let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."));
        let unit_dir = home.join(".config/systemd/user");
        fs::create_dir_all(&unit_dir).map_err(|e| e.to_string())?;

        // 1. Safe Cleaner Timer
        let safe_svc = unit_dir.join("aura-cleaner-safe.service");
        let safe_tmr = unit_dir.join("aura-cleaner-safe.timer");
        if cfg.safe_clean_enabled {
            let svc = format!(
                "[Unit]\nDescription=AURA-APEX Low-Level Safe Sweep\n\n\
                 [Service]\nType=oneshot\nExecStart=\"{exe_str}\" --run-safe-clean\nNice=15\nIOSchedulingClass=idle\n"
            );
            let tmr = format!(
                "[Unit]\nDescription=Schedule AURA-APEX Low-Level Safe Sweep\n\n\
                 [Timer]\nOnCalendar={}\nPersistent=true\nRandomizedDelaySec=120\n\n\
                 [Install]\nWantedBy=timers.target\n",
                cfg.safe_clean_cadence.systemd_on_calendar(false)
            );
            fs::write(&safe_svc, svc).map_err(|e| e.to_string())?;
            fs::write(&safe_tmr, tmr).map_err(|e| e.to_string())?;
        }

        // 2. Scheduled AI Health Agent Timer
        let ag_svc = unit_dir.join("aura-cleaner-agent.service");
        let ag_tmr = unit_dir.join("aura-cleaner-agent.timer");
        if cfg.agent_enabled {
            let svc = format!(
                "[Unit]\nDescription=AURA-APEX Scheduled AI Weak-Point Agent\nAfter=network-online.target\n\n\
                 [Service]\nType=oneshot\nExecStart=\"{exe_str}\" --run-agent-audit\nNice=10\n"
            );
            let tmr = format!(
                "[Unit]\nDescription=Schedule AURA-APEX AI Health Agent\n\n\
                 [Timer]\nOnCalendar={}\nPersistent=true\nRandomizedDelaySec=180\n\n\
                 [Install]\nWantedBy=timers.target\n",
                cfg.agent_cadence.systemd_on_calendar(true)
            );
            fs::write(&ag_svc, svc).map_err(|e| e.to_string())?;
            fs::write(&ag_tmr, tmr).map_err(|e| e.to_string())?;
        }

        let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
        if cfg.safe_clean_enabled {
            let _ = Command::new("systemctl")
                .args(["--user", "enable", "--now", "aura-cleaner-safe.timer"])
                .status();
        } else {
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "--now", "aura-cleaner-safe.timer"])
                .status();
        }
        if cfg.agent_enabled {
            let _ = Command::new("systemctl")
                .args(["--user", "enable", "--now", "aura-cleaner-agent.timer"])
                .status();
        } else {
            let _ = Command::new("systemctl")
                .args(["--user", "disable", "--now", "aura-cleaner-agent.timer"])
                .status();
        }
        Ok("Updated systemd user timers.".into())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let apply_win = |name: &str, enabled: bool, cadence: Cadence, flag: &str, st: &str| {
            if !enabled {
                let _ = Command::new("schtasks")
                    .args(["/Delete", "/F", "/TN", name])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
                return;
            }
            let (sc, mo) = match cadence {
                Cadence::Every6Hours => ("HOURLY", "6"),
                Cadence::Every12Hours => ("HOURLY", "12"),
                Cadence::Daily => ("DAILY", "1"),
                Cadence::Weekly => ("WEEKLY", "1"),
            };
            let tr = format!("\"{exe_str}\" {flag}");
            let _ = Command::new("schtasks")
                .args(["/Create", "/F", "/TN", name, "/SC", sc, "/MO", mo, "/ST", st, "/TR", &tr])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        };
        apply_win("AuraCleanerSafeSweep", cfg.safe_clean_enabled, cfg.safe_clean_cadence, "--run-safe-clean", "03:00");
        apply_win("AuraCleanerAgentAudit", cfg.agent_enabled, cfg.agent_cadence, "--run-agent-audit", "09:00");
        Ok("Updated Windows Task Scheduler entries.".into())
    }
}

/// Low-level safe cleaner: strictly touches ONLY `CleanTier::Safe` targets (caches, temp, thumbnails, crash dumps).
/// Never removes Nuclear build caches, Aggressive package caches, or symlink-backed dirs.
pub fn run_safe_clean_now() -> Result<String, String> {
    let targets = cleaner::scan_targets();
    let safe_targets: Vec<_> = targets
        .into_iter()
        .filter(|t| t.tier == CleanTier::Safe && t.bytes > 0)
        .collect();
    let mut reclaimed: u64 = 0;
    let mut cleaned_count: usize = 0;
    let mut skipped: usize = 0;
    for t in &safe_targets {
        match cleaner::execute_clean(t) {
            Ok(b) => {
                reclaimed = reclaimed.saturating_add(b);
                cleaned_count += 1;
            }
            Err(_) => {
                skipped += 1;
            }
        }
    }
    let summary = format!(
        "SAFE CLEAN: reclaimed {} across {} safe target(s) ({} skipped)",
        theme::fmt_bytes(reclaimed),
        cleaned_count,
        skipped
    );
    append_log(&summary);
    notify_desktop("AURA-APEX — Safe Sweep", &summary);
    Ok(summary)
}

/// Headless AI Health Agent: runs full 5-subsystem weak-point audit, invokes configured Optimizer LLM,
/// saves report to ~/.aura/aura-cleaner-agent-reports/latest.md, and optionally pins the script to Clipboard Vault.
pub fn run_agent_audit_now(goal_override: Option<&str>, auto_pin: bool) -> Result<String, String> {
    let http = Client::builder().build().unwrap_or_default();
    let cfg = OptimizerConfig::load();
    let sched = ScheduleConfig::load();
    let goal = goal_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(sched.agent_goal.as_str());

    let mut telemetry = TelemetryCollector::default();
    std::thread::sleep(std::time::Duration::from_millis(250));
    telemetry.sample();
    let live_summary = telemetry.diagnostic_summary();

    let (tx, rx) = mpsc::channel();
    let snap = telemetry.latest.clone();
    let http_bench = http.clone();
    std::thread::spawn(move || {
        bench::run_full_audit(http_bench, snap, tx);
    });

    let mut report = None;
    for msg in rx {
        if let AuditMsg::Done(r) = msg {
            report = Some(r);
            break;
        }
    }
    let report = report.ok_or_else(|| "System audit did not complete.".to_string())?;
    let brief = report.to_agent_brief();

    let local_base = if report.llm_online {
        Some(telemetry.inference.base_url.as_str())
    } else {
        None
    };
    let local_model = telemetry.inference.loaded_models.first().map(|s| s.as_str());

    let (backend, text, script) = optimizer::ask_optimizer(
        &http,
        &cfg,
        goal,
        &live_summary,
        Some(&brief),
        local_base,
        local_model,
    )?;

    let reports_dir = aura_dir().join("aura-cleaner-agent-reports");
    let _ = fs::create_dir_all(&reports_dir);
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
    let slug = Local::now().format("%Y%m%d-%H%M%S");
    let script_md = match &script {
        Some(sc) => {
            let lang = if cfg!(target_os = "windows") { "powershell" } else { "bash" };
            format!("\n\n```{lang}\n{sc}\n```\n")
        }
        None => String::new(),
    };
    let md = format!(
        "# Aura Scheduled Health Agent Report\n\
         - Timestamp: {ts}\n\
         - Overall Score: {}/100 ({} weak point(s))\n\
         - Provider: {backend}\n\
         - Mission: {goal}\n\n\
         ## Measured Weak-Point Dossier\n\
         ```\n{brief}\n```\n\n\
         ## Agent Analysis & Script\n\
         {text}{script_md}",
        report.overall_score,
        report.issue_count(),
    );
    let _ = fs::write(reports_dir.join("latest.md"), &md);
    let _ = fs::write(reports_dir.join(format!("audit-{slug}.md")), &md);

    if auto_pin {
        if let Some(ref sc) = script {
            let mut vault = ClipboardVault::default();
            vault.add_entry(
                &format!("Scheduled Agent ({}/100)", report.overall_score),
                "Agent",
                sc,
                true,
            );
        }
    }

    let summary = format!(
        "AGENT AUDIT: score {}/100, {} weak point(s) via {}",
        report.overall_score,
        report.issue_count(),
        backend
    );
    append_log(&summary);
    notify_desktop("AURA-APEX — Scheduled Agent", &summary);
    Ok(summary)
}

fn notify_desktop(title: &str, body: &str) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("notify-send")
            .args(["-a", "AURA-APEX", title, body])
            .status();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (title, body);
    }
}
