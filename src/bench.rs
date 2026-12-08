use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use chrono::Local;
use reqwest::blocking::Client;

use crate::telemetry::{self, TelemetrySnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Critical,
    Warning,
    Optimal,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Critical => "CRITICAL",
            Severity::Warning => "WEAK POINT",
            Severity::Optimal => "HEALTHY",
        }
    }
}

#[derive(Clone, Debug)]
pub struct WeakPoint {
    pub severity: Severity,
    pub subsystem: String,
    pub title: String,
    pub evidence: String,
    pub recommendation: String,
}

#[derive(Clone, Debug)]
pub struct SystemAuditReport {
    pub timestamp: String,
    pub os_label: String,
    pub logical_cores: usize,

    pub overall_score: u8,
    pub cpu_score: u8,
    pub memory_score: u8,
    pub storage_score: u8,
    pub power_score: u8,
    pub ai_score: u8,

    // Measured numbers
    pub cpu_single_mops: f64,
    pub cpu_multi_mops: f64,
    pub cpu_scaling_ratio: f32,
    pub cpu_temp_before_c: Option<f32>,
    pub cpu_temp_peak_c: Option<f32>,
    pub cpu_freq_before_mhz: Option<f32>,
    pub cpu_freq_peak_mhz: Option<f32>,

    pub mem_bandwidth_gbs: f32,
    pub mem_used_pct: f32,
    pub swap_used_gb: f32,
    pub swappiness: Option<u32>,

    pub disk_write_mbs: f32,
    pub disk_read_mbs: f32,
    pub disk_rand4k_iops: u32,
    pub worst_mount: Option<(String, f32, f32)>, // (mount, used_pct, avail_gb)

    pub battery_health_pct: Option<f32>,
    pub battery_status: String,
    pub power_watts: Option<f32>,
    pub cpu_governor: String,
    pub failed_services: Vec<String>,

    pub llm_online: bool,
    pub llm_endpoint: String,
    pub llm_tok_per_sec: Option<f32>,
    pub llm_ttft_ms: Option<u64>,

    pub weak_points: Vec<WeakPoint>,
}

pub enum AuditMsg {
    Progress(f32, String),
    Done(SystemAuditReport),
}

impl SystemAuditReport {
    pub fn issue_count(&self) -> usize {
        self.weak_points
            .iter()
            .filter(|w| w.severity != Severity::Optimal)
            .count()
    }

    /// Structured diagnostic dossier passed directly to AI Optimizer so scripts target measured bottlenecks.
    pub fn to_agent_brief(&self) -> String {
        let mut out = Vec::new();
        out.push(format!(
            "=== AURA SYSTEM AUDIT ({}) | {} | {} logical cores | OVERALL SCORE: {}/100 ===",
            self.timestamp, self.os_label, self.logical_cores, self.overall_score
        ));
        out.push(format!(
            "Subsystem Scores: CPU/Thermal={}/100, Memory={}/100, Storage={}/100, Power/OS={}/100, LocalAI={}/100",
            self.cpu_score, self.memory_score, self.storage_score, self.power_score, self.ai_score
        ));
        out.push(format!(
            "CPU Bench: single={:.1} Mops/s, multi={:.1} Mops/s (scaling {:.2}x across {} threads), temp {:?}->{:?} C, freq {:?}->{:?} MHz, governor={}",
            self.cpu_single_mops,
            self.cpu_multi_mops,
            self.cpu_scaling_ratio,
            self.logical_cores,
            self.cpu_temp_before_c.map(|v| format!("{v:.1}")),
            self.cpu_temp_peak_c.map(|v| format!("{v:.1}")),
            self.cpu_freq_before_mhz.map(|v| format!("{v:.0}")),
            self.cpu_freq_peak_mhz.map(|v| format!("{v:.0}")),
            self.cpu_governor,
        ));
        out.push(format!(
            "Memory Bench: bandwidth={:.2} GB/s, RAM used={:.1}%, swap used={:.2} GiB, vm.swappiness={:?}",
            self.mem_bandwidth_gbs, self.mem_used_pct, self.swap_used_gb, self.swappiness
        ));
        out.push(format!(
            "Storage Bench: seq_write={:.0} MB/s, seq_read={:.0} MB/s, rand4k={} IOPS, tightest_mount={:?}",
            self.disk_write_mbs, self.disk_read_mbs, self.disk_rand4k_iops, self.worst_mount
        ));
        out.push(format!(
            "Power & Services: battery_status={}, battery_health={:?}%, power_draw={:?}W, failed_services={:?}",
            self.battery_status,
            self.battery_health_pct.map(|v| format!("{v:.0}")),
            self.power_watts.map(|v| format!("{v:.1}")),
            self.failed_services
        ));
        out.push(format!(
            "Local LLM: online={}, endpoint={}, tok/s={:?}, ttft_ms={:?}",
            self.llm_online, self.llm_endpoint, self.llm_tok_per_sec, self.llm_ttft_ms
        ));
        out.push("DETECTED WEAK POINTS (prioritized):".into());
        for (i, w) in self.weak_points.iter().enumerate() {
            out.push(format!(
                "{}. [{}] ({}) {} — Evidence: {} | Direction: {}",
                i + 1,
                w.severity.label(),
                w.subsystem,
                w.title,
                w.evidence,
                w.recommendation
            ));
        }
        out.join("\n")
    }
}

