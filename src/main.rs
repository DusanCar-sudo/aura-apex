#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod boost;
mod brand;
mod cleaner;
mod clipboard_ui;
mod clipboard_vault;
mod curator;
mod mouse;
mod optimizer;
mod scheduler;
mod telemetry;
mod terminal_pane;
mod theme;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use reqwest::blocking::Client;

use bench::{AuditMsg, Severity, SystemAuditReport};
use boost::BoostState;
use cleaner::{CleanTarget, CleanTier};
use clipboard_vault::{ClipboardVault, VaultTier};
use curator::{CuratorScope, CuratorState};
use mouse::MouseState;
use optimizer::{ChatTurn, OptimizerState, ProviderKind};
use scheduler::{Cadence, ScheduleConfig, TimerStatus};
use telemetry::{LocalInferenceStatus, TelemetryCollector, TelemetrySnapshot};
use terminal_pane::TerminalPane;
use theme::ThemeKind;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Cleaner,
    Boost,
    Mouse,
    Diagnostics,
    Optimizer,
    Schedules,
    Clipboard,
    Brand,
}

impl Page {
    const ALL: [(Page, &'static str, &'static str); 8] = [
        (Page::Cleaner, "Deep Sweep", "Safe caches & protected build artifacts"),
        (Page::Boost, "Apex Boost", "One-click RAM trim, startup apps & services"),
        (Page::Mouse, "Aura Mouse", "Wireless mouse battery, speed & pointer styles"),
        (Page::Diagnostics, "Diagnostics & Audit", "Live sensors, stress benches & weak points"),
        (Page::Optimizer, "AURA-APEX", "Weak-point script forge & integrated shell"),
        (Page::Schedules, "Schedules", "Automated safe sweep & AI health agent"),
        (Page::Clipboard, "Clipboard Vault", "Persistent copy-paste board & snippets"),
        (Page::Brand, "Aura Circle", "Aura ecosystem & engineering contact"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TierFilter {
    All,
    Safe,
    Aggressive,
    Nuclear,
}

struct App {
    http: Client,
    theme_kind: ThemeKind,
    show_theme_studio: bool,
    mark_tex: Option<egui::TextureHandle>,
    page: Page,
    page_switch_time: f64,
    tier_filter: TierFilter,

    // Smoothly interpolated live UI metrics (60fps glide)
    disp_cpu: f32,
    disp_temp: f32,
    disp_mem_gb: f32,
    disp_watts: f32,
    disp_score: f32,

    targets: Vec<CleanTarget>,
    scanning: bool,
    cleaning: bool,
    reclaimed_total: u64,
    scan_rx: Option<mpsc::Receiver<Vec<CleanTarget>>>,
    clean_rx: Option<mpsc::Receiver<(usize, Result<u64, String>)>>,

    telemetry: TelemetryCollector,
    telemetry_rx: mpsc::Receiver<TelemetrySnapshot>,
    bench_running: bool,
    inf_rx: Option<mpsc::Receiver<LocalInferenceStatus>>,

    // Real system weak-point audit suite
    audit_running: bool,
    audit_progress: f32,
    audit_stage: String,
    audit_report: Option<SystemAuditReport>,
    audit_rx: Option<mpsc::Receiver<AuditMsg>>,

    optimizer: OptimizerState,
    opt_rx: Option<mpsc::Receiver<Result<(String, String, Option<String>), String>>>,
    key_test_rx: Option<mpsc::Receiver<Result<String, String>>>,
    models_rx: Option<mpsc::Receiver<(String, Result<Vec<String>, String>)>>,
    terminal: TerminalPane,

    // Schedules & background automation
    sched_cfg: ScheduleConfig,
    timer_status: TimerStatus,
    sched_logs: Vec<String>,
    latest_agent_md: Option<String>,
    sched_job_running: bool,
    sched_job_rx: Option<mpsc::Receiver<Result<String, String>>>,

    vault: ClipboardVault,
    curator: CuratorState,
    boost: BoostState,
    mouse: MouseState,
    last_clip_poll: Instant,
    banner: Option<(bool, String)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let optimizer = OptimizerState::default();
        let env_theme = std::env::var("AURA_CLEANER_THEME").ok();
        let theme_kind = if let Some(ref tid) = env_theme {
            ThemeKind::from_id(tid)
        } else if !optimizer.config.theme_id.is_empty() {
            ThemeKind::from_id(&optimizer.config.theme_id)
        } else {
            ThemeKind::AuraCircle
        };
        theme::apply(&cc.egui_ctx, theme_kind);
        let mark_tex = theme::load_aura_mark(&cc.egui_ctx);

        let http = Client::builder().build().unwrap_or_default();
        let sched_cfg = ScheduleConfig::load();
        let timer_status = scheduler::query_timer_status();
        let sched_logs = scheduler::read_recent_logs(16);
        let latest_agent_md = scheduler::read_latest_agent_report();

        let mut terminal = TerminalPane::default();
        terminal.open = !optimizer.show_key_panel;
        let show_theme_studio = std::env::var("AURA_CLEANER_OPEN_THEMES").ok().as_deref() == Some("1");
        let telemetry_rx = TelemetryCollector::spawn_background_sampler();

        let mut app = Self {
            http,
            theme_kind,
            show_theme_studio,
            mark_tex,
            page: Page::Cleaner,
            page_switch_time: -10.0,
            tier_filter: TierFilter::All,
            disp_cpu: 0.0,
            disp_temp: 0.0,
            disp_mem_gb: 0.0,
            disp_watts: 0.0,
            disp_score: 0.0,
            targets: Vec::new(),
            scanning: false,
            cleaning: false,
            reclaimed_total: 0,
            scan_rx: None,
            clean_rx: None,
            telemetry: TelemetryCollector::default(),
            telemetry_rx,
            bench_running: false,
            inf_rx: None,
            audit_running: false,
            audit_progress: 0.0,
            audit_stage: String::new(),
            audit_report: None,
            audit_rx: None,
            optimizer,
            opt_rx: None,
            key_test_rx: None,
            models_rx: None,
            terminal,
            sched_cfg,
            timer_status,
            sched_logs,
            latest_agent_md,
            sched_job_running: false,
            sched_job_rx: None,
            vault: ClipboardVault::default(),
            curator: CuratorState::default(),
            boost: BoostState::default(),
            mouse: MouseState::default(),
            last_clip_poll: Instant::now(),
            banner: None,
        };
        app.start_scan();
        app.start_probe_inference();
        if let Ok(pg) = std::env::var("AURA_CLEANER_PAGE") {
            app.page = match pg.to_lowercase().as_str() {
                "boost" | "ram" | "startup" => Page::Boost,
                "mouse" => Page::Mouse,
                "diagnostics" | "audit" => Page::Diagnostics,
                "optimizer" | "ai" => {
                    app.terminal.open = true;
                    Page::Optimizer
                }
                "schedules" | "schedule" => Page::Schedules,
                "clipboard" => Page::Clipboard,
                "brand" | "aura" => Page::Brand,
                _ => Page::Cleaner,
            };
        }
        if std::env::var("AURA_CLEANER_AUTO_AUDIT").ok().as_deref() == Some("1") {
            app.start_full_audit();
        }
        app
    }

    fn set_theme(&mut self, ctx: &egui::Context, kind: ThemeKind) {
        if self.theme_kind != kind {
            self.theme_kind = kind;
            theme::apply(ctx, kind);
            self.optimizer.config.theme_id = kind.id().to_string();
            let _ = self.optimizer.config.save();
        }
    }

    fn switch_page(&mut self, ctx: &egui::Context, pg: Page) {
        if self.page != pg {
            self.page = pg;
            self.page_switch_time = ctx.input(|i| i.time);
            if pg == Page::Schedules {
                self.refresh_schedule_state();
            } else if pg == Page::Boost && self.boost.snapshot.startup.is_empty() && self.boost.snapshot.services.is_empty() {
                self.boost.spawn_refresh();
            } else if pg == Page::Mouse && self.mouse.devices.is_empty() {
                self.mouse.spawn_refresh();
            }
            ctx.request_repaint();
        }
    }

    fn refresh_schedule_state(&mut self) {
        self.timer_status = scheduler::query_timer_status();
        self.sched_logs = scheduler::read_recent_logs(16);
        self.latest_agent_md = scheduler::read_latest_agent_report();
    }

    fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        std::thread::spawn(move || {
            let found = cleaner::scan_targets();
            let _ = tx.send(found);
        });
    }

    fn start_clean_selected(&mut self) {
        if self.cleaning {
            return;
        }
        let jobs: Vec<(usize, CleanTarget)> = self
            .targets
            .iter()
            .enumerate()
            .filter(|(_, t)| t.selected)
            .map(|(i, t)| (i, t.clone()))
            .collect();
        if jobs.is_empty() {
            self.banner = Some((false, "Select at least one target to clean.".into()));
            return;
        }
        self.cleaning = true;
        let (tx, rx) = mpsc::channel();
        self.clean_rx = Some(rx);
        std::thread::spawn(move || {
            for (idx, t) in jobs {
                let res = cleaner::execute_clean(&t);
                let _ = tx.send((idx, res));
            }
        });
    }

    fn start_probe_inference(&mut self) {
        let http = self.http.clone();
        let (tx, rx) = mpsc::channel();
        self.inf_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(telemetry::probe_local_inference(&http));
        });
    }

    fn start_bench_inference(&mut self) {
        if self.bench_running {
            return;
        }
        self.bench_running = true;
        let http = self.http.clone();
        let cur = self.telemetry.inference.clone();
        let (tx, rx) = mpsc::channel();
        self.inf_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(telemetry::benchmark_local_inference(&http, &cur));
        });
    }

    fn start_full_audit(&mut self) {
        if self.audit_running {
            return;
        }
        self.audit_running = true;
        self.audit_progress = 0.04;
        self.audit_stage = "Initializing full system weak-point audit…".into();
        let http = self.http.clone();
        let snap = self.telemetry.latest.clone();
        let (tx, rx) = mpsc::channel();
        self.audit_rx = Some(rx);
        std::thread::spawn(move || {
            bench::run_full_audit(http, snap, tx);
        });
    }

    fn start_test_provider_key(&mut self) {
        if self.optimizer.testing_key {
            return;
        }
        self.optimizer.testing_key = true;
        self.optimizer.key_test_status = None;
        let http = self.http.clone();
        let cfg = self.optimizer.config.clone();
        let local_base = if self.telemetry.inference.online {
            Some(self.telemetry.inference.base_url.clone())
        } else {
            None
        };
        let local_model = self.telemetry.inference.loaded_models.first().cloned();
        let (tx, rx) = mpsc::channel();
        self.key_test_rx = Some(rx);
        std::thread::spawn(move || {
            let res = optimizer::test_provider_connection(
                &http,
                &cfg,
                local_base.as_deref(),
                local_model.as_deref(),
            );
            let _ = tx.send(res);
        });
    }

    fn start_fetch_models(&mut self, prov: ProviderKind) {
        if self.optimizer.fetching_models || prov == ProviderKind::Auto {
            return;
        }
        self.optimizer.fetching_models = true;
        let http = self.http.clone();
        let cfg = self.optimizer.config.clone();
        let prov_id = prov.id().to_string();
        let (tx, rx) = mpsc::channel();
        self.models_rx = Some(rx);
        std::thread::spawn(move || {
            let res = optimizer::fetch_live_models(&http, &cfg, prov);
            let _ = tx.send((prov_id, res));
        });
    }

    fn start_scheduled_safe_clean_now(&mut self) {
        if self.sched_job_running {
            return;
        }
        self.sched_job_running = true;
        let (tx, rx) = mpsc::channel();
        self.sched_job_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(scheduler::run_safe_clean_now());
        });
    }

    fn start_scheduled_agent_now(&mut self) {
        if self.sched_job_running {
            return;
        }
        self.sched_job_running = true;
        let goal = self.sched_cfg.agent_goal.clone();
        let auto_pin = self.sched_cfg.agent_auto_pin;
        let (tx, rx) = mpsc::channel();
        self.sched_job_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(scheduler::run_agent_audit_now(Some(&goal), auto_pin));
        });
    }

    fn send_optimizer_prompt(&mut self, goal: String) {
        let trimmed = goal.trim().to_string();
        if trimmed.is_empty() || self.optimizer.busy {
            return;
        }
        self.optimizer.turns.push(ChatTurn {
            role: "user".into(),
            text: trimmed.clone(),
            script: None,
            backend: None,
        });
        self.optimizer.busy = true;
        self.optimizer.last_error = None;

        let http = self.http.clone();
        let cfg = self.optimizer.config.clone();
        let summary = self.telemetry.diagnostic_summary();
        let audit_brief = self.audit_report.as_ref().map(|r| r.to_agent_brief());
        let local_base = if self.telemetry.inference.online {
            Some(self.telemetry.inference.base_url.clone())
        } else {
            None
        };
        let local_model = self.telemetry.inference.loaded_models.first().cloned();
        let (tx, rx) = mpsc::channel();
        self.opt_rx = Some(rx);
        std::thread::spawn(move || {
            let res = optimizer::ask_optimizer(
                &http,
                &cfg,
                &trimmed,
                &summary,
                audit_brief.as_deref(),
                local_base.as_deref(),
                local_model.as_deref(),
            );
            let _ = tx.send(res);
        });
    }

    fn poll_background(&mut self) {
        if let Some(rx) = &self.scan_rx {
            if let Ok(found) = rx.try_recv() {
                self.targets = found;
                self.scanning = false;
                self.scan_rx = None;
            }
        }

        if let Some(rx) = &self.clean_rx {
            let mut disconnected = false;
            loop {
                match rx.try_recv() {
                    Ok((idx, res)) => {
                        if let Some(t) = self.targets.get_mut(idx) {
                            match res {
                                Ok(bytes) => {
                                    self.reclaimed_total = self.reclaimed_total.saturating_add(bytes);
                                    t.last_status = Some(format!("Cleaned {}", theme::fmt_bytes(bytes)));
                                    t.bytes = 0;
                                    t.selected = false;
                                }
                                Err(e) => {
                                    t.last_status = Some(format!("Skipped: {e}"));
                                }
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            if disconnected {
                self.cleaning = false;
                self.clean_rx = None;
                self.banner = Some((
                    true,
                    format!(
                        "Sweep complete — reclaimed {} total this session.",
                        theme::fmt_bytes(self.reclaimed_total)
                    ),
                ));
            }
        }

        if let Some(rx) = &self.inf_rx {
            if let Ok(st) = rx.try_recv() {
                self.telemetry.inference = st;
                self.bench_running = false;
                self.inf_rx = None;
            }
        }

        if let Some(rx) = &self.audit_rx {
            let mut done = false;
            loop {
                match rx.try_recv() {
                    Ok(AuditMsg::Progress(pct, msg)) => {
                        self.audit_progress = pct;
                        self.audit_stage = msg;
                    }
                    Ok(AuditMsg::Done(report)) => {
                        let issues = report.issue_count();
                        let score = report.overall_score;
                        self.audit_report = Some(report);
                        self.audit_running = false;
                        self.audit_progress = 1.0;
                        self.audit_stage = "Audit complete".into();
                        self.banner = Some((
                            true,
                            format!(
                                "System audit complete: Score {score}/100 ({issues} weak point{} detected).",
                                if issues == 1 { "" } else { "s" }
                            ),
                        ));
                        done = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.audit_running = false;
                        done = true;
                        break;
                    }
                }
            }
            if done {
                self.audit_rx = None;
            }
        }

        if let Some(rx) = &self.key_test_rx {
            if let Ok(res) = rx.try_recv() {
                self.optimizer.testing_key = false;
                self.key_test_rx = None;
                self.optimizer.key_test_status = Some(match res {
                    Ok(msg) => (true, msg),
                    Err(e) => (false, e),
                });
            }
        }

        if let Some(rx) = &self.models_rx {
            if let Ok((prov_id, res)) = rx.try_recv() {
                self.optimizer.fetching_models = false;
                self.models_rx = None;
                match res {
                    Ok(list) => {
                        let n = list.len();
                        self.optimizer.fetched_models.insert(prov_id, list);
                        self.optimizer.key_test_status = Some((true, format!("Loaded {n} live models")));
                    }
                    Err(e) => {
                        self.optimizer.key_test_status = Some((false, format!("Model fetch failed: {e}")));
                    }
                }
            }
        }

        if let Some(rx) = &self.sched_job_rx {
            if let Ok(res) = rx.try_recv() {
                self.sched_job_running = false;
                self.sched_job_rx = None;
                match res {
                    Ok(msg) => {
                        self.banner = Some((true, msg));
                        self.vault = ClipboardVault::default();
                    }
                    Err(e) => {
                        self.banner = Some((false, e));
                    }
                }
                self.refresh_schedule_state();
            }
        }

        if let Some(rx) = &self.opt_rx {
            if let Ok(res) = rx.try_recv() {
                self.optimizer.busy = false;
                self.opt_rx = None;
                match res {
                    Ok((backend, text, script)) => {
                        if let Some(ref sc) = script {
                            self.vault.add_entry("AURA-APEX Script", "Script", sc, false);
                        }
                        if self.optimizer.speak_replies {
                            optimizer::speak_text_async(
                                self.http.clone(),
                                self.optimizer.config.resolve_elevenlabs_key(),
                                text.clone(),
                            );
                        }
                        self.optimizer.turns.push(ChatTurn {
                            role: "assistant".into(),
                            text,
                            script,
                            backend: Some(backend),
                        });
                    }
                    Err(e) => {
                        self.optimizer.last_error = Some(e);
                    }
                }
            }
        }

        self.terminal.poll();
        self.boost.poll();
        self.mouse.poll();
        self.curator.poll();

        // Drain non-blocking background telemetry snapshots (zero UI-thread stalls!)
        while let Ok(snap) = self.telemetry_rx.try_recv() {
            self.telemetry.ingest(snap);
        }

        if self.last_clip_poll.elapsed() >= Duration::from_millis(1400) {
            self.vault.poll_system();
            self.last_clip_poll = Instant::now();
        }
    }

    fn tick_smooth_values(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.004, 0.05);
        let alpha = (1.0 - (-8.5 * dt).exp()).clamp(0.05, 0.45);
        let s = &self.telemetry.latest;
        let lerp = |cur: f32, tgt: f32| cur + (tgt - cur) * alpha;

        self.disp_cpu = lerp(self.disp_cpu, s.cpu_pct);
        if let Some(t) = s.cpu_temp_c {
            self.disp_temp = if self.disp_temp < 1.0 { t } else { lerp(self.disp_temp, t) };
        }
        self.disp_mem_gb = if self.disp_mem_gb < 0.05 { s.mem_used_gb } else { lerp(self.disp_mem_gb, s.mem_used_gb) };
        if let Some(w) = s.power_watts {
            self.disp_watts = lerp(self.disp_watts, w);
        }
        if let Some(rep) = &self.audit_report {
            self.disp_score = lerp(self.disp_score, rep.overall_score as f32);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        self.tick_smooth_values(ctx);
        // Smooth 30-60fps cadence for living wave, glides & telemetry (zero background blocking)
        let now = ctx.input(|i| i.time);
        let page_anim_active = (now - self.page_switch_time) < 0.22;
        if page_anim_active || self.audit_running || self.terminal.running || self.optimizer.busy {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        let p = theme::palette();

        // === LEFT NAVIGATION RAIL (Aura Harness architecture, 236px) ===
        egui::SidePanel::left("aura-rail")
            .resizable(false)
            .exact_width(236.0)
            .frame(
                egui::Frame::none()
                    .fill(p.rail)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(egui::Margin::symmetric(14.0, 14.0)),
            )
            .show(ctx, |ui| {
                self.show_sidebar(ctx, ui);
            });

        // === MAIN STUDIO CANVAS ===
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.bg).inner_margin(egui::Margin::same(0.0)))
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                let wave_phase = (now * 0.28) as f32;
                theme::draw_studio_backdrop(&ui.painter_at(full_rect), full_rect, wave_phase);

                let (_, title, subtitle) = Page::ALL
                    .iter()
                    .find(|(pg, _, _)| *pg == self.page)
                    .copied()
                    .unwrap_or(Page::ALL[0]);

                egui::TopBottomPanel::top("page-header")
                    .frame(
                        egui::Frame::none()
                            .fill(p.rail.gamma_multiply(0.86))
                            .stroke(Stroke::new(1.0_f32, p.border_subtle))
                            .inner_margin(egui::Margin::symmetric(20.0, 12.0)),
                    )
                    .show_inside(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(egui::RichText::new(title).size(17.0).strong().color(p.text));
                                ui.label(egui::RichText::new(subtitle).size(11.5).color(p.dim));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                match self.page {
                                    Page::Cleaner => {
                                        let sel_bytes: u64 =
                                            self.targets.iter().filter(|t| t.selected).map(|t| t.bytes).sum();
                                        let label = if self.cleaning {
                                            "Sweeping…".into()
                                        } else if sel_bytes > 0 {
                                            format!("Clean Selected ({})", theme::fmt_bytes(sel_bytes))
                                        } else {
                                            "Clean Selected".into()
                                        };
                                        if ui
                                            .add_enabled(!self.cleaning && sel_bytes > 0, theme::btn_primary(&label))
                                            .clicked()
                                        {
                                            self.start_clean_selected();
                                        }
                                        if ui.add_enabled(!self.scanning, theme::btn_secondary("Rescan")).clicked() {
                                            self.start_scan();
                                        }
                                    }
                                    Page::Boost => {
                                        let trim_lbl = if self.boost.trimming {
                                            "Trimming RAM…"
                                        } else {
                                            "Trim RAM Now"
                                        };
                                        if ui
                                            .add_enabled(!self.boost.trimming, theme::btn_primary(trim_lbl))
                                            .clicked()
                                        {
                                            self.boost.spawn_ram_trim();
                                        }
                                        if ui
                                            .add_enabled(!self.boost.busy, theme::btn_secondary("Refresh"))
                                            .clicked()
                                        {
                                            self.boost.spawn_refresh();
                                        }
                                    }
                                    Page::Mouse => {
                                        if ui
                                            .add_enabled(!self.mouse.busy, theme::btn_primary("Apply Settings"))
                                            .clicked()
                                        {
                                            self.mouse.spawn_apply();
                                        }
                                        if ui
                                            .add_enabled(!self.mouse.busy, theme::btn_secondary("Scan Mice"))
                                            .clicked()
                                        {
                                            self.mouse.spawn_refresh();
                                        }
                                    }
                                    Page::Diagnostics => {
                                        let btn_lbl = if self.audit_running {
                                            "Auditing System…"
                                        } else {
                                            "Run Full System Audit"
                                        };
                                        if ui
                                            .add_enabled(!self.audit_running, theme::btn_primary(btn_lbl))
                                            .clicked()
                                        {
                                            self.start_full_audit();
                                        }
                                        if self.audit_report.is_some()
                                            && ui.add(theme::btn_teal("Send Weak Points to AI ->")).clicked()
                                        {
                                            self.page = Page::Optimizer;
                                            self.send_optimizer_prompt(
                                                "Analyze the measured weak points from my full system audit report and write a safe, targeted optimization script fixing the highest-impact issues first.".into(),
                                            );
                                        }
                                    }
                                    Page::Optimizer => {
                                        let key_lbl = if self.optimizer.show_key_panel {
                                            "Hide API Keys"
                                        } else {
                                            "API Keys & Provider"
                                        };
                                        if ui.add(theme::btn_primary(key_lbl)).clicked() {
                                            self.optimizer.show_key_panel = !self.optimizer.show_key_panel;
                                        }
                                        let term_lbl = if self.terminal.open {
                                            ">_ Terminal (On)"
                                        } else {
                                            ">_ Terminal"
                                        };
                                        if ui
                                            .add(if self.terminal.open {
                                                theme::btn_teal(term_lbl)
                                            } else {
                                                theme::btn_secondary(term_lbl)
                                            })
                                            .clicked()
                                        {
                                            self.terminal.open = !self.terminal.open;
                                        }
                                        if !self.audit_running && self.audit_report.is_none()
                                            && ui.add(theme::btn_secondary("Run System Audit First")).clicked()
                                        {
                                            self.page = Page::Diagnostics;
                                            self.start_full_audit();
                                        }
                                    }
                                    Page::Schedules => {
                                        if ui.add(theme::btn_primary("Save & Apply Schedules")).clicked() {
                                            match scheduler::apply_schedules(&self.sched_cfg) {
                                                Ok(msg) => {
                                                    self.banner = Some((true, msg));
                                                    self.refresh_schedule_state();
                                                }
                                                Err(e) => self.banner = Some((false, e)),
                                            }
                                        }
                                        if ui.add(theme::btn_secondary("Refresh Status")).clicked() {
                                            self.refresh_schedule_state();
                                        }
                                    }
                                    Page::Clipboard => {
                                        let cur_lbl = if self.curator.busy {
                                            "Curating…"
                                        } else {
                                            "Curate Recall Report"
                                        };
                                        if ui
                                            .add_enabled(!self.curator.busy, theme::btn_primary(cur_lbl))
                                            .clicked()
                                        {
                                            let local_url = self.telemetry.inference.online.then(|| self.telemetry.inference.base_url.clone());
                                            let local_model = self.telemetry.inference.online.then(|| self.telemetry.inference.loaded_models.first().cloned()).flatten();
                                            self.curator.spawn_curate(
                                                self.http.clone(),
                                                self.optimizer.config.clone(),
                                                self.vault.entries.clone(),
                                                local_url,
                                                local_model,
                                            );
                                        }
                                        ui.checkbox(&mut self.vault.watch_system_clipboard, "Auto-capture clipboard");
                                    }
                                    Page::Brand => {
                                        theme::pill_badge(ui, "AURA CIRCLE · v1.4", p.teal);
                                    }
                                }
                            });
                        });
                    });

                // Centered studio reading measure (max 1360px on 4K) + smooth page entrance settle
                let settle_t = ((now - self.page_switch_time) as f32 / 0.17).clamp(0.0, 1.0);
                let ease_out = 1.0 - (1.0 - settle_t).powi(3);
                let top_slide = (1.0 - ease_out) * 9.0;
                egui::Frame::none()
                    .inner_margin(egui::Margin {
                        left: 22.0,
                        right: 22.0,
                        top: 16.0 + top_slide,
                        bottom: 16.0,
                    })
                    .show(ui, |ui| {
                        let max_measure = 1360.0_f32;
                        let avail = ui.available_width();
                        let side_pad = ((avail - max_measure) * 0.5).max(0.0);
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(side_pad, 0.0))
                            .show(ui, |ui| {
                                if let Some((ok, msg)) = self.banner.clone() {
                                    let col = if ok { p.teal } else { p.coral };
                                    egui::Frame::none()
                                        .fill(col.gamma_multiply(0.12))
                                        .stroke(Stroke::new(1.0_f32, col.gamma_multiply(0.40)))
                                        .rounding(Rounding::same(8.0))
                                        .inner_margin(egui::Margin::symmetric(12.0, 7.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new(&msg).size(12.5).color(col).strong());
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if ui.add(theme::btn_small("Dismiss")).clicked() {
                                                        self.banner = None;
                                                    }
                                                });
                                            });
                                        });
                                    ui.add_space(10.0);
                                }

                                match self.page {
                                    Page::Cleaner => self.show_cleaner(ui),
                                    Page::Boost => self.show_boost(ui),
                                    Page::Mouse => mouse::show_mouse_ui(ui, &mut self.mouse),
                                    Page::Diagnostics => self.show_diagnostics(ui),
                                    Page::Optimizer => self.show_optimizer(ui),
                                    Page::Schedules => self.show_schedules(ui),
                                    Page::Clipboard => self.show_clipboard(ui),
                                    Page::Brand => {
                                        let mut copy_req = None;
                                        brand::show_brand_page(ui, self.mark_tex.as_ref(), &mut copy_req);
                                        if let Some(txt) = copy_req {
                                            self.vault.copy_to_system(&txt);
                                            self.banner = Some((true, format!("Copied {txt} to clipboard.")));
                                        }
                                    }
                                }
                            });
                    });
            });

        // Floating 10-Theme Studio Picker Window
        if self.show_theme_studio {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.show_theme_studio = false;
            } else {
                self.show_theme_studio_window(ctx);
            }
        }

        // Mirror any egui label selection copy (Ctrl+C on any read-only text) to Wayland/Windows clipboard
        clipboard_ui::mirror_egui_copied_text(ctx);
    }
}

