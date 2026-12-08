use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanTier {
    Safe,
    Aggressive,
    Nuclear,
}

impl CleanTier {
    pub fn label(self) -> &'static str {
        match self {
            CleanTier::Safe => "SAFE",
            CleanTier::Aggressive => "AGGRESSIVE",
            CleanTier::Nuclear => "NUCLEAR",
        }
    }
}

#[derive(Clone, Debug)]
pub enum CleanAction {
    DeleteContents(PathBuf),
    DeleteDir(PathBuf),
    RunCommand(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct CleanTarget {
    pub id: String,
    pub category: String,
    pub title: String,
    pub description: String,
    pub path_hint: String,
    pub tier: CleanTier,
    pub bytes: u64,
    pub selected: bool,
    pub action: CleanAction,
    pub last_status: Option<String>,
}

fn user_home() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

pub fn scan_targets() -> Vec<CleanTarget> {
    let home = user_home();
    let mut out = Vec::new();

    #[cfg(target_os = "windows")]
    {
        let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| home.join("AppData/Local"));
        let roaming = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| home.join("AppData/Roaming"));
        let win_dir = std::env::var("WINDIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("C:\\Windows"));
        let static_paths: Vec<(&str, &str, &str, &str, PathBuf, CleanTier, bool)> = vec![
            ("win-user-temp", "Windows", "User Temp Folder", "Stale installer & app temp files in AppData\\Local\\Temp", local.join("Temp"), CleanTier::Safe, true),
            ("win-sys-temp", "Windows", "Windows Temp Folder", "System-wide temp files in C:\\Windows\\Temp", win_dir.join("Temp"), CleanTier::Safe, true),
            ("win-crashdumps", "Windows", "Crash Dumps", "Dead process .dmp files left after crashes", local.join("CrashDumps"), CleanTier::Safe, true),
            ("win-d3d", "GPU", "DirectX Shader Cache", "Stale D3DSCache GPU shaders (rebuilt automatically)", local.join("D3DSCache"), CleanTier::Safe, true),
            ("win-uv", "Python / Dev", "uv Package Cache", "Hidden Python wheel & source cache", local.join("uv/cache"), CleanTier::Safe, true),
            ("win-pip", "Python / Dev", "pip Wheel Cache", "Downloaded Python wheels", local.join("pip/Cache"), CleanTier::Safe, true),
            ("win-npm", "Node / JS", "npm Cache", "Redundant npm tarballs", roaming.join("npm-cache"), CleanTier::Safe, true),
            ("win-chrome", "Browsers", "Chrome Cache", "Chrome HTTP/Code cache (keeps logins)", local.join("Google/Chrome/User Data/Default/Cache"), CleanTier::Safe, true),
            ("win-edge", "Browsers", "Edge Cache", "Microsoft Edge cache (keeps logins)", local.join("Microsoft/Edge/User Data/Default/Cache"), CleanTier::Safe, true),
            ("win-gradle", "Android / JVM", "Gradle Caches", "Old Gradle dependency caches", home.join(".gradle/caches"), CleanTier::Aggressive, true),
            ("win-cargo", "Rust", "Cargo Crate Archives", "Compressed .crate tarballs", home.join(".cargo/registry/cache"), CleanTier::Aggressive, true),
            ("win-wu", "Windows", "Windows Update Download Cache", "Old downloaded Windows Update installers", win_dir.join("SoftwareDistribution/Download"), CleanTier::Aggressive, true),
        ];
        for (id, cat, title, desc, path, tier, delete_contents) in static_paths {
            if path.exists() {
                let bytes = dir_size(&path, 5);
                if bytes >= 256 * 1024 {
                    out.push(CleanTarget {
                        id: id.to_string(),
                        category: cat.to_string(),
                        title: title.to_string(),
                        description: desc.to_string(),
                        path_hint: path.display().to_string(),
                        tier,
                        bytes,
                        selected: tier == CleanTier::Safe,
                        action: if delete_contents { CleanAction::DeleteContents(path) } else { CleanAction::DeleteDir(path) },
                        last_status: None,
                    });
                }
            }
        }
        let protected = collect_protected_paths(&home);
        for root in [home.clone(), PathBuf::from("C:\\projects"), PathBuf::from("D:\\projects")] {
            if root.exists() {
                discover_build_artifacts(&root, 0, 3, &protected, &mut out);
            }
        }
        out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        return out;
    }

    // Linux & Unix targets
    // 1. Standard & Hidden Caches (Safe / Aggressive)
    let static_paths: Vec<(&str, &str, &str, &str, PathBuf, CleanTier, bool)> = vec![
        ("uv-cache", "Python / Dev", "uv Package Cache", "Hidden Python wheel & source cache that grows >10 GB silently", home.join(".cache/uv"), CleanTier::Safe, true),
        ("pip-cache", "Python / Dev", "pip Wheel Cache", "Downloaded Python wheels and HTTP cache", home.join(".cache/pip"), CleanTier::Safe, true),
        ("npm-cache", "Node / JS", "npm Global Cache", "Redundant npm tarballs and _cacache index", home.join(".npm"), CleanTier::Safe, true),
        ("pnpm-store", "Node / JS", "pnpm / yarn Cache", "Cached pnpm/yarn downloads", home.join(".cache/yarn"), CleanTier::Safe, true),
        ("go-build", "Go / Dev", "Go Build Cache", "Compiled Go object cache", home.join(".cache/go-build"), CleanTier::Safe, true),
        ("yay-cache", "Arch / Pkg", "AUR (yay) Build Cache", "Stale AUR source clones & compiled packages", home.join(".cache/yay"), CleanTier::Aggressive, true),
        ("stremio-cache", "Media", "Stremio Streaming Cache", "Huge hidden video buffer inside Flatpak sandbox", home.join(".var/app/com.stremio.Stremio/.stremio-server/stremio-cache"), CleanTier::Safe, true),
        ("thumbs", "Desktop", "Thumbnail Cache", "Old file-manager image/video thumbnails", home.join(".cache/thumbnails"), CleanTier::Safe, true),
        ("chrome-cache", "Browsers", "Chrome / Chromium GPU & HTTP Cache", "Browser cache & ShaderCache (keeps logins intact)", home.join(".cache/google-chrome"), CleanTier::Safe, true),
        ("chromium-cache", "Browsers", "Chromium Cache", "Chromium cache files", home.join(".cache/chromium"), CleanTier::Safe, true),
        ("gradle-caches", "Android / JVM", "Gradle Global Caches", "Old Gradle dependency & transform caches (re-downloaded if needed)", home.join(".gradle/caches"), CleanTier::Aggressive, true),
        ("cargo-registry-cache", "Rust", "Cargo Crate Archives (.crate)", "Compressed .crate tarballs (keeps unpacked src)", home.join(".cargo/registry/cache"), CleanTier::Aggressive, true),
        ("electron-caches", "Apps", "Code / Electron / Mesa Shader Caches", "Stale GPU & Mesa shader caches", home.join(".cache/mesa_shader_cache"), CleanTier::Safe, true),
    ];

    for (id, cat, title, desc, path, tier, delete_contents) in static_paths {
        if path.exists() {
            let bytes = dir_size(&path, 5);
            if bytes >= 256 * 1024 {
                out.push(CleanTarget {
                    id: id.to_string(),
                    category: cat.to_string(),
                    title: title.to_string(),
                    description: desc.to_string(),
                    path_hint: path.display().to_string(),
                    tier,
                    bytes,
                    selected: tier == CleanTier::Safe,
                    action: if delete_contents {
                        CleanAction::DeleteContents(path)
                    } else {
                        CleanAction::DeleteDir(path)
                    },
                    last_status: None,
                });
            }
        }
    }

    // 2. Aggressive Scan: Stale Rust `target/` and Android `build/` folders across home & /mnt/bigdata & /mnt/onedata
    let protected = collect_protected_paths(&home);
    let scan_roots = [
        home.clone(),
        PathBuf::from("/mnt/bigdata"),
        PathBuf::from("/mnt/onedata/projects"),
    ];
    for root in &scan_roots {
        if !root.exists() {
            continue;
        }
        discover_build_artifacts(root, 0, 3, &protected, &mut out);
    }

    // 3. System-level aggressive targets (pacman cache, journald, coredumps)
    let pacman_dir = PathBuf::from("/var/cache/pacman/pkg");
    if pacman_dir.exists() {
        let bytes = dir_size(&pacman_dir, 2);
        if bytes > 10 * 1024 * 1024 {
            out.push(CleanTarget {
                id: "pacman-pkg".to_string(),
                category: "Arch / System".to_string(),
                title: "Pacman Package Cache".to_string(),
                description: "Old downloaded .pkg.tar.zst installers (runs paccache / pacman -Sc)".to_string(),
                path_hint: "/var/cache/pacman/pkg".to_string(),
                tier: CleanTier::Aggressive,
                bytes,
                selected: false,
                action: CleanAction::RunCommand(vec![
                    "sudo".into(), "-n".into(), "pacman".into(), "-Sc".into(), "--noconfirm".into(),
                ]),
                last_status: None,
            });
        }
    }

    let coredump_dir = PathBuf::from("/var/lib/systemd/coredump");
    if coredump_dir.exists() {
        let bytes = dir_size(&coredump_dir, 2);
        if bytes > 1024 * 1024 {
            out.push(CleanTarget {
                id: "coredumps".to_string(),
                category: "Arch / System".to_string(),
                title: "Systemd Crash Coredumps".to_string(),
                description: "Dead process memory dumps left after crashes (e.g. LM Studio / Electron)".to_string(),
                path_hint: "/var/lib/systemd/coredump".to_string(),
                tier: CleanTier::Safe,
                bytes,
                selected: true,
                action: CleanAction::RunCommand(vec![
                    "sudo".into(), "-n".into(), "rm".into(), "-rf".into(), "/var/lib/systemd/coredump/*".into(),
                ]),
                last_status: None,
            });
        }
    }

    let journal_dir = PathBuf::from("/var/log/journal");
    if journal_dir.exists() {
        let bytes = dir_size(&journal_dir, 3);
        if bytes > 150 * 1024 * 1024 {
            out.push(CleanTarget {
                id: "journald".to_string(),
                category: "Arch / System".to_string(),
                title: "Vacuum Systemd Journal (>80M)".to_string(),
                description: "Trim oversized systemd binary logs down to 80 MiB".to_string(),
                path_hint: "/var/log/journal".to_string(),
                tier: CleanTier::Safe,
                bytes: bytes.saturating_sub(80 * 1024 * 1024),
                selected: true,
                action: CleanAction::RunCommand(vec![
                    "sudo".into(), "-n".into(), "journalctl".into(), "--vacuum-size=80M".into(),
                ]),
                last_status: None,
            });
        }
    }

    // 4. Hidden __pycache__ & orphan /tmp/.mount_* cleanup
    let tmp_bytes = scan_tmp_leftovers();
    if tmp_bytes > 512 * 1024 {
        out.push(CleanTarget {
            id: "tmp-orphans".to_string(),
            category: "System".to_string(),
            title: "Stale /tmp Build & AppImage Leftovers".to_string(),
            description: "Old temp directories, core files, and stale logs owned by current user".to_string(),
            path_hint: "/tmp".to_string(),
            tier: CleanTier::Aggressive,
            bytes: tmp_bytes,
            selected: false,
            action: CleanAction::RunCommand(vec![
                "bash".into(), "-c".into(),
                "find /tmp -maxdepth 1 -user \"$USER\" -mtime +1 -name '*.log' -o -name 'core.*' 2>/dev/null | xargs -r rm -rf".into(),
            ]),
            last_status: None,
        });
    }

    // Sort biggest space hogs first
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    out
}

/// Collect canonical paths of live binaries referenced by bin symlinks, systemd
/// services, or the current executable so build-folder cleanup never breaks live tools.
fn collect_protected_paths(home: &Path) -> Vec<PathBuf> {
    let mut protected = Vec::new();
    if let Ok(exe) = std::env::current_exe().and_then(fs::canonicalize) {
        protected.push(exe);
    }

    let bin_dirs = [
        home.join(".local/bin"),
        home.join("bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    for dir in bin_dirs {
        if let Ok(entries) = fs::read_dir(&dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.is_symlink() {
                    if let Ok(canon) = fs::canonicalize(&p) {
                        protected.push(canon);
                    }
                }
            }
        }
    }

    // Protect binaries referenced by systemd user/system service ExecStart= lines
    let unit_dirs = [
        home.join(".config/systemd/user"),
        PathBuf::from("/etc/systemd/system"),
    ];
    for dir in unit_dirs {
        if let Ok(entries) = fs::read_dir(&dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) != Some("service") {
                    continue;
                }
                if let Ok(txt) = fs::read_to_string(&p) {
                    for line in txt.lines() {
                        let trimmed = line.trim();
                        if let Some(rest) = trimmed.strip_prefix("ExecStart=") {
                            let cmd = rest.trim_start_matches(['-', '@', '+', '!', ':']);
                            if let Some(tok) = cmd.split_whitespace().next() {
                                let candidate = PathBuf::from(tok);
                                if candidate.is_absolute() {
                                    if let Ok(canon) = fs::canonicalize(&candidate) {
                                        protected.push(canon);
                                    } else {
                                        protected.push(candidate);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    protected
}

fn is_protected_build_dir(dir: &Path, protected: &[PathBuf]) -> bool {
    let canon = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    protected.iter().any(|prot| prot.starts_with(&canon))
}

fn discover_build_artifacts(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    protected: &[PathBuf],
    out: &mut Vec<CleanTarget>,
) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for ent in entries.flatten() {
        let p = ent.path();
        if !p.is_dir() || p.is_symlink() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "node_modules" {
            if name == "node_modules" {
                let cache = p.join(".cache");
                if cache.exists() {
                    let b = dir_size(&cache, 4);
                    if b > 5 * 1024 * 1024 {
                        out.push(CleanTarget {
                            id: format!("nm-cache:{}", cache.display()),
                            category: "Node / Deep".to_string(),
                            title: format!("node_modules/.cache ({})", dir.file_name().unwrap_or_default().to_string_lossy()),
                            description: "Bundler cache (Vite/Webpack/Babel) inside project".to_string(),
                            path_hint: cache.display().to_string(),
                            tier: CleanTier::Safe,
                            bytes: b,
                            selected: true,
                            action: CleanAction::DeleteDir(cache),
                            last_status: None,
                        });
                    }
                }
            }
            continue;
        }

        if name == "target" && dir.join("Cargo.toml").is_file() {
            // Skip leanpro-cleaner's own target and any target/ backing a live symlink or systemd service
            if p.to_string_lossy().contains("leanpro-cleaner") || is_protected_build_dir(&p, protected) {
                continue;
            }
            let b = dir_size(&p, 5);
            if b > 50 * 1024 * 1024 {
                let proj = dir.file_name().unwrap_or_default().to_string_lossy();
                out.push(CleanTarget {
                    id: format!("rust-target:{}", p.display()),
                    category: "Rust / Deep".to_string(),
                    title: format!("Rust target/ ({proj})"),
                    description: "Compiled Cargo debug/release intermediates (rebuilds on cargo build)".to_string(),
                    path_hint: p.display().to_string(),
                    tier: CleanTier::Nuclear,
                    bytes: b,
                    selected: false,
                    action: CleanAction::DeleteDir(p),
                    last_status: None,
                });
            }
            continue;
        }

        if name == "build" && (dir.join("build.gradle.kts").is_file() || dir.join("build.gradle").is_file() || dir.join("app").join("build.gradle.kts").is_file()) {
            if is_protected_build_dir(&p, protected) {
                continue;
            }
            let b = dir_size(&p, 5);
            if b > 40 * 1024 * 1024 {
                let proj = dir.file_name().unwrap_or_default().to_string_lossy();
                out.push(CleanTarget {
                    id: format!("gradle-build:{}", p.display()),
                    category: "Android / Deep".to_string(),
                    title: format!("Gradle build/ ({proj})"),
                    description: "Android/Gradle intermediate dex & APK build outputs".to_string(),
                    path_hint: p.display().to_string(),
                    tier: CleanTier::Aggressive,
                    bytes: b,
                    selected: false,
                    action: CleanAction::DeleteDir(p),
                    last_status: None,
                });
            }
            continue;
        }

        discover_build_artifacts(&p, depth + 1, max_depth, protected, out);
    }
}

fn scan_tmp_leftovers() -> u64 {
    let mut sum = 0u64;
    if let Ok(entries) = fs::read_dir("/tmp") {
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if name.ends_with(".log") || name.starts_with("core.") {
                if let Ok(m) = ent.metadata() {
                    sum += m.len();
                }
            }
        }
    }
    sum
}

pub fn execute_clean(target: &CleanTarget) -> Result<u64, String> {
    let reclaimed = target.bytes;
    match &target.action {
        CleanAction::DeleteContents(dir) => {
            if let Ok(entries) = fs::read_dir(dir) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if p.is_dir() && !p.is_symlink() {
                        fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                    } else {
                        fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                    }
                }
            }
            Ok(reclaimed)
        }
        CleanAction::DeleteDir(dir) => {
            if dir.exists() {
                fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            Ok(reclaimed)
        }
        CleanAction::RunCommand(argv) => {
            if argv.is_empty() {
                return Err("Empty command".into());
            }
            let out = if argv.len() >= 4 && argv[0] == "sudo" && argv[2] == "rm" {
                Command::new("sudo")
                    .args(["-n", "bash", "-c", "rm -rf /var/lib/systemd/coredump/*"])
                    .output()
            } else {
                Command::new(&argv[0]).args(&argv[1..]).output()
            }
            .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(reclaimed)
            } else {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                Err(if err.is_empty() { format!("exit {}", out.status) } else { err })
            }
        }
    }
}

pub fn dir_size(path: &Path, max_depth: usize) -> u64 {
    if max_depth == 0 {
        return 0;
    }
    let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for ent in entries.flatten() {
            total = total.saturating_add(dir_size(&ent.path(), max_depth - 1));
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_live_symlinked_targets() {
        let protected = collect_protected_paths(&user_home());
        let aura_os_target = Path::new("/mnt/bigdata/aura-os-work/rust/target");
        if aura_os_target.exists() {
            assert!(is_protected_build_dir(aura_os_target, &protected));
        }
        let aura_portal_target = Path::new("/mnt/onedata/projects/aura-portal/target");
        if aura_portal_target.exists() {
            assert!(is_protected_build_dir(aura_portal_target, &protected));
        }
        let evac_target = Path::new("/mnt/bigdata/data-evac/Apis-Aura/dae-desktop/target");
        if evac_target.exists() {
            assert!(!is_protected_build_dir(evac_target, &protected));
        }
    }
}