/// Deterministic compute kernel that the compiler cannot optimize away.
fn compute_kernel(iters: u64, seed: u64) -> u64 {
    let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut acc = 1.000_001_f64;
    for i in 0..iters {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 ^ i);
        x ^= x >> 29;
        let v = ((x & 0xFFFF) as f64) * 1e-6 + 0.5;
        acc = (acc * v + 0.31415926535).fract() + 0.5;
    }
    x ^ acc.to_bits()
}

pub fn run_full_audit(http: Client, snap: TelemetrySnapshot, tx: Sender<AuditMsg>) {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let os_label = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);

    // 1. CPU Single + Multi-Core Stress & Thermal Spike
    let _ = tx.send(AuditMsg::Progress(0.10, "1/5 Running CPU single & multi-core stress + thermal delta…".into()));
    let temp_before = read_cpu_temp_now().or(snap.cpu_temp_c);
    let freq_before = read_cpu_freq_mhz();

    let single_iters: u64 = 18_000_000;
    let t0 = Instant::now();
    let sink1 = compute_kernel(single_iters, 1);
    std::hint::black_box(sink1);
    let dt1 = t0.elapsed().as_secs_f64().max(0.001);
    let cpu_single_mops = (single_iters as f64 / 1_000_000.0) / dt1;

    // Multi-core stress (~1.0-1.4s across all threads) while sampling peak temp & frequency
    let per_thread_iters: u64 = 24_000_000;
    let t1 = Instant::now();
    let mut handles = Vec::with_capacity(cores);
    for c in 0..cores {
        handles.push(std::thread::spawn(move || compute_kernel(per_thread_iters, (c as u64) + 17)));
    }
    let mut temp_peak = temp_before;
    let mut freq_peak = freq_before;
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(65));
        if let Some(tc) = read_cpu_temp_now() {
            temp_peak = Some(temp_peak.map_or(tc, |cur| cur.max(tc)));
        }
        if let Some(f) = read_cpu_freq_mhz() {
            freq_peak = Some(freq_peak.map_or(f, |cur| cur.max(f)));
        }
        if handles.iter().all(|h| h.is_finished()) {
            break;
        }
    }
    let mut sink_all = 0u64;
    for h in handles {
        if let Ok(v) = h.join() {
            sink_all ^= v;
        }
    }
    std::hint::black_box(sink_all);
    if let Some(tc) = read_cpu_temp_now() {
        temp_peak = Some(temp_peak.map_or(tc, |cur| cur.max(tc)));
    }
    let dt_multi = t1.elapsed().as_secs_f64().max(0.001);
    let cpu_multi_mops = ((per_thread_iters as f64 * cores as f64) / 1_000_000.0) / dt_multi;
    let cpu_scaling_ratio = if cpu_single_mops > 0.1 {
        (cpu_multi_mops / cpu_single_mops) as f32
    } else {
        1.0
    };

    // 2. Memory Bandwidth & Swap Audit
    let _ = tx.send(AuditMsg::Progress(0.32, "2/5 Measuring memory bandwidth & swap pressure…".into()));
    let buf_bytes: usize = 64 * 1024 * 1024;
    let t_mem = Instant::now();
    let mut a = vec![0x5Au8; buf_bytes];
    let mut b = vec![0u8; buf_bytes];
    // Write + copy + read pass (3 * 64 MiB = 192 MiB effective memory traffic)
    for (i, byte) in a.iter_mut().step_by(64).enumerate() {
        *byte = (i & 0xFF) as u8;
    }
    b.copy_from_slice(&a);
    let mut checksum = 0u64;
    for chunk in b.chunks_exact(64) {
        checksum = checksum.wrapping_add(chunk[0] as u64);
    }
    std::hint::black_box(checksum);
    let mem_sec = t_mem.elapsed().as_secs_f32().max(0.001);
    let total_gb = (buf_bytes as f32 * 3.0) / (1024.0 * 1024.0 * 1024.0);
    let mem_bandwidth_gbs = total_gb / mem_sec;
    drop(a);
    drop(b);

    let mem_used_pct = if snap.mem_total_gb > 0.1 {
        (snap.mem_used_gb / snap.mem_total_gb) * 100.0
    } else {
        0.0
    };
    let swappiness = read_swappiness();

    // 3. Storage Sequential Write / Read + Random 4K IOPS
    let _ = tx.send(AuditMsg::Progress(0.55, "3/5 Testing storage sequential MB/s & random 4K IOPS…".into()));
    let (disk_write_mbs, disk_read_mbs, disk_rand4k_iops) = bench_storage_io();
    let worst_mount = snap
        .mounts
        .iter()
        .max_by(|x, y| x.used_pct.partial_cmp(&y.used_pct).unwrap_or(std::cmp::Ordering::Equal))
        .map(|m| (m.mount.clone(), m.used_pct, m.avail_gb));

    // 4. Power, Battery Health, Services & OS Config Audit
    let _ = tx.send(AuditMsg::Progress(0.76, "4/5 Auditing battery wear, governor & failed services…".into()));
    let battery_health_pct = read_battery_health_pct();
    let failed_services = read_failed_services();

    // 5. Local LLM Readiness & Speed Probe
    let _ = tx.send(AuditMsg::Progress(0.90, "5/5 Probing local LLM endpoint & classifying weak points…".into()));
    let mut inf = telemetry::probe_local_inference(&http);
    if inf.online && !inf.loaded_models.is_empty() {
        inf = telemetry::benchmark_local_inference(&http, &inf);
    }

    // Score Subsystems & Classify Concrete Weak Points
    let mut weak_points = Vec::new();

    // --- CPU & Thermal scoring ---
    let mut cpu_score: i32 = 94;
    let ideal_scale = (cores as f32 * 0.55).min(cores as f32);
    if let (Some(tb), Some(tp)) = (temp_before, temp_peak) {
        let delta = tp - tb;
        if tp >= 90.0 {
            cpu_score -= 32;
            weak_points.push(WeakPoint {
                severity: Severity::Critical,
                subsystem: "CPU / Thermals".into(),
                title: "Thermal ceiling hit under short load".into(),
                evidence: format!("CPU rose from {tb:.1}°C to {tp:.1}°C (+{delta:.1}°C) in <1.5s"),
                recommendation: "Limit boost / switch governor from performance to schedutil or powersave; inspect fan curve or thermal paste.".into(),
            });
        } else if tp >= 80.0 || delta >= 25.0 {
            cpu_score -= 16;
            weak_points.push(WeakPoint {
                severity: Severity::Warning,
                subsystem: "CPU / Thermals".into(),
                title: "Elevated thermal spike under burst compute".into(),
                evidence: format!("CPU rose {tb:.1}°C -> {tp:.1}°C (+{delta:.1}°C)"),
                recommendation: "Tune thermal ceiling or drop turbo/DPM performance level during sustained runs.".into(),
            });
        }
    }
    if cores >= 4 && cpu_scaling_ratio < ideal_scale * 0.65 {
        cpu_score -= 18;
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "CPU / Thermals".into(),
            title: "Sub-linear multi-core scaling".into(),
            evidence: format!(
                "{:.2}x scaling across {} threads (single {:.1} -> multi {:.1} Mops/s)",
                cpu_scaling_ratio, cores, cpu_single_mops, cpu_multi_mops
            ),
            recommendation: "Check power/thermal throttling limits and background CPU hogs competing for cores.".into(),
        });
    }
    if snap.cpu_pct > 70.0 {
        cpu_score -= 14;
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "CPU / Thermals".into(),
            title: "High baseline CPU contention".into(),
            evidence: format!("Baseline CPU already at {:.1}% (load avg {})", snap.cpu_pct, snap.load_avg),
            recommendation: "Pause heavy background daemons or runaways before benchmarking or running local AI.".into(),
        });
    }

    // --- Memory scoring ---
    let mut memory_score: i32 = 95;
    if mem_used_pct >= 85.0 {
        memory_score -= 35;
        weak_points.push(WeakPoint {
            severity: Severity::Critical,
            subsystem: "Memory".into(),
            title: "Severe RAM pressure".into(),
            evidence: format!(
                "{:.1} / {:.1} GiB used ({:.0}%), swap {:.2} GiB",
                snap.mem_used_gb, snap.mem_total_gb, mem_used_pct, snap.swap_used_gb
            ),
            recommendation: "Close top memory-hungry apps or enable zram / trim idle background services.".into(),
        });
    } else if mem_used_pct >= 70.0 {
        memory_score -= 18;
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "Memory".into(),
            title: "High baseline memory usage".into(),
            evidence: format!(
                "{:.1} / {:.1} GiB used ({:.0}%), top process: {}",
                snap.mem_used_gb,
                snap.mem_total_gb,
                mem_used_pct,
                snap.top_procs
                    .first()
                    .map(|p| format!("{} ({:.0} MiB)", p.name, p.mem_mb))
                    .unwrap_or_else(|| "n/a".into())
            ),
            recommendation: "Trim idle browser tabs, Electron apps, or heavy local daemons before local inference.".into(),
        });
    }
    if snap.swap_used_gb >= 1.5 {
        memory_score -= 15;
        let swap_note = swappiness
            .map(|v| format!("vm.swappiness={v}"))
            .unwrap_or_else(|| "swappiness=n/a".into());
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "Memory".into(),
            title: "Active swap spill detected".into(),
            evidence: format!("Swap used: {:.2} GiB ({swap_note})", snap.swap_used_gb),
            recommendation: "Lower vm.swappiness to 10-20 or configure zram-generator to reduce disk paging latency.".into(),
        });
    }
    if mem_bandwidth_gbs < 6.0 {
        memory_score -= 15;
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "Memory".into(),
            title: "Low effective memory bandwidth".into(),
            evidence: format!("Measured {:.2} GB/s sequential copy throughput", mem_bandwidth_gbs),
            recommendation: "Memory bandwidth directly caps local LLM tok/s; close memory-heavy background processes.".into(),
        });
    }

    // --- Storage scoring ---
    let mut storage_score: i32 = 95;
    if let Some((ref mnt, pct, avail)) = worst_mount {
        if pct >= 90.0 || (mnt == "/" && avail < 15.0) {
            storage_score -= 35;
            weak_points.push(WeakPoint {
                severity: Severity::Critical,
                subsystem: "Storage".into(),
                title: format!("Critical free space on {mnt}"),
                evidence: format!("{mnt} is {pct:.0}% full ({avail:.1} GiB free)"),
                recommendation: "Run Deep Sweep immediately on caches, journald, pacman, and stale build artifacts.".into(),
            });
        } else if pct >= 80.0 || (mnt == "/" && avail < 28.0) {
            storage_score -= 18;
            weak_points.push(WeakPoint {
                severity: Severity::Warning,
                subsystem: "Storage".into(),
                title: format!("Tight disk headroom on {mnt}"),
                evidence: format!("{mnt} is {pct:.0}% full ({avail:.1} GiB free)"),
                recommendation: "Keep >=15-20% free on SSD/NVMe to maintain write speed and wear-leveling.".into(),
            });
        }
    }
    if disk_write_mbs > 0.0 && disk_write_mbs < 180.0 {
        storage_score -= 22;
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "Storage".into(),
            title: "Slow sequential disk write throughput".into(),
            evidence: format!("Seq write {:.0} MB/s, seq read {:.0} MB/s, rand4k {} IOPS", disk_write_mbs, disk_read_mbs, disk_rand4k_iops),
            recommendation: "Run periodic fstrim, free space above 20%, and check NVMe thermal throttling.".into(),
        });
    }

    // --- Power / Battery / Services scoring ---
    let mut power_score: i32 = 94;
    let gov_low = snap.cpu_governor.to_lowercase();
    let on_battery = snap.battery_status.to_lowercase().contains("discharg")
        || snap.battery_status.to_lowercase().contains("on battery");
    if gov_low == "performance" {
        power_score -= if on_battery { 30 } else { 14 };
        weak_points.push(WeakPoint {
            severity: if on_battery { Severity::Critical } else { Severity::Warning },
            subsystem: "Power / OS".into(),
            title: if on_battery {
                "CPU governor locked to 'performance' while on battery"
            } else {
                "CPU governor locked to 'performance' continuously"
            }
            .into(),
            evidence: format!(
                "Governor='{}', status='{}', draw={}",
                snap.cpu_governor,
                snap.battery_status,
                snap.power_watts.map(|w| format!("{w:.1} W")).unwrap_or_else(|| "n/a".into())
            ),
            recommendation: "Switch to 'schedutil' for desktop work or 'powersave' on trips to cut idle watts and heat.".into(),
        });
    }
    if let Some(w) = snap.power_watts {
        if on_battery && w > 22.0 {
            power_score -= 18;
            weak_points.push(WeakPoint {
                severity: Severity::Warning,
                subsystem: "Power / OS".into(),
                title: "High battery discharge wattage".into(),
                evidence: format!("Drawing {w:.1} W while discharging"),
                recommendation: "Lower display brightness, switch governor to powersave, disable idle Bluetooth/services.".into(),
            });
        }
    }
    if let Some(h) = battery_health_pct {
        if h < 75.0 {
            power_score -= 18;
            weak_points.push(WeakPoint {
                severity: Severity::Warning,
                subsystem: "Power / OS".into(),
                title: "Battery cell wear detected".into(),
                evidence: format!("Full charge capacity is {h:.0}% of original design capacity"),
                recommendation: "Use conservative charge thresholds (80% cap on AC) and raise UPower low-battery warning.".into(),
            });
        }
    }
    if !failed_services.is_empty() {
        power_score -= 15;
        let preview = if failed_services.len() <= 3 {
            failed_services.join(", ")
        } else {
            format!(
                "{} (+{} more)",
                failed_services[..3].join(", "),
                failed_services.len() - 3
            )
        };
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "Services".into(),
            title: format!("{} failed systemd service(s)", failed_services.len()),
            evidence: preview,
            recommendation: "Inspect failed units with journalctl and disable stale/broken services to stop restart loops.".into(),
        });
    }

    // --- Local AI scoring ---
    let mut ai_score: i32 = 85;
    if !inf.online {
        ai_score = 55;
        weak_points.push(WeakPoint {
            severity: Severity::Warning,
            subsystem: "Local AI".into(),
            title: "No local LLM inference server detected".into(),
            evidence: "Checked LM Studio (:1234), Ollama (:11434), llama.cpp (:8080) — all offline".into(),
            recommendation: "Start Ollama or LM Studio for zero-cost offline scripts, or configure a cloud API key in AURA-APEX.".into(),
        });
    } else if let Some(tps) = inf.last_tok_per_sec {
        if tps < 12.0 {
            ai_score = 62;
            weak_points.push(WeakPoint {
                severity: Severity::Warning,
                subsystem: "Local AI".into(),
                title: "Slow local token generation speed".into(),
                evidence: format!("{:.1} tok/s (TTFT {} ms) on {}", tps, inf.last_ttft_ms.unwrap_or(0), inf.endpoint_name),
                recommendation: "Use Q4_K_M quantization, verify GPU layer offload (ROCm/Vulkan/CUDA), and free system RAM.".into(),
            });
        } else if tps >= 35.0 {
            ai_score = 96;
        }
    }

    if weak_points.is_empty() {
        weak_points.push(WeakPoint {
            severity: Severity::Optimal,
            subsystem: "System".into(),
            title: "No major hardware bottlenecks detected".into(),
            evidence: format!(
                "CPU {:.1}/{:.1} Mops/s, RAM {:.1} GB/s, Disk {:.0}/{:.0} MB/s",
                cpu_single_mops, cpu_multi_mops, mem_bandwidth_gbs, disk_write_mbs, disk_read_mbs
            ),
            recommendation: "System is well-balanced; use AURA-APEX for workload-specific profiles (trip battery, gaming, local LLM).".into(),
        });
    }

    // Sort Critical first, then Warning, then Optimal
    weak_points.sort_by_key(|w| match w.severity {
        Severity::Critical => 0,
        Severity::Warning => 1,
        Severity::Optimal => 2,
    });

    let cpu_s = cpu_score.clamp(15, 100) as u8;
    let mem_s = memory_score.clamp(15, 100) as u8;
    let sto_s = storage_score.clamp(15, 100) as u8;
    let pow_s = power_score.clamp(15, 100) as u8;
    let ai_s = ai_score.clamp(15, 100) as u8;

    let overall_score = ((cpu_s as f32 * 0.28)
        + (mem_s as f32 * 0.22)
        + (sto_s as f32 * 0.22)
        + (pow_s as f32 * 0.18)
        + (ai_s as f32 * 0.10))
        .round()
        .clamp(0.0, 100.0) as u8;

    let report = SystemAuditReport {
        timestamp: Local::now().format("%H:%M:%S").to_string(),
        os_label,
        logical_cores: cores,
        overall_score,
        cpu_score: cpu_s,
        memory_score: mem_s,
        storage_score: sto_s,
        power_score: pow_s,
        ai_score: ai_s,
        cpu_single_mops,
        cpu_multi_mops,
        cpu_scaling_ratio,
        cpu_temp_before_c: temp_before,
        cpu_temp_peak_c: temp_peak,
        cpu_freq_before_mhz: freq_before,
        cpu_freq_peak_mhz: freq_peak,
        mem_bandwidth_gbs,
        mem_used_pct,
        swap_used_gb: snap.swap_used_gb,
        swappiness,
        disk_write_mbs,
        disk_read_mbs,
        disk_rand4k_iops,
        worst_mount,
        battery_health_pct,
        battery_status: snap.battery_status,
        power_watts: snap.power_watts,
        cpu_governor: snap.cpu_governor,
        failed_services,
        llm_online: inf.online,
        llm_endpoint: inf.endpoint_name,
        llm_tok_per_sec: inf.last_tok_per_sec,
        llm_ttft_ms: inf.last_ttft_ms,
        weak_points,
    };

    let _ = tx.send(AuditMsg::Done(report));
}

