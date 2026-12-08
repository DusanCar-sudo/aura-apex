use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

#[derive(Clone, Debug, Default)]
pub struct MountStat {
    pub mount: String,
    pub total_gb: f32,
    pub avail_gb: f32,
    pub used_pct: f32,
}

#[derive(Clone, Debug, Default)]
pub struct TopProcess {
    pub pid: String,
    pub name: String,
    pub cpu_pct: f32,
    pub mem_mb: f32,
}

#[derive(Clone, Debug, Default)]
pub struct LocalInferenceStatus {
    pub endpoint_name: String,
    pub base_url: String,
    pub online: bool,
    pub loaded_models: Vec<String>,
    pub last_ttft_ms: Option<u64>,
    pub last_tok_per_sec: Option<f32>,
    pub last_bench_note: String,
}

#[derive(Clone, Debug, Default)]
pub struct TelemetrySnapshot {
    pub cpu_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_busy_pct: Option<f32>,
    pub nvme_temp_c: Option<f32>,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
    pub swap_used_gb: f32,
    pub swap_total_gb: f32,
    pub battery_pct: Option<f32>,
    pub battery_status: String,
    pub power_watts: Option<f32>,
    pub cpu_governor: String,
    pub load_avg: String,
    pub mounts: Vec<MountStat>,
    pub top_procs: Vec<TopProcess>,
}

pub struct TelemetryCollector {
    prev_idle: u64,
    prev_total: u64,
    pub cpu_history: VecDeque<f32>,
    pub temp_history: VecDeque<f32>,
    pub mem_history: VecDeque<f32>,
    pub watt_history: VecDeque<f32>,
    pub latest: TelemetrySnapshot,
    pub inference: LocalInferenceStatus,
}

impl Default for TelemetryCollector {
    fn default() -> Self {
        Self {
            prev_idle: 0,
            prev_total: 0,
            cpu_history: VecDeque::from(vec![0.0; 60]),
            temp_history: VecDeque::from(vec![0.0; 60]),
            mem_history: VecDeque::from(vec![0.0; 60]),
            watt_history: VecDeque::from(vec![0.0; 60]),
            latest: TelemetrySnapshot::default(),
            inference: LocalInferenceStatus {
                endpoint_name: "Scanning…".into(),
                base_url: "http://127.0.0.1:1234/v1".into(),
                online: false,
                loaded_models: Vec::new(),
                last_ttft_ms: None,
                last_tok_per_sec: None,
                last_bench_note: "Click 'Probe' or 'Run LLM Bench'".into(),
            },
        }
    }
}

