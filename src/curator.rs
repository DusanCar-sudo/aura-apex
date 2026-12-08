use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use chrono::Local;
use reqwest::blocking::Client;

use crate::clipboard_vault::{ClipEntry, VaultTier};
use crate::optimizer::{self, OptimizerConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CuratorScope {
    Today,
    All,
}

pub struct CuratorState {
    pub scope: CuratorScope,
    pub report: String,
    pub provider_used: String,
    pub status: String,
    pub busy: bool,
    pub open: bool,
    rx: Option<Receiver<(String, String)>>,
}

impl Default for CuratorState {
    fn default() -> Self {
        let existing = load_today_report().unwrap_or_default();
        let has_existing = !existing.is_empty();
        Self {
            scope: CuratorScope::Today,
            report: existing,
            provider_used: if has_existing { "Saved today".into() } else { String::new() },
            status: if has_existing {
                "Loaded today's saved recall report.".into()
            } else {
                "Click 'Curate Recall Report' to summarize what you worked on from your Clipboard Vault.".into()
            },
            busy: false,
            open: true,
            rx: None,
        }
    }
}

pub fn curations_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".aura").join("vault-curations")
}

pub fn today_report_path() -> PathBuf {
    let day = Local::now().format("%Y-%m-%d").to_string();
    curations_dir().join(format!("{day}.md"))
}

fn load_today_report() -> Option<String> {
    fs::read_to_string(today_report_path())
        .ok()
        .filter(|s| !s.trim().is_empty())
}

fn save_today_report(body: &str) {
    let p = today_report_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(p, body);
}

fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for word in input.split_inclusive(char::is_whitespace) {
        let trimmed = word.trim();
        let looks_secret = (trimmed.starts_with("sk-") && trimmed.len() > 20)
            || (trimmed.starts_with("AIza") && trimmed.len() > 25)
            || (trimmed.starts_with("ghp_") && trimmed.len() > 20)
            || (trimmed.starts_with("xox") && trimmed.len() > 20);
        if looks_secret {
            out.push_str("[REDACTED_KEY]");
            if word.ends_with('\n') {
                out.push('\n');
            } else if word.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push_str(word);
        }
    }
    out
}

impl CuratorState {
    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        if let Ok((prov, report)) = rx.try_recv() {
            self.provider_used = prov;
            self.report = report;
            self.status = format!("Curated at {} · saved to {}", Local::now().format("%H:%M"), today_report_path().display());
            self.busy = false;
            self.open = true;
            self.rx = None;
        }
    }

    pub fn spawn_curate(
        &mut self,
        http: Client,
        cfg: OptimizerConfig,
        entries: Vec<ClipEntry>,
        local_url: Option<String>,
        local_model: Option<String>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.open = true;
        self.status = "Curating your Clipboard Vault into a daily recall report…".into();
        let scope = self.scope;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let today_prefix = Local::now().format("%Y-%m-%d").to_string();
            // Never read PIN Vault secrets into Curator reports!
            let safe_entries: Vec<ClipEntry> = entries
                .into_iter()
                .filter(|e| e.tier != VaultTier::PinVault)
                .collect();
            let filtered: Vec<ClipEntry> = match scope {
                CuratorScope::Today => {
                    let todays: Vec<ClipEntry> = safe_entries
                        .iter()
                        .filter(|e| e.timestamp.starts_with(&today_prefix) || e.timestamp.len() <= 8)
                        .cloned()
                        .collect();
                    if todays.is_empty() { safe_entries } else { todays }
                }
                CuratorScope::All => safe_entries,
            };

            if filtered.is_empty() {
                let _ = tx.send((
                    "Offline Curator".into(),
                    "No clipboard entries found to curate yet.".into(),
                ));
                return;
            }

            // Build compact redacted context (up to 45 most recent items)
            let mut digest_input = String::new();
            for (i, e) in filtered.iter().take(45).enumerate() {
                let snippet: String = redact_secrets(&e.text).chars().take(280).collect();
                digest_input.push_str(&format!(
                    "{}. [{}] ({}) {}: {}\n",
                    i + 1,
                    e.timestamp,
                    e.tag,
                    e.title,
                    snippet.replace('\n', " ")
                ));
            }

            let prompt = format!(
                "You are the AURA-APEX Vault Curator. Based ONLY on the user's Clipboard Vault entries below, \
                 write a short, comprehensive Daily Recall Report so the user can immediately remember what they worked on.\n\n\
                 Format cleanly with these 4 concise sections (no code blocks unless quoting a key command):\n\
                 1. **Overview** — 2–3 sentences summarizing the main focus of the day.\n\
                 2. **What Was Worked On** — crisp bullet list of projects, fixes, or topics.\n\
                 3. **Key Links, Paths & Commands** — important URLs, files, or snippets captured.\n\
                 4. **Open Threads / Next** — anything unfinished or worth revisiting.\n\n\
                 CLIPBOARD VAULT ENTRIES ({} items):\n{}",
                filtered.len(),
                digest_input
            );

            let llm_res = optimizer::ask_optimizer(
                &http,
                &cfg,
                &prompt,
                "Vault Curator mode — summarize clipboard activity only; do not emit hardware tuning scripts.",
                None,
                local_url.as_deref(),
                local_model.as_deref(),
            );

            let (provider, report) = match llm_res {
                Ok((prov, prose, _script)) if !prose.trim().is_empty() => (prov, prose),
                _ => ("Offline Curator".into(), build_offline_report(&filtered)),
            };

            save_today_report(&report);
            let _ = tx.send((provider, report));
        });
    }
}

fn build_offline_report(entries: &[ClipEntry]) -> String {
    let day = Local::now().format("%Y-%m-%d %H:%M").to_string();
    let mut links = Vec::new();
    let mut paths_or_cmds = Vec::new();
    let mut notes = Vec::new();

    for e in entries.iter().take(45) {
        let t = redact_secrets(e.text.trim());
        let one_line: String = t.lines().next().unwrap_or("").chars().take(110).collect();
        if t.contains("http://") || t.contains("https://") {
            links.push(format!("- [{}] {}", e.timestamp, one_line));
        } else if e.tag.eq_ignore_ascii_case("Script")
            || t.starts_with('/')
            || t.starts_with("~/")
            || t.contains("cargo ")
            || t.contains("git ")
            || t.contains("sudo ")
        {
            paths_or_cmds.push(format!("- [{}] {}", e.timestamp, one_line));
        } else {
            notes.push(format!("- [{}] {}: {}", e.timestamp, e.title, one_line));
        }
    }

    let mut out = format!(
        "AURA-APEX Daily Recall Report ({day})\nItems curated: {} (Offline mode — configure an LLM in AURA-APEX for AI synthesis)\n\n",
        entries.len()
    );
    if !links.is_empty() {
        out.push_str("KEY LINKS\n");
        for l in links.iter().take(10) {
            out.push_str(l);
            out.push('\n');
        }
        out.push('\n');
    }
    if !paths_or_cmds.is_empty() {
        out.push_str("PATHS & COMMANDS\n");
        for c in paths_or_cmds.iter().take(12) {
            out.push_str(c);
            out.push('\n');
        }
        out.push('\n');
    }
    if !notes.is_empty() {
        out.push_str("RECENT NOTES & SNIPPETS\n");
        for n in notes.iter().take(12) {
            out.push_str(n);
            out.push('\n');
        }
    }
    out
}
