use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use chrono::Local;

pub enum TermEvent {
    Line(String),
    Done(i32),
}

pub struct TerminalPane {
    pub open: bool,
    pub cwd: PathBuf,
    pub input: String,
    pub output: String,
    pub running: bool,
    pub last_exit: Option<i32>,
    rx: Option<Receiver<TermEvent>>,
    kill_pid: Arc<Mutex<Option<u32>>>,
}

impl Default for TerminalPane {
    fn default() -> Self {
        let cwd = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let shell_name = if cfg!(target_os = "windows") {
            "PowerShell"
        } else {
            "bash"
        };
        Self {
            open: false,
            cwd,
            input: String::new(),
            output: format!(
                "Aura Integrated Terminal ({shell_name}) — paste any script below or click 'Send to Terminal' on an Optimizer script, then click Run.\n"
            ),
            running: false,
            last_exit: None,
            rx: None,
            kill_pid: Arc::new(Mutex::new(None)),
        }
    }
}

fn strip_markdown_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }
    let mut lines: Vec<&str> = trimmed.lines().collect();
    if lines.first().is_some_and(|l| l.trim_start().starts_with("```")) {
        lines.remove(0);
    }
    if lines.last().is_some_and(|l| l.trim() == "```") {
        lines.pop();
    }
    lines.join("\n").trim().to_string()
}

impl TerminalPane {
    pub fn load_script(&mut self, script: &str) {
        self.open = true;
        self.input = strip_markdown_fences(script);
    }

    pub fn clear_output(&mut self) {
        self.output.clear();
        self.last_exit = None;
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut finished = false;
        loop {
            match rx.try_recv() {
                Ok(TermEvent::Line(line)) => {
                    self.output.push_str(&line);
                    self.output.push('\n');
                    // Cap buffer to ~120 KB so UI stays razor fast
                    if self.output.len() > 120_000 {
                        let cut = self.output.len() - 90_000;
                        if let Some(nl) = self.output[cut..].find('\n') {
                            self.output.drain(..cut + nl + 1);
                        }
                    }
                }
                Ok(TermEvent::Done(code)) => {
                    self.running = false;
                    self.last_exit = Some(code);
                    self.output.push_str(&format!("[exit {code}]\n"));
                    if let Ok(mut g) = self.kill_pid.lock() {
                        *g = None;
                    }
                    finished = true;
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.running = false;
                    if let Ok(mut g) = self.kill_pid.lock() {
                        *g = None;
                    }
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.rx = None;
        }
    }

    pub fn stop_running(&mut self) {
        let pid = self.kill_pid.lock().ok().and_then(|g| *g);
        if let Some(pid) = pid {
            #[cfg(not(target_os = "windows"))]
            {
                let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status();
            }
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            }
            self.output.push_str("[sent stop signal]\n");
        }
    }

    pub fn run_current(&mut self) {
        let script = strip_markdown_fences(&self.input);
        if script.is_empty() || self.running {
            return;
        }
        // Keep the input box clean if the user pasted markdown fences
        if script != self.input.trim() {
            self.input = script.clone();
        }

        // Fast built-in `cd <dir>` handling for single-line navigation
        if !script.contains('\n') {
            if let Some(rest) = script.strip_prefix("cd ") {
                let target = rest.trim().trim_matches('"').trim_matches('\'');
                let next = if target == "~" {
                    std::env::var("HOME")
                        .or_else(|_| std::env::var("USERPROFILE"))
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| self.cwd.clone())
                } else {
                    let p = PathBuf::from(target);
                    if p.is_absolute() { p } else { self.cwd.join(p) }
                };
                if next.is_dir() {
                    self.cwd = next.canonicalize().unwrap_or(next);
                    self.output.push_str(&format!("$ {script}\n-> {}\n", self.cwd.display()));
                    self.input.clear();
                    return;
                } else {
                    self.output.push_str(&format!("$ {script}\ncd: no such directory: {target}\n"));
                    return;
                }
            }
        }

        let ts = Local::now().format("%H:%M:%S");
        let first_line = script.lines().next().unwrap_or("");
        let multi_tag = if script.lines().count() > 1 {
            format!(" (+{} lines)", script.lines().count() - 1)
        } else {
            String::new()
        };
        self.output.push_str(&format!(
            "\n[{ts} {}] $ {first_line}{multi_tag}\n",
            self.cwd.display()
        ));

        self.running = true;
        self.last_exit = None;
        let cwd = self.cwd.clone();
        let kill_slot = Arc::clone(&self.kill_pid);
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let spawn_res = {
                #[cfg(not(target_os = "windows"))]
                {
                    Command::new("bash")
                        .args(["-c", &script])
                        .current_dir(&cwd)
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .spawn()
                }
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x08000000;
                    Command::new("powershell")
                        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script])
                        .current_dir(&cwd)
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped())
                        .creation_flags(CREATE_NO_WINDOW)
                        .spawn()
                }
            };

            let mut child = match spawn_res {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(TermEvent::Line(format!("Failed to launch shell: {e}")));
                    let _ = tx.send(TermEvent::Done(-1));
                    return;
                }
            };

            if let Ok(mut g) = kill_slot.lock() {
                *g = Some(child.id());
            }

            let tx_out = tx.clone();
            let out_handle = child.stdout.take().map(|stdout| {
                std::thread::spawn(move || {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        let _ = tx_out.send(TermEvent::Line(line));
                    }
                })
            });

            let tx_err = tx.clone();
            let err_handle = child.stderr.take().map(|stderr| {
                std::thread::spawn(move || {
                    let reader = BufReader::new(stderr);
                    for line in reader.lines().map_while(Result::ok) {
                        let _ = tx_err.send(TermEvent::Line(line));
                    }
                })
            });

            if let Some(h) = out_handle {
                let _ = h.join();
            }
            if let Some(h) = err_handle {
                let _ = h.join();
            }

            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            let _ = tx.send(TermEvent::Done(code));
        });
    }
}
