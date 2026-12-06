//! Silicon topology discovery: physical cores, SMT, hybrid efficiency classes, L3/CCD domains, NUMA.

use super::reg_read_dword;
use super::reg_read_string;
use super::types::{HardwareTopology, LogicalCoreInfo};
use std::collections::{BTreeSet, HashMap};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetSystemCpuSetInformation, GlobalMemoryStatusEx, RelationAll,
    RelationCache, RelationNumaNode, RelationProcessorCore, GROUP_AFFINITY, MEMORYSTATUSEX,
    SYSTEM_CPU_SET_INFORMATION, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

const CPU_KEY: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
const NT_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

#[inline]
fn lp_key(group: u16, index: u32) -> u32 {
    group as u32 * 64 + index
}

/// Expand a GROUP_AFFINITY into global logical-processor keys.
fn mask_lps(g: &GROUP_AFFINITY) -> impl Iterator<Item = u32> + '_ {
    (0..usize::BITS).filter(move |b| g.Mask & (1usize << b) != 0).map(move |b| lp_key(g.Group, b))
}

struct Glpi {
    /// logical key -> (physical core ordinal, efficiency class, is first thread of core)
    core_of: HashMap<u32, (u32, u8, bool)>,
    /// logical key -> L3 domain ordinal
    l3_of: HashMap<u32, u32>,
    physical_cores: u32,
    l2_kb: u64,
    l3_kb: u64,
    l3_count: u32,
    numa_nodes: u32,
}

fn read_glpi() -> Glpi {
    let mut g = Glpi {
        core_of: HashMap::new(),
        l3_of: HashMap::new(),
        physical_cores: 0,
        l2_kb: 0,
        l3_kb: 0,
        l3_count: 0,
        numa_nodes: 0,
    };
    let mut len = 0u32;
    // SAFETY: size probe.
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationAll, None, &mut len) };
    if len == 0 {
        return g;
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: 8-byte aligned buffer of at least `len` bytes.
    if unsafe { GetLogicalProcessorInformationEx(RelationAll, Some(buf.as_mut_ptr().cast()), &mut len) }.is_err() {
        return g;
    }
    let base = buf.as_ptr() as *const u8;
    let mut off = 0usize;
    while off + 8 <= len as usize {
        // SAFETY: each record is self-sized via `.Size`, within `len` bytes returned by the OS.
        let rec = unsafe { &*(base.add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX) };
        if rec.Size == 0 {
            break;
        }
        unsafe {
            if rec.Relationship == RelationProcessorCore {
                let p = &rec.Anonymous.Processor;
                let groups = std::slice::from_raw_parts(p.GroupMask.as_ptr(), p.GroupCount.max(1) as usize);
                let ord = g.physical_cores;
                let mut lps: Vec<u32> = groups.iter().flat_map(mask_lps).collect();
                lps.sort_unstable();
                for (i, lp) in lps.iter().enumerate() {
                    g.core_of.insert(*lp, (ord, p.EfficiencyClass, i == 0));
                }
                g.physical_cores += 1;
            } else if rec.Relationship == RelationCache {
                let c = &rec.Anonymous.Cache;
                let kb = c.CacheSize as u64 / 1024;
                if c.Level == 2 {
                    g.l2_kb += kb;
                } else if c.Level == 3 {
                    g.l3_kb += kb;
                    let groups =
                        std::slice::from_raw_parts(c.Anonymous.GroupMasks.as_ptr(), c.GroupCount.max(1) as usize);
                    let ord = g.l3_count;
                    for lp in groups.iter().flat_map(mask_lps) {
                        g.l3_of.insert(lp, ord);
                    }
                    g.l3_count += 1;
                }
            } else if rec.Relationship == RelationNumaNode {
                g.numa_nodes += 1;
            }
        }
        off += rec.Size as usize;
    }
    g
}

struct CpuSet {
    id: u32,
    key: u32,
    llc: u8,
    numa: u8,
    eff: u8,
    parked: bool,
}