impl App {
    fn show_sidebar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = theme::palette();
        let (_, opt_ready) = self.optimizer.config.active_status_label(self.telemetry.inference.online);

        // Pin footer cleanly at bottom of the rail BEFORE allocating top nav items so they never overlap
        egui::TopBottomPanel::bottom("aura-rail-footer")
            .frame(egui::Frame::none().inner_margin(egui::Margin {
                left: 0.0,
                right: 0.0,
                top: 8.0,
                bottom: 0.0,
            }))
            .show_inside(ui, |ui| {
                let key_btn = theme::btn_secondary(if opt_ready {
                    "API Keys & Providers  (OK)"
                } else {
                    "Set Optimizer API Key…"
                })
                .min_width(ui.available_width())
                .text_color(if opt_ready { p.teal } else { p.gold });
                if ui.add(key_btn).clicked() {
                    self.switch_page(ctx, Page::Optimizer);
                    self.optimizer.show_key_panel = true;
                }

                ui.add_space(6.0);

                // Theme Studio Trigger Pill with live 4-dot palette preview (opens all 10 themes!)
                {
                    let tw = ui.available_width();
                    let (trect, tresp) = ui.allocate_exact_size(Vec2::new(tw, 32.0), egui::Sense::click());
                    let tresp = tresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if tresp.clicked() {
                        self.show_theme_studio = !self.show_theme_studio;
                    }
                    let press_t = ui.ctx().animate_bool_with_time(
                        tresp.id.with("theme-press"),
                        tresp.is_pointer_button_down_on(),
                        0.08,
                    );
                    let hover_t = ui.ctx().animate_bool_with_time(
                        tresp.id.with("theme-hover"),
                        tresp.hovered(),
                        0.10,
                    );
                    let depth = 2.4_f32;
                    let travel = 2.0 * press_t;
                    let plinth = Rect::from_min_max(
                        Pos2::new(trect.left(), trect.top() + depth),
                        trect.max,
                    );
                    let cap = Rect::from_min_max(
                        Pos2::new(trect.left(), trect.top() + travel),
                        Pos2::new(trect.right(), trect.bottom() - depth + travel),
                    );
                    ui.painter().rect_filled(plinth, Rounding::same(7.5), Color32::from_rgba_unmultiplied(0, 0, 0, if p.dark { 145 } else { 40 }));
                    ui.painter().rect_filled(
                        cap,
                        Rounding::same(7.5),
                        if hover_t > 0.1 || self.show_theme_studio { p.card_elevated } else { p.card },
                    );
                    ui.painter().rect_stroke(
                        cap,
                        Rounding::same(7.5),
                        Stroke::new(1.0_f32, if self.show_theme_studio || hover_t > 0.1 { p.border_strong } else { p.border_subtle }),
                    );
                    let sw = p.swatches();
                    for (i, c) in sw.iter().enumerate() {
                        ui.painter().circle_filled(
                            Pos2::new(cap.left() + 12.0 + i as f32 * 9.5, cap.center().y),
                            3.6,
                            *c,
                        );
                    }
                    ui.painter().text(
                        Pos2::new(cap.left() + 52.0, cap.center().y),
                        egui::Align2::LEFT_CENTER,
                        self.theme_kind.label(),
                        egui::FontId::proportional(11.6),
                        p.text,
                    );
                    ui.painter().text(
                        Pos2::new(cap.right() - 10.0, cap.center().y),
                        egui::Align2::RIGHT_CENTER,
                        "10",
                        egui::FontId::monospace(10.0),
                        p.teal,
                    );
                }

                ui.add_space(6.0);

                let s = &self.telemetry.latest;
                let gov_short = match s.cpu_governor.as_str() {
                    "performance" => "perf",
                    "powersave" => "save",
                    "schedutil" => "sched",
                    other => other,
                };
                egui::Frame::none()
                    .fill(p.field)
                    .stroke(Stroke::new(1.0_f32, p.border_subtle))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::symmetric(9.0, 7.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                egui::RichText::new(format!(
                                    "CPU {:>3.0}% · {} · {}",
                                    self.disp_cpu,
                                    if s.cpu_temp_c.is_some() {
                                        format!("{:.0}°C", self.disp_temp)
                                    } else {
                                        "--°C".into()
                                    },
                                    if s.power_watts.is_some() {
                                        format!("{:.1}W", self.disp_watts)
                                    } else {
                                        "AC".into()
                                    },
                                ))
                                .monospace()
                                .size(10.4)
                                .color(p.text_sec),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "RAM {:.1}/{:.0}G · gov:{gov_short}",
                                    self.disp_mem_gb, s.mem_total_gb
                                ))
                                .monospace()
                                .size(10.2)
                                .color(p.dim),
                            );
                        });
                    });
            });

        // 1. Aura Harness Brand Lockup
        ui.horizontal(|ui| {
            let size = Vec2::new(36.0, 36.0);
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().rect_filled(rect, Rounding::same(8.0), p.card);
            if let Some(tex) = &self.mark_tex {
                ui.painter().image(
                    tex.id(),
                    rect.shrink(1.5),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                theme::draw_aura_circle_emblem(ui.painter(), rect.center(), 16.0);
            }
            ui.painter()
                .rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0_f32, p.border_strong));

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.5;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("AURA").size(16.5).strong().color(p.text));
                    theme::pill_badge(ui, "APEX", p.teal);
                });
                ui.label(egui::RichText::new("aura circle · apex studio").size(10.5).color(p.dim));
            });
        });

        ui.add_space(8.0);
        let (stripe_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.5), egui::Sense::hover());
        theme::draw_slanted_stripes(ui.painter(), Rect::from_min_size(stripe_r.min, Vec2::new(64.0, 4.5)));
        ui.painter().line_segment(
            [
                Pos2::new(stripe_r.left() + 72.0, stripe_r.center().y),
                Pos2::new(stripe_r.right(), stripe_r.center().y),
            ],
            Stroke::new(1.0_f32, p.border_subtle),
        );

        ui.add_space(12.0);

        // 2. System Health Ring Widget
        theme::inset_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                let (ring_r, _) = ui.allocate_exact_size(Vec2::new(56.0, 56.0), egui::Sense::click());
                let score_anim = self.audit_report.as_ref().map(|_| self.disp_score);
                let sub = if self.audit_running {
                    "TEST"
                } else if score_anim.is_some() {
                    "SCORE"
                } else {
                    "AUDIT"
                };
                theme::draw_score_ring(ui.painter(), ring_r.center(), 24.0, score_anim, sub);

                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    theme::section_eyebrow(ui, "SYSTEM HEALTH");
                    if self.audit_running {
                        ui.label(
                            egui::RichText::new(format!("{:.0}% running", self.audit_progress * 100.0))
                                .size(12.0)
                                .strong()
                                .color(p.gold),
                        );
                    } else if let Some(rep) = &self.audit_report {
                        let n = rep.issue_count();
                        ui.label(
                            egui::RichText::new(if n == 0 {
                                "All checks healthy".into()
                            } else {
                                format!("{n} weak point{}", if n == 1 { "" } else { "s" })
                            })
                            .size(12.5)
                            .strong()
                            .color(if n == 0 { p.teal } else { p.gold }),
                        );
                        ui.label(egui::RichText::new(format!("Tested {}", rep.timestamp)).size(10.5).color(p.dim));
                    } else {
                        ui.label(egui::RichText::new("Not audited yet").size(12.0).color(p.text_sec));
                        if ui.add(theme::btn_small("Run Audit")).clicked() {
                            self.switch_page(ctx, Page::Diagnostics);
                            self.start_full_audit();
                        }
                    }
                });
            });
        });

        ui.add_space(12.0);
        theme::section_eyebrow(ui, "WORKSPACE");
        ui.add_space(4.0);

        // 3. Hover-Clean Full-Width Navigation Items with gliding active accent indicator
        let reclaimable: u64 = self.targets.iter().map(|t| t.bytes).sum();
        let active_timers = (self.timer_status.safe_active as u8) + (self.timer_status.agent_active as u8);
        let mut active_target_rect: Option<Rect> = None;

        for (pg, label, _) in Page::ALL {
            let active = self.page == pg;
            let badge_txt = match pg {
                Page::Cleaner => {
                    if self.scanning {
                        "scan".into()
                    } else {
                        theme::fmt_bytes(reclaimable)
                    }
                }
                Page::Diagnostics => {
                    if let Some(r) = &self.audit_report {
                        format!("{}/100", r.overall_score)
                    } else {
                        "live".into()
                    }
                }
                Page::Optimizer => {
                    if opt_ready {
                        "ready".into()
                    } else {
                        "no key".into()
                    }
                }
                Page::Schedules => {
                    if active_timers > 0 {
                        format!("{active_timers} on")
                    } else {
                        "off".into()
                    }
                }
                Page::Clipboard => format!("{}", self.vault.entries.len()),
                Page::Brand => "v1.3".into(),
                Page::Boost => "RAM".into(),
                Page::Mouse => {
                    if let Some(pct) = self.mouse.devices.iter().find_map(|d| d.battery_pct) {
                        format!("{pct}%")
                    } else {
                        "BT".into()
                    }
                }
            };
            let badge_col = match pg {
                Page::Optimizer if !opt_ready => p.gold,
                Page::Schedules if active_timers > 0 => p.teal,
                Page::Diagnostics if self.audit_report.as_ref().is_some_and(|r| r.issue_count() > 0) => p.gold,
                _ if active => p.accent,
                _ => p.dim,
            };

            let w = ui.available_width();
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), egui::Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                self.switch_page(ctx, pg);
            }
            if active {
                active_target_rect = Some(rect);
            }
            if ui.is_rect_visible(rect) {
                let press_t = ui
                    .ctx()
                    .animate_bool_with_time(resp.id.with("nav-press"), resp.is_pointer_button_down_on(), 0.08);
                let hover_t = ui
                    .ctx()
                    .animate_bool_with_time(resp.id.with("nav-hover"), resp.hovered(), 0.12);
                let draw_rect = rect.shrink(1.4 * press_t).translate(Vec2::new(0.0, 0.8 * press_t));
                let bg = if press_t > 0.1 {
                    p.field
                } else if active {
                    p.card_elevated
                } else if hover_t > 0.02 {
                    p.card.gamma_multiply(hover_t)
                } else {
                    Color32::TRANSPARENT
                };
                if bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(draw_rect, Rounding::same(7.5), bg);
                }
                ui.painter().text(
                    Pos2::new(draw_rect.left() + 14.0, draw_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(13.0),
                    if active { p.text } else { p.text_sec },
                );
                ui.painter().text(
                    Pos2::new(draw_rect.right() - 10.0, draw_rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    badge_txt,
                    egui::FontId::monospace(10.5),
                    badge_col,
                );
            }
        }

        // Gliding luminous left indicator pill for the active nav row
        if let Some(target_r) = active_target_rect {
            let glide_y = ui.ctx().animate_value_with_time(
                egui::Id::new("nav-active-glide-y"),
                target_r.center().y,
                0.15,
            );
            let bar = Rect::from_center_size(
                Pos2::new(target_r.left() + 2.5, glide_y),
                Vec2::new(3.0, 20.0),
            );
            ui.painter().rect_filled(bar.expand(2.0), Rounding::same(3.0), p.teal.gamma_multiply(0.24));
            ui.painter().rect_filled(bar, Rounding::same(1.5), p.teal);
        }
    }

    fn show_theme_studio_window(&mut self, ctx: &egui::Context) {
        let p = theme::palette();
        let mut open = self.show_theme_studio;
        let mut picked: Option<ThemeKind> = None;

        egui::Window::new("Theme Studio · 10 Worlds")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(p.rail)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(egui::Margin::same(16.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 12.0),
                        blur: 32.0,
                        spread: 2.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, if p.dark { 170 } else { 65 }),
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("3 Aura Classics + 7 Original Material Worlds")
                            .size(12.5)
                            .color(p.text_sec),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::pill_badge(ui, self.theme_kind.label(), p.teal);
                    });
                });
                ui.add_space(10.0);

                egui::Grid::new("theme-studio-grid")
                    .num_columns(2)
                    .spacing(Vec2::new(10.0, 10.0))
                    .show(ui, |ui| {
                        for (idx, kind) in ThemeKind::ALL.iter().copied().enumerate() {
                            let tp = theme::palette_for(kind);
                            let selected = self.theme_kind == kind;
                            let card_size = Vec2::new(258.0, 74.0);
                            let (rect, resp) = ui.allocate_exact_size(card_size, egui::Sense::click());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if resp.clicked() {
                                picked = Some(kind);
                            }

                            let press_t = ui.ctx().animate_bool_with_time(
                                resp.id.with("ts-press"),
                                resp.is_pointer_button_down_on(),
                                0.07,
                            );
                            let hover_t = ui.ctx().animate_bool_with_time(
                                resp.id.with("ts-hover"),
                                resp.hovered(),
                                0.10,
                            );
                            let depth = 3.0_f32;
                            let travel = 2.4 * press_t;
                            let plinth = Rect::from_min_max(
                                Pos2::new(rect.left(), rect.top() + depth),
                                rect.max,
                            );
                            let cap = Rect::from_min_max(
                                Pos2::new(rect.left(), rect.top() + travel),
                                Pos2::new(rect.right(), rect.bottom() - depth + travel),
                            );

                            let painter = ui.painter();
                            painter.rect_filled(plinth, Rounding::same(10.0), Color32::from_rgba_unmultiplied(0, 0, 0, 120));
                            // Preview card rendered IN THAT THEME'S OWN SURFACE COLORS!
                            painter.rect_filled(cap, Rounding::same(10.0), tp.bg);

                            // Mini elevated card stripe along top-right of swatch
                            let mini = Rect::from_min_max(
                                Pos2::new(cap.right() - 74.0, cap.top() + 8.0),
                                Pos2::new(cap.right() - 8.0, cap.bottom() - 8.0),
                            );
                            painter.rect_filled(mini, Rounding::same(6.0), tp.card);
                            painter.rect_stroke(mini, Rounding::same(6.0), Stroke::new(1.0_f32, tp.border_subtle));
                            // 4 orbital dots inside mini preview
                            for (si, sc) in tp.swatches().iter().enumerate() {
                                let col_x = mini.left() + 18.0 + (si % 2) as f32 * 28.0;
                                let row_y = mini.top() + 18.0 + (si / 2) as f32 * 20.0;
                                painter.circle_filled(Pos2::new(col_x, row_y), 6.2, *sc);
                            }

                            // Active / hover rim highlight
                            let rim = if selected {
                                tp.accent
                            } else if hover_t > 0.1 {
                                p.border_strong
                            } else {
                                tp.border_subtle
                            };
                            painter.rect_stroke(
                                cap,
                                Rounding::same(10.0),
                                Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, rim),
                            );

                            // Theme name + tagline + NEW/LIGHT tags
                            painter.text(
                                Pos2::new(cap.left() + 12.0, cap.top() + 18.0),
                                egui::Align2::LEFT_CENTER,
                                kind.label(),
                                egui::FontId::proportional(13.2),
                                tp.text,
                            );
                            painter.text(
                                Pos2::new(cap.left() + 12.0, cap.top() + 36.0),
                                egui::Align2::LEFT_CENTER,
                                kind.tagline(),
                                egui::FontId::proportional(10.8),
                                tp.text_sec,
                            );
                            let tag_txt = if selected {
                                "ACTIVE"
                            } else if !tp.dark {
                                if kind.is_original() { "ORIGINAL · LIGHT" } else { "LIGHT" }
                            } else if kind.is_original() {
                                "ORIGINAL"
                            } else {
                                "AURA CLASSIC"
                            };
                            let tag_col = if selected {
                                tp.teal
                            } else if kind.is_original() {
                                tp.accent
                            } else {
                                tp.dim
                            };
                            painter.text(
                                Pos2::new(cap.left() + 12.0, cap.bottom() - 14.0),
                                egui::Align2::LEFT_CENTER,
                                tag_txt,
                                egui::FontId::monospace(9.5),
                                tag_col,
                            );

                            if idx % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });

        self.show_theme_studio = open;
        if let Some(k) = picked {
            self.set_theme(ctx, k);
            self.banner = Some((true, format!("Applied theme: {} ({})", k.label(), k.tagline())));
        }
    }

    fn show_boost(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let mem_total = self.telemetry.latest.mem_total_gb.max(0.1);
        let mem_used = self.disp_mem_gb;
        let mem_pct = (mem_used / mem_total * 100.0).clamp(0.0, 100.0);

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // 1. RAM Trim & Power Profile Hero Card
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::section_eyebrow(ui, "APEX BOOST  ·  WORKING-SET RAM TRIM & POWER PROFILE");
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Live RAM: {:.2} / {:.1} GB ({:.0}%)",
                                mem_used, mem_total, mem_pct
                            ))
                            .size(20.0)
                            .strong()
                            .color(p.text),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(&self.boost.status_line)
                                .size(12.0)
                                .color(p.text_sec),
                        );
                        if let Some(ref rep) = self.boost.last_trim {
                            ui.add_space(4.0);
                            theme::pill_badge(
                                ui,
                                &format!(
                                    "LAST TRIM: {:.1} MB ({} procs)",
                                    rep.reclaimed_mb, rep.processes_trimmed
                                ),
                                p.teal,
                            );
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let lbl = if self.boost.trimming {
                            "Trimming…"
                        } else {
                            "Boost RAM Now"
                        };
                        if ui
                            .add_enabled(!self.boost.trimming, theme::btn_primary(lbl))
                            .clicked()
                        {
                            self.boost.spawn_ram_trim();
                        }
                    });
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Active Power Profile: {}",
                            self.boost.snapshot.power_plan
                        ))
                        .size(12.5)
                        .strong()
                        .color(p.text),
                    );
                    ui.add_space(10.0);
                    for plan in ["Balanced", "High Performance", "Ultimate Performance"] {
                        let active = self
                            .boost
                            .snapshot
                            .power_plan
                            .to_lowercase()
                            .contains(&plan.to_lowercase());
                        let btn = if active {
                            theme::btn_teal(plan)
                        } else {
                            theme::btn_small(plan)
                        };
                        if ui.add_enabled(!self.boost.busy, btn).clicked() {
                            self.boost.spawn_set_power_plan(plan);
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // 2. Startup Applications Card
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::section_eyebrow(
                        ui,
                        &format!(
                            "STARTUP APPLICATIONS  ·  {} DETECTED",
                            self.boost.snapshot.startup.len()
                        ),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.boost.busy, theme::btn_small("Rescan"))
                            .clicked()
                        {
                            self.boost.spawn_refresh();
                        }
                    });
                });
                ui.add_space(6.0);

                let startup_list = self.boost.snapshot.startup.clone();
                if startup_list.is_empty() {
                    ui.label(
                        egui::RichText::new("No startup entries loaded yet — click Refresh above.")
                            .size(12.5)
                            .color(p.dim),
                    );
                } else {
                    for entry in startup_list {
                        ui.horizontal(|ui| {
                            theme::pill_badge(
                                ui,
                                if entry.enabled { "ENABLED" } else { "DISABLED" },
                                if entry.enabled { p.teal } else { p.dim },
                            );
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(&entry.name)
                                        .size(13.0)
                                        .strong()
                                        .color(p.text),
                                );
                                let cmd_short: String = entry.command.chars().take(90).collect();
                                ui.label(
                                    egui::RichText::new(format!("{} · {}", entry.scope, cmd_short))
                                        .monospace()
                                        .size(10.5)
                                        .color(p.dim),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if entry.editable {
                                    let btn_lbl = if entry.enabled { "Disable" } else { "Enable" };
                                    let btn = if entry.enabled {
                                        theme::btn_small(btn_lbl)
                                    } else {
                                        theme::btn_teal(btn_lbl)
                                    };
                                    if ui.add_enabled(!self.boost.busy, btn).clicked() {
                                        self.boost.spawn_toggle_startup(entry);
                                    }
                                } else {
                                    theme::pill_badge(ui, "SYSTEM", p.gold);
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                }
            });

            ui.add_space(12.0);

            // 3. Background Services Card
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                theme::section_eyebrow(ui, "CURATED BACKGROUND SERVICES");
                ui.add_space(6.0);

                let services = self.boost.snapshot.services.clone();
                if services.is_empty() {
                    ui.label(
                        egui::RichText::new("Click Refresh to inspect optional background services.")
                            .size(12.5)
                            .color(p.dim),
                    );
                } else {
                    for svc in services {
                        ui.horizontal(|ui| {
                            let running = svc.state == "RUNNING";
                            theme::pill_badge(
                                ui,
                                &svc.state,
                                if running { p.gold } else { p.teal },
                            );
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{} ({})", svc.label, svc.id))
                                        .size(13.0)
                                        .strong()
                                        .color(p.text),
                                );
                                ui.label(
                                    egui::RichText::new(&svc.description)
                                        .size(11.5)
                                        .color(p.text_sec),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let lbl = if running { "Stop" } else { "Start" };
                                if ui
                                    .add_enabled(!self.boost.busy, theme::btn_small(lbl))
                                    .clicked()
                                {
                                    self.boost.spawn_toggle_service(svc);
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                }
            });
        });
    }

    fn show_cleaner(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let total_found: u64 = self.targets.iter().map(|t| t.bytes).sum();
        let selected_bytes: u64 = self.targets.iter().filter(|t| t.selected).map(|t| t.bytes).sum();
        let selected_count = self.targets.iter().filter(|t| t.selected).count();

        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    theme::section_eyebrow(ui, "RECLAIMABLE FOOTPRINT");
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(theme::fmt_bytes(total_found))
                                .size(28.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Selected: {} ({} items)",
                                    theme::fmt_bytes(selected_bytes),
                                    selected_count
                                ))
                                .size(12.5)
                                .strong()
                                .color(p.teal),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "Live ~/.local/bin symlinks & systemd services are auto-protected.",
                                )
                                .size(11.0)
                                .color(p.dim),
                            );
                        });
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::btn_secondary("Select None")).clicked() {
                        for t in &mut self.targets {
                            t.selected = false;
                        }
                    }
                    if ui.add(theme::btn_secondary("Select Aggressive")).clicked() {
                        for t in &mut self.targets {
                            if t.tier != CleanTier::Nuclear && t.bytes > 0 {
                                t.selected = true;
                            }
                        }
                    }
                    if ui.add(theme::btn_secondary("Safe Only")).clicked() {
                        for t in &mut self.targets {
                            t.selected = t.tier == CleanTier::Safe && t.bytes > 0;
                        }
                    }
                });
            });

            // Multi-segment footprint breakdown bar (Safe / Aggressive / Nuclear)
            if total_found > 0 {
                let safe_b: u64 = self.targets.iter().filter(|t| t.tier == CleanTier::Safe).map(|t| t.bytes).sum();
                let aggr_b: u64 = self.targets.iter().filter(|t| t.tier == CleanTier::Aggressive).map(|t| t.bytes).sum();
                let nuc_b: u64 = self.targets.iter().filter(|t| t.tier == CleanTier::Nuclear).map(|t| t.bytes).sum();
                ui.add_space(8.0);
                let (bar_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
                ui.painter().rect_filled(bar_r, Rounding::same(3.0), p.field);
                let mut x = bar_r.left();
                for (bytes, col) in [(safe_b, p.teal), (aggr_b, p.gold), (nuc_b, p.coral)] {
                    if bytes > 0 {
                        let w = (bar_r.width() * (bytes as f32 / total_found as f32)).max(4.0).min(bar_r.right() - x);
                        if w > 0.5 {
                            ui.painter().rect_filled(
                                Rect::from_min_size(Pos2::new(x, bar_r.top()), Vec2::new(w, bar_r.height())),
                                Rounding::same(2.5),
                                col,
                            );
                            x += w + 1.5;
                        }
                    }
                }
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (f, label) in [
                    (TierFilter::All, "All Targets"),
                    (TierFilter::Safe, "Safe"),
                    (TierFilter::Aggressive, "Aggressive"),
                    (TierFilter::Nuclear, "Nuclear (Build Caches)"),
                ] {
                    let active = self.tier_filter == f;
                    if ui.add(theme::btn_chip(label, active, false, false)).clicked() {
                        self.tier_filter = f;
                    }
                }
            });
        });

        ui.add_space(10.0);

        if self.scanning {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new("Scanning hidden caches, Flatpak, Rust target/, Gradle build/, pacman & systemd…")
                        .color(p.text_sec),
                );
            });
            ui.add_space(6.0);
        }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            clipboard_ui::drag_select_autoscroll(ui);
            ui.spacing_mut().item_spacing.y = 6.0;
            let max_bytes = self.targets.iter().map(|t| t.bytes).max().unwrap_or(1).max(1);
            for t in &mut self.targets {
                let show = match self.tier_filter {
                    TierFilter::All => true,
                    TierFilter::Safe => t.tier == CleanTier::Safe,
                    TierFilter::Aggressive => t.tier == CleanTier::Aggressive,
                    TierFilter::Nuclear => t.tier == CleanTier::Nuclear,
                };
                if !show {
                    continue;
                }
                let tier_col = match t.tier {
                    CleanTier::Safe => p.teal,
                    CleanTier::Aggressive => p.gold,
                    CleanTier::Nuclear => p.coral,
                };
                let frac = (t.bytes as f32 / max_bytes as f32).clamp(0.02, 1.0);
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (bar_r, _) = ui.allocate_exact_size(Vec2::new(3.0, 44.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar_r, Rounding::same(1.5), tier_col);
                        ui.checkbox(&mut t.selected, "");
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal_wrapped(|ui| {
                                theme::pill_badge(ui, t.tier.label(), tier_col);
                                ui.label(egui::RichText::new(&t.title).strong().size(13.5).color(p.text));
                                ui.label(egui::RichText::new(format!("·  {}", t.category)).size(11.5).color(p.dim));
                            });
                            ui.label(egui::RichText::new(&t.description).size(12.0).color(p.text_sec));
                            ui.label(egui::RichText::new(&t.path_hint).monospace().size(10.8).color(p.dim));

                            let bw = (ui.available_width() - 100.0).clamp(80.0, 320.0);
                            let (prog_r, _) = ui.allocate_exact_size(Vec2::new(bw, 3.0), egui::Sense::hover());
                            ui.painter().rect_filled(prog_r, Rounding::same(1.5), p.field);
                            let fill_r = Rect::from_min_size(prog_r.min, Vec2::new(prog_r.width() * frac, 3.0));
                            ui.painter().rect_filled(fill_r, Rounding::same(1.5), tier_col);

                            if let Some(st) = &t.last_status {
                                ui.label(egui::RichText::new(st).size(11.5).color(p.teal));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(theme::fmt_bytes(t.bytes))
                                    .monospace()
                                    .size(15.0)
                                    .strong()
                                    .color(if t.bytes > 1024 * 1024 * 1024 { p.gold } else { p.text }),
                            );
                        });
                    });
                });
            }
        });
    }

    fn show_diagnostics(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let s = self.telemetry.latest.clone();

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            clipboard_ui::drag_select_autoscroll(ui);
            // 1. HERO: System Weak-Point Benchmark & Stress Suite
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::section_eyebrow(ui, "HARDWARE WEAK-POINT STRESS SUITE");
                        ui.label(
                            egui::RichText::new("Measure bottlenecks before generating optimization scripts")
                                .size(15.0)
                                .strong()
                                .color(p.text),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                !self.audit_running,
                                theme::btn_primary(if self.audit_running {
                                    "Running Audit…"
                                } else {
                                    "Run Full Audit (5s)"
                                }),
                            )
                            .clicked()
                        {
                            self.start_full_audit();
                        }
                    });
                });

                if self.audit_running {
                    ui.add_space(10.0);
                    ui.add(
                        egui::ProgressBar::new(self.audit_progress)
                            .desired_height(7.0)
                            .fill(p.teal),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(&self.audit_stage).size(12.5).color(p.text_sec));
                    });
                } else if let Some(rep) = self.audit_report.clone() {
                    ui.add_space(12.0);
                    ui.columns(2, |cols| {
                        cols[0].horizontal(|ui| {
                            let (ring_r, _) = ui.allocate_exact_size(Vec2::new(112.0, 112.0), egui::Sense::hover());
                            theme::draw_score_ring(
                                ui.painter(),
                                ring_r.center(),
                                48.0,
                                Some(self.disp_score),
                                "HEALTH",
                            );
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 6.0;
                                subsystem_bar(ui, "CPU & Thermals", rep.cpu_score);
                                subsystem_bar(ui, "Memory & Swap", rep.memory_score);
                                subsystem_bar(ui, "Storage I/O", rep.storage_score);
                                subsystem_bar(ui, "Power & OS", rep.power_score);
                                subsystem_bar(ui, "Local AI", rep.ai_score);
                            });
                        });

                        theme::inset_frame().show(&mut cols[1], |ui| {
                            ui.columns(2, |mc| {
                                bench_kv(
                                    &mut mc[0],
                                    "CPU COMPUTE",
                                    &format!("{:.0} / {:.0} Mops/s", rep.cpu_single_mops, rep.cpu_multi_mops),
                                    &format!("Scaling {:.2}x ({} threads)", rep.cpu_scaling_ratio, rep.logical_cores),
                                );
                                bench_kv(
                                    &mut mc[1],
                                    "THERMAL DELTA",
                                    &match (rep.cpu_temp_before_c, rep.cpu_temp_peak_c) {
                                        (Some(a), Some(b)) => format!("{a:.0}°C -> {b:.0}°C"),
                                        _ => "Sensor n/a".into(),
                                    },
                                    &format!("Gov: {}", rep.cpu_governor),
                                );
                            });
                            ui.add_space(8.0);
                            ui.columns(2, |mc| {
                                bench_kv(
                                    &mut mc[0],
                                    "MEMORY BANDWIDTH",
                                    &format!("{:.1} GB/s", rep.mem_bandwidth_gbs),
                                    &format!("RAM {:.0}% · Swap {:.1} GiB", rep.mem_used_pct, rep.swap_used_gb),
                                );
                                bench_kv(
                                    &mut mc[1],
                                    "STORAGE I/O",
                                    &format!("{:.0}W / {:.0}R MB/s", rep.disk_write_mbs, rep.disk_read_mbs),
                                    &format!("Random 4K: {} IOPS", rep.disk_rand4k_iops),
                                );
                            });
                        });
                    });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        theme::section_eyebrow(
                            ui,
                            &format!(
                                "MEASURED WEAK POINTS & FINDINGS ({} DETECTED)",
                                rep.issue_count()
                            ),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(theme::btn_teal("Forge Script for These Weak Points ->"))
                                .clicked()
                            {
                                self.page = Page::Optimizer;
                                self.send_optimizer_prompt(
                                    "Analyze every detected weak point from my latest system audit and produce a safe, reversible optimization script addressing them in priority order.".into(),
                                );
                            }
                        });
                    });
                    ui.add_space(6.0);

                    for wp in &rep.weak_points {
                        let col = match wp.severity {
                            Severity::Critical => p.coral,
                            Severity::Warning => p.gold,
                            Severity::Optimal => p.teal,
                        };
                        theme::inset_frame().show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (b, _) = ui.allocate_exact_size(Vec2::new(3.0, 38.0), egui::Sense::hover());
                                ui.painter().rect_filled(b, Rounding::same(1.5), col);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.horizontal_wrapped(|ui| {
                                        theme::pill_badge(ui, wp.severity.label(), col);
                                        ui.label(egui::RichText::new(&wp.subsystem).size(11.0).color(p.dim));
                                        ui.label(egui::RichText::new(&wp.title).strong().size(13.0).color(p.text));
                                    });
                                    ui.label(
                                        egui::RichText::new(format!("Measured: {}", wp.evidence))
                                            .monospace()
                                            .size(11.2)
                                            .color(p.text_sec),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("Action: {}", wp.recommendation))
                                            .size(11.8)
                                            .color(p.dim),
                                    );
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                } else {
                    ui.add_space(8.0);
                    theme::inset_frame().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(
                                "Click 'Run Full Audit (5s)' to benchmark 5 subsystems: (1) CPU single/multi-core scaling & thermal spike, \
                                 (2) RAM bandwidth & swap pressure, (3) persistent disk sequential & 4K random IOPS, (4) battery wear, governor & failed services, \
                                 and (5) local LLM tok/s. Results feed straight into AURA-APEX.",
                            )
                            .size(12.5)
                            .color(p.text_sec),
                        );
                    });
                }
            });

            ui.add_space(12.0);

            // 2. Four Live Sparkline Cards (smoothly interpolated metrics)
            ui.columns(4, |cols| {
                spark_card(
                    &mut cols[0],
                    "CPU LOAD",
                    &format!("{:.1}%", self.disp_cpu),
                    &format!("Gov: {} · Load {}", s.cpu_governor, s.load_avg),
                    &self.telemetry.cpu_history,
                    100.0,
                    p.teal,
                );
                spark_card(
                    &mut cols[1],
                    "THERMALS",
                    &s.cpu_temp_c.map(|_| format!("{:.1}°C", self.disp_temp)).unwrap_or_else(|| "n/a".into()),
                    &format!(
                        "GPU {} · NVMe {}",
                        s.gpu_temp_c.map(|v| format!("{v:.0}°C")).unwrap_or_else(|| "-".into()),
                        s.nvme_temp_c.map(|v| format!("{v:.0}°C")).unwrap_or_else(|| "-".into()),
                    ),
                    &self.telemetry.temp_history,
                    105.0,
                    if self.disp_temp > 78.0 { p.coral } else { p.gold },
                );
                let mem_pct = if s.mem_total_gb > 0.1 { (self.disp_mem_gb / s.mem_total_gb) * 100.0 } else { 0.0 };
                spark_card(
                    &mut cols[2],
                    "MEMORY & SWAP",
                    &format!("{:.1} / {:.0} GiB", self.disp_mem_gb, s.mem_total_gb),
                    &format!("{:.0}% used · Swap {:.1} GiB", mem_pct, s.swap_used_gb),
                    &self.telemetry.mem_history,
                    100.0,
                    p.violet,
                );
                spark_card(
                    &mut cols[3],
                    "POWER & BATTERY",
                    &s.battery_pct.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "AC".into()),
                    &format!(
                        "{} · {}",
                        s.battery_status,
                        s.power_watts.map(|_| format!("{:.1} W", self.disp_watts)).unwrap_or_else(|| "- W".into())
                    ),
                    &self.telemetry.watt_history,
                    65.0,
                    p.gold,
                );
            });

            ui.add_space(12.0);

            // 3. Local Inference + Storage Mounts
            ui.columns(2, |cols| {
                theme::card_frame().show(&mut cols[0], |ui| {
                    ui.horizontal(|ui| {
                        theme::section_eyebrow(ui, "LOCAL INFERENCE BENCHMARK");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(!self.bench_running, theme::btn_secondary("Run LLM Bench")).clicked() {
                                self.start_bench_inference();
                            }
                            if ui.add(theme::btn_secondary("Probe")).clicked() {
                                self.start_probe_inference();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let inf = &self.telemetry.inference;
                    ui.horizontal(|ui| {
                        theme::pill_badge(
                            ui,
                            if inf.online { "ONLINE" } else { "OFFLINE" },
                            if inf.online { p.teal } else { p.coral },
                        );
                        ui.label(egui::RichText::new(&inf.endpoint_name).strong().color(p.text));
                    });
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(&inf.last_bench_note).size(12.2).color(p.text_sec));
                    if !inf.loaded_models.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!("Models: {}", inf.loaded_models.join(", ")))
                                .monospace()
                                .size(11.0)
                                .color(p.dim),
                        );
                    }
                });

                theme::card_frame().show(&mut cols[1], |ui| {
                    theme::section_eyebrow(ui, "STORAGE MOUNTS");
                    ui.add_space(6.0);
                    for m in &s.mounts {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&m.mount).monospace().strong().color(p.text));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{:.1} GiB free / {:.0} GiB ({:.0}%)",
                                        m.avail_gb, m.total_gb, m.used_pct
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(if m.used_pct > 85.0 { p.coral } else { p.text_sec }),
                                );
                            });
                        });
                        let col = if m.used_pct > 85.0 { p.coral } else if m.used_pct > 75.0 { p.gold } else { p.teal };
                        ui.add(
                            egui::ProgressBar::new((m.used_pct / 100.0).clamp(0.0, 1.0))
                                .desired_height(5.0)
                                .fill(col),
                        );
                        ui.add_space(4.0);
                    }
                });
            });

            ui.add_space(12.0);

            // 4. Top Processes
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                theme::section_eyebrow(ui, "TOP MEMORY & CPU PROCESSES");
                ui.add_space(6.0);
                for proc_item in &s.top_procs {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{:>6}", proc_item.pid)).monospace().size(11.5).color(p.dim));
                        ui.label(egui::RichText::new(&proc_item.name).strong().size(12.5).color(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("{:>6.0} MiB", proc_item.mem_mb))
                                    .monospace()
                                    .size(12.0)
                                    .color(p.gold),
                            );
                            ui.label(
                                egui::RichText::new(format!("{:>5.1}% CPU", proc_item.cpu_pct))
                                    .monospace()
                                    .size(12.0)
                                    .color(p.teal),
                            );
                        });
                    });
                }
            });
        });
    }

    fn show_optimizer(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let (status_lbl, status_ok) = self.optimizer.config.active_status_label(self.telemetry.inference.online);

        // 1. Provider Status + API Keys Drawer + Presets
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                theme::pill_badge(ui, &status_lbl, if status_ok { p.teal } else { p.gold });
                if let Some(rep) = &self.audit_report {
                    theme::pill_badge(
                        ui,
                        &format!("Audit Attached · {}/100 ({} issues)", rep.overall_score, rep.issue_count()),
                        theme::score_color(rep.overall_score),
                    );
                } else {
                    theme::pill_badge(ui, "Live telemetry only (run audit for full test data)", p.dim);
                }
                ui.checkbox(&mut self.optimizer.speak_replies, "Speak replies (ElevenLabs)");
            });

            if self.optimizer.show_key_panel {
                ui.add_space(10.0);
                theme::inset_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        theme::section_eyebrow(ui, "PROVIDER, MODEL & API KEY CONFIGURATION");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.checkbox(&mut self.optimizer.reveal_keys, "Show keys");
                            ui.label(
                                egui::RichText::new(optimizer::OptimizerConfig::config_path().display().to_string())
                                    .monospace()
                                    .size(10.5)
                                    .color(p.dim),
                            );
                        });
                    });

                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for prov in ProviderKind::ALL {
                            let active = self.optimizer.config.provider == prov;
                            let has_k = prov != ProviderKind::Auto
                                && prov != ProviderKind::LocalCustom
                                && self.optimizer.config.resolve_key(prov).is_some();
                            let lbl = if has_k {
                                format!("{} *", prov.label())
                            } else {
                                prov.label().to_string()
                            };
                            if ui.add(theme::btn_chip(lbl, active, false, false)).clicked() {
                                self.optimizer.config.provider = prov;
                                self.optimizer.key_test_status = None;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    let cur_prov = self.optimizer.config.provider;
                    if cur_prov == ProviderKind::Auto {
                        ui.label(
                            egui::RichText::new(
                                "Auto tries a local LLM first, then OpenCode Go, OpenRouter, Gemini, Groq, DeepSeek, OpenAI, or Anthropic (* = key detected). Click any provider tab above to pick a specific model or paste its API key.",
                            )
                            .size(12.0)
                            .color(p.text_sec),
                        );
                    } else {
                        if cur_prov == ProviderKind::LocalCustom {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Base URL:").size(12.0).color(p.text_sec));
                                clipboard_ui::text_edit(
                                    ui,
                                    &mut self.optimizer.config.custom_base_url,
                                    clipboard_ui::EditSpec::singleline()
                                        .width(360.0)
                                        .hint("http://127.0.0.1:1234/v1"),
                                );
                            });
                            ui.add_space(4.0);
                        }

                        let detected_src = self.optimizer.config.resolve_key(cur_prov).map(|(_, s)| s);
                        if let Some(field) = self.optimizer.config.key_field_mut(cur_prov) {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{} API Key:", cur_prov.label()))
                                        .size(12.0)
                                        .strong()
                                        .color(p.text),
                                );
                                clipboard_ui::text_edit(
                                    ui,
                                    field,
                                    clipboard_ui::EditSpec::singleline()
                                        .password(!self.optimizer.reveal_keys)
                                        .width(360.0)
                                        .hint(if detected_src == Some("from ~/.aura / env") {
                                            "Auto-loaded from ~/.aura (paste to override)"
                                        } else {
                                            "Paste API key"
                                        }),
                                );
                                if let Some(src) = detected_src {
                                    theme::pill_badge(ui, src, p.teal);
                                }
                            });
                        }

                        ui.add_space(6.0);
                        let default_m = cur_prov.default_model();
                        let default_hint = format!("Default: {default_m}");
                        let mut fetch_clicked = false;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Model:").size(12.0).strong().color(p.text));
                            let m_field = self.optimizer.config.model_field_mut(cur_prov);
                            clipboard_ui::text_edit(
                                ui,
                                m_field,
                                clipboard_ui::EditSpec::singleline()
                                    .width(290.0)
                                    .hint(&default_hint),
                            );
                            if ui
                                .add_enabled(
                                    !self.optimizer.fetching_models,
                                    theme::btn_secondary(if self.optimizer.fetching_models {
                                        "Fetching…"
                                    } else {
                                        "Fetch Live Models"
                                    }),
                                )
                                .clicked()
                            {
                                fetch_clicked = true;
                            }
                        });
                        if fetch_clicked {
                            let _ = self.optimizer.config.save();
                            self.start_fetch_models(cur_prov);
                        }

                        // Clickable live-fetched OR preset model chips for this provider
                        let live_list = self.optimizer.fetched_models.get(cur_prov.id()).cloned();
                        let chips: Vec<String> = match live_list {
                            Some(v) if !v.is_empty() => v.into_iter().take(12).collect(),
                            _ => cur_prov.preset_models().iter().map(|s| s.to_string()).collect(),
                        };
                        if !chips.is_empty() {
                            ui.add_space(4.0);
                            let active_model = self.optimizer.config.model_for(cur_prov);
                            let mut picked: Option<String> = None;
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                                for m in &chips {
                                    let is_cur = active_model == *m;
                                    if ui.add(theme::btn_chip(m, is_cur, true, true)).clicked() {
                                        picked = Some(m.clone());
                                    }
                                }
                            });
                            if let Some(m) = picked {
                                *self.optimizer.config.model_field_mut(cur_prov) = m;
                            }
                        }
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("ElevenLabs Key (voice):").size(11.5).color(p.dim));
                        clipboard_ui::text_edit(
                            ui,
                            &mut self.optimizer.config.elevenlabs_key,
                            clipboard_ui::EditSpec::singleline()
                                .password(!self.optimizer.reveal_keys)
                                .width(260.0)
                                .hint("Optional — spoken replies"),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::btn_primary("Save Keys")).clicked() {
                            match self.optimizer.config.save() {
                                Ok(()) => {
                                    self.banner = Some((true, "Saved API configuration (0600).".into()));
                                }
                                Err(e) => {
                                    self.banner = Some((false, format!("Could not save config: {e}")));
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                !self.optimizer.testing_key,
                                theme::btn_teal(if self.optimizer.testing_key {
                                    "Testing…"
                                } else {
                                    "Test Connection"
                                }),
                            )
                            .clicked()
                        {
                            let _ = self.optimizer.config.save();
                            self.start_test_provider_key();
                        }
                        if let Some((ok, msg)) = &self.optimizer.key_test_status {
                            ui.label(
                                egui::RichText::new(msg)
                                    .size(12.0)
                                    .strong()
                                    .color(if *ok { p.teal } else { p.coral }),
                            );
                        }
                    });
                });
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (label, goal) in [
                    (
                        "Fix Weak Points",
                        "Review my latest measured weak-point audit report and generate one safe script that fixes the most impactful bottlenecks.",
                    ),
                    (
                        "Trip Battery Mode",
                        "I am going on a trip and need maximum battery endurance. Use my live power draw, governor, and audit data to generate a reversible battery profile script.",
                    ),
                    (
                        "Cool & Quiet",
                        "Lower my CPU/GPU thermal spikes and fan noise based on my live temperature and stress readings.",
                    ),
                    (
                        "Local LLM Boost",
                        "Optimize governor, RAM, swap, and background services for maximum local inference tok/s on this hardware.",
                    ),
                    (
                        "Safe Disk Recovery",
                        "Write a safe script to reclaim disk headroom on my tightest mount without breaking live tools.",
                    ),
                ] {
                    if ui.add(theme::btn_secondary(label)).clicked() {
                        self.send_optimizer_prompt(goal.into());
                    }
                }
            });
        });

        ui.add_space(8.0);

        // 2. Collapsible Resizable Integrated Terminal Drawer (paste & run scripts immediately!)
        if self.terminal.open {
            egui::TopBottomPanel::bottom("opt-terminal-drawer")
                .resizable(true)
                .default_height(240.0)
                .height_range(165.0..=440.0)
                .frame(egui::Frame::none().inner_margin(egui::Margin {
                    left: 0.0,
                    right: 0.0,
                    top: 6.0,
                    bottom: 0.0,
                }))
                .show_inside(ui, |ui| {
                    self.show_terminal_drawer(ui);
                });
        }

        // 3. Unified Aura Harness Composer Capsule pinned above terminal / bottom
        egui::TopBottomPanel::bottom("opt-composer")
            .frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(0.0, 6.0)))
            .show_inside(ui, |ui| {
                egui::Frame::none()
                    .fill(p.field)
                    .stroke(Stroke::new(1.0_f32, p.border_strong))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let resp = clipboard_ui::text_edit(
                                ui,
                                &mut self.optimizer.prompt,
                                clipboard_ui::EditSpec::singleline()
                                    .frame(false)
                                    .width((ui.available_width() - 125.0).max(180.0))
                                    .hint("Ask Aura to optimize or diagnose…"),
                            );
                            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ui
                                .add_enabled(
                                    !self.optimizer.busy,
                                    theme::btn_primary(if self.optimizer.busy {
                                        "Forging…"
                                    } else {
                                        "Ask & Forge"
                                    }),
                                )
                                .clicked()
                                || enter)
                                && !self.optimizer.busy
                            {
                                let pr = std::mem::take(&mut self.optimizer.prompt);
                                self.send_optimizer_prompt(pr);
                            }
                        });
                    });
                if let Some(err) = &self.optimizer.last_error {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(err).color(p.coral).size(12.0));
                }
            });

        // 3. Conversation & Script Forge Stream
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .drag_to_scroll(false)
            .show(ui, |ui| {
            clipboard_ui::drag_select_autoscroll(ui);
            ui.spacing_mut().item_spacing.y = 8.0;
            let turns = self.optimizer.turns.clone();
            for turn in turns {
                let is_user = turn.role == "user";
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        theme::pill_badge(
                            ui,
                            if is_user { "YOU" } else { "AURA OPTIMIZER" },
                            if is_user { p.gold } else { p.teal },
                        );
                        if let Some(b) = &turn.backend {
                            ui.label(egui::RichText::new(b).size(11.0).color(p.dim));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(theme::btn_small("Copy Reply")).clicked() {
                                self.vault.copy_to_system(&turn.text);
                                self.banner = Some((true, "Copied reply to clipboard.".into()));
                            }
                        });
                    });
                    ui.add_space(5.0);
                    let mut reply_view = turn.text.clone();
                    clipboard_ui::text_edit(
                        ui,
                        &mut reply_view,
                        clipboard_ui::EditSpec::multiline(2)
                            .frame(false)
                            .read_only(),
                    );
                    if let Some(sc) = &turn.script {
                        ui.add_space(8.0);
                        theme::inset_frame().show(ui, |ui| {
                            let mut code = sc.clone();
                            clipboard_ui::text_edit(
                                ui,
                                &mut code,
                                clipboard_ui::EditSpec::multiline(4)
                                    .frame(false)
                                    .monospace(11.8)
                                    .read_only(),
                            );
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(theme::btn_teal("Send to Terminal")).clicked() {
                                self.terminal.load_script(sc);
                                self.banner = Some((
                                    true,
                                    "Loaded script into terminal below — review and click Run Script.".into(),
                                ));
                            }
                            if ui.add(theme::btn_primary("Copy Script")).clicked() {
                                self.vault.copy_to_system(sc);
                                self.banner = Some((true, "Copied script to clipboard.".into()));
                            }
                            if ui.add(theme::btn_secondary("Pin to Clipboard Vault")).clicked() {
                                self.vault.add_entry("Pinned Optimizer Script", "Script", sc, true);
                                self.banner = Some((true, "Pinned script to Clipboard Vault.".into()));
                            }
                        });
                    }
                });
            }
        });
    }

    fn show_terminal_drawer(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();
        let shell_label = if cfg!(target_os = "windows") {
            "POWERSHELL"
        } else {
            "BASH"
        };

        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Top bar: Terminal title, cwd, status pill, and 3D action keycaps
            ui.horizontal_wrapped(|ui| {
                theme::pill_badge(ui, &format!(">_ TERMINAL · {shell_label}"), p.teal);
                ui.label(
                    egui::RichText::new(self.terminal.cwd.display().to_string())
                        .monospace()
                        .size(11.0)
                        .color(p.dim),
                );
                if self.terminal.running {
                    theme::pill_badge(ui, "RUNNING", p.gold);
                } else if let Some(code) = self.terminal.last_exit {
                    theme::pill_badge(
                        ui,
                        &format!("EXIT {code}"),
                        if code == 0 { p.teal } else { p.coral },
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::btn_small("Hide")).clicked() {
                        self.terminal.open = false;
                    }
                    if ui.add(theme::btn_small("Clear")).clicked() {
                        self.terminal.clear_output();
                    }
                    if ui.add(theme::btn_small("Copy Output")).clicked() {
                        let out = self.terminal.output.clone();
                        self.vault.copy_to_system(&out);
                        self.banner = Some((true, "Copied terminal output.".into()));
                    }
                    if self.terminal.running && ui.add(theme::btn_small("Stop")).clicked() {
                        self.terminal.stop_running();
                    }
                    if ui.add(theme::btn_secondary("Paste")).clicked() {
                        if let Some(txt) = clipboard_ui::paste_fast() {
                            self.terminal.input = txt;
                        }
                    }
                    if ui
                        .add_enabled(
                            !self.terminal.running && !self.terminal.input.trim().is_empty(),
                            theme::btn_teal(if self.terminal.running {
                                "Running…"
                            } else {
                                "Run Script"
                            }),
                        )
                        .clicked()
                    {
                        self.terminal.run_current();
                    }
                });
            });

            ui.add_space(6.0);

            // 2-column split: Left = Paste / Edit script box, Right = Live streaming output
            let body_h = (ui.available_height() - 4.0).max(95.0);
            ui.columns(2, |cols| {
                // Left: Script / command input
                theme::inset_frame().show(&mut cols[0], |ui| {
                    ui.set_min_height(body_h - 16.0);
                    egui::ScrollArea::vertical()
                        .id_salt("opt-term-in-scroll")
                        .max_height(body_h - 18.0)
                        .drag_to_scroll(false)
                        .show(ui, |ui| {
                            clipboard_ui::drag_select_autoscroll(ui);
                            let resp = clipboard_ui::text_edit(
                                ui,
                                &mut self.terminal.input,
                                clipboard_ui::EditSpec::multiline(5)
                                    .frame(false)
                                    .monospace(11.8)
                                    .hint("Paste script or type command here… (Ctrl+Enter to run)"),
                            );
                            let ctrl_enter = resp.has_focus()
                                && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                            if ctrl_enter && !self.terminal.running {
                                self.terminal.run_current();
                            }
                        });
                });

                // Right: Live streaming output log
                theme::inset_frame().show(&mut cols[1], |ui| {
                    ui.set_min_height(body_h - 16.0);
                    egui::ScrollArea::vertical()
                        .id_salt("opt-term-out-scroll")
                        .max_height(body_h - 18.0)
                        .stick_to_bottom(true)
                        .drag_to_scroll(false)
                        .show(ui, |ui| {
                            clipboard_ui::drag_select_autoscroll(ui);
                            let mut out_view = self.terminal.output.clone();
                            clipboard_ui::text_edit(
                                ui,
                                &mut out_view,
                                clipboard_ui::EditSpec::multiline(5)
                                    .frame(false)
                                    .monospace(11.4)
                                    .read_only(),
                            );
                        });
                });
            });
        });
    }

    fn show_schedules(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .drag_to_scroll(false)
            .show(ui, |ui| {
                clipboard_ui::drag_select_autoscroll(ui);
                // Top 2 Schedule Control Cards side-by-side
            ui.columns(2, |cols| {
                // 1. Low-Level Safe Cleaner Schedule
                theme::card_frame().show(&mut cols[0], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        theme::section_eyebrow(ui, "LOW-LEVEL SAFE CLEANER");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            theme::pill_badge(
                                ui,
                                if self.timer_status.safe_active { "ACTIVE" } else { "OFF" },
                                if self.timer_status.safe_active { p.teal } else { p.dim },
                            );
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Automatic Safe-Tier Sweep")
                            .size(15.5)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Runs headless in background (`AURA-APEX --run-safe-clean`). Touches ONLY Safe caches, temp files, thumbnails, and crash dumps — never build caches or symlinks.",
                        )
                        .size(12.0)
                        .color(p.text_sec),
                    );
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.sched_cfg.safe_clean_enabled, "Enable scheduled low-level safe sweep");
                    ui.add_space(6.0);

                    ui.horizontal_wrapped(|ui| {
                        for cad in Cadence::ALL {
                            let active = self.sched_cfg.safe_clean_cadence == cad;
                            if ui.add(theme::btn_chip(cad.label(), active, false, false)).clicked() {
                                self.sched_cfg.safe_clean_cadence = cad;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    theme::inset_frame().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!("Next fire: {}", self.timer_status.safe_next))
                                .monospace()
                                .size(11.2)
                                .color(p.text_sec),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::btn_primary("Save Safe Schedule")).clicked() {
                            match scheduler::apply_schedules(&self.sched_cfg) {
                                Ok(msg) => {
                                    self.banner = Some((true, msg));
                                    self.refresh_schedule_state();
                                }
                                Err(e) => self.banner = Some((false, e)),
                            }
                        }
                        if ui
                            .add_enabled(
                                !self.sched_job_running,
                                theme::btn_teal(if self.sched_job_running {
                                    "Running…"
                                } else {
                                    "Run Safe Clean Now"
                                }),
                            )
                            .clicked()
                        {
                            self.start_scheduled_safe_clean_now();
                        }
                    });
                });

                // 2. Scheduled AI Health Agent
                theme::card_frame().show(&mut cols[1], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        theme::section_eyebrow(ui, "SCHEDULED AI HEALTH AGENT");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            theme::pill_badge(
                                ui,
                                if self.timer_status.agent_active { "ACTIVE" } else { "OFF" },
                                if self.timer_status.agent_active { p.teal } else { p.dim },
                            );
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Autonomous Weak-Point Audit Agent")
                            .size(15.5)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Runs the 5-subsystem hardware audit headless (`--run-agent-audit`), asks your configured Optimizer model to diagnose bottlenecks, saves a Markdown report, and pins the script.",
                        )
                        .size(12.0)
                        .color(p.text_sec),
                    );
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.sched_cfg.agent_enabled, "Enable scheduled AI health agent");
                    ui.checkbox(&mut self.sched_cfg.agent_auto_pin, "Auto-pin generated script to Clipboard Vault");
                    ui.add_space(6.0);

                    ui.horizontal_wrapped(|ui| {
                        for cad in Cadence::ALL {
                            let active = self.sched_cfg.agent_cadence == cad;
                            if ui.add(theme::btn_chip(cad.label(), active, false, false)).clicked() {
                                self.sched_cfg.agent_cadence = cad;
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Agent Mission Prompt:").size(11.5).color(p.dim));
                    clipboard_ui::text_edit(
                        ui,
                        &mut self.sched_cfg.agent_goal,
                        clipboard_ui::EditSpec::multiline(2)
                            .hint("Describe what the scheduled agent should audit and prepare…"),
                    );

                    ui.add_space(6.0);
                    theme::inset_frame().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(format!("Next fire: {}", self.timer_status.agent_next))
                                .monospace()
                                .size(11.2)
                                .color(p.text_sec),
                        );
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::btn_primary("Save Agent Schedule")).clicked() {
                            match scheduler::apply_schedules(&self.sched_cfg) {
                                Ok(msg) => {
                                    self.banner = Some((true, msg));
                                    self.refresh_schedule_state();
                                }
                                Err(e) => self.banner = Some((false, e)),
                            }
                        }
                        if ui
                            .add_enabled(
                                !self.sched_job_running,
                                theme::btn_teal(if self.sched_job_running {
                                    "Running…"
                                } else {
                                    "Run Agent Now"
                                }),
                            )
                            .clicked()
                        {
                            let _ = self.sched_cfg.save();
                            self.start_scheduled_agent_now();
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // 3. Recent Schedule Activity Log
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::section_eyebrow(ui, "RECENT SCHEDULED RUNS");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(scheduler::log_path().display().to_string())
                                .monospace()
                                .size(10.5)
                                .color(p.dim),
                        );
                    });
                });
                ui.add_space(6.0);
                if self.sched_logs.is_empty() {
                    ui.label(
                        egui::RichText::new("No scheduled runs recorded yet. Click 'Run Safe Clean Now' or 'Run Agent Now' to test.")
                            .size(12.2)
                            .color(p.dim),
                    );
                } else {
                    theme::inset_frame().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        for line in &self.sched_logs {
                            ui.label(egui::RichText::new(line).monospace().size(11.2).color(p.text_sec));
                        }
                    });
                }
            });

            // 4. Latest Agent Report Preview
            if let Some(md) = self.latest_agent_md.clone() {
                ui.add_space(12.0);
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        theme::section_eyebrow(ui, "LATEST SCHEDULED AGENT REPORT");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(sc) = optimizer::extract_code_block(&md) {
                                if ui.add(theme::btn_teal("Send to Terminal")).clicked() {
                                    self.terminal.load_script(&sc);
                                    self.page = Page::Optimizer;
                                    self.banner = Some((
                                        true,
                                        "Loaded scheduled agent script into Optimizer terminal.".into(),
                                    ));
                                }
                                if ui.add(theme::btn_primary("Copy Latest Script")).clicked() {
                                    self.vault.copy_to_system(&sc);
                                    self.banner = Some((true, "Copied latest scheduled agent script.".into()));
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);
                    theme::inset_frame().show(ui, |ui| {
                        let mut view = md.clone();
                        clipboard_ui::text_edit(
                            ui,
                            &mut view,
                            clipboard_ui::EditSpec::multiline(8)
                                .frame(false)
                                .monospace(11.4)
                                .read_only(),
                        );
                    });
                });
            }
        });
    }

    fn show_clipboard(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette();

        // Vault Curator · Daily Recall Report Card
        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::section_eyebrow(ui, "VAULT CURATOR  ·  DAILY WORK RECALL REPORT");
                if !self.curator.provider_used.is_empty() {
                    theme::pill_badge(ui, &self.curator.provider_used, p.teal);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle = if self.curator.open { "Hide" } else { "Show" };
                    if ui.add(theme::btn_small(toggle)).clicked() {
                        self.curator.open = !self.curator.open;
                    }
                    if !self.curator.report.is_empty()
                        && ui.add(theme::btn_small("Copy Report")).clicked()
                    {
                        self.vault.copy_to_system(&self.curator.report);
                        self.banner = Some((true, "Copied Daily Recall Report to clipboard.".into()));
                    }
                    for (sc, lbl) in [(CuratorScope::Today, "Today"), (CuratorScope::All, "All Vault")] {
                        let btn = if self.curator.scope == sc {
                            theme::btn_teal(lbl)
                        } else {
                            theme::btn_small(lbl)
                        };
                        if ui.add(btn).clicked() {
                            self.curator.scope = sc;
                        }
                    }
                });
            });
            ui.add_space(3.0);
            ui.label(egui::RichText::new(&self.curator.status).size(11.0).color(p.text_sec));

            if self.curator.open && !self.curator.report.is_empty() {
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("vault-curator-report")
                    .max_height(210.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut buf = self.curator.report.clone();
                        ui.add(
                            egui::TextEdit::multiline(&mut buf)
                                .desired_width(f32::INFINITY)
                                .frame(false)
                                .interactive(true),
                        );
                    });
            }
        });
        ui.add_space(10.0);

        // 3-Tier Vault Selector: Free | Frozen (No-Delete) | PIN Vault (Secrets)
        let free_n = self.vault.entries.iter().filter(|e| e.tier == VaultTier::Free).count();
        let frozen_n = self.vault.entries.iter().filter(|e| e.tier == VaultTier::Frozen).count();
        let pin_n = self.vault.entries.iter().filter(|e| e.tier == VaultTier::PinVault).count();

        ui.horizontal(|ui| {
            for (tier, lbl) in [
                (VaultTier::Free, format!("Free ({free_n})")),
                (VaultTier::Frozen, format!("Frozen · No-Delete ({frozen_n})")),
                (
                    VaultTier::PinVault,
                    format!(
                        "PIN Vault ({pin_n}) {}",
                        if self.vault.pin_unlocked { "🔓" } else { "🔒" }
                    ),
                ),
            ] {
                let btn = if self.vault.active_tier == tier {
                    theme::btn_teal(&lbl)
                } else {
                    theme::btn_secondary(&lbl)
                };
                if ui.add(btn).clicked() {
                    self.vault.active_tier = tier;
                }
            }
            if self.vault.active_tier == VaultTier::PinVault && self.vault.pin_unlocked {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::btn_small("Lock PIN Vault")).clicked() {
                        self.vault.lock_pin();
                    }
                });
            }
        });
        ui.add_space(8.0);

        // PIN Gate for Tier 3 (PIN Vault)
        if self.vault.active_tier == VaultTier::PinVault && !self.vault.pin_unlocked {
            theme::card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                theme::section_eyebrow(ui, "PIN VAULT  ·  ENCRYPTED SECRETS & API KEYS");
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&self.vault.pin_status).size(12.0).color(p.text_sec));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let has_pin = self.vault.has_pin();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.vault.pin_input)
                            .password(true)
                            .desired_width(180.0)
                            .hint_text(if has_pin { "Enter PIN" } else { "Create 4+ digit PIN" }),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let lbl = if has_pin { "Unlock Vault" } else { "Set PIN & Unlock" };
                    if ui.add(theme::btn_primary(lbl)).clicked() || enter {
                        self.vault.submit_pin();
                    }
                });
            });
            return;
        }

        theme::card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                clipboard_ui::text_edit(
                    ui,
                    &mut self.vault.draft_title,
                    clipboard_ui::EditSpec::singleline()
                        .width(180.0)
                        .hint(if self.vault.active_tier == VaultTier::PinVault {
                            "Secret / Key name"
                        } else {
                            "Snippet title"
                        }),
                );
                clipboard_ui::text_edit(
                    ui,
                    &mut self.vault.draft_text,
                    clipboard_ui::EditSpec::singleline()
                        .width((ui.available_width() - 330.0).max(160.0))
                        .hint(if self.vault.active_tier == VaultTier::PinVault {
                            "API key, token, or credential"
                        } else {
                            "Paste command, note, or file path"
                        }),
                );
                let save_lbl = match self.vault.active_tier {
                    VaultTier::Free => "Save Clip",
                    VaultTier::Frozen => "Save Frozen",
                    VaultTier::PinVault => "Lock Secret",
                };
                if ui.add(theme::btn_primary(save_lbl)).clicked() && !self.vault.draft_text.trim().is_empty() {
                    let t = if self.vault.draft_title.trim().is_empty() {
                        "Saved Entry".into()
                    } else {
                        std::mem::take(&mut self.vault.draft_title)
                    };
                    let body = std::mem::take(&mut self.vault.draft_text);
                    let tier = self.vault.active_tier;
                    let tag = match tier {
                        VaultTier::Free => "Note",
                        VaultTier::Frozen => "Frozen",
                        VaultTier::PinVault => "Secret",
                    };
                    self.vault.add_rich_entry(
                        &t,
                        tag,
                        &body,
                        tier == VaultTier::Frozen,
                        tier,
                        clipboard_vault::MediaKind::Text,
                        None,
                        None,
                    );
                }
                clipboard_ui::text_edit(
                    ui,
                    &mut self.vault.search,
                    clipboard_ui::EditSpec::singleline()
                        .width(160.0)
                        .hint("Filter vault"),
                );
            });
        });

        ui.add_space(8.0);

        let q = self.vault.search.trim().to_lowercase();
        let active_tier = self.vault.active_tier;
        let mut copy_req: Option<String> = None;
        let mut del_id: Option<u64> = None;
        let mut move_tier: Option<(u64, VaultTier)> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            clipboard_ui::drag_select_autoscroll(ui);
            ui.spacing_mut().item_spacing.y = 7.0;
            for entry in &self.vault.entries {
                if entry.tier != active_tier {
                    continue;
                }
                if !q.is_empty()
                    && !entry.title.to_lowercase().contains(&q)
                    && !entry.text.to_lowercase().contains(&q)
                {
                    continue;
                }
                theme::card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let badge_col = match entry.tier {
                            VaultTier::Free => p.teal,
                            VaultTier::Frozen => p.gold,
                            VaultTier::PinVault => p.coral,
                        };
                        theme::pill_badge(ui, &entry.tag, badge_col);
                        ui.label(egui::RichText::new(&entry.title).strong().color(p.text));
                        ui.label(egui::RichText::new(&entry.timestamp).size(10.5).color(p.dim));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if entry.tier != VaultTier::Frozen {
                                if ui.add(theme::btn_small("Remove")).clicked() {
                                    del_id = Some(entry.id);
                                }
                            }
                            if entry.tier == VaultTier::Free {
                                if ui.add(theme::btn_small("PIN Vault")).clicked() {
                                    move_tier = Some((entry.id, VaultTier::PinVault));
                                }
                                if ui.add(theme::btn_small("Freeze")).clicked() {
                                    move_tier = Some((entry.id, VaultTier::Frozen));
                                }
                            }
                            if ui.add(theme::btn_secondary("Copy")).clicked() {
                                copy_req = Some(entry.text.clone());
                            }
                        });
                    });
                    if let Some(ref mp) = entry.media_path {
                        ui.label(egui::RichText::new(format!("Media: {mp}")).monospace().size(10.5).color(p.teal));
                    }
                    ui.add_space(5.0);
                    theme::inset_frame().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(egui::RichText::new(&entry.text).monospace().size(11.5).color(p.text_sec));
                    });
                });
            }
        });

        if let Some(txt) = copy_req {
            self.vault.copy_to_system(&txt);
            self.banner = Some((true, "Copied to system clipboard.".into()));
        }
        if let Some(id) = del_id {
            self.vault.remove(id);
        }
        if let Some((id, tier)) = move_tier {
            self.vault.set_tier(id, tier);
        }
    }
}

