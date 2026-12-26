//! Formatting helpers, label maps, and SmartTrim guard classification.

use crate::sys::types::{ArbiterConfig, ProcessEntry};

pub fn clamp_f32(v: f32, lo: f32, hi: f32) -> f32 {
    v.clamp(lo, hi)
}

pub fn clamp_f64(v: f64, lo: f64, hi: f64) -> f64 {
    v.clamp(lo, hi)
}

pub fn fmt_pct(v: f32, digits: usize) -> String {
    format!("{v:.digits$}%")
}

pub fn fmt_mb(mb: f64, digits: usize) -> String {
    if mb >= 10240.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.digits$} MB")
    }
}

pub fn fmt_kb_s(kb: f64) -> String {
    if kb >= 1_048_576.0 {
        format!("{:.1} GB/s", kb / 1_048_576.0)
    } else if kb >= 1024.0 {
        format!("{:.1} MB/s", kb / 1024.0)
    } else {
        format!("{kb:.0} KB/s")
    }
}

pub fn fmt_mb_s(mb: f64) -> String {
    if mb >= 1024.0 {
        format!("{:.2} GB/s", mb / 1024.0)
    } else if mb >= 100.0 {
        format!("{mb:.0} MB/s")
    } else {
        format!("{mb:.1} MB/s")
    }
}

pub fn fmt_mhz(mhz: u32) -> String {
    if mhz >= 1000 {
        format!("{:.2} GHz", mhz as f64 / 1000.0)
    } else {
        format!("{mhz} MHz")
    }
}

pub fn fmt_cache_kb(kb: u64) -> String {
    if kb == 0 {
        "—".into()
    } else if kb >= 1024 {
        let mb = kb as f64 / 1024.0;
        if mb >= 10.0 {
            format!("{mb:.0} MB")
        } else {
            format!("{mb:.1} MB")
        }
    } else {
        format!("{kb} KB")
    }
}

pub fn fmt_duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn fmt_ago(timestamp_ms: u64) -> String {
    let now = now_ms();
    let diff_s = now.saturating_sub(timestamp_ms) / 1000;
    if diff_s < 5 {
        "just now".into()
    } else if diff_s < 60 {
        format!("{diff_s}s ago")
    } else if diff_s < 3600 {
        format!("{}m ago", diff_s / 60)
    } else {
        format!("{}h ago", diff_s / 3600)
    }
}

pub fn fmt_time_hms(timestamp_ms: u64) -> String {
    let secs = (timestamp_ms / 1000) % 86_400;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn intent_label(mode: &str) -> &'static str {
    match mode {
        "adaptive" => "Adaptive Auto",
        "focus" => "Focus",
        "throughput" => "Throughput",
        "quiet" => "Quiet",
        _ => "Adaptive Auto",
    }
}

pub fn workload_label(workload: &str) -> &'static str {
    match workload {
        "Gaming" => "Gaming",
        "Interactive" => "Interactive",
        "HeavyCompute" => "Heavy Compute",
        "Idle" => "Idle",
        "BatterySaving" => "Battery Saving",
        _ => "Interactive",
    }
}

pub fn persona_label(persona: &str) -> &'static str {
    match persona {
        "balanced" => "Balanced",
        "developer" => "Developer",
        "creative" => "Creative",
        "productivity" => "Productivity",
        "quiet" => "Quiet",
        _ => "Balanced",
    }
}

pub fn short_cpu_name(raw: &str) -> String {
    if raw.trim().is_empty() {
        return "Detecting CPU".into();
    }
    let mut s = raw
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(r)", "")
        .replace("(tm)", "")
        .replace('®', "")
        .replace('™', "");
    for needle in [
        "Processor",
        "processor",
        "CPU",
        "16-Core",
        "14-Core",
        "12-Core",
        "10-Core",
        "8-Core",
        "6-Core",
        "4-Core",
        "24-Core",
        "32-Core",
    ] {
        s = s.replace(needle, "");
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn short_gpu_name(raw: &str) -> String {
    let mut s = raw
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace('®', "")
        .replace('™', "");
    for prefix in [
        "NVIDIA GeForce ",
        "AMD Radeon ",
        "Intel ",
        "NVIDIA ",
        "AMD ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimGuard {
    Protected,
    Game,
    Foreground,
    Excluded,
    Warm,
    BelowMinWs,
    Cold,
}

impl TrimGuard {
    pub fn label(self) -> &'static str {
        match self {
            Self::Protected => "Protected",
            Self::Game => "Game",
            Self::Foreground => "Foreground",
            Self::Excluded => "Excluded",
            Self::Warm => "Warm",
            Self::BelowMinWs => "Below min WS",
            Self::Cold => "Cold",
        }
    }
}

pub fn smart_trim_guard(p: &ProcessEntry, cfg: &ArbiterConfig) -> TrimGuard {
    if p.is_protected || p.pid <= 4 {
        return TrimGuard::Protected;
    }
    if p.is_game {
        return TrimGuard::Game;
    }
    if p.is_foreground {
        return TrimGuard::Foreground;
    }
    if let Some(ref rule_id) = p.matched_rule_id {
        if cfg
            .rules
            .iter()
            .any(|r| &r.id == rule_id && r.exclude_smart_trim)
        {
            return TrimGuard::Excluded;
        }
    }
    if p.cpu_pct >= 2.0
        || p.page_faults_per_sec > cfg.smart_trim_max_faults_per_sec
        || (p.io_read_kb_s + p.io_write_kb_s) >= 512.0
    {
        return TrimGuard::Warm;
    }
    if p.working_set_mb < cfg.smart_trim_min_working_set_mb {
        return TrimGuard::BelowMinWs;
    }
    TrimGuard::Cold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_units_consistently() {
        assert_eq!(fmt_mb(512.0, 0), "512 MB");
        assert_eq!(fmt_mb(2048.0, 0), "2.00 GB");
        assert_eq!(fmt_mb(16384.0, 0), "16.0 GB");
        assert_eq!(fmt_mhz(4850), "4.85 GHz");
        assert_eq!(fmt_mhz(800), "800 MHz");
        assert_eq!(fmt_duration(45), "45s");
        assert_eq!(fmt_duration(185), "3m 5s");
        assert_eq!(short_gpu_name("AMD Radeon(TM) RX 6700 XT"), "RX 6700 XT");
    }
}