fn read_cpu_sets() -> Vec<CpuSet> {
    let mut len = 0u32;
    // SAFETY: size probe.
    unsafe {
        let _ = GetSystemCpuSetInformation(None, 0, &mut len, HANDLE::default(), 0);
    }
    if len == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: aligned buffer of at least `len` bytes.
    let ok = unsafe { GetSystemCpuSetInformation(Some(buf.as_mut_ptr().cast()), len, &mut len, HANDLE::default(), 0) };
    if !ok.as_bool() {
        return Vec::new();
    }
    let base = buf.as_ptr() as *const u8;
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + 8 <= len as usize {
        // SAFETY: self-sized records within returned length.
        let rec = unsafe { &*(base.add(off) as *const SYSTEM_CPU_SET_INFORMATION) };
        if rec.Size == 0 {
            break;
        }
        if rec.Type.0 == 0 {
            // SAFETY: Type == CpuSetInformation selects the CpuSet union arm.
            let cs = unsafe { &rec.Anonymous.CpuSet };
            let flags = unsafe { cs.Anonymous1.AllFlags };
            out.push(CpuSet {
                id: cs.Id,
                key: lp_key(cs.Group, cs.LogicalProcessorIndex as u32),
                llc: cs.LastLevelCacheIndex,
                numa: cs.NumaNodeIndex,
                eff: cs.EfficiencyClass,
                parked: flags & 0x1 != 0,
            });
        }
        off += rec.Size as usize;
    }
    out
}

fn os_version() -> String {
    let product = reg_read_string(HKEY_LOCAL_MACHINE, NT_KEY, "ProductName").unwrap_or_else(|| "Windows".into());
    let build = reg_read_string(HKEY_LOCAL_MACHINE, NT_KEY, "CurrentBuildNumber").unwrap_or_default();
    let ubr = reg_read_dword(HKEY_LOCAL_MACHINE, NT_KEY, "UBR");
    let display = reg_read_string(HKEY_LOCAL_MACHINE, NT_KEY, "DisplayVersion").unwrap_or_default();
    // ProductName still says "Windows 10" on Windows 11; the build number is authoritative.
    let product = if build.parse::<u32>().unwrap_or(0) >= 22000 {
        product.replacen("Windows 10", "Windows 11", 1)
    } else {
        product
    };
    let mut s = product;
    if !display.is_empty() {
        s.push(' ');
        s.push_str(&display);
    }
    if !build.is_empty() {
        s.push_str(&format!(" (Build {build}{})", ubr.map(|u| format!(".{u}")).unwrap_or_default()));
    }
    s
}

pub(crate) fn total_memory_mb() -> u64 {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength initialised.
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
        m.ullTotalPhys / (1024 * 1024)
    } else {
        0
    }
}

pub fn discover_topology() -> HardwareTopology {
    let glpi = read_glpi();
    let sets = read_cpu_sets();

    let cpu_name = reg_read_string(HKEY_LOCAL_MACHINE, CPU_KEY, "ProcessorNameString")
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_else(|| "Unknown CPU".into());
    let vendor_id = reg_read_string(HKEY_LOCAL_MACHINE, CPU_KEY, "VendorIdentifier").unwrap_or_default();
    let vendor = match () {
        _ if vendor_id.contains("AMD") => "AMD",
        _ if vendor_id.contains("Intel") => "Intel",
        _ if cfg!(target_arch = "aarch64") || vendor_id.contains("ARM") || vendor_id.contains("Qualcomm") => "ARM",
        _ => "Unknown",
    }
    .to_string();

    // Sort CPU sets by logical-processor key so ids are stable 0..N-1.
    let mut sets = sets;
    sets.sort_by_key(|s| s.key);

    let mut cores: Vec<LogicalCoreInfo> = Vec::with_capacity(sets.len());
    let mut llc_ord: HashMap<u8, u32> = HashMap::new();
    for (i, s) in sets.iter().enumerate() {
        let (phys, eff_glpi, first) = glpi.core_of.get(&s.key).copied().unwrap_or((i as u32, s.eff, true));
        let next = llc_ord.len() as u32;
        let cache_domain_id = glpi.l3_of.get(&s.key).copied().unwrap_or_else(|| *llc_ord.entry(s.llc).or_insert(next));
        cores.push(LogicalCoreInfo {
            id: i as u32,
            cpu_set_id: s.id,
            physical_core_index: phys,
            smt_sibling: !first,
            efficiency_class: eff_glpi.max(s.eff),
            core_kind: String::new(),
            cache_domain_id,
            numa_node: s.numa as u32,
            parked: s.parked,
        });
    }

    let classes: BTreeSet<u8> = cores.iter().map(|c| c.efficiency_class).collect();
    let is_hybrid = classes.len() > 1;
    for c in &mut cores {
        c.core_kind = match (is_hybrid, c.efficiency_class) {
            (false, _) => "Core",
            (true, 0) => "E-Core",
            (true, _) => "P-Core",
        }
        .into();
    }
    let cache_domains = cores.iter().map(|c| c.cache_domain_id).collect::<BTreeSet<_>>().len() as u32;
    let numa_nodes = glpi.numa_nodes.max(cores.iter().map(|c| c.numa_node).collect::<BTreeSet<_>>().len() as u32);
    let physical_cores = if glpi.physical_cores > 0 {
        glpi.physical_cores
    } else {
        cores.iter().map(|c| c.physical_core_index).collect::<BTreeSet<_>>().len() as u32
    };

    HardwareTopology {
        cpu_name,
        vendor,
        physical_cores,
        logical_processors: cores.len() as u32,
        is_hybrid,
        cache_domains: cache_domains.max(1),
        numa_nodes: numa_nodes.max(1),
        l2_cache_kb: glpi.l2_kb,
        l3_cache_kb: glpi.l3_kb,
        total_memory_mb: total_memory_mb(),
        os_version: os_version(),
        cores,
    }
}

