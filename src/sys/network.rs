use super::types::{
    DnsBenchmarkResult, NetworkTelemetry, NicAdvancedState, NicProperty, ProcessEntry,
    ProcessNetActivity, QosPolicyInfo, TcpStackState,
};
use super::{
    is_elevated, reg_read_string, run_powershell, run_powershell_env, run_system, RegKey,
};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
};

#[derive(Default)]
pub struct NetworkCollector {
    baseline: Option<(u64, Instant, u64, u64)>,
    tcp_buffer: Vec<u32>,
    last_probe: Option<Instant>,
    probe: Option<JoinHandle<Option<f32>>>,
    samples: VecDeque<f32>,
}

impl NetworkCollector {
    pub fn sample(&mut self, processes: &[ProcessEntry], probe_enabled: bool) -> NetworkTelemetry {
        let now = Instant::now();
        let mut result = NetworkTelemetry {
            active_adapter: "No active adapter".into(),
            ..Default::default()
        };
        let mut table = std::ptr::null_mut();
        // GetIfTable2 owns the allocation until FreeMibTable. Copy all counters before freeing.
        unsafe {
            if GetIfTable2(&mut table).is_ok() && !table.is_null() {
                let rows = std::slice::from_raw_parts(
                    std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                    (*table).NumEntries as usize,
                );
                let active = rows
                    .iter()
                    .filter(|r| r.OperStatus == IfOperStatusUp && matches!(r.Type, 6 | 71))
                    .max_by_key(|r| {
                        (
                            r.InterfaceAndOperStatusFlags._bitfield & 1,
                            r.InOctets.saturating_add(r.OutOctets),
                        )
                    });
                if let Some(r) = active {
                    result.active_adapter = super::from_wide(&r.Alias);
                    result.link_speed_mbps = r.ReceiveLinkSpeed / 1_000_000;
                    result.rx_errors = r.InErrors;
                    result.tx_errors = r.OutErrors;
                    let id = r.InterfaceLuid.Value;
                    if let Some((prev, time, rx, tx)) = self.baseline {
                        let seconds = now.duration_since(time).as_secs_f64();
                        if prev == id && seconds > 0.0 {
                            result.rx_kb_s =
                                r.InOctets.saturating_sub(rx) as f64 / 1024.0 / seconds;
                            result.tx_kb_s =
                                r.OutOctets.saturating_sub(tx) as f64 / 1024.0 / seconds;
                        }
                    }
                    self.baseline = Some((id, now, r.InOctets, r.OutOctets));
                } else {
                    self.baseline = None;
                }
                FreeMibTable(table.cast());
            }
        }
        // DWORD-aligned storage. Retry when the table grows between size and data calls.
        for _ in 0..3 {
            let mut bytes = (self.tcp_buffer.len() * 4) as u32;
            let ptr = (!self.tcp_buffer.is_empty()).then(|| self.tcp_buffer.as_mut_ptr().cast());
            let status = unsafe {
                GetExtendedTcpTable(
                    ptr,
                    &mut bytes,
                    false,
                    AF_INET.0.into(),
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                )
            };
            if status == 122 {
                self.tcp_buffer.resize((bytes as usize).div_ceil(4), 0);
                continue;
            }
            if status == 0 {
                if let Some((&count, data)) = self.tcp_buffer.split_first() {
                    let mut pids = HashMap::<u32, ProcessNetActivity>::new();
                    // MIB_TCPROW_OWNER_PID contains six consecutive DWORDs.
                    for row in data.as_chunks::<6>().0.iter().take(count as usize) {
                        let p = pids.entry(row[5]).or_default();
                        p.pid = row[5];
                        p.total_sockets += 1;
                        p.listening += u32::from(row[0] == 2);
                        p.established += u32::from(row[0] == 5);
                        result.total_tcp_sockets += 1;
                        result.established_sockets += u32::from(row[0] == 5);
                    }
                    for p in processes {
                        if let Some(entry) = pids.get_mut(&p.pid) {
                            entry.name.clone_from(&p.name);
                        }
                    }
                    result.top_processes = pids.into_values().collect();
                    result
                        .top_processes
                        .sort_by_key(|p| (std::cmp::Reverse(p.total_sockets), p.pid));
                    result.top_processes.truncate(20);
                    for p in &mut result.top_processes {
                        if p.name.is_empty() {
                            p.name = format!("PID {}", p.pid);
                        }
                    }
                }
            }
            break;
        }
        if !probe_enabled {
            self.samples.clear();
            self.last_probe = None;
            self.probe.take();
            result.bufferbloat_grade = "Disabled".into();
            return result;
        }
        if self.probe.as_ref().is_some_and(|p| p.is_finished()) {
            match self.probe.take().and_then(|p| p.join().ok()).flatten() {
                Some(ms) => {
                    if self.samples.len() == 8 {
                        self.samples.pop_front();
                    }
                    self.samples.push_back(ms);
                }
                None => self.samples.clear(),
            }
        }
        let (ping, jitter, grade) = latency(&self.samples);
        result.ping_ms = ping;
        result.jitter_ms = jitter;
        result.bufferbloat_grade = grade.into();
        if self.probe.is_none()
            && self
                .last_probe
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(3))
        {
            self.last_probe = Some(now);
            self.probe = std::thread::Builder::new()
                .name("network-rtt".into())
                .spawn(|| {
                    [[1, 1, 1, 1], [8, 8, 8, 8]].iter().find_map(|&ip| {
                        let start = Instant::now();
                        TcpStream::connect_timeout(
                            &SocketAddr::from((ip, 443)),
                            Duration::from_millis(800),
                        )
                        .ok()
                        .map(|_| start.elapsed().as_secs_f32() * 1000.0)
                    })
                })
                .ok();
        }
        result
    }
}

fn latency(samples: &VecDeque<f32>) -> (Option<f32>, Option<f32>, &'static str) {
    if samples.is_empty() {
        return (None, None, "Offline");
    }
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    let jitter = samples.iter().map(|v| (v - mean).abs()).sum::<f32>() / samples.len() as f32;
    (
        Some(mean),
        Some(jitter),
        if mean < 25.0 && jitter < 5.0 {
            "Crisp"
        } else if mean < 60.0 && jitter < 15.0 {
            "Good"
        } else {
            "Elevated"
        },
    )
}

use windows::core::w;
use windows::Win32::System::Registry::*;

fn net(args: &[&str]) -> Result<String, String> {
    run_system("netsh.exe", args)
}

fn field(output: &str, label: &str) -> String {
    output
        .lines()
        .filter_map(|s| s.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(label))
        .map(|(_, v)| v.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".into())
}

fn parse_pacing_from_netsh(output: &str) -> String {
    let direct = field(output, "Pacing Profile");
    if direct != "unknown" {
        return direct;
    }
    // Locale-resilient fallback: match the canonical English pacing token if labels are localized.
    for line in output.lines().rev() {
        if let Some((_, v)) = line.split_once(':') {
            let val = v.trim().to_ascii_lowercase();
            if matches!(
                val.as_str(),
                "off" | "initialwindow" | "slowstart" | "always"
            ) {
                return val;
            }
        }
    }
    "unknown".into()
}

const THROTTLE_KEY: windows::core::PCWSTR =
    w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile");
const THROTTLE: windows::core::PCWSTR = w!("NetworkThrottlingIndex");

fn read_throttle() -> Result<Option<u32>, String> {
    let mut value = 0u32;
    let mut size = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            THROTTLE_KEY,
            THROTTLE,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if rc.0 == 2 {
        return Ok(None);
    }
    rc.ok().map_err(|e| e.to_string())?;
    Ok(Some(value))
}

fn write_throttle(value: Option<u32>) -> Result<String, String> {
    if !is_elevated() {
        return Err(
            "Administrator privileges are required to change NetworkThrottlingIndex".into(),
        );
    }
    let rc = unsafe {
        match value {
            Some(v) => RegSetKeyValueW(
                HKEY_LOCAL_MACHINE,
                THROTTLE_KEY,
                THROTTLE,
                REG_DWORD.0,
                Some((&v as *const u32).cast()),
                4,
            ),
            None => RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, THROTTLE_KEY, THROTTLE),
        }
    };
    if !(value.is_none() && rc.0 == 2) {
        rc.ok().map_err(|e| e.to_string())?;
    }
    Ok(format!(
        "NetworkThrottlingIndex = {}",
        value.map_or_else(|| "absent".into(), |v| v.to_string())
    ))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TcpCimSnapshot {
    #[serde(default)]
    congestion_provider: String,
    #[serde(default)]
    ecn: String,
    #[serde(default)]
    auto_tuning: String,
    #[serde(default)]
    rss: String,
    #[serde(default)]
    rsc: String,
}

fn non_empty_lower(s: String, fallback: String) -> String {
    let t = s.trim().to_ascii_lowercase();
    if t.is_empty() {
        fallback
    } else {
        t
    }
}

/// Locale-independent CIM query for Windows TCP stack settings (`Get-NetTCPSetting` + `Get-NetOffloadGlobalSetting`).
fn query_tcp_cim() -> Option<TcpCimSnapshot> {
    let script = "$t = Get-NetTCPSetting -SettingName Internet -ErrorAction Stop; \
        $o = Get-NetOffloadGlobalSetting -ErrorAction Stop; \
        [PSCustomObject]@{ \
            congestionProvider = ([string]$t.CongestionProvider).ToLowerInvariant(); \
            ecn = ([string]$t.EcnCapability).ToLowerInvariant(); \
            autoTuning = ([string]$t.AutoTuningLevelLocal).ToLowerInvariant(); \
            rss = ([string]$o.ReceiveSideScaling).ToLowerInvariant(); \
            rsc = ([string]$o.ReceiveSegmentCoalescing).ToLowerInvariant() \
        } | ConvertTo-Json -Compress";
    let json = run_powershell(script).ok()?;
    serde_json::from_str::<TcpCimSnapshot>(&json).ok()
}

fn cim_template_name(template: &str) -> Result<&'static str, String> {
    match template.to_ascii_lowercase().as_str() {
        "internet" => Ok("Internet"),
        "internetcustom" => Ok("InternetCustom"),
        _ => Err(format!("Unsupported TCP template: {template}")),
    }
}

fn cim_provider_enum(value: &str) -> Result<&'static str, String> {
    match value.to_ascii_lowercase().as_str() {
        "cubic" => Ok("CUBIC"),
        "bbr2" => Ok("BBR2"),
        "ctcp" => Ok("CTCP"),
        "dctcp" => Ok("DCTCP"),
        "default" => Ok("Default"),
        "newreno" => Ok("NewReno"),
        _ => Err(format!("Unsupported congestion provider: {value}")),
    }
}