impl TelemetryCollector {
    /// Spawns a dedicated background telemetry worker so `df`, `ps`, or Windows CIM
    /// NEVER block the UI thread — keeping animations silky at 60 FPS on Linux & Windows.
    pub fn spawn_background_sampler() -> std::sync::mpsc::Receiver<TelemetrySnapshot> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut worker = TelemetryCollector::default();
            loop {
                worker.sample();
                if tx.send(worker.latest.clone()).is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1100));
            }
        });
        rx
    }

    pub fn ingest(&mut self, s: TelemetrySnapshot) {
        push_hist(&mut self.cpu_history, s.cpu_pct);
        push_hist(&mut self.temp_history, s.cpu_temp_c.unwrap_or(0.0));
        let mem_pct = if s.mem_total_gb > 0.1 {
            (s.mem_used_gb / s.mem_total_gb) * 100.0
        } else {
            0.0
        };
        push_hist(&mut self.mem_history, mem_pct);
        push_hist(&mut self.watt_history, s.power_watts.unwrap_or(0.0));
        self.latest = s;
    }

    pub fn sample(&mut self) {
        #[cfg(target_os = "windows")]
        let s = self.sample_windows();
        #[cfg(not(target_os = "windows"))]
        let mut s = TelemetrySnapshot::default();
        #[cfg(not(target_os = "windows"))]
        {
            s.cpu_pct = self.read_cpu_pct();
            let (mu, mt, su, st) = read_mem_gb();
            s.mem_used_gb = mu;
            s.mem_total_gb = mt;
            s.swap_used_gb = su;
            s.swap_total_gb = st;
            let (cpu_t, gpu_t, nvme_t) = read_hwmon_temps();
            s.cpu_temp_c = cpu_t;
            s.gpu_temp_c = gpu_t;
            s.nvme_temp_c = nvme_t;
            s.gpu_busy_pct = read_gpu_busy();
            let (bp, bs, pw) = read_battery();
            s.battery_pct = bp;
            s.battery_status = bs;
            s.power_watts = pw;
            s.cpu_governor = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
                .unwrap_or_else(|_| "unknown".into())
                .trim()
                .to_string();
            s.load_avg = fs::read_to_string("/proc/loadavg")
                .unwrap_or_default()
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ");
            s.mounts = read_mounts();
            s.top_procs = read_top_processes();
        }

        push_hist(&mut self.cpu_history, s.cpu_pct);
        push_hist(&mut self.temp_history, s.cpu_temp_c.unwrap_or(0.0));
        let mem_pct = if s.mem_total_gb > 0.1 {
            (s.mem_used_gb / s.mem_total_gb) * 100.0
        } else {
            0.0
        };
        push_hist(&mut self.mem_history, mem_pct);
        push_hist(&mut self.watt_history, s.power_watts.unwrap_or(0.0));

        self.latest = s;
    }

    #[cfg(target_os = "windows")]
    fn sample_windows(&self) -> TelemetrySnapshot {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let mut s = TelemetrySnapshot::default();
        let ps_script = r#"
$os = Get-CimInstance Win32_OperatingSystem
$cpu = (Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average
$bat = Get-CimInstance Win32_Battery | Select-Object -First 1
$disks = Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" | ForEach-Object { "$($_.DeviceID)|$([math]::Round($_.Size/1GB,1))|$([math]::Round($_.FreeSpace/1GB,1))" }
$procs = Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 8 | ForEach-Object { "$($_.Id)|$($_.ProcessName)|$([math]::Round($_.WorkingSet64/1MB,0))" }
[PSCustomObject]@{
  cpu = [double]$cpu
  mem_total = [math]::Round($os.TotalVisibleMemorySize/1MB, 2)
  mem_free = [math]::Round($os.FreePhysicalMemory/1MB, 2)
  bat_pct = if ($bat) { [double]$bat.EstimatedChargeRemaining } else { $null }
  bat_st = if ($bat) { if ($bat.BatteryStatus -eq 2) { "Charging" } else { "On Battery" } } else { "AC Power" }
  disks = @($disks)
  procs = @($procs)
} | ConvertTo-Json -Compress
"#;
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", ps_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
                s.cpu_pct = v.get("cpu").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                s.mem_total_gb = v.get("mem_total").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                let free = v.get("mem_free").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                s.mem_used_gb = (s.mem_total_gb - free).max(0.0);
                s.battery_pct = v.get("bat_pct").and_then(|x| x.as_f64()).map(|x| x as f32);
                s.battery_status = v.get("bat_st").and_then(|x| x.as_str()).unwrap_or("Windows").to_string();
                s.cpu_governor = "WinPower".into();
                if let Some(arr) = v.get("disks").and_then(|x| x.as_array()) {
                    for item in arr {
                        if let Some(line) = item.as_str() {
                            let parts: Vec<&str> = line.split('|').collect();
                            if parts.len() == 3 {
                                let tot = parts[1].parse::<f32>().unwrap_or(0.0);
                                let avail = parts[2].parse::<f32>().unwrap_or(0.0);
                                let pct = if tot > 0.1 { ((tot - avail) / tot) * 100.0 } else { 0.0 };
                                s.mounts.push(MountStat { mount: parts[0].into(), total_gb: tot, avail_gb: avail, used_pct: pct });
                            }
                        }
                    }
                }
                if let Some(arr) = v.get("procs").and_then(|x| x.as_array()) {
                    for item in arr {
                        if let Some(line) = item.as_str() {
                            let parts: Vec<&str> = line.split('|').collect();
                            if parts.len() == 3 {
                                s.top_procs.push(TopProcess {
                                    pid: parts[0].into(),
                                    name: parts[1].into(),
                                    cpu_pct: 0.0,
                                    mem_mb: parts[2].parse::<f32>().unwrap_or(0.0),
                                });
                            }
                        }
                    }
                }
            }
        }
        s
    }

    fn read_cpu_pct(&mut self) -> f32 {
        let Ok(raw) = fs::read_to_string("/proc/stat") else { return 0.0 };
        let Some(line) = raw.lines().next() else { return 0.0 };
        let nums: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .filter_map(|x| x.parse::<u64>().ok())
            .collect();
        if nums.len() < 4 {
            return 0.0;
        }
        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let total: u64 = nums.iter().sum();
        let d_total = total.saturating_sub(self.prev_total);
        let d_idle = idle.saturating_sub(self.prev_idle);
        self.prev_total = total;
        self.prev_idle = idle;
        if d_total == 0 {
            0.0
        } else {
            ((d_total.saturating_sub(d_idle)) as f32 / d_total as f32) * 100.0
        }
    }

    pub fn diagnostic_summary(&self) -> String {
        let s = &self.latest;
        let mut lines = vec![
            format!("CPU Load: {:.1}% | Governor: {} | LoadAvg: {}", s.cpu_pct, s.cpu_governor, s.load_avg),
            format!(
                "Temps: CPU={} | GPU={} | NVMe={}",
                s.cpu_temp_c.map(|v| format!("{v:.1}°C")).unwrap_or_else(|| "n/a".into()),
                s.gpu_temp_c.map(|v| format!("{v:.1}°C")).unwrap_or_else(|| "n/a".into()),
                s.nvme_temp_c.map(|v| format!("{v:.1}°C")).unwrap_or_else(|| "n/a".into()),
            ),
            format!(
                "Memory: {:.1}/{:.1} GiB | Swap: {:.1}/{:.1} GiB",
                s.mem_used_gb, s.mem_total_gb, s.swap_used_gb, s.swap_total_gb
            ),
            format!(
                "Battery: {} ({}) | Power Draw: {}",
                s.battery_pct.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "AC".into()),
                s.battery_status,
                s.power_watts.map(|w| format!("{w:.1} W")).unwrap_or_else(|| "n/a".into()),
            ),
        ];
        for m in &s.mounts {
            lines.push(format!("Disk {}: {:.1} GiB free / {:.1} GiB ({:.0}% used)", m.mount, m.avail_gb, m.total_gb, m.used_pct));
        }
        if !s.top_procs.is_empty() {
            let procs: Vec<String> = s.top_procs.iter().take(5).map(|p| format!("{}({:.0}MB)", p.name, p.mem_mb)).collect();
            lines.push(format!("Top RAM procs: {}", procs.join(", ")));
        }
        lines.push(format!(
            "Local Inference: {} ({})",
            if self.inference.online { "ONLINE" } else { "offline" },
            self.inference.endpoint_name
        ));
        lines.join("\n")
    }
}