/// Resolve a soft CPU-set preset into Windows CPU Set IDs.
/// Returns an empty Vec when the preset does not apply to this silicon (meaning "OS default").
pub fn resolve_cpu_set_preset(topo: &HardwareTopology, preset: &str) -> Vec<u32> {
    let max_class = topo.cores.iter().map(|c| c.efficiency_class).max().unwrap_or(0);
    let pick = |f: &dyn Fn(&LogicalCoreInfo) -> bool| -> Vec<u32> {
        let mut v: Vec<u32> = topo.cores.iter().filter(|c| f(c)).map(|c| c.cpu_set_id).collect();
        v.sort_unstable();
        v
    };
    match preset {
        "pCores" if topo.is_hybrid => pick(&|c| c.efficiency_class == max_class),
        "eCores" if topo.is_hybrid => pick(&|c| c.efficiency_class < max_class),
        "ccd0" if topo.cache_domains > 1 => pick(&|c| c.cache_domain_id == 0),
        "ccd1" if topo.cache_domains > 1 => pick(&|c| c.cache_domain_id == 1),
        "noSmt" if topo.cores.iter().any(|c| c.smt_sibling) => pick(&|c| !c.smt_sibling),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_topology_discovery() {
        let t = discover_topology();
        assert!(t.physical_cores > 0);
        assert!(t.logical_processors >= t.physical_cores);
        assert_eq!(t.cores.len() as u32, t.logical_processors);
        assert!(t.total_memory_mb > 0);
        assert!(t.os_version.starts_with("Windows"));
        assert!(t.cores.iter().all(|c| c.physical_core_index < t.physical_cores));
        // CPU set ids are unique.
        let ids: BTreeSet<u32> = t.cores.iter().map(|c| c.cpu_set_id).collect();
        assert_eq!(ids.len(), t.cores.len());
        println!("{} | {} | {}C/{}T | hybrid={} | L3 domains={} | {}", t.cpu_name, t.vendor,
                 t.physical_cores, t.logical_processors, t.is_hybrid, t.cache_domains, t.os_version);
    }

    #[test]
    fn presets_resolve_to_known_ids() {
        let t = discover_topology();
        let all: BTreeSet<u32> = t.cores.iter().map(|c| c.cpu_set_id).collect();
        for p in ["pCores", "eCores", "ccd0", "ccd1", "noSmt", "custom"] {
            let ids = resolve_cpu_set_preset(&t, p);
            assert!(ids.iter().all(|i| all.contains(i)), "{p}");
            assert!(ids.len() <= all.len());
        }
        if t.logical_processors > t.physical_cores {
            assert_eq!(resolve_cpu_set_preset(&t, "noSmt").len() as u32, t.physical_cores);
        }
        assert!(resolve_cpu_set_preset(&t, "custom").is_empty());
    }
}