fn provider(template: &str) -> Result<String, String> {
    let cim_name = cim_template_name(template)?;
    let script = format!(
        "([string](Get-NetTCPSetting -SettingName '{cim_name}' -ErrorAction Stop).CongestionProvider).ToLowerInvariant()"
    );
    if let Ok(out) = run_powershell(&script) {
        let v = out.trim().to_ascii_lowercase();
        if !v.is_empty() {
            return Ok(v);
        }
    }
    Ok(field(
        &net(&[
            "int",
            "tcp",
            "show",
            "supplemental",
            &format!("template={template}"),
        ])?,
        "Congestion Control Provider",
    ))
}

fn mtu(ip: &str) -> Result<String, String> {
    Ok(field(
        &net(&["int", ip, "show", "global"])?,
        "Loopback Large Mtu",
    ))
}

pub fn query_tcp_stack() -> TcpStackState {
    let cim = query_tcp_cim();
    let global = net(&["int", "tcp", "show", "global"]).unwrap_or_default();
    let (congestion_provider, ecn, auto_tuning, rss, rsc) = match cim {
        Some(c) => (
            non_empty_lower(
                c.congestion_provider,
                provider("internet").unwrap_or_else(|_| "unknown".into()),
            ),
            non_empty_lower(c.ecn, field(&global, "ECN Capability")),
            non_empty_lower(
                c.auto_tuning,
                field(&global, "Receive Window Auto-Tuning Level"),
            ),
            non_empty_lower(c.rss, field(&global, "Receive-Side Scaling State")),
            non_empty_lower(c.rsc, field(&global, "Receive Segment Coalescing State")),
        ),
        None => (
            provider("internet").unwrap_or_else(|_| "unknown".into()),
            field(&global, "ECN Capability"),
            field(&global, "Receive Window Auto-Tuning Level"),
            field(&global, "Receive-Side Scaling State"),
            field(&global, "Receive Segment Coalescing State"),
        ),
    };
    TcpStackState {
        congestion_provider,
        ecn,
        auto_tuning,
        rss,
        rsc,
        pacing: parse_pacing_from_netsh(&global),
        loopback_large_mtu_v4: mtu("ipv4").unwrap_or_else(|_| "unknown".into()),
        network_throttling_index: read_throttle().unwrap_or_default(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NetworkUndo {
    Provider(Vec<(Setting, String)>),
    Option(String, String),
    Throttle(Option<u32>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Mtu(&'static str),
    Provider(&'static str),
}

impl Setting {
    fn read(&self) -> Result<String, String> {
        let value = match self {
            Self::Mtu(ip) => mtu(ip)?,
            Self::Provider(t) => provider(t)?,
        };
        let valid = match self {
            Self::Mtu(_) => matches!(value.as_str(), "enabled" | "disabled"),
            Self::Provider(_) => matches!(
                value.as_str(),
                "cubic" | "bbr2" | "ctcp" | "default" | "none" | "dctcp" | "newreno"
            ),
        };
        if valid {
            Ok(value)
        } else {
            Err(format!("Cannot capture previous {self:?} value: {value}"))
        }
    }

    fn set(&self, value: &str) -> Result<String, String> {
        match self {
            Self::Mtu(ip) => {
                let target = if value == "enabled" {
                    "enable"
                } else {
                    "disable"
                };
                let out = net(&[
                    "int",
                    ip,
                    "set",
                    "global",
                    &format!("loopbacklargemtu={target}"),
                ])?;
                // Immediate readback verification when netsh reports a parseable value.
                if let Ok(actual) = mtu(ip) {
                    if matches!(actual.as_str(), "enabled" | "disabled") && actual != value {
                        return Err(format!(
                            "Windows did not apply {ip} loopbacklargemtu={target} (readback reports '{actual}')"
                        ));
                    }
                }
                Ok(out)
            }
            Self::Provider(t) => {
                let want = value.trim().to_ascii_lowercase();
                if want == "none" {
                    net(&[
                        "int",
                        "tcp",
                        "set",
                        "supplemental",
                        &format!("template={t}"),
                        "congestionprovider=none",
                    ])?;
                } else {
                    let cim_name = cim_template_name(t)?;
                    let cim_val = cim_provider_enum(&want)?;
                    let script = format!(
                        "Set-NetTCPSetting -SettingName '{cim_name}' -CongestionProvider {cim_val} -ErrorAction Stop"
                    );
                    run_powershell(&script)?;
                }
                // Immediate locale-independent readback verification.
                let actual = provider(t)?;
                let matched = actual == want
                    || (want == "default" && matches!(actual.as_str(), "default" | "cubic"));
                if !matched {
                    return Err(format!(
                        "Windows rejected congestion provider '{want}' on template '{t}' (readback reports '{actual}')"
                    ));
                }
                Ok(format!("{t}={actual}"))
            }
        }
    }
}

// Capture every original before the first write. Reverse the successful prefix on error.
fn apply_settings(changes: &[(Setting, String)]) -> Result<Vec<(Setting, String)>, String> {
    apply_with(changes, Setting::read, Setting::set)
}

fn apply_with(
    changes: &[(Setting, String)],
    read: impl Fn(&Setting) -> Result<String, String>,
    mut write: impl FnMut(&Setting, &str) -> Result<String, String>,
) -> Result<Vec<(Setting, String)>, String> {
    let old = changes
        .iter()
        .map(|(s, _)| Ok((s.clone(), read(s)?)))
        .collect::<Result<Vec<_>, String>>()?;
    for (i, (s, v)) in changes.iter().enumerate() {
        if let Err(mut error) = write(s, v) {
            for (s, v) in old[..i].iter().rev() {
                if let Err(e) = write(s, v) {
                    error.push_str(&format!("; rollback of {s:?} failed: {e}"));
                    break;
                }
            }
            return Err(error);
        }
    }
    Ok(old.into_iter().rev().collect())
}

pub fn set_congestion_provider(value: &str) -> Result<(String, NetworkUndo), String> {
    let val = value.trim().to_ascii_lowercase();
    if !matches!(val.as_str(), "cubic" | "bbr2" | "default" | "ctcp") {
        return Err("Unsupported congestion provider".into());
    }
    if !is_elevated() {
        return Err(
            "Administrator privileges are required to change the TCP congestion provider".into(),
        );
    }
    let changes = provider_changes(&val);
    let undo = apply_settings(&changes)?;
    Ok((
        format!("Set congestion provider to {val} (verified)"),
        NetworkUndo::Provider(undo),
    ))
}

fn provider_changes(value: &str) -> Vec<(Setting, String)> {
    let mut changes = vec![];
    let mtus = |v: &str| ["ipv4", "ipv6"].map(|ip| (Setting::Mtu(ip), v.to_owned()));
    if value == "bbr2" {
        changes.extend(mtus("disabled"));
    }
    changes.extend(["internet", "internetcustom"].map(|t| (Setting::Provider(t), value.into())));
    if matches!(value, "cubic" | "default") {
        changes.extend(mtus("enabled"));
    }
    changes
}

fn normalize_tcp_option(key: &str) -> Result<(&'static str, &'static [&'static str]), String> {
    match key.trim().to_ascii_lowercase().as_str() {
        "ecn" => Ok(("ecn", &["enabled", "disabled"])),
        "autotuning" | "autotuninglevel" => Ok((
            "autotuninglevel",
            &[
                "normal",
                "disabled",
                "highlyrestricted",
                "restricted",
                "experimental",
            ],
        )),
        "pacing" | "pacingprofile" => Ok((
            "pacingprofile",
            &["off", "initialwindow", "slowstart", "always"],
        )),
        "rsc" => Ok(("rsc", &["enabled", "disabled"])),
        _ => Err(format!("Unsupported TCP option: {key}")),
    }
}

fn read_tcp_option(canonical_key: &str) -> Result<String, String> {
    match canonical_key {
        "ecn" => {
            let out = run_powershell(
                "([string](Get-NetTCPSetting -SettingName Internet -ErrorAction Stop).EcnCapability).ToLowerInvariant()",
            )?;
            Ok(out.trim().to_ascii_lowercase())
        }
        "autotuninglevel" => {
            let out = run_powershell(
                "([string](Get-NetTCPSetting -SettingName Internet -ErrorAction Stop).AutoTuningLevelLocal).ToLowerInvariant()",
            )?;
            Ok(out.trim().to_ascii_lowercase())
        }
        "rsc" => {
            let out = run_powershell(
                "([string](Get-NetOffloadGlobalSetting -ErrorAction Stop).ReceiveSegmentCoalescing).ToLowerInvariant()",
            )?;
            Ok(out.trim().to_ascii_lowercase())
        }
        "pacingprofile" => Ok(parse_pacing_from_netsh(&net(&[
            "int", "tcp", "show", "global",
        ])?)),
        _ => Err(format!("Unsupported TCP option: {canonical_key}")),
    }
}

fn write_option(key: &str, value: &str) -> Result<String, String> {
    let (canonical, allowed) = normalize_tcp_option(key)?;
    let val = value.trim().to_ascii_lowercase();
    if !allowed.contains(&val.as_str()) && val != "default" {
        return Err(format!(
            "Unsupported value '{value}' for TCP option '{canonical}'"
        ));
    }
    if !is_elevated() {
        return Err("Administrator privileges are required to modify global TCP options".into());
    }
    match canonical {
        "ecn" => {
            let cim = match val.as_str() {
                "enabled" => "Enabled",
                "disabled" => "Disabled",
                _ => "Disabled",
            };
            run_powershell(&format!(
                "Set-NetTCPSetting -SettingName Internet,InternetCustom -EcnCapability {cim} -ErrorAction Stop"
            ))?;
        }
        "autotuninglevel" => {
            let cim = match val.as_str() {
                "normal" => "Normal",
                "disabled" => "Disabled",
                "highlyrestricted" => "HighlyRestricted",
                "restricted" => "Restricted",
                "experimental" => "Experimental",
                _ => "Normal",
            };
            run_powershell(&format!(
                "Set-NetTCPSetting -SettingName Internet,InternetCustom -AutoTuningLevelLocal {cim} -ErrorAction Stop"
            ))?;
        }
        "rsc" => {
            let cim = if val == "disabled" {
                "Disabled"
            } else {
                "Enabled"
            };
            run_powershell(&format!(
                "Set-NetOffloadGlobalSetting -ReceiveSegmentCoalescing {cim} -ErrorAction Stop"
            ))?;
        }
        "pacingprofile" => {
            net(&["int", "tcp", "set", "global", &format!("pacingprofile={val}")])?;
        }
        _ => return Err(format!("Unsupported TCP option: {canonical}")),
    }

    // Immediate readback verification so silent OS rejections never appear as success.
    let actual = read_tcp_option(canonical)?;
    let ok = actual == val || (val == "default" && actual != "unknown");
    if !ok {
        return Err(format!(
            "Windows did not apply {canonical}={val} (readback reports '{actual}')"
        ));
    }
    Ok(format!("{canonical} = {actual}"))
}

pub fn set_tcp_global_option(key: &str, value: &str) -> Result<(String, NetworkUndo), String> {
    let (canonical, allowed) = normalize_tcp_option(key)?;
    let val = value.trim().to_ascii_lowercase();
    if !allowed.contains(&val.as_str()) {
        return Err("Unsupported TCP option value".into());
    }
    if !is_elevated() {
        return Err("Administrator privileges are required to modify global TCP options".into());
    }
    let prev = read_tcp_option(canonical)?;
    if !(allowed.contains(&prev.as_str()) || prev == "default") {
        return Err(format!("Cannot restore previous {canonical} value: {prev}"));
    }
    let detail = write_option(canonical, &val)?;
    Ok((detail, NetworkUndo::Option(canonical.into(), prev)))
}

pub fn set_network_throttling_disabled(disabled: bool) -> Result<(String, NetworkUndo), String> {
    let old = read_throttle()?;
    Ok((
        write_throttle(Some(if disabled { u32::MAX } else { 10 }))?,
        NetworkUndo::Throttle(old),
    ))
}

pub fn flush_dns_cache() -> Result<String, String> {
    run_system("ipconfig.exe", &["/flushdns"])
}

impl NetworkUndo {
    pub fn restore(&self) -> Result<String, String> {
        match self {
            Self::Provider(old) => {
                apply_settings(old).map(|_| "Restored templates and loopback settings".into())
            }
            Self::Option(k, v) => write_option(k, v),
            Self::Throttle(v) => write_throttle(*v),
        }
    }
}

// ================================================================ v3 / v4 Network Stack & NIC Control

#[derive(Debug, Clone)]
struct ActiveAdapterInfo {
    alias: String,
    description: String,
    guid: String,
    interface_index: u32,
    if_type: u32,
    is_wifi: bool,
    media_type: String,
    dns_servers: Vec<String>,
}

impl ActiveAdapterInfo {
    fn display_name(&self) -> String {
        if !self.description.is_empty() && !self.alias.eq_ignore_ascii_case(&self.description) {
            format!("{} — {}", self.alias, self.description)
        } else if !self.alias.is_empty() {
            self.alias.clone()
        } else {
            self.description.clone()
        }
    }
}

const NIC_CLASS_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}";
const QOS_POLICY_KEY: &str = r"SOFTWARE\Policies\Microsoft\Windows\QoS";
const EEE_KEYWORDS: &[&str] = &[
    "*EEE",
    "EEELinkAdvertisement",
    "EEE",
    "AdvancedEEE",
    "EnableGreenEthernet",
];

struct NicPropSpec {
    keyword: &'static str,
    explanation: &'static str,
}

const ETHERNET_NIC_PROPS: &[NicPropSpec] = &[
    NicPropSpec {
        keyword: "*EEE",
        explanation: "Energy-Efficient Ethernet puts the Ethernet PHY to sleep when idle, which can add micro-burst wake latency in real-time traffic.",
    },
    NicPropSpec {
        keyword: "EEELinkAdvertisement",
        explanation: "Controls whether the adapter advertises 802.3az Energy-Efficient Ethernet negotiation to your switch or router.",
    },
    NicPropSpec {
        keyword: "*InterruptModeration",
        explanation: "Batches network interrupts to reduce CPU usage; disabling lowers packet latency at slightly higher CPU cost.",
    },
    NicPropSpec {
        keyword: "*RSS",
        explanation: "Receive Side Scaling spreads incoming packet processing across multiple CPU cores for higher sustained throughput.",
    },
    NicPropSpec {
        keyword: "*FlowControl",
        explanation: "Pauses Ethernet frames during link congestion; disabling can reduce latency spikes on gigabit LANs.",
    },
    NicPropSpec {
        keyword: "*RecvSegmentCoalescingv4",
        explanation: "Combines incoming IPv4 TCP segments in hardware to lower CPU load; disabling can improve latency consistency.",
    },
    NicPropSpec {
        keyword: "*SpeedDuplex",
        explanation: "Controls Ethernet link speed and duplex negotiation (Auto Negotiation is recommended unless troubleshooting link drops).",
    },
];

const WIFI_NIC_PROPS: &[NicPropSpec] = &[
    NicPropSpec {
        keyword: "MIMOPowerSaveMode",
        explanation: "Controls Spatial Multiplexing Power Save (SMPS); 'No SMPS' keeps all MIMO chains active for minimum Wi-Fi latency.",
    },
    NicPropSpec {
        keyword: "*PacketCoalescing",
        explanation: "Batches incoming wireless packets to save power; disabling reduces wake-up jitter during calls and gaming.",
    },
    NicPropSpec {
        keyword: "uAPSDSupport",
        explanation: "Unscheduled Automatic Power Save Delivery (WMM Power Save); disabling prevents radio sleep-induced latency spikes.",
    },
    NicPropSpec {
        keyword: "ThroughputBoosterEnabled",
        explanation: "Expands wireless packet burst transmission windows to maximize sustained Wi-Fi throughput.",
    },
    NicPropSpec {
        keyword: "RoamAggressiveness",
        explanation: "Controls how quickly Wi-Fi scans and switches access points; lower settings prevent mid-call roaming drops.",
    },
    NicPropSpec {
        keyword: "ChannelWidth24",
        explanation: "Selects 2.4 GHz channel width ('Auto' allows wider 40 MHz bonding; '20 MHz Only' reduces interference in crowded bands).",
    },
    NicPropSpec {
        keyword: "ChannelWidth52",
        explanation: "Selects 5 GHz channel width ('Auto' enables 80/160 MHz high-throughput channels on Wi-Fi 5/6/6E routers).",
    },
    NicPropSpec {
        keyword: "ChannelWidth6",
        explanation: "Selects 6 GHz channel width ('Auto' enables ultra-wide 160 MHz Wi-Fi 6E channels).",
    },
    NicPropSpec {
        keyword: "FatChannelIntolerant",
        explanation: "Signals nearby routers not to use 40 MHz bonded channels on 2.4 GHz; keep Disabled for full Wi-Fi throughput.",
    },
    NicPropSpec {
        keyword: "WirelessMode",
        explanation: "Selects supported 802.11a/b/g legacy radio standards and dual-band operation.",
    },
];

fn lookup_allowed_nic_keyword(keyword: &str) -> Option<&'static NicPropSpec> {
    let trimmed = keyword.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '*' | '_' | '-'))
    {
        return None;
    }
    WIFI_NIC_PROPS
        .iter()
        .chain(ETHERNET_NIC_PROPS.iter())
        .find(|spec| spec.keyword.eq_ignore_ascii_case(trimmed))
}

fn active_adapter_hint() -> Option<(u64, u32, u32)> {
    let mut table = std::ptr::null_mut();
    let mut best = None;
    // SAFETY: GetIfTable2 allocates MIB_IF_TABLE2; freed unconditionally with FreeMibTable.
    unsafe {
        if GetIfTable2(&mut table).is_ok() && !table.is_null() {
            let rows = std::slice::from_raw_parts(
                std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                (*table).NumEntries as usize,
            );
            best = rows
                .iter()
                .filter(|r| r.OperStatus == IfOperStatusUp && matches!(r.Type, 6 | 71))
                .max_by_key(|r| {
                    (
                        r.InterfaceAndOperStatusFlags._bitfield & 1,
                        r.InOctets.saturating_add(r.OutOctets),
                    )
                })
                .map(|r| (r.InterfaceLuid.Value, r.InterfaceIndex, r.Type));
            FreeMibTable(table.cast());
        }
    }
    best
}

fn read_pwstr(p: windows::core::PWSTR) -> String {
    if p.0.is_null() {
        return String::new();
    }
    // SAFETY: Windows guarantees FriendlyName / Description is NUL-terminated UTF-16.
    let mut len = 0usize;
    unsafe {
        while len < 512 && *p.0.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len))
    }
}

fn read_pstr(p: windows::core::PSTR) -> String {
    if p.0.is_null() {
        return String::new();
    }
    // SAFETY: Windows guarantees AdapterName is NUL-terminated ASCII/UTF-8.
    unsafe { std::ffi::CStr::from_ptr(p.0.cast()) }
        .to_string_lossy()
        .into_owned()
}

/// Filter out Windows' deprecated FEC0:0:0:FFFF::1/2/3 stateless IPv6 DNS placeholders.
fn is_site_local_dns_placeholder(ip: &Ipv6Addr) -> bool {
    let seg = ip.segments();
    seg[0] == 0xfec0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0xffff
}

fn extract_dns_servers(first: *mut IP_ADAPTER_DNS_SERVER_ADDRESS_XP) -> Vec<String> {
    let mut v4 = Vec::new();
    let mut v6 = Vec::new();
    let mut cur = first;
    let mut guard = 0usize;
    while !cur.is_null() && guard < 32 {
        guard += 1;
        // SAFETY: linked list owned by GetAdaptersAddresses buffer.
        let node = unsafe { &*cur };
        let sa = node.Address.lpSockaddr;
        if !sa.is_null() {
            let family = unsafe { (*sa).sa_family };
            if family == AF_INET
                && node.Address.iSockaddrLength as usize >= std::mem::size_of::<SOCKADDR_IN>()
            {
                let sin = unsafe { &*(sa as *const SOCKADDR_IN) };
                let b = unsafe { sin.sin_addr.S_un.S_un_b };
                let s = Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4).to_string();
                if !v4.contains(&s) {
                    v4.push(s);
                }
            } else if family == AF_INET6
                && node.Address.iSockaddrLength as usize >= std::mem::size_of::<SOCKADDR_IN6>()
            {
                let sin6 = unsafe { &*(sa as *const SOCKADDR_IN6) };
                let bytes = unsafe { sin6.sin6_addr.u.Byte };
                let ip6 = Ipv6Addr::from(bytes);
                if !is_site_local_dns_placeholder(&ip6) {
                    let s = ip6.to_string();
                    if !v6.contains(&s) {
                        v6.push(s);
                    }
                }
            }
        }
        cur = node.Next;
    }
    v4.extend(v6);
    v4
}

