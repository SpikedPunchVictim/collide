//! Lightweight system memory/CPU sampler helpers (ts-0564-sb).
//!
//! Unreadable figures return `None` (never `0`).

/// One point-in-time snapshot of the host machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HostSample {
    pub ram_used_bytes: Option<u64>,
    pub ram_total_bytes: Option<u64>,
    pub load_avg_1m: Option<f64>,
}

/// Parses Linux `/proc/meminfo` text into `(used_bytes, total_bytes)`.
pub fn parse_proc_meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let mut total_kb: Option<u64> = None;
    let mut avail_kb: Option<u64> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
    }
    match (total_kb, avail_kb) {
        (Some(total), Some(avail)) => (
            Some(total.saturating_sub(avail).saturating_mul(1024)),
            Some(total.saturating_mul(1024)),
        ),
        (Some(total), None) => (None, Some(total.saturating_mul(1024))),
        _ => (None, None),
    }
}

/// Parses macOS `vm_stat` output using its page size header into used bytes (active + wired + compressed).
pub fn parse_vm_stat(text: &str) -> Option<u64> {
    let mut page_size: Option<u64> = None;
    let mut active = 0u64;
    let mut wired = 0u64;
    let mut compressed = 0u64;
    for line in text.lines() {
        if let Some(rest) = line.split("page size of ").nth(1) {
            page_size = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(val) = vm_pages(line, "Pages active:") {
            active = val;
        } else if let Some(val) = vm_pages(line, "Pages wired down:") {
            wired = val;
        } else if let Some(val) = vm_pages(line, "Pages occupied by compressor:") {
            compressed = val;
        }
    }
    let size = page_size?;
    Some((active + wired + compressed).saturating_mul(size))
}

fn vm_pages(line: &str, prefix: &str) -> Option<u64> {
    line.strip_prefix(prefix)?
        .trim()
        .trim_end_matches('.')
        .parse()
        .ok()
}

/// Samples current host memory and 1-minute load average. Missing values stay `None`.
pub fn sample_host() -> HostSample {
    #[cfg(target_os = "linux")]
    {
        let (ram_used_bytes, ram_total_bytes) = std::fs::read_to_string("/proc/meminfo")
            .map(|t| parse_proc_meminfo(&t))
            .unwrap_or((None, None));
        let load_avg_1m = std::fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|t| t.split_whitespace().next()?.parse().ok());
        HostSample {
            ram_used_bytes,
            ram_total_bytes,
            load_avg_1m,
        }
    }
    #[cfg(target_os = "macos")]
    {
        let ram_total_bytes = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok());
        let ram_used_bytes = std::process::Command::new("vm_stat")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| parse_vm_stat(&String::from_utf8_lossy(&o.stdout)));
        HostSample {
            ram_used_bytes,
            ram_total_bytes,
            load_avg_1m: None,
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        HostSample {
            ram_used_bytes: None,
            ram_total_bytes: None,
            load_avg_1m: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_meminfo_and_vm_stat_without_faking_zero() {
        let meminfo = "MemTotal:       16384000 kB\nMemAvailable:    4096000 kB\n";
        let (used, total) = parse_proc_meminfo(meminfo);
        assert_eq!(total, Some(16_384_000 * 1024));
        assert_eq!(used, Some(12_288_000 * 1024));
        assert_eq!(parse_proc_meminfo(""), (None, None));

        let vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
                  Pages active: 100.\n\
                  Pages wired down: 50.\n\
                  Pages occupied by compressor: 25.\n";
        assert_eq!(parse_vm_stat(vm), Some(175 * 16384));
        assert_eq!(parse_vm_stat("unreadable"), None);
    }
}