fn bench_storage_io() -> (f32, f32, u32) {
    // Benchmark on real persistent disk (~/.cache on Linux, %LOCALAPPDATA%\Temp on Windows),
    // avoiding RAM-backed tmpfs (/tmp) on Arch/Linux so numbers reflect true SSD/NVMe I/O.
    let base_dir: PathBuf = {
        #[cfg(not(target_os = "windows"))]
        {
            std::env::var("HOME")
                .map(|h| PathBuf::from(h).join(".cache"))
                .unwrap_or_else(|_| std::env::temp_dir())
        }
        #[cfg(target_os = "windows")]
        {
            std::env::temp_dir()
        }
    };
    let _ = fs::create_dir_all(&base_dir);
    let tmp_path: PathBuf = base_dir.join(format!("aura_cleaner_io_bench_{}.bin", std::process::id()));
    let total_mb = 48usize;
    let chunk = vec![0xA5u8; 1024 * 1024];

    // Sequential write + sync
    let t_w = Instant::now();
    let write_ok = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().create(true).write(true).truncate(true).open(&tmp_path)?;
        for _ in 0..total_mb {
            f.write_all(&chunk)?;
        }
        f.sync_all()?;
        Ok(())
    })()
    .is_ok();
    let w_sec = t_w.elapsed().as_secs_f32().max(0.001);
    let write_mbs = if write_ok { total_mb as f32 / w_sec } else { 0.0 };

    // Sequential read
    let mut read_mbs = 0.0;
    let mut rand_iops = 0u32;
    if write_ok {
        let t_r = Instant::now();
        let mut buf = vec![0u8; 1024 * 1024];
        if let Ok(mut f) = File::open(&tmp_path) {
            let mut read_total = 0usize;
            while let Ok(n) = f.read(&mut buf) {
                if n == 0 {
                    break;
                }
                read_total += n;
            }
            let r_sec = t_r.elapsed().as_secs_f32().max(0.001);
            read_mbs = (read_total as f32 / (1024.0 * 1024.0)) / r_sec;

            // Random 4K seeks/reads (256 ops)
            let ops = 256u32;
            let mut small = [0u8; 4096];
            let max_off = (total_mb as u64).saturating_sub(1) * 1024 * 1024;
            let t_rand = Instant::now();
            let mut rng = 0x1234_5678_9ABC_DEF0u64;
            for _ in 0..ops {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                let off = (rng % max_off.max(4096)) & !4095;
                let _ = f.seek(SeekFrom::Start(off));
                let _ = f.read_exact(&mut small);
            }
            let rand_sec = t_rand.elapsed().as_secs_f32().max(0.0005);
            rand_iops = (ops as f32 / rand_sec) as u32;
        }
        let _ = fs::remove_file(&tmp_path);
    }

    (write_mbs, read_mbs, rand_iops)
}

