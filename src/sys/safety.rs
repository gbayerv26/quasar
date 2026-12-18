//! Immutable protected-process shield and case-insensitive glob matcher.

/// Never touch these: OS-critical, security, audio, compositor, anti-cheat, and ourselves.
const PROTECTED_PATTERNS: &[&str] = &[
    "system",
    "system idle process",
    "idle",
    "registry",
    "secure system",
    "memory compression",
    "vmmem",
    "vmmemwsl",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    "audiodg.exe",
    "msmpeng.exe",
    "mssense.exe",
    "nissrv.exe",
    "securityhealthservice.exe",
    "vgtray.exe",
    "vgc.exe",
    "vgk.sys",
    "easyanticheat*",
    "eaanticheat*",
    "beservice*",
    "battleye*",
    "faceit*",
    "arbiter.exe",
    "quasar.exe",
    "quasar-*.exe",
];

/// `true` if Arbiter must refuse to modify this process.
/// PIDs 0 (Idle) and 4 (System) are always protected, as is our own PID.
pub fn is_protected_process(pid: u32, name: &str) -> bool {
    if pid == 0 || pid == 4 || pid == std::process::id() {
        return true;
    }
    let name = name.trim();
    if name.is_empty() {
        // Unnamed processes are kernel/minimal processes; leave them alone.
        return true;
    }
    PROTECTED_PATTERNS.iter().any(|p| matches_pattern(name, p))
}

/// Guard used by every mutating API: `Err` with a clear message if protected.
pub(crate) fn guard(pid: u32, name: &str) -> Result<(), String> {
    if is_protected_process(pid, name) {
        Err(format!("Refused: '{name}' (PID {pid}) is a protected process"))
    } else {
        Ok(())
    }
}

/// Case-insensitive glob: `*` matches any run (incl. empty), `?` matches one char.
pub fn matches_pattern(name: &str, pattern: &str) -> bool {
    let n: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let p: Vec<char> = pattern.chars().flat_map(char::to_lowercase).collect();
    // Iterative wildcard match with single backtrack point (linear-ish, no recursion).
    let (mut i, mut j) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while i < n.len() {
        if j < p.len() && (p[j] == '?' || p[j] == n[i]) {
            i += 1;
            j += 1;
        } else if j < p.len() && p[j] == '*' {
            star = Some(j);
            mark = i;
            j += 1;
        } else if let Some(s) = star {
            j = s + 1;
            mark += 1;
            i = mark;
        } else {
            return false;
        }
    }
    while j < p.len() && p[j] == '*' {
        j += 1;
    }
    j == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shield_protects_critical_processes() {
        for n in ["System", "csrss.exe", "LSASS.EXE", "dwm.exe", "audiodg.exe", "Memory Compression",
                  "MsMpEng.exe", "EasyAntiCheat_EOS.exe", "BEService.exe", "vgc.exe", "arbiter.exe", "quasar.exe", "quasar-v1.0.0.exe", "quasar-v1.1.0.exe"] {
            assert!(is_protected_process(1234, n), "{n} must be protected");
        }
        assert!(is_protected_process(0, "anything.exe"));
        assert!(is_protected_process(4, "anything.exe"));
        assert!(is_protected_process(std::process::id(), "whatever.exe"));
        assert!(!is_protected_process(1234, "chrome.exe"));
        assert!(!is_protected_process(1234, "notepad.exe"));
        assert!(guard(1234, "lsass.exe").is_err());
        assert!(guard(1234, "code.exe").is_ok());
    }

    #[test]
    fn wildcard_matching() {
        assert!(matches_pattern("chrome.exe", "chrome.exe"));
        assert!(matches_pattern("Chrome.EXE", "chrome.exe"));
        assert!(matches_pattern("node20.exe", "node*.exe"));
        assert!(matches_pattern("node.exe", "node*.exe"));
        assert!(matches_pattern("abc.exe", "a?c.exe"));
        assert!(matches_pattern("anything", "*"));
        assert!(matches_pattern("", "*"));
        assert!(matches_pattern("aXbXc", "*b*c"));
        assert!(!matches_pattern("ac.exe", "a?c.exe"));
        assert!(!matches_pattern("chrome.exe", "chrom.exe"));
        assert!(!matches_pattern("nodejs.dll", "node*.exe"));
        assert!(!matches_pattern("", "?"));
    }
}