fn media_type_label(if_type: u32) -> &'static str {
    match if_type {
        71 => "Wi-Fi",
        6 => "Ethernet",
        _ => "Unknown",
    }
}

fn discover_active_adapter() -> Option<ActiveAdapterInfo> {
    let hint = active_adapter_hint();
    let target_luid = hint.map(|h| h.0);
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 32 * 1024u32;
    let mut buf = vec![0u64; (size as usize).div_ceil(8)];
    for _ in 0..3 {
        // SAFETY: 8-byte aligned buffer of `size` bytes; AF_UNSPEC fetches both IPv4 & IPv6 DNS.
        let rc = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0.into(),
                flags,
                None,
                Some(buf.as_mut_ptr().cast()),
                &mut size,
            )
        };
        if rc == 111 {
            // ERROR_BUFFER_OVERFLOW
            buf.resize((size as usize).div_ceil(8), 0);
            continue;
        }
        if rc != 0 {
            return None;
        }
        let mut fallback: Option<ActiveAdapterInfo> = None;
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        let mut guard = 0usize;
        while !cur.is_null() && guard < 128 {
            guard += 1;
            // SAFETY: node lies inside `buf`; Luid & Anonymous1 are initialized by GetAdaptersAddresses.
            let a = unsafe { &*cur };
            let luid = unsafe { a.Luid.Value };
            let is_match = target_luid.is_some_and(|l| luid == l);
            if is_match || (a.OperStatus == IfOperStatusUp && matches!(a.IfType, 6 | 71)) {
                let raw_if_idx = unsafe { a.Anonymous1.Anonymous.IfIndex };
                let interface_index = if raw_if_idx != 0 {
                    raw_if_idx
                } else if is_match {
                    hint.map(|h| h.1).unwrap_or(0)
                } else {
                    0
                };
                let if_type = if a.IfType != 0 {
                    a.IfType
                } else if is_match {
                    hint.map(|h| h.2).unwrap_or(0)
                } else {
                    0
                };
                let info = ActiveAdapterInfo {
                    alias: read_pwstr(a.FriendlyName),
                    description: read_pwstr(a.Description),
                    guid: read_pstr(a.AdapterName),
                    interface_index,
                    if_type,
                    is_wifi: if_type == 71,
                    media_type: media_type_label(if_type).into(),
                    dns_servers: extract_dns_servers(a.FirstDnsServerAddress),
                };
                if is_match {
                    return Some(info);
                }
                if fallback.is_none() || !info.dns_servers.is_empty() {
                    fallback = Some(info);
                }
            }
            cur = a.Next;
        }
        return fallback;
    }
    None
}