fn read_cpu_temp_now() -> Option<f32> {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for ent in entries.flatten() {
                let dir = ent.path();
                let name = fs::read_to_string(dir.join("name")).unwrap_or_default().trim().to_lowercase();
                if name.contains("k10temp") || name.contains("coretemp") || name.contains("zenpower") || name.contains("acpitz") {
                    if let Ok(raw) = fs::read_to_string(dir.join("temp1_input")) {
                        if let Ok(mc) = raw.trim().parse::<f32>() {
                            return Some(mc / 1000.0);
                        }
                    }
                }
            }
        }
    }
    None
}

fn read_cpu_freq_mhz() -> Option<f32> {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(raw) = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq") {
            if let Ok(khz) = raw.trim().parse::<f32>() {
                return Some(khz / 1000.0);
            }
        }
    }
    None
}

fn read_swappiness() -> Option<u32> {
    #[cfg(not(target_os = "windows"))]
    {
        fs::read_to_string("/proc/sys/vm/swappiness").ok()?.trim().parse::<u32>().ok()
    }
    #[cfg(target_os = "windows")]
    {
        None
    }
}

fn read_battery_health_pct() -> Option<f32> {
    #[cfg(not(target_os = "windows"))]
    {
        for bat in ["BAT0", "BAT1"] {
            let base = format!("/sys/class/power_supply/{bat}");
            if let (Ok(full), Ok(design)) = (
                fs::read_to_string(format!("{base}/energy_full")),
                fs::read_to_string(format!("{base}/energy_full_design")),
            ) {
                if let (Ok(f), Ok(d)) = (full.trim().parse::<f32>(), design.trim().parse::<f32>()) {
                    if d > 0.0 {
                        return Some((f / d * 100.0).clamp(0.0, 120.0));
                    }
                }
            }
            if let (Ok(full), Ok(design)) = (
                fs::read_to_string(format!("{base}/charge_full")),
                fs::read_to_string(format!("{base}/charge_full_design")),
            ) {
                if let (Ok(f), Ok(d)) = (full.trim().parse::<f32>(), design.trim().parse::<f32>()) {
                    if d > 0.0 {
                        return Some((f / d * 100.0).clamp(0.0, 120.0));
                    }
                }
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        None
    }
}

fn read_failed_services() -> Vec<String> {
    let mut failed = Vec::new();
    #[cfg(not(target_os = "windows"))]
    {
        for args in [
            vec!["--failed", "--no-legend", "--plain"],
            vec!["--user", "--failed", "--no-legend", "--plain"],
        ] {
            if let Ok(out) = Command::new("systemctl").args(&args).output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    for line in s.lines() {
                        if let Some(unit) = line.split_whitespace().next() {
                            if !unit.is_empty() && !failed.contains(&unit.to_string()) {
                                failed.push(unit.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    failed
}
