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

/// The processor's `(busy, total)` ticks since the machine started.
pub fn cpu_ticks() -> Option<(u64, u64)> {
    #[cfg(target_os = "linux")]
    {
        parse_proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn mach_host_self() -> u32;
            fn host_statistics(host: u32, flavor: i32, info: *mut u32, count: *mut u32) -> i32;
        }
        const HOST_CPU_LOAD_INFO: i32 = 3;
        // user, system, idle, nice
        let mut ticks = [0u32; 4];
        let mut count = 4u32;
        // SAFETY: `ticks` holds the `count` words this flavor writes.
        let rc = unsafe {
            host_statistics(
                mach_host_self(),
                HOST_CPU_LOAD_INFO,
                ticks.as_mut_ptr(),
                &mut count,
            )
        };
        if rc != 0 {
            return None;
        }
        let [user, system, idle, nice] = ticks.map(u64::from);
        let busy = user + system + nice;
        Some((busy, busy + idle))
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;
        let empty = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut idle, mut kernel, mut user) = (empty, empty, empty);
        // SAFETY: the three arguments are valid for writes.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        let wide = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        // Kernel time counts idle time too.
        let total = wide(kernel).saturating_add(wide(user));
        Some((total.saturating_sub(wide(idle)), total))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// Parses the `cpu` line of Linux `/proc/stat` into `(busy, total)`; idle and I/O wait are not busy.
pub fn parse_proc_stat(text: &str) -> Option<(u64, u64)> {
    let fields = text.lines().find_map(|line| line.strip_prefix("cpu "))?;
    // user nice system idle iowait irq softirq steal; guest time is already inside user.
    let ticks: Vec<u64> = fields
        .split_whitespace()
        .take(8)
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;
    let total: u64 = ticks.iter().sum();
    let idle = ticks.get(3)? + ticks.get(4)?;
    Some((total.saturating_sub(idle), total))
}

/// The bytes free to this user on the disk that holds the home folder.
pub fn free_disk_bytes() -> Option<u64> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(home.as_bytes()).ok()?;
        // SAFETY: a zeroed `statvfs` is valid, and `path` ends with a NUL.
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let path: Vec<u16> = home.encode_wide().chain([0]).collect();
        let mut free = 0u64;
        // SAFETY: `path` ends with a NUL and `free` is valid for writes; the other two are not asked for.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                path.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }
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
/// Returns `None` if page size or all page counters are missing (never fakes `Some(0)`).
pub fn parse_vm_stat(text: &str) -> Option<u64> {
    let mut page_size: Option<u64> = None;
    let mut active: Option<u64> = None;
    let mut wired: Option<u64> = None;
    let mut compressed: Option<u64> = None;
    for line in text.lines() {
        if let Some(rest) = line.split("page size of ").nth(1) {
            page_size = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(val) = vm_pages(line, "Pages active:") {
            active = Some(val);
        } else if let Some(val) = vm_pages(line, "Pages wired down:") {
            wired = Some(val);
        } else if let Some(val) = vm_pages(line, "Pages occupied by compressor:") {
            compressed = Some(val);
        }
    }
    let size = page_size?;
    if active.is_none() && wired.is_none() && compressed.is_none() {
        return None;
    }
    let pages = active
        .unwrap_or(0)
        .saturating_add(wired.unwrap_or(0))
        .saturating_add(compressed.unwrap_or(0));
    Some(pages.saturating_mul(size))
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
        let mut avg = [0.0f64; 1];
        // SAFETY: `avg` holds one `f64` and `nelem` is 1.
        let got = unsafe { libc::getloadavg(avg.as_mut_ptr(), 1) };
        let load_avg_1m = (got == 1 && avg[0].is_finite()).then_some(avg[0]);
        HostSample {
            ram_used_bytes,
            ram_total_bytes,
            load_avg_1m,
        }
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: `status.dwLength` is initialized to the exact struct size.
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
        if ok != 0 && status.ullTotalPhys > 0 {
            HostSample {
                ram_used_bytes: Some(status.ullTotalPhys.saturating_sub(status.ullAvailPhys)),
                ram_total_bytes: Some(status.ullTotalPhys),
                load_avg_1m: None,
            }
        } else {
            HostSample {
                ram_used_bytes: None,
                ram_total_bytes: None,
                load_avg_1m: None,
            }
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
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
    fn processor_ticks_and_free_disk_are_read() {
        assert_eq!(
            parse_proc_stat("cpu  10 0 5 80 5 0 0 0 0 0\ncpu0 1 1 1 1\n"),
            Some((15, 100))
        );
        assert_eq!(parse_proc_stat("unreadable"), None);
        let (busy, total) = cpu_ticks().expect("this machine's ticks");
        assert!(busy <= total && total > 0);
        assert!(free_disk_bytes().is_some());
    }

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
        assert_eq!(
            parse_vm_stat("Mach Virtual Memory Statistics: (page size of 16384 bytes)\n"),
            None
        );
        assert_eq!(parse_vm_stat("unreadable"), None);
    }
}