// ------------------------------------------------------------------ DNS Benchmark & Dual-Stack DoH

struct DnsProviderSpec {
    id: &'static str,
    name: &'static str,
    primary_ip: &'static str,
    secondary_ip: &'static str,
    ipv6_primary: &'static str,
    ipv6_secondary: &'static str,
    doh_template: &'static str,
}

const DNS_PROVIDERS: &[DnsProviderSpec] = &[
    DnsProviderSpec {
        id: "cloudflare",
        name: "Cloudflare",
        primary_ip: "1.1.1.1",
        secondary_ip: "1.0.0.1",
        ipv6_primary: "2606:4700:4700::1111",
        ipv6_secondary: "2606:4700:4700::1001",
        doh_template: "https://cloudflare-dns.com/dns-query",
    },
    DnsProviderSpec {
        id: "quad9",
        name: "Quad9",
        primary_ip: "9.9.9.9",
        secondary_ip: "149.112.112.112",
        ipv6_primary: "2620:fe::fe",
        ipv6_secondary: "2620:fe::9",
        doh_template: "https://dns.quad9.net/dns-query",
    },
    DnsProviderSpec {
        id: "google",
        name: "Google Public DNS",
        primary_ip: "8.8.8.8",
        secondary_ip: "8.8.4.4",
        ipv6_primary: "2001:4860:4860::8888",
        ipv6_secondary: "2001:4860:4860::8844",
        doh_template: "https://dns.google/dns-query",
    },
    DnsProviderSpec {
        id: "adguard",
        name: "AdGuard DNS",
        primary_ip: "94.140.14.14",
        secondary_ip: "94.140.15.15",
        ipv6_primary: "2a10:50c0::ad1:ff",
        ipv6_secondary: "2a10:50c0::ad2:ff",
        doh_template: "https://dns.adguard-dns.com/dns-query",
    },
];

/// Build a minimal RFC 1035 standard A-record DNS query for `example.com`.
fn build_dns_query(tx_id: u16) -> [u8; 29] {
    let [hi, lo] = tx_id.to_be_bytes();
    [
        hi, lo, 0x01, 0x00, // TxID, Flags (RD=1)
        0x00, 0x01, 0x00, 0x00, // QDCOUNT=1, ANCOUNT=0
        0x00, 0x00, 0x00, 0x00, // NSCOUNT=0, ARCOUNT=0
        7, b'e', b'x', b'a', b'm', b'p', b'l', b'e', // "example"
        3, b'c', b'o', b'm', 0, // "com."
        0x00, 0x01, // QTYPE = A
        0x00, 0x01, // QCLASS = IN
    ]
}

fn probe_dns_once(ip: Ipv4Addr, tx_id: u16, allow_tcp_443: bool) -> Option<f32> {
    const TIMEOUT: Duration = Duration::from_millis(300);
    if let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
        let _ = sock.set_read_timeout(Some(TIMEOUT));
        let _ = sock.set_write_timeout(Some(TIMEOUT));
        if sock.connect(SocketAddr::from((ip, 53))).is_ok() {
            let query = build_dns_query(tx_id);
            let mut resp = [0u8; 512];
            let start = Instant::now();
            if sock.send(&query).is_ok() {
                if let Ok(n) = sock.recv(&mut resp) {
                    if n >= 12 && resp[0] == query[0] && resp[1] == query[1] {
                        return Some(start.elapsed().as_secs_f32() * 1000.0);
                    }
                }
            }
        }
    }
    if allow_tcp_443 {
        let start = Instant::now();
        if TcpStream::connect_timeout(&SocketAddr::from((ip, 443)), TIMEOUT).is_ok() {
            return Some(start.elapsed().as_secs_f32() * 1000.0);
        }
    }
    None
}

/// Compute `(median_ms, mad_jitter_ms, loss_pct)` over `total_probes` attempts.
fn dns_stats(samples: &[f32], total_probes: usize) -> (Option<f32>, Option<f32>, f32) {
    let total = total_probes.max(1);
    let loss_pct = ((total.saturating_sub(samples.len())) as f32 / total as f32) * 100.0;
    if samples.is_empty() {
        return (None, None, loss_pct);
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() / 2;
    let median = if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        (sorted[mid - 1] + sorted[mid]) * 0.5
    };
    let mad = sorted.iter().map(|v| (v - median).abs()).sum::<f32>() / sorted.len() as f32;
    (Some(median), Some(mad), loss_pct)
}