fn push_hist(q: &mut VecDeque<f32>, val: f32) {
    if q.len() >= 60 {
        q.pop_front();
    }
    q.push_back(val);
}

#[cfg(not(target_os = "windows"))]
fn read_mem_gb() -> (f32, f32, f32, f32) {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else { return (0.0, 0.0, 0.0, 0.0) };
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    let mut swap_total_kb = 0u64;
    let mut swap_free_kb = 0u64;
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let key = it.next().unwrap_or("");
        let val = it.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match key {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => avail_kb = val,
            "SwapTotal:" => swap_total_kb = val,
            "SwapFree:" => swap_free_kb = val,
            _ => {}
        }
    }
    let to_gb = |kb: u64| kb as f32 / (1024.0 * 1024.0);
    (
        to_gb(total_kb.saturating_sub(avail_kb)),
        to_gb(total_kb),
        to_gb(swap_total_kb.saturating_sub(swap_free_kb)),
        to_gb(swap_total_kb),
    )
}

#[cfg(not(target_os = "windows"))]
fn read_hwmon_temps() -> (Option<f32>, Option<f32>, Option<f32>) {
    let mut cpu = None;
    let mut gpu = None;
    let mut nvme = None;
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else { return (None, None, None) };
    for ent in entries.flatten() {
        let d = ent.path();
        let name = fs::read_to_string(d.join("name")).unwrap_or_default().trim().to_string();
        let t1 = fs::read_to_string(d.join("temp1_input"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .map(|mc| mc / 1000.0);
        match name.as_str() {
            "k10temp" | "coretemp" | "zenpower" => cpu = t1.or(cpu),
            "amdgpu" | "nvidia" | "nouveau" => gpu = t1.or(gpu),
            "nvme" => nvme = t1.or(nvme),
            _ => {}
        }
    }
    (cpu, gpu, nvme)
}

#[cfg(not(target_os = "windows"))]
fn read_gpu_busy() -> Option<f32> {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else { return None };
    for ent in entries.flatten() {
        let p = ent.path().join("device/gpu_busy_percent");
        if p.exists() {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(v) = raw.trim().parse::<f32>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn read_battery() -> (Option<f32>, String, Option<f32>) {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return (None, "Unknown".into(), None);
    };
    for ent in entries.flatten() {
        let p = ent.path();
        let typ = fs::read_to_string(p.join("type")).unwrap_or_default();
        if typ.trim() == "Battery" {
            let cap = fs::read_to_string(p.join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok());
            let status = fs::read_to_string(p.join("status"))
                .unwrap_or_else(|_| "Unknown".into())
                .trim()
                .to_string();
            let watts = fs::read_to_string(p.join("power_now"))
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok())
                .map(|uw| uw / 1_000_000.0);
            return (cap, status, watts);
        }
    }
    (None, "AC Power".into(), None)
}

#[cfg(not(target_os = "windows"))]
fn read_mounts() -> Vec<MountStat> {
    let Ok(out) = Command::new("df").args(["-B1", "/", "/mnt/data", "/mnt/bigdata"]).output() else {
        return Vec::new();
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut seen = std::collections::BTreeSet::new();
    let mut res = Vec::new();
    for line in txt.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 6 {
            let mount = cols[5].to_string();
            if !seen.insert(mount.clone()) {
                continue;
            }
            let total = cols[1].parse::<f32>().unwrap_or(0.0) / 1_073_741_824.0;
            let avail = cols[3].parse::<f32>().unwrap_or(0.0) / 1_073_741_824.0;
            let pct = cols[4].trim_end_matches('%').parse::<f32>().unwrap_or(0.0);
            res.push(MountStat {
                mount,
                total_gb: total,
                avail_gb: avail,
                used_pct: pct,
            });
        }
    }
    res
}

#[cfg(not(target_os = "windows"))]
fn read_top_processes() -> Vec<TopProcess> {
    let Ok(out) = Command::new("ps")
        .args(["-eo", "pid,comm,pcpu,rss", "--sort=-rss"])
        .output()
    else {
        return Vec::new();
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    txt.lines()
        .skip(1)
        .take(10)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                let rss_kb = cols[3].parse::<f32>().unwrap_or(0.0);
                Some(TopProcess {
                    pid: cols[0].to_string(),
                    name: cols[1].to_string(),
                    cpu_pct: cols[2].parse::<f32>().unwrap_or(0.0),
                    mem_mb: rss_kb / 1024.0,
                })
            } else {
                None
            }
        })
        .collect()
}

pub fn probe_local_inference(http: &reqwest::blocking::Client) -> LocalInferenceStatus {
    let candidates = [
        ("LM Studio (:1234)", "http://127.0.0.1:1234/v1"),
        ("Ollama (:11434)", "http://127.0.0.1:11434/v1"),
        ("llama.cpp (:8080)", "http://127.0.0.1:8080/v1"),
    ];
    for (name, base) in candidates {
        if let Ok(resp) = http.get(format!("{base}/models")).timeout(std::time::Duration::from_millis(900)).send() {
            if resp.status().is_success() {
                let json: serde_json::Value = resp.json().unwrap_or_default();
                let models: Vec<String> = json
                    .get("data")
                    .and_then(|d| d.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|m| m.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                return LocalInferenceStatus {
                    endpoint_name: name.into(),
                    base_url: base.into(),
                    online: true,
                    loaded_models: models.clone(),
                    last_ttft_ms: None,
                    last_tok_per_sec: None,
                    last_bench_note: if models.is_empty() {
                        "Server online (load a model in LM Studio / Ollama)".into()
                    } else {
                        format!("{} model(s) ready", models.len())
                    },
                };
            }
        }
    }
    LocalInferenceStatus {
        endpoint_name: "None running (LM Studio / Ollama)".into(),
        base_url: "http://127.0.0.1:1234/v1".into(),
        online: false,
        loaded_models: Vec::new(),
        last_ttft_ms: None,
        last_tok_per_sec: None,
        last_bench_note: "Start LM Studio (:1234) or Ollama (:11434) to measure local tokens/sec.".into(),
    }
}

pub fn benchmark_local_inference(
    http: &reqwest::blocking::Client,
    _status: &LocalInferenceStatus,
) -> LocalInferenceStatus {
    let mut next = probe_local_inference(http);
    if !next.online {
        return next;
    }
    let model = next
        .loaded_models
        .first()
        .cloned()
        .unwrap_or_else(|| "local-model".into());

    let t0 = Instant::now();
    let payload = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": "Answer in one short technical paragraph."},
            {"role": "user", "content": "Give 3 quick Linux battery-saving tips."}
        ],
        "max_tokens": 96,
        "temperature": 0.2
    });

    match http
        .post(format!("{}/chat/completions", next.base_url))
        .json(&payload)
        .timeout(std::time::Duration::from_secs(30))
        .send()
    {
        Ok(resp) if resp.status().is_success() => {
            let elapsed = t0.elapsed().as_secs_f32().max(0.01);
            let body: serde_json::Value = resp.json().unwrap_or_default();
            let comp_tokens = body
                .pointer("/usage/completion_tokens")
                .and_then(|v| v.as_u64())
                .unwrap_or(64) as f32;
            let tps = comp_tokens / elapsed;
            next.last_ttft_ms = Some((elapsed * 1000.0) as u64);
            next.last_tok_per_sec = Some(tps);
            next.last_bench_note = format!(
                "Benchmarked `{model}`: {tps:.1} tok/s ({:.0} tokens in {elapsed:.2}s)",
                comp_tokens
            );
        }
        Ok(resp) => {
            next.last_bench_note = format!("Benchmark HTTP {}", resp.status());
        }
        Err(e) => {
            next.last_bench_note = format!("Benchmark error: {e}");
        }
    }
    let _ = Path::new("/tmp");
    next
}