fn subsystem_bar(ui: &mut egui::Ui, label: &str, score: u8) {
    let p = theme::palette();
    let col = theme::score_color(score);
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(108.0, 14.0),
            egui::Label::new(egui::RichText::new(label).size(11.5).color(p.text_sec)),
        );
        let bw = (ui.available_width() - 42.0).clamp(50.0, 160.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(bw, 5.0), egui::Sense::hover());
        ui.painter().rect_filled(r, Rounding::same(2.5), p.field);
        let fill = Rect::from_min_size(r.min, Vec2::new(r.width() * (score as f32 / 100.0), 5.0));
        ui.painter().rect_filled(fill, Rounding::same(2.5), col);
        ui.label(egui::RichText::new(format!("{score:>3}")).monospace().size(11.5).strong().color(col));
    });
}

fn bench_kv(ui: &mut egui::Ui, label: &str, val: &str, sub: &str) {
    let p = theme::palette();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.5;
        ui.label(egui::RichText::new(label).size(10.0).strong().color(p.dim));
        ui.label(egui::RichText::new(val).monospace().size(13.5).strong().color(p.text));
        ui.label(egui::RichText::new(sub).size(11.0).color(p.text_sec));
    });
}

fn spark_card(
    ui: &mut egui::Ui,
    title: &str,
    big_val: &str,
    sub: &str,
    history: &std::collections::VecDeque<f32>,
    max_val: f32,
    color: Color32,
) {
    let p_theme = theme::palette();
    theme::card_frame().show(ui, |ui| {
        ui.label(egui::RichText::new(title).size(10.2).strong().color(p_theme.dim));
        ui.label(egui::RichText::new(big_val).monospace().size(22.0).strong().color(color));
        ui.label(egui::RichText::new(sub).size(11.0).color(p_theme.text_sec));
        ui.add_space(6.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, Rounding::same(7.0), p_theme.field);
        p.rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.0_f32, p_theme.border_subtle));
        for frac in [0.33_f32, 0.66_f32] {
            let y = rect.top() + rect.height() * frac;
            p.line_segment(
                [Pos2::new(rect.left() + 4.0, y), Pos2::new(rect.right() - 4.0, y)],
                Stroke::new(1.0_f32, p_theme.border_subtle),
            );
        }
        if history.len() >= 2 {
            let step = rect.width() / (history.len() - 1) as f32;
            let pts: Vec<Pos2> = history
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let norm = (v / max_val).clamp(0.0, 1.0);
                    Pos2::new(rect.left() + i as f32 * step, rect.bottom() - 4.0 - norm * (rect.height() - 8.0))
                })
                .collect();
            let fill_col = color.gamma_multiply(0.16);
            for w in pts.windows(2) {
                let poly = vec![
                    w[0],
                    w[1],
                    Pos2::new(w[1].x, rect.bottom() - 2.0),
                    Pos2::new(w[0].x, rect.bottom() - 2.0),
                ];
                p.add(egui::Shape::convex_polygon(poly, fill_col, Stroke::NONE));
            }
            p.add(egui::Shape::line(pts.clone(), Stroke::new(2.0_f32, color)));
            if let Some(&last) = pts.last() {
                p.circle_filled(last, 4.0, color.gamma_multiply(0.28));
                p.circle_filled(last, 2.2, color);
            }
        }
    });
}

fn main() -> eframe::Result<()> {
    // Headless CLI entrypoints used by systemd timers / Windows Task Scheduler
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--run-safe-clean") {
        match scheduler::run_safe_clean_now() {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("AURA-APEX safe-clean error: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--run-agent-audit") {
        let cfg = ScheduleConfig::load();
        match scheduler::run_agent_audit_now(None, cfg.agent_auto_pin) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("AURA-APEX agent-audit error: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([980.0, 660.0])
        .with_app_id("aura-apex")
        .with_title("AURA-APEX · Aura Circle Studio");

    if let Some(icon) = theme::load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        })),
        ..Default::default()
    };

    eframe::run_native(
        "AURA-APEX",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