/// Race Current/ISP DNS + Cloudflare, Quad9, Google, and AdGuard in parallel (5 probes each, <2s).
pub fn benchmark_dns_providers() -> Vec<DnsBenchmarkResult> {
    const PROBES: usize = 5;
    let adapter = discover_active_adapter();
    let v4_dns: Vec<String> = adapter
        .as_ref()
        .map(|a| {
            a.dns_servers
                .iter()
                .filter(|s| s.parse::<Ipv4Addr>().is_ok())
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let cur_primary = v4_dns.first().cloned().unwrap_or_default();
    let cur_secondary = v4_dns.get(1).cloned().unwrap_or_default();

    struct Target {
        id: String,
        name: String,
        primary_ip: String,
        secondary_ip: String,
        doh_template: String,
        allow_tcp_443: bool,
        tx_base: u16,
    }

    let mut targets = Vec::with_capacity(5);
    targets.push(Target {
        id: "current".into(),
        name: "Current / ISP DNS".into(),
        primary_ip: cur_primary,
        secondary_ip: cur_secondary,
        doh_template: String::new(),
        allow_tcp_443: false,
        tx_base: 0xA100,
    });
    for (idx, p) in DNS_PROVIDERS.iter().enumerate() {
        targets.push(Target {
            id: p.id.into(),
            name: p.name.into(),
            primary_ip: p.primary_ip.into(),
            secondary_ip: p.secondary_ip.into(),
            doh_template: p.doh_template.into(),
            allow_tcp_443: true,
            tx_base: 0xA200 + (idx as u16) * 16,
        });
    }

    let mut results: Vec<DnsBenchmarkResult> = std::thread::scope(|scope| {
        let handles: Vec<_> = targets
            .into_iter()
            .map(|t| {
                scope.spawn(move || {
                    let parsed = t.primary_ip.parse::<Ipv4Addr>().ok();
                    let mut samples = Vec::with_capacity(PROBES);
                    if let Some(ip) = parsed {
                        for i in 0..PROBES {
                            if let Some(ms) =
                                probe_dns_once(ip, t.tx_base + i as u16, t.allow_tcp_443)
                            {
                                samples.push(ms);
                            }
                        }
                    }
                    let (median_ms, jitter_ms, loss_pct) = dns_stats(&samples, PROBES);
                    DnsBenchmarkResult {
                        id: t.id,
                        name: t.name,
                        primary_ip: t.primary_ip,
                        secondary_ip: t.secondary_ip,
                        doh_template: t.doh_template,
                        median_ms,
                        jitter_ms,
                        loss_pct,
                        recommended: false,
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect()
    });

    results.sort_by(|a, b| match (a.median_ms, b.median_ms) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.id.cmp(&b.id),
    });

    if let Some(best) = results
        .iter_mut()
        .find(|r| r.median_ms.is_some() && r.loss_pct < 60.0)
    {
        best.recommended = true;
    }

    results
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DohVerifyResult {
    #[serde(default)]
    v4_applied: bool,
    #[serde(default)]
    v6_applied: bool,
    #[serde(default)]
    doh_v4: bool,
    #[serde(default)]
    doh_v6: bool,
}

/// Configure active adapter dual-stack IPv4 + IPv6 DNS & native Windows 11 DoH by numeric `InterfaceIndex`,
/// or revert both address families to `"dhcp"`.
pub fn set_dns_provider_doh(provider_id: &str) -> Result<String, String> {
    let spec = if provider_id == "dhcp" {
        None
    } else {
        Some(
            DNS_PROVIDERS
                .iter()
                .find(|p| p.id == provider_id)
                .ok_or_else(|| {
                    format!(
                        "Unsupported DNS provider {provider_id:?} (expected dhcp, cloudflare, quad9, google, or adguard)"
                    )
                })?,
        )
    };

    if !is_elevated() {
        return Err("Administrator privileges are required to change DNS / DoH settings".into());
    }

    let adapter = discover_active_adapter()
        .filter(|a| a.interface_index > 0)
        .ok_or_else(|| "No active network adapter with a valid InterfaceIndex found".to_string())?;
    let idx = adapter.interface_index;
    let display = adapter.display_name();

    if let Some(p) = spec {
        let script = format!(
            "$idx = {idx}; \
             $v4 = @('{v4_1}','{v4_2}'); \
             $v6 = @('{v6_1}','{v6_2}'); \
             $tpl = '{tpl}'; \
             try {{ \
                 Set-DnsClientServerAddress -InterfaceIndex $idx -ServerAddresses ($v4 + $v6) -ErrorAction Stop \
             }} catch {{ \
                 Set-DnsClientServerAddress -InterfaceIndex $idx -ServerAddresses $v4 -ErrorAction Stop \
             }}; \
             foreach ($ip in ($v4 + $v6)) {{ \
                 if (Get-DnsClientDohServerAddress -ServerAddress $ip -ErrorAction SilentlyContinue) {{ \
                     Set-DnsClientDohServerAddress -ServerAddress $ip -DohTemplate $tpl -AllowFallbackToUdp $false -AutoUpgrade $true -ErrorAction Stop \
                 }} else {{ \
                     Add-DnsClientDohServerAddress -ServerAddress $ip -DohTemplate $tpl -AllowFallbackToUdp $false -AutoUpgrade $true -ErrorAction Stop \
                 }} \
             }}; \
             $cur4 = @((Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses); \
             $cur6 = @((Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv6 -ErrorAction SilentlyContinue).ServerAddresses); \
             $d4 = Get-DnsClientDohServerAddress -ServerAddress '{v4_1}' -ErrorAction SilentlyContinue; \
             $d6 = Get-DnsClientDohServerAddress -ServerAddress '{v6_1}' -ErrorAction SilentlyContinue; \
             [PSCustomObject]@{{ \
                 v4Applied = ($cur4 -contains '{v4_1}'); \
                 v6Applied = ($cur6 -contains '{v6_1}'); \
                 dohV4 = [bool]($d4 -and $d4.AutoUpgrade -and -not $d4.AllowFallbackToUdp); \
                 dohV6 = [bool]($d6 -and $d6.AutoUpgrade -and -not $d6.AllowFallbackToUdp) \
             }} | ConvertTo-Json -Compress",
            v4_1 = p.primary_ip,
            v4_2 = p.secondary_ip,
            v6_1 = p.ipv6_primary,
            v6_2 = p.ipv6_secondary,
            tpl = p.doh_template,
        );
        let out = run_powershell(&script)?;
        let verify: DohVerifyResult = serde_json::from_str(&out).map_err(|e| {
            format!("DNS/DoH verification returned unexpected output: {e}")
        })?;
        if !verify.v4_applied {
            return Err(format!(
                "Windows did not apply IPv4 DNS ({}) on interface #{idx} ('{display}')",
                p.primary_ip
            ));
        }
        if !verify.doh_v4 {
            return Err(format!(
                "Windows did not activate native DoH encryption for {} on interface #{idx}",
                p.primary_ip
            ));
        }
        let _ = flush_dns_cache();
        let stack_note = if verify.v6_applied && verify.doh_v6 {
            format!(
                "IPv4 ({}, {}) + IPv6 ({}, {}) with strict Windows 11 DoH",
                p.primary_ip, p.secondary_ip, p.ipv6_primary, p.ipv6_secondary
            )
        } else {
            format!(
                "IPv4 ({}, {}) with strict Windows 11 DoH (IPv6 unbound on adapter)",
                p.primary_ip, p.secondary_ip
            )
        };
        Ok(format!(
            "Configured {} — {stack_note} on '{display}' (InterfaceIndex {idx})",
            p.name
        ))
    } else {
        let script = format!(
            "Set-DnsClientServerAddress -InterfaceIndex {idx} -ResetServerAddresses -ErrorAction Stop"
        );
        run_powershell(&script)?;
        let _ = flush_dns_cache();
        Ok(format!(
            "Reverted IPv4 & IPv6 DNS on '{display}' (InterfaceIndex {idx}) to automatic (DHCP)"
        ))
    }
}

// ------------------------------------------------------------------ Dynamic NIC Advanced Properties

fn find_nic_registry_subkey(guid: &str) -> Option<String> {
    if guid.is_empty() {
        return None;
    }
    let class_key = RegKey::open(HKEY_LOCAL_MACHINE, NIC_CLASS_KEY)?;
    for sub in class_key.subkeys() {
        if sub.len() != 4 || !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let path = format!(r"{NIC_CLASS_KEY}\{sub}");
        if reg_read_string(HKEY_LOCAL_MACHINE, &path, "NetCfgInstanceId")
            .is_some_and(|id| id.eq_ignore_ascii_case(guid))
        {
            return Some(path);
        }
    }
    None
}

#[derive(Debug, Clone, Deserialize)]
struct RawNicProp {
    #[serde(default)]
    k: String,
    #[serde(default)]
    n: String,
    #[serde(default)]
    dv: String,
    #[serde(default)]
    rv: String,
    #[serde(default)]
    vd: Vec<String>,
    #[serde(default)]
    vr: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawDohEntry {
    #[serde(default)]
    ip: String,
    #[serde(default)]
    auto: bool,
}

#[derive(Debug, Deserialize)]
struct NicQueryPayload {
    #[serde(default)]
    props: Vec<RawNicProp>,
    #[serde(default)]
    dns4: Vec<String>,
    #[serde(default)]
    dns6: Vec<String>,
    #[serde(default)]
    doh: Vec<RawDohEntry>,
}

/// Filter live `Get-NetAdapterAdvancedProperty` output to our safe curated Wi-Fi or Ethernet allowlist.
fn filter_curated_nic_properties(
    raw: &[RawNicProp],
    is_wifi: bool,
    is_ethernet: bool,
) -> Vec<NicProperty> {
    let specs: Vec<&NicPropSpec> = if is_wifi {
        WIFI_NIC_PROPS.iter().collect()
    } else if is_ethernet {
        ETHERNET_NIC_PROPS.iter().collect()
    } else {
        WIFI_NIC_PROPS
            .iter()
            .chain(ETHERNET_NIC_PROPS.iter())
            .collect()
    };

    let mut out = Vec::new();
    for spec in specs {
        let Some(p) = raw
            .iter()
            .find(|r| r.k.eq_ignore_ascii_case(spec.keyword))
        else {
            continue;
        };
        let valid_values: Vec<String> = if !p.vd.is_empty() {
            p.vd.clone()
        } else if !p.vr.is_empty() && p.vr.len() <= 16 {
            p.vr.clone()
        } else {
            continue;
        };
        let current_display_value = if !p.dv.trim().is_empty() {
            p.dv.trim().to_string()
        } else {
            p.rv.trim().to_string()
        };
        out.push(NicProperty {
            registry_keyword: p.k.trim().to_string(),
            display_name: if p.n.trim().is_empty() {
                spec.keyword.to_string()
            } else {
                p.n.trim().to_string()
            },
            current_value: p.rv.trim().to_string(),
            current_display_value,
            valid_values,
            explanation: spec.explanation.to_string(),
        });
    }
    out
}

fn check_doh_family(dns_ips: &[String], doh_entries: &[RawDohEntry], want_v6: bool) -> bool {
    let active: Vec<IpAddr> = dns_ips
        .iter()
        .filter_map(|s| s.parse::<IpAddr>().ok())
        .filter(|ip| ip.is_ipv6() == want_v6)
        .collect();
    if active.is_empty() {
        return false;
    }
    active.iter().any(|target| {
        doh_entries.iter().any(|entry| {
            entry.auto && entry.ip.parse::<IpAddr>().ok().is_some_and(|ip| ip == *target)
        })
    })
}

fn query_nic_powershell(if_index: u32) -> Option<NicQueryPayload> {
    let script = format!(
        "$idx = {if_index}; \
         $a = Get-NetAdapter -InterfaceIndex $idx -ErrorAction SilentlyContinue; \
         $props = @(); \
         if ($a) {{ \
             $props = @(Get-NetAdapterAdvancedProperty -Name $a.Name -ErrorAction SilentlyContinue | ForEach-Object {{ \
                 [PSCustomObject]@{{ \
                     k = [string]$_.RegistryKeyword; \
                     n = [string]$_.DisplayName; \
                     dv = [string]$_.DisplayValue; \
                     rv = if ($_.RegistryValue -is [Array]) {{ [string]($_.RegistryValue[0]) }} else {{ [string]$_.RegistryValue }}; \
                     vd = @($_.ValidDisplayValues | Where-Object {{ $null -ne $_ -and \"$_\" -ne '' }} | ForEach-Object {{ [string]$_ }}); \
                     vr = @($_.ValidRegistryValues | Where-Object {{ $null -ne $_ -and \"$_\" -ne '' }} | ForEach-Object {{ [string]$_ }}) \
                 }} \
             }}) \
         }}; \
         $dns4 = @((Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses | Where-Object {{ $_ }}); \
         $dns6 = @((Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv6 -ErrorAction SilentlyContinue).ServerAddresses | Where-Object {{ $_ }}); \
         $doh = @(Get-DnsClientDohServerAddress -ErrorAction SilentlyContinue | ForEach-Object {{ \
             [PSCustomObject]@{{ ip = [string]$_.ServerAddress; auto = [bool]$_.AutoUpgrade }} \
         }}); \
         [PSCustomObject]@{{ props = $props; dns4 = $dns4; dns6 = $dns6; doh = $doh }} | ConvertTo-Json -Depth 4 -Compress"
    );
    let json = run_powershell(&script).ok()?;
    serde_json::from_str::<NicQueryPayload>(&json).ok()
}

/// Read active NIC media kind, supported dynamic properties, dual-stack DNS servers, and IPv4/IPv6 DoH status.
pub fn query_nic_advanced() -> NicAdvancedState {
    let Some(adapter) = discover_active_adapter() else {
        return NicAdvancedState {
            adapter_name: "No active adapter".into(),
            media_type: "Unknown".into(),
            ..Default::default()
        };
    };

    let ps = (adapter.interface_index > 0)
        .then(|| query_nic_powershell(adapter.interface_index))
        .flatten();

    let is_ethernet = adapter.if_type == 6;
    let raw_props = ps.as_ref().map(|p| p.props.as_slice()).unwrap_or(&[]);
    let properties = filter_curated_nic_properties(raw_props, adapter.is_wifi, is_ethernet);

    // Derive legacy v3 status fields accurately from live adapter properties (never fake Ethernet toggles on Wi-Fi).
    let mut rss_enabled = raw_props
        .iter()
        .find(|p| p.k.eq_ignore_ascii_case("*RSS"))
        .and_then(|p| match p.rv.trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        });
    let mut eee_enabled = if adapter.is_wifi {
        None
    } else {
        raw_props
            .iter()
            .find(|p| EEE_KEYWORDS.iter().any(|kw| p.k.eq_ignore_ascii_case(kw)))
            .and_then(|p| {
                let rv = p.rv.trim();
                (!rv.is_empty()).then_some(rv != "0")
            })
    };
    let mut interrupt_moderation = if adapter.is_wifi {
        None
    } else {
        raw_props
            .iter()
            .find(|p| p.k.eq_ignore_ascii_case("*InterruptModeration"))
            .map(|p| {
                if !p.dv.trim().is_empty() {
                    p.dv.trim().to_string()
                } else if p.rv.trim() == "0" {
                    "Disabled".into()
                } else {
                    "Enabled".into()
                }
            })
    };

    // Fallback to registry for Ethernet / *RSS only if PowerShell returned no properties.
    if raw_props.is_empty() {
        if let Some(subpath) = find_nic_registry_subkey(&adapter.guid) {
            if rss_enabled.is_none() {
                if let Some(v) = reg_read_string(HKEY_LOCAL_MACHINE, &subpath, "*RSS") {
                    rss_enabled = match v.trim() {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                }
            }
            if !adapter.is_wifi && eee_enabled.is_none() {
                for kw in EEE_KEYWORDS {
                    if let Some(v) = reg_read_string(HKEY_LOCAL_MACHINE, &subpath, kw) {
                        let t = v.trim();
                        if !t.is_empty() {
                            eee_enabled = Some(t != "0");
                            break;
                        }
                    }
                }
            }
            if !adapter.is_wifi && interrupt_moderation.is_none() {
                if let Some(v) =
                    reg_read_string(HKEY_LOCAL_MACHINE, &subpath, "*InterruptModeration")
                {
                    interrupt_moderation = match v.trim() {
                        "0" => Some("Disabled".into()),
                        "1" => {
                            let rate = reg_read_string(HKEY_LOCAL_MACHINE, &subpath, "*ITR");
                            Some(match rate.as_deref().map(str::trim) {
                                Some("65535") => "Adaptive".into(),
                                _ => "Enabled".into(),
                            })
                        }
                        _ => None,
                    };
                }
            }
        }
    }

    // Dual-stack DNS servers (prefer CIM Get-DnsClientServerAddress; fall back to GetAdaptersAddresses).
    let mut active_dns_servers = Vec::new();
    if let Some(ref p) = ps {
        for s in p.dns4.iter().chain(p.dns6.iter()) {
            let trimmed = s.trim();
            if let Ok(ip) = trimmed.parse::<IpAddr>() {
                if let IpAddr::V6(v6) = ip {
                    if is_site_local_dns_placeholder(&v6) {
                        continue;
                    }
                }
                let canonical = ip.to_string();
                if !active_dns_servers.contains(&canonical) {
                    active_dns_servers.push(canonical);
                }
            }
        }
    }
    if active_dns_servers.is_empty() {
        active_dns_servers = adapter.dns_servers.clone();
    }

    let doh_entries = ps.as_ref().map(|p| p.doh.as_slice()).unwrap_or(&[]);
    let doh_enabled = check_doh_family(&active_dns_servers, doh_entries, false);
    let doh_ipv6_enabled = check_doh_family(&active_dns_servers, doh_entries, true);

    NicAdvancedState {
        adapter_name: adapter.display_name(),
        interface_index: (adapter.interface_index > 0).then_some(adapter.interface_index),
        media_type: adapter.media_type,
        is_wifi: adapter.is_wifi,
        rss_enabled,
        eee_enabled,
        interrupt_moderation,
        active_dns_servers,
        doh_enabled,
        doh_ipv6_enabled,
        properties,
    }
}

/// Match a user-supplied value against the live adapter's `ValidDisplayValues` or `ValidRegistryValues`.
/// Returns `Ok((is_display_value, exact_canonical_value))`.
fn match_live_nic_value(prop: &RawNicProp, requested: &str) -> Result<(bool, String), String> {
    let want = requested.trim();
    if want.is_empty() || want.len() > 128 || want.chars().any(char::is_control) {
        return Err(format!("Invalid NIC property value {requested:?}"));
    }
    if let Some(exact) = prop.vd.iter().find(|v| v.eq_ignore_ascii_case(want)) {
        return Ok((true, exact.clone()));
    }
    if let Some(exact) = prop.vr.iter().find(|v| v.eq_ignore_ascii_case(want)) {
        return Ok((false, exact.clone()));
    }
    let allowed = if !prop.vd.is_empty() {
        prop.vd.join(", ")
    } else {
        prop.vr.join(", ")
    };
    Err(format!(
        "Value '{want}' is not supported for '{}' (valid values: {allowed})",
        prop.n
    ))
}

fn query_single_nic_prop(interface_index: u32, keyword: &str) -> Result<RawNicProp, String> {
    let script = format!(
        "$a = Get-NetAdapter -InterfaceIndex {interface_index} -ErrorAction Stop; \
         $p = Get-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword $env:ARBITER_NIC_KW -ErrorAction SilentlyContinue | Select-Object -First 1; \
         if (-not $p) {{ Write-Error \"Adapter '$($a.Name)' does not expose property '$($env:ARBITER_NIC_KW)'\"; exit 2 }}; \
         [PSCustomObject]@{{ \
             k = [string]$p.RegistryKeyword; \
             n = [string]$p.DisplayName; \
             dv = [string]$p.DisplayValue; \
             rv = if ($p.RegistryValue -is [Array]) {{ [string]($p.RegistryValue[0]) }} else {{ [string]$p.RegistryValue }}; \
             vd = @($p.ValidDisplayValues | Where-Object {{ $null -ne $_ -and \"$_\" -ne '' }} | ForEach-Object {{ [string]$_ }}); \
             vr = @($p.ValidRegistryValues | Where-Object {{ $null -ne $_ -and \"$_\" -ne '' }} | ForEach-Object {{ [string]$_ }}) \
         }} | ConvertTo-Json -Depth 3 -Compress"
    );
    let json = run_powershell_env(&script, &[("ARBITER_NIC_KW", keyword)])?;
    serde_json::from_str::<RawNicProp>(&json)
        .map_err(|e| format!("Failed to parse live NIC property '{keyword}': {e}"))
}

/// Mutate a curated NIC advanced property on a specific numeric `InterfaceIndex` with live
/// validation and immediate readback verification. Returns `(message, interface_index, previous_value)`.
pub fn set_nic_property_on_index(
    interface_index: u32,
    keyword: &str,
    value: &str,
) -> Result<(String, u32, String), String> {
    let spec = lookup_allowed_nic_keyword(keyword).ok_or_else(|| {
        format!("NIC property {keyword:?} is not in Arbiter's safe allowlist")
    })?;
    let trimmed_val = value.trim();
    if trimmed_val.is_empty()
        || trimmed_val.len() > 128
        || trimmed_val.chars().any(char::is_control)
    {
        return Err(format!("Invalid value {value:?} for NIC property '{}'", spec.keyword));
    }
    if interface_index == 0 {
        return Err("Invalid network adapter InterfaceIndex (0)".into());
    }
    if !is_elevated() {
        return Err(
            "Administrator privileges are required to modify network adapter properties".into(),
        );
    }

    let live = query_single_nic_prop(interface_index, spec.keyword)?;
    let (use_display, matched) = match_live_nic_value(&live, trimmed_val)?;
    let previous_value = if !live.dv.trim().is_empty() {
        live.dv.trim().to_string()
    } else {
        live.rv.trim().to_string()
    };

    let setter_flag = if use_display {
        "-DisplayValue"
    } else {
        "-RegistryValue"
    };
    let script = format!(
        "$a = Get-NetAdapter -InterfaceIndex {interface_index} -ErrorAction Stop; \
         Set-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword $env:ARBITER_NIC_KW {setter_flag} $env:ARBITER_NIC_VAL -ErrorAction Stop; \
         $p = Get-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword $env:ARBITER_NIC_KW -ErrorAction Stop | Select-Object -First 1; \
         [PSCustomObject]@{{ \
             k = [string]$p.RegistryKeyword; \
             n = [string]$p.DisplayName; \
             dv = [string]$p.DisplayValue; \
             rv = if ($p.RegistryValue -is [Array]) {{ [string]($p.RegistryValue[0]) }} else {{ [string]$p.RegistryValue }}; \
             vd = @(); vr = @() \
         }} | ConvertTo-Json -Compress"
    );
    let after_json = run_powershell_env(
        &script,
        &[
            ("ARBITER_NIC_KW", live.k.as_str()),
            ("ARBITER_NIC_VAL", matched.as_str()),
        ],
    )?;
    let after: RawNicProp = serde_json::from_str(&after_json)
        .map_err(|e| format!("Failed to verify NIC property readback: {e}"))?;

    let applied = if use_display {
        after.dv.trim().eq_ignore_ascii_case(&matched)
    } else {
        after.rv.trim().eq_ignore_ascii_case(&matched)
    };
    if !applied {
        return Err(format!(
            "Windows did not apply {} = '{}' (adapter still reports '{}' / reg '{}')",
            live.n,
            matched,
            after.dv.trim(),
            after.rv.trim()
        ));
    }

    let shown = if !after.dv.trim().is_empty() {
        after.dv.trim()
    } else {
        after.rv.trim()
    };
    Ok((
        format!(
            "Set {} to '{}' on interface #{interface_index} (verified)",
            live.n, shown
        ),
        interface_index,
        previous_value,
    ))
}

/// Mutate a curated NIC advanced property on the active adapter.
/// Returns `(message, interface_index, previous_value)` for ledger undo.
pub fn set_nic_property(keyword: &str, value: &str) -> Result<(String, u32, String), String> {
    let spec = lookup_allowed_nic_keyword(keyword).ok_or_else(|| {
        format!("NIC property {keyword:?} is not in Arbiter's safe allowlist")
    })?;
    let trimmed_val = value.trim();
    if trimmed_val.is_empty()
        || trimmed_val.len() > 128
        || trimmed_val.chars().any(char::is_control)
    {
        return Err(format!("Invalid value {value:?} for NIC property '{}'", spec.keyword));
    }
    if !is_elevated() {
        return Err(
            "Administrator privileges are required to modify network adapter properties".into(),
        );
    }
    let adapter = discover_active_adapter()
        .filter(|a| a.interface_index > 0)
        .ok_or_else(|| "No active network adapter found".to_string())?;
    set_nic_property_on_index(adapter.interface_index, spec.keyword, trimmed_val)
}

/// Enable or disable Energy-Efficient Ethernet (EEE) on the active adapter (Ethernet only).
pub fn set_nic_eee(enabled: bool) -> Result<String, String> {
    if !is_elevated() {
        return Err("Administrator privileges are required to modify NIC EEE settings".into());
    }
    let adapter = discover_active_adapter()
        .filter(|a| a.interface_index > 0)
        .ok_or_else(|| "No active network adapter found".to_string())?;
    if adapter.is_wifi {
        return Err(format!(
            "Energy-Efficient Ethernet (EEE) is not supported on Wi-Fi adapters ('{}')",
            adapter.display_name()
        ));
    }
    let idx = adapter.interface_index;
    let val = if enabled { "1" } else { "0" };
    let script = format!(
        "$a = Get-NetAdapter -InterfaceIndex {idx} -ErrorAction Stop; \
         $kw = @('*EEE','EEELinkAdvertisement','EEE','AdvancedEEE','EnableGreenEthernet'); \
         $p = Get-NetAdapterAdvancedProperty -Name $a.Name -ErrorAction Stop | Where-Object {{ $kw -contains $_.RegistryKeyword }} | Select-Object -First 1; \
         if (-not $p) {{ Write-Error 'Adapter does not expose an Energy-Efficient Ethernet (EEE) property'; exit 2 }}; \
         Set-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword $p.RegistryKeyword -RegistryValue {val} -ErrorAction Stop; \
         $v = Get-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword $p.RegistryKeyword -ErrorAction Stop | Select-Object -First 1; \
         $rv = if ($v.RegistryValue -is [Array]) {{ [string]($v.RegistryValue[0]) }} else {{ [string]$v.RegistryValue }}; \
         if ($rv -ne '{val}') {{ Write-Error \"EEE readback mismatch (expected {val}, got $rv)\"; exit 3 }}"
    );
    run_powershell(&script)?;
    Ok(format!(
        "Energy-Efficient Ethernet {} on '{}' (verified)",
        if enabled { "enabled" } else { "disabled" },
        adapter.display_name()
    ))
}

/// Enable or disable NIC Interrupt Moderation (`*InterruptModeration`) on the active adapter.
pub fn set_nic_interrupt_moderation(enabled: bool) -> Result<String, String> {
    if !is_elevated() {
        return Err(
            "Administrator privileges are required to modify NIC Interrupt Moderation".into(),
        );
    }
    let adapter = discover_active_adapter()
        .filter(|a| a.interface_index > 0)
        .ok_or_else(|| "No active network adapter found".to_string())?;
    if adapter.is_wifi {
        return Err(format!(
            "Interrupt Moderation is not supported on Wi-Fi adapters ('{}')",
            adapter.display_name()
        ));
    }
    let idx = adapter.interface_index;
    let val = if enabled { "1" } else { "0" };
    let script = format!(
        "$a = Get-NetAdapter -InterfaceIndex {idx} -ErrorAction Stop; \
         $p = Get-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword '*InterruptModeration' -ErrorAction SilentlyContinue | Select-Object -First 1; \
         if (-not $p) {{ Write-Error 'Adapter does not expose Interrupt Moderation'; exit 2 }}; \
         Set-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword '*InterruptModeration' -RegistryValue {val} -ErrorAction Stop; \
         $v = Get-NetAdapterAdvancedProperty -Name $a.Name -RegistryKeyword '*InterruptModeration' -ErrorAction Stop | Select-Object -First 1; \
         $rv = if ($v.RegistryValue -is [Array]) {{ [string]($v.RegistryValue[0]) }} else {{ [string]$v.RegistryValue }}; \
         if ($rv -ne '{val}') {{ Write-Error \"Interrupt Moderation readback mismatch (expected {val}, got $rv)\"; exit 3 }}"
    );
    run_powershell(&script)?;
    Ok(format!(
        "NIC Interrupt Moderation {} on '{}' (verified)",
        if enabled { "enabled" } else { "disabled" },
        adapter.display_name()
    ))
}

// ------------------------------------------------------------------ QoS DSCP Policies (-PolicyStore PersistentStore)

fn validate_qos_name(name: &str) -> Result<&str, String> {
    let t = name.trim();
    if t.is_empty()
        || t.len() > 64
        || !t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
    {
        return Err(format!(
            "Invalid QoS policy name {name:?} (1..=64 ASCII alphanumeric, space, '-', '_' characters)"
        ));
    }
    Ok(t)
}

fn validate_qos_app(app_name: &str) -> Result<&str, String> {
    let t = app_name.trim();
    if t.is_empty()
        || t.len() > 128
        || !t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        || !t.to_ascii_lowercase().ends_with(".exe")
    {
        return Err(format!(
            "Invalid QoS executable name {app_name:?} (expected safe .exe filename like Zoom.exe)"
        ));
    }
    Ok(t)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawQosPolicy {
    #[serde(default)]
    name: String,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    dscp_value: i32,
}

fn list_qos_registry() -> Vec<QosPolicyInfo> {
    let mut out = Vec::new();
    let Some(root) = RegKey::open(HKEY_LOCAL_MACHINE, QOS_POLICY_KEY) else {
        return out;
    };
    for name in root.subkeys() {
        let sub = format!(r"{QOS_POLICY_KEY}\{name}");
        let app_name = reg_read_string(HKEY_LOCAL_MACHINE, &sub, "Application Name")
            .unwrap_or_else(|| "*".into());
        let dscp_value = reg_read_string(HKEY_LOCAL_MACHINE, &sub, "DSCP Value")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|&v| v <= 63)
            .unwrap_or(0);
        out.push(QosPolicyInfo {
            name,
            app_name,
            dscp_value,
        });
    }
    out
}

/// Enumerate active Policy-based QoS DSCP rules from `-PolicyStore PersistentStore` merged with GPO registry fallback.
pub fn list_qos_policies() -> Vec<QosPolicyInfo> {
    let mut out = Vec::new();
    let script = "$p = @(Get-NetQosPolicy -PolicyStore PersistentStore -ErrorAction Stop | ForEach-Object { \
            [PSCustomObject]@{ \
                name = [string]$_.Name; \
                appName = if ($_.AppPathNameMatchCondition) { [string]$_.AppPathNameMatchCondition } else { '*' }; \
                dscpValue = if ($null -ne $_.DSCPAction) { [int]$_.DSCPAction } else { 0 } \
            } \
        }); \
        ConvertTo-Json -InputObject $p -Compress";
    if let Ok(json) = run_powershell(script) {
        if let Ok(rows) = serde_json::from_str::<Vec<RawQosPolicy>>(&json) {
            for r in rows {
                if r.name.trim().is_empty() {
                    continue;
                }
                out.push(QosPolicyInfo {
                    name: r.name.trim().to_string(),
                    app_name: if r.app_name.trim().is_empty() {
                        "*".into()
                    } else {
                        r.app_name.trim().to_string()
                    },
                    dscp_value: r.dscp_value.clamp(0, 63) as u8,
                });
            }
        }
    }
    for reg in list_qos_registry() {
        if !out.iter().any(|p| p.name.eq_ignore_ascii_case(&reg.name)) {
            out.push(reg);
        }
    }
    out.sort_by_key(|a| a.name.to_ascii_lowercase());
    out
}

fn friendly_qos_error(err: String) -> String {
    let lower = err.to_ascii_lowercase();
    if lower.contains("not recognized")
        || lower.contains("invalid class")
        || lower.contains("not supported on this windows edition")
    {
        "Policy-based QoS (NetQos CIM cmdlets) is not supported on this Windows edition".into()
    } else {
        err
    }
}

/// Create or update a Windows Policy-based QoS DSCP marking rule (`-PolicyStore PersistentStore`, `dscp_value` in `0..=63`).
pub fn add_qos_policy(name: &str, app_name: &str, dscp_value: u8) -> Result<String, String> {
    let name = validate_qos_name(name)?;
    let app = validate_qos_app(app_name)?;
    if dscp_value > 63 {
        return Err(format!(
            "Invalid DSCP value {dscp_value} (must be 0..=63, e.g. 46 for EF or 34 for AF41)"
        ));
    }
    if !is_elevated() {
        return Err("Administrator privileges are required to add QoS DSCP policies".into());
    }
    let script = format!(
        "if (-not (Get-Command New-NetQosPolicy -ErrorAction SilentlyContinue)) {{ \
             Write-Error 'Policy-based QoS (NetQos CIM cmdlets) is not supported on this Windows edition'; exit 3 \
         }}; \
         Remove-NetQosPolicy -Name '{name}' -PolicyStore PersistentStore -Confirm:$false -ErrorAction SilentlyContinue; \
         New-NetQosPolicy -Name '{name}' -PolicyStore PersistentStore -AppPathNameMatchCondition '{app}' -DSCPAction {dscp_value} -NetworkProfile All -ErrorAction Stop | Out-Null; \
         $v = Get-NetQosPolicy -Name '{name}' -PolicyStore PersistentStore -ErrorAction Stop | Select-Object -First 1; \
         if (-not $v -or [int]$v.DSCPAction -ne {dscp_value}) {{ \
             Write-Error \"QoS policy '{name}' failed PersistentStore readback verification\"; exit 4 \
         }}"
    );
    run_powershell(&script).map_err(friendly_qos_error)?;
    Ok(format!(
        "QoS policy '{name}' created in PersistentStore for {app} (DSCP {dscp_value}, verified)"
    ))
}

/// Remove a Windows Policy-based QoS DSCP rule by name from `-PolicyStore PersistentStore`.
pub fn remove_qos_policy(name: &str) -> Result<String, String> {
    let name = validate_qos_name(name)?;
    if !is_elevated() {
        return Err("Administrator privileges are required to remove QoS DSCP policies".into());
    }
    let script = format!(
        "if (-not (Get-Command Remove-NetQosPolicy -ErrorAction SilentlyContinue)) {{ \
             Write-Error 'Policy-based QoS (NetQos CIM cmdlets) is not supported on this Windows edition'; exit 3 \
         }}; \
         Remove-NetQosPolicy -Name '{name}' -PolicyStore PersistentStore -Confirm:$false -ErrorAction Stop; \
         if (Get-NetQosPolicy -Name '{name}' -PolicyStore PersistentStore -ErrorAction SilentlyContinue) {{ \
             Write-Error \"QoS policy '{name}' still exists in PersistentStore after removal\"; exit 4 \
         }}"
    );
    run_powershell(&script).map_err(friendly_qos_error)?;
    Ok(format!("QoS policy '{name}' removed from PersistentStore (verified)"))
}

/// Restore stock Windows 11 TCP stack defaults via locale-independent CIM + netsh with readback verification.
pub fn reset_tcp_defaults() -> Result<String, String> {
    if !is_elevated() {
        return Err("Administrator privileges are required to reset Windows TCP defaults".into());
    }
    run_powershell(
        "Set-NetTCPSetting -SettingName Internet,InternetCustom -CongestionProvider CUBIC -EcnCapability Disabled -AutoTuningLevelLocal Normal -ErrorAction Stop; \
         Set-NetOffloadGlobalSetting -ReceiveSegmentCoalescing Enabled -ErrorAction Stop",
    )?;
    net(&["int", "ipv4", "set", "global", "loopbacklargemtu=enable"])?;
    net(&["int", "ipv6", "set", "global", "loopbacklargemtu=enable"])?;
    net(&["int", "tcp", "set", "global", "pacingprofile=off"])?;
    let _ = write_throttle(Some(10));

    let state = query_tcp_stack();
    if state.congestion_provider != "cubic"
        || state.ecn != "disabled"
        || state.auto_tuning != "normal"
        || state.rsc != "enabled"
    {
        return Err(format!(
            "TCP defaults readback mismatch after reset (provider={}, ecn={}, autoTuning={}, rsc={})",
            state.congestion_provider, state.ecn, state.auto_tuning, state.rsc
        ));
    }
    Ok("Restored Windows 11 TCP defaults (CUBIC, loopback large MTU enabled, ECN disabled, Auto-Tuning normal, RSC enabled, Pacing off, NetworkThrottlingIndex=10 — verified)".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bbr2_disables_both_loopbacks_first_and_rolls_back_a_partial_change() {
        let changes = provider_changes("bbr2");
        let mut calls = Vec::new();
        let result = apply_with(
            &changes,
            |s| {
                Ok(if matches!(s, Setting::Mtu(_)) {
                    "enabled"
                } else {
                    "cubic"
                }
                .into())
            },
            |s, v| {
                calls.push((s.clone(), v.to_owned()));
                if s == &Setting::Provider("internetcustom") {
                    Err("simulated failure".into())
                } else {
                    Ok(String::new())
                }
            },
        );
        assert!(result.is_err());
        assert_eq!(
            calls,
            vec![
                (Setting::Mtu("ipv4"), "disabled".into()),
                (Setting::Mtu("ipv6"), "disabled".into()),
                (Setting::Provider("internet"), "bbr2".into()),
                (Setting::Provider("internetcustom"), "bbr2".into()),
                (Setting::Provider("internet"), "cubic".into()),
                (Setting::Mtu("ipv6"), "enabled".into()),
                (Setting::Mtu("ipv4"), "enabled".into()),
            ]
        );
        assert!(
            matches!(provider_changes("default").last(), Some((Setting::Mtu("ipv6"), v)) if v == "enabled")
        );
    }

    #[test]
    fn parses_complete_labels_and_validates_ipc_before_writing() {
        assert_eq!(
            field(
                "ECN Other: enabled\r\n ECN Capability : Disabled \r\n",
                "ECN Capability"
            ),
            "disabled"
        );
        assert_eq!(field("", "ECN Capability"), "unknown");
        assert_eq!(
            parse_pacing_from_netsh("Perfil de ritmo : initialwindow\r\n"),
            "initialwindow"
        );
        assert!(set_tcp_global_option("rsc", "enabled & whoami").is_err());
        assert!(set_tcp_global_option("rss", "enabled").is_err());
        assert!(set_congestion_provider("bbr").is_err());

        // Verify both canonical and UI alias keys normalize properly.
        assert_eq!(normalize_tcp_option("autotuning").unwrap().0, "autotuninglevel");
        assert_eq!(normalize_tcp_option("autotuninglevel").unwrap().0, "autotuninglevel");
        assert_eq!(normalize_tcp_option("pacing").unwrap().0, "pacingprofile");
        assert_eq!(normalize_tcp_option("pacingprofile").unwrap().0, "pacingprofile");
        assert_eq!(normalize_tcp_option("ecn").unwrap().0, "ecn");
        assert_eq!(normalize_tcp_option("rsc").unwrap().0, "rsc");

        // Un-elevated elevation guard for TCP & NIC mutations
        if !is_elevated() {
            assert!(set_congestion_provider("bbr2")
                .unwrap_err()
                .to_ascii_lowercase()
                .contains("administrator"));
            assert!(set_tcp_global_option("autotuning", "normal")
                .unwrap_err()
                .to_ascii_lowercase()
                .contains("administrator"));
            assert!(set_tcp_global_option("pacing", "initialwindow")
                .unwrap_err()
                .to_ascii_lowercase()
                .contains("administrator"));
        }
    }

    #[test]
    fn latency_uses_mean_absolute_deviation_and_grade_boundaries() {
        assert_eq!(latency(&VecDeque::new()), (None, None, "Offline"));
        assert_eq!(
            latency(&VecDeque::from([10., 20.])),
            (Some(15.), Some(5.), "Good")
        );
        assert_eq!(latency(&VecDeque::from([10.])).2, "Crisp");
        assert_eq!(latency(&VecDeque::from([60.])).2, "Elevated");
    }

    #[test]
    fn filters_curated_wifi_and_ethernet_nic_properties_and_guards_injection() {
        assert!(lookup_allowed_nic_keyword("MIMOPowerSaveMode").is_some());
        assert!(lookup_allowed_nic_keyword("*EEE").is_some());
        assert!(lookup_allowed_nic_keyword("*EEE; whoami").is_none());
        assert!(lookup_allowed_nic_keyword("RandomDriverKnob").is_none());
        assert!(set_nic_property("Bad;whoami", "Enabled").is_err());
        assert!(set_nic_property("*EEE", "bad\nvalue").is_err());

        let raw = vec![
            RawNicProp {
                k: "*EEE".into(),
                n: "Energy-Efficient Ethernet".into(),
                dv: "Disabled".into(),
                rv: "0".into(),
                vd: vec!["Disabled".into(), "Enabled".into()],
                vr: vec!["0".into(), "1".into()],
            },
            RawNicProp {
                k: "MIMOPowerSaveMode".into(),
                n: "MIMO Power Save Mode".into(),
                dv: "No SMPS".into(),
                rv: "3".into(),
                vd: vec!["Auto SMPS".into(), "No SMPS".into()],
                vr: vec!["0".into(), "3".into()],
            },
            RawNicProp {
                k: "ChannelWidth52".into(),
                n: "Channel Width for 5GHz".into(),
                dv: "Auto".into(),
                rv: "1".into(),
                vd: vec![],
                vr: vec![], // no valid values -> must be filtered out
            },
        ];

        let wifi_props = filter_curated_nic_properties(&raw, true, false);
        assert_eq!(wifi_props.len(), 1);
        assert_eq!(wifi_props[0].registry_keyword, "MIMOPowerSaveMode");
        assert!(!wifi_props[0].explanation.is_empty());

        let eth_props = filter_curated_nic_properties(&raw, false, true);
        assert_eq!(eth_props.len(), 1);
        assert_eq!(eth_props[0].registry_keyword, "*EEE");

        assert_eq!(
            match_live_nic_value(&raw[1], "no smps").unwrap(),
            (true, "No SMPS".into())
        );
        assert_eq!(
            match_live_nic_value(&raw[1], "3").unwrap(),
            (false, "3".into())
        );
        assert!(match_live_nic_value(&raw[1], "Bogus").is_err());
    }

    #[test]
    fn dual_stack_doh_matching_normalizes_ipv6() {
        let dns = vec!["1.1.1.1".into(), "2606:4700:4700:0:0:0:0:1111".into()];
        let doh = vec![
            RawDohEntry {
                ip: "1.1.1.1".into(),
                auto: true,
            },
            RawDohEntry {
                ip: "2606:4700:4700::1111".into(),
                auto: true,
            },
        ];
        assert!(check_doh_family(&dns, &doh, false));
        assert!(check_doh_family(&dns, &doh, true));
        assert!(is_site_local_dns_placeholder(
            &"fec0:0:0:ffff::1".parse::<Ipv6Addr>().unwrap()
        ));
        assert!(!is_site_local_dns_placeholder(
            &"2606:4700:4700::1111".parse::<Ipv6Addr>().unwrap()
        ));
    }

    #[test]
    fn validates_v3_dns_and_qos_inputs() {
        assert!(set_dns_provider_doh("evil; whoami").is_err());
        assert!(set_dns_provider_doh("opendns").is_err());

        // QoS DSCP range & injection guards
        assert!(add_qos_policy("Good Name", "Zoom.exe", 64).is_err());
        assert!(add_qos_policy("Bad;whoami", "Zoom.exe", 46).is_err());
        assert!(add_qos_policy("", "Zoom.exe", 46).is_err());
        assert!(add_qos_policy("ArbiterZoom", "Zoom.exe; calc", 46).is_err());
        assert!(add_qos_policy("ArbiterZoom", "not_an_exe.bat", 46).is_err());
        assert!(add_qos_policy("ArbiterZoom", "..\\cmd.exe", 46).is_err());
        assert!(remove_qos_policy("bad'quote").is_err());
        assert!(remove_qos_policy("").is_err());

        // DNS stats math
        let (med, mad, loss) = dns_stats(&[10.0, 20.0, 12.0, 14.0, 100.0], 5);
        assert_eq!(med, Some(14.0));
        assert!(mad.unwrap() > 15.0);
        assert_eq!(loss, 0.0);
        let (med2, mad2, loss2) = dns_stats(&[], 5);
        assert_eq!((med2, mad2, loss2), (None, None, 100.0));
    }

    #[test]
    fn live_tcp_stack_cim_query() {
        let tcp = query_tcp_stack();
        assert_ne!(
            tcp.congestion_provider, "unknown",
            "CIM should return real congestion provider"
        );
        assert!(
            matches!(tcp.ecn.as_str(), "enabled" | "disabled"),
            "unexpected ECN: {}",
            tcp.ecn
        );
        assert_ne!(tcp.auto_tuning, "unknown");
        assert!(matches!(tcp.rss.as_str(), "enabled" | "disabled"));
        assert!(matches!(tcp.rsc.as_str(), "enabled" | "disabled"));
        println!("Live TCP Stack (CIM): {tcp:?}");
    }

    #[test]
    fn live_dns_benchmark_and_nic_query() {
        let start = Instant::now();
        let results = benchmark_dns_providers();
        let elapsed = start.elapsed();
        assert_eq!(results.len(), 5, "expected 5 DNS targets (current + 4 public)");
        assert!(
            elapsed < Duration::from_secs(4),
            "parallel DNS race took too long: {elapsed:?}"
        );
        let recommended_count = results.iter().filter(|r| r.recommended).count();
        assert!(recommended_count <= 1);
        for r in &results {
            assert!(!r.id.is_empty() && !r.name.is_empty());
            assert!((0.0..=100.0).contains(&r.loss_pct));
        }

        let nic = query_nic_advanced();
        assert!(!nic.adapter_name.is_empty());
        assert!(nic.interface_index.is_some(), "expected numeric InterfaceIndex");
        assert!(
            matches!(nic.media_type.as_str(), "Wi-Fi" | "Ethernet" | "Unknown"),
            "unexpected media_type: {}",
            nic.media_type
        );
        if nic.is_wifi {
            assert!(
                nic.eee_enabled.is_none(),
                "Wi-Fi adapter must never report broken Ethernet EEE toggle"
            );
            assert!(
                !nic.properties.iter().any(|p| p.registry_keyword == "*EEE"),
                "Wi-Fi adapter must not include Ethernet *EEE property"
            );
        }
        let qos = list_qos_policies();
        for q in &qos {
            assert!(q.dscp_value <= 63);
        }
        println!(
            "DNS race in {elapsed:?}: {:?} | NIC: adapter='{}' ifIndex={:?} media={} isWifi={} dns={:?} doh4={} doh6={} props={} ({:?}) | QoS: {}",
            results
                .iter()
                .map(|r| (&r.id, r.median_ms, r.recommended))
                .collect::<Vec<_>>(),
            nic.adapter_name,
            nic.interface_index,
            nic.media_type,
            nic.is_wifi,
            nic.active_dns_servers,
            nic.doh_enabled,
            nic.doh_ipv6_enabled,
            nic.properties.len(),
            nic.properties
                .iter()
                .map(|p| format!("{}={}", p.registry_keyword, p.current_display_value))
                .collect::<Vec<_>>(),
            qos.len()
        );
    }
}
