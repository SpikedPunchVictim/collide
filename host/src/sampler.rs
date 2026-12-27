//! The sampler (0.13, Metrics; Stage 3b for the tick, Stage 13 for the resource sources). One tick a second reads the
//! clocks and records resource samples tied to the run's spans.
//!
//! **Sleep is not work.** On macOS the uptime clock stops during sleep and the continuous clock does not, so on each
//! tick `slept = Δcontinuous − Δuptime` ([`crate::clock::sleep_gap`]). A gap over [`SLEEP_THRESHOLD`] (two ticks) is
//! recorded as a sleep interval and counted as waiting, not active time. The tick takes its clocks as a value
//! ([`crate::clock::Clocks`]), so a test injects a gap and never waits.
//!
//! The resource sources are measured by S8 and cost 0.11% of one core at 1 s for a run's tree:
//!
//! | source | how | stage |
//! |---|---|---|
//! | process tree | `proc_pid_rusage` per pid, CPU in mach time units converted with `mach_timebase_info`, never a constant | 13 |
//! | network | one streamed `nettop`, read through a pty, stdin held open; a process's total is the sum of the stream's deltas | 13 |
//! | GPU | `ioreg` device utilization and memory, every [`GPU_POLL`], only when a run declares a local model | 13 |
//! | containers | the Docker API one-shot, never the CLI | 13 |
//!
//! | tag | function | what it does |
//! |---|---|---|
//! | `sampler: process tree` | [`sample_process_tree`] | CPU, memory and disk I/O of every process of the tree |
//! | `sampler: network` | [`NetworkStream`] | per-process network deltas from the streamed `nettop` |
//! | `sampler: gpu` | [`poll_gpu`] | device utilization and memory |
//! | `sampler: containers` | [`sample_containers`] | CPU, memory and I/O of the run's lane containers |

use crate::clock::{ClockPair, Clocks, sleep_gap};
use std::io;
use std::time::Duration;

/// The tick: one second (S8).
pub const TICK: Duration = Duration::from_secs(1);

/// A gap over this is a sleep interval: two ticks (0.13).
pub const SLEEP_THRESHOLD: Duration = Duration::from_secs(2);

/// How often the GPU is polled while a run declares a local model: each `ioreg` call costs about 25 ms of CPU.
pub const GPU_POLL: Duration = Duration::from_secs(5);

/// A stretch the machine slept, as the tick measured it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepInterval {
    /// How long the machine slept.
    pub length: Duration,
}

/// What one tick found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    /// The clocks at this tick, which the next tick measures from.
    pub now: ClockPair,
    /// A sleep over [`SLEEP_THRESHOLD`] since the last tick, if there was one.
    pub sleep: Option<SleepInterval>,
}

/// The sampler's memory between ticks: the clocks at the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sampler {
    last: ClockPair,
}

impl Sampler {
    /// A sampler that measures its first tick from `first`.
    pub fn new(first: ClockPair) -> Self {
        Self { last: first }
    }

    /// The clocks at the last tick.
    pub fn last(&self) -> ClockPair {
        self.last
    }

    /// Reads both clocks, compares them with the last tick's and returns what changed. The sampler's `last` becomes
    /// this tick's clocks.
    pub fn tick(&mut self, clocks: &dyn Clocks) -> Tick {
        let now = ClockPair::read(clocks);
        let gap = sleep_gap(&self.last, &now);
        self.last = now;
        Tick {
            now,
            sleep: (gap > SLEEP_THRESHOLD).then_some(SleepInterval { length: gap }),
        }
    }
}

/// One process's resources at one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSample {
    pub pid: u32,
    /// CPU time used so far, in nanoseconds (converted from mach time units).
    pub cpu_nanos: u64,
    pub resident_bytes: u64,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
}

/// Collects `root_pid` and all reachable descendants from `(pid, parent)` pairs, cycle-safe and deduplicated.
fn descendants_of(root_pid: u32, links: &[(u32, u32)]) -> Vec<u32> {
    let mut children: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for &(pid, parent) in links {
        if pid != parent {
            children.entry(parent).or_default().push(pid);
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let mut out = Vec::new();
    seen.insert(root_pid);
    queue.push_back(root_pid);
    while let Some(pid) = queue.pop_front() {
        out.push(pid);
        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                if seen.insert(kid) {
                    queue.push_back(kid);
                }
            }
        }
    }
    out
}

/// The resources of every process in the tree of `root_pid`, as [`crate::stop::find_tree`] finds it.
pub fn sample_process_tree(root_pid: u32) -> io::Result<Vec<ProcessSample>> {
    let mut results = sample_process_trees(&[("".to_string(), root_pid, None)])?;
    Ok(results.remove("").unwrap_or_default())
}

/// Samples multiple run process trees from a single OS snapshot, verifying `started_us` on each root when provided
/// to avoid attributing reused PIDs to a run (`ts-0564-sb`).
pub fn sample_process_trees(
    roots: &[(String, u32, Option<u64>)],
) -> io::Result<std::collections::BTreeMap<String, Vec<ProcessSample>>> {
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    {
        let mut out: std::collections::BTreeMap<String, Vec<ProcessSample>> =
            std::collections::BTreeMap::new();
        if roots.is_empty() {
            return Ok(out);
        }
        let records: std::collections::HashMap<u32, crate::sysproc::ProcRecord> =
            crate::sysproc::all_pids()?
                .into_iter()
                .filter_map(|pid| crate::sysproc::record_of(pid).map(|r| (r.pid, r)))
                .collect();
        let links: Vec<(u32, u32)> = records.values().map(|r| (r.pid, r.parent)).collect();
        let mut cache: std::collections::HashMap<u32, Option<ProcessSample>> =
            std::collections::HashMap::new();
        let mut seen_by_label: std::collections::HashMap<String, std::collections::HashSet<u32>> =
            std::collections::HashMap::new();
        for (label, root_pid, expected_start_us) in roots {
            let Some(root_rec) = records.get(root_pid) else {
                continue;
            };
            if root_rec.zombie {
                continue;
            }
            if let Some(expected) = expected_start_us
                && root_rec.started_us != *expected
            {
                continue;
            }
            let pids = descendants_of(*root_pid, &links);
            let seen_pids = seen_by_label.entry(label.clone()).or_default();
            let entry = out.entry(label.clone()).or_default();
            for pid in pids {
                if !seen_pids.insert(pid) {
                    continue;
                }
                let sample = cache
                    .entry(pid)
                    .or_insert_with(|| sample_one_process(pid))
                    .clone();
                if let Some(s) = sample {
                    entry.push(s);
                }
            }
        }
        Ok(out)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = roots;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "process tree sampling is not supported on this platform",
        ))
    }
}

#[cfg(target_os = "windows")]
fn sample_one_process(pid: u32) -> Option<ProcessSample> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessIoCounters, GetProcessTimes, IO_COUNTERS, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: `OpenProcess` returns null on failure, and we always close a non-null handle before returning.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut create = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut exit = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut kernel = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let mut user = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: all out-parameters are initialized local structs alive for the call.
    let got_times = unsafe { GetProcessTimes(handle, &mut create, &mut exit, &mut kernel, &mut user) };
    let ft_to_nanos = |ft: FILETIME| -> u64 {
        let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
        ticks.saturating_mul(100) // FILETIME is in 100 ns intervals.
    };
    let cpu_nanos = if got_times != 0 {
        ft_to_nanos(kernel).saturating_add(ft_to_nanos(user))
    } else {
        0
    };

    let mut mem: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    mem.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let got_mem = unsafe { K32GetProcessMemoryInfo(handle, &mut mem, mem.cb) };
    let resident_bytes = if got_mem != 0 {
        mem.WorkingSetSize as u64
    } else {
        0
    };

    let mut io_counters: IO_COUNTERS = unsafe { std::mem::zeroed() };
    let got_io = unsafe { GetProcessIoCounters(handle, &mut io_counters) };
    let (disk_read_bytes, disk_write_bytes) = if got_io != 0 {
        (io_counters.ReadTransferCount, io_counters.WriteTransferCount)
    } else {
        (0, 0)
    };

    // SAFETY: `handle` is non-null and owned exclusively by this function.
    unsafe { CloseHandle(handle) };
    if got_times == 0 && got_mem == 0 && got_io == 0 {
        return None;
    }
    Some(ProcessSample {
        pid,
        cpu_nanos,
        resident_bytes,
        disk_read_bytes,
        disk_write_bytes,
    })
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // libc deprecates mach_timebase_info in favor of adding a new `mach2` dependency.
fn sample_one_process(pid: u32) -> Option<ProcessSample> {
    use std::ffi::c_int;
    use std::mem::MaybeUninit;

    let c_pid = c_int::try_from(pid).ok()?;
    let mut info = MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: `info` is a zeroed `rusage_info_v2` alive for the call; `proc_pid_rusage` writes into it when it
    // returns 0.
    let rc = unsafe {
        libc::proc_pid_rusage(
            c_pid,
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast::<*mut libc::c_void>(),
        )
    };
    if rc != 0 {
        return None;
    }
    // SAFETY: the kernel reported success and initialized the struct.
    let info = unsafe { info.assume_init() };

    let mut tb = libc::mach_timebase_info_data_t { numer: 0, denom: 0 };
    // SAFETY: `tb` is a valid mutable local struct filled by `mach_timebase_info`.
    let tb_rc = unsafe { libc::mach_timebase_info(&mut tb) };
    let mach_units = info.ri_user_time.saturating_add(info.ri_system_time);
    let cpu_nanos = if tb_rc == 0 && tb.denom > 0 {
        (mach_units as u128)
            .saturating_mul(tb.numer as u128)
            .checked_div(tb.denom as u128)
            .unwrap_or(0) as u64
    } else {
        0
    };

    Some(ProcessSample {
        pid,
        cpu_nanos,
        resident_bytes: info.ri_resident_size,
        disk_read_bytes: info.ri_diskio_bytesread,
        disk_write_bytes: info.ri_diskio_byteswritten,
    })
}

#[cfg(target_os = "linux")]
fn sample_one_process(pid: u32) -> Option<ProcessSample> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after_comm = stat.rsplit_once(')')?.1;
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    // After ')': index 11 is utime, 12 is stime (1-based fields 14 and 15).
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    // SAFETY: `sysconf` with `_SC_CLK_TCK` and `_SC_PAGESIZE` has no preconditions.
    let ticks_per_sec = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    let cpu_nanos = if ticks_per_sec > 0 {
        (utime.saturating_add(stime) as u128)
            .saturating_mul(1_000_000_000u128)
            .checked_div(ticks_per_sec as u128)
            .unwrap_or(0) as u64
    } else {
        0
    };

    let resident_bytes = std::fs::read_to_string(format!("/proc/{pid}/statm"))
        .ok()
        .and_then(|t| t.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages.saturating_mul(page_size.max(0) as u64))
        .unwrap_or(0);

    let (mut disk_read_bytes, mut disk_write_bytes) = (0u64, 0u64);
    if let Ok(io_text) = std::fs::read_to_string(format!("/proc/{pid}/io")) {
        for line in io_text.lines() {
            if let Some(rest) = line.strip_prefix("read_bytes:") {
                disk_read_bytes = rest.trim().parse().unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("write_bytes:") {
                disk_write_bytes = rest.trim().parse().unwrap_or(0);
            }
        }
    }

    Some(ProcessSample {
        pid,
        cpu_nanos,
        resident_bytes,
        disk_read_bytes,
        disk_write_bytes,
    })
}

/// Network bytes a process moved since the last read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkDelta {
    pub pid: u32,
    /// `nettop` cuts a name to 16 characters.
    pub name: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// The one streamed `nettop`, which must run for the whole span, because a closed socket's counters vanish.
#[derive(Debug)]
pub struct NetworkStream {
    _private: (),
}

impl NetworkStream {
    /// Starts `nettop` on a pty, with stdin held open: at end of file it spins at 56 to 134% of a core.
    pub fn start() -> io::Result<NetworkStream> {
        todo!("sampler: network")
    }

    /// The deltas the stream wrote since the last call.
    pub fn deltas(&mut self) -> io::Result<Vec<NetworkDelta>> {
        todo!("sampler: network")
    }
}

/// The device's GPU use at one poll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSample {
    /// Device utilization, in percent.
    pub utilization_percent: u8,
    pub memory_bytes: u64,
}

/// Reads the device's utilization and memory. The caller polls it every [`GPU_POLL`], and only while a run in the tree
/// declares a local model.
pub fn poll_gpu() -> io::Result<GpuSample> {
    todo!("sampler: gpu")
}

/// One lane container's resources at one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSample {
    pub id: String,
    pub cpu_nanos: u64,
    pub memory_bytes: u64,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
}

/// The resources of the containers named by `ids`, which a pack's `metrics.processes` hook returns, from the Docker
/// API one-shot (8 to 14 ms a call; the CLI takes 2 s).
pub fn sample_containers(ids: &[String]) -> io::Result<Vec<ContainerSample>> {
    let _ = ids;
    todo!("sampler: containers")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{Clock, Reading};

    struct Fixed;

    impl Clocks for Fixed {
        fn read(&self, clock: Clock) -> Reading {
            Reading { clock, nanos: 1 }
        }
    }

    #[test]
    fn a_sleep_is_a_gap_over_two_ticks() {
        assert_eq!(SLEEP_THRESHOLD, TICK * 2);
    }

    #[test]
    fn a_new_sampler_measures_from_the_clocks_it_was_given() {
        let first = ClockPair::read(&Fixed);
        assert_eq!(Sampler::new(first).last(), first);
    }

    /// Clocks a test sets: the uptime and the continuous reading, in nanoseconds.
    struct Set(std::cell::Cell<(u64, u64)>);

    impl Clocks for Set {
        fn read(&self, clock: Clock) -> Reading {
            let (uptime, continuous) = self.0.get();
            let nanos = match clock {
                Clock::Uptime => uptime,
                _ => continuous,
            };
            Reading { clock, nanos }
        }
    }

    const SECOND: u64 = 1_000_000_000;

    /// One tick after the clocks moved from `(0, 0)` to `(uptime, continuous)` seconds-in-nanoseconds.
    fn tick_after(uptime: u64, continuous: u64) -> (Tick, Sampler) {
        let clocks = Set(std::cell::Cell::new((0, 0)));
        let mut sampler = Sampler::new(ClockPair::read(&clocks));
        clocks.0.set((uptime, continuous));
        (sampler.tick(&clocks), sampler)
    }

    #[test]
    fn an_awake_tick_finds_no_sleep() {
        assert_eq!(tick_after(SECOND, SECOND).0.sleep, None);
    }

    #[test]
    fn a_gap_under_the_threshold_is_no_sleep() {
        assert_eq!(tick_after(SECOND, 2 * SECOND).0.sleep, None);
    }

    #[test]
    fn a_gap_of_exactly_the_threshold_is_no_sleep() {
        assert_eq!(tick_after(0, 2 * SECOND).0.sleep, None);
    }

    #[test]
    fn a_gap_over_the_threshold_is_a_sleep_of_that_length() {
        let sleep = tick_after(SECOND, 11 * SECOND).0.sleep;
        assert_eq!(
            sleep,
            Some(SleepInterval {
                length: Duration::from_secs(10)
            })
        );
    }

    #[test]
    fn clocks_that_went_backwards_find_no_sleep() {
        let clocks = Set(std::cell::Cell::new((10 * SECOND, 10 * SECOND)));
        let mut sampler = Sampler::new(ClockPair::read(&clocks));
        clocks.0.set((SECOND, SECOND));
        assert_eq!(sampler.tick(&clocks).sleep, None);
    }

    #[test]
    fn a_tick_makes_its_clocks_the_next_ones_start() {
        let (tick, sampler) = tick_after(SECOND, 11 * SECOND);
        assert_eq!(sampler.last(), tick.now);
    }

    #[test]
    fn the_sleep_is_counted_once() {
        let clocks = Set(std::cell::Cell::new((0, 0)));
        let mut sampler = Sampler::new(ClockPair::read(&clocks));
        clocks.0.set((SECOND, 11 * SECOND));
        assert!(sampler.tick(&clocks).sleep.is_some());
        clocks.0.set((2 * SECOND, 12 * SECOND));
        assert_eq!(sampler.tick(&clocks).sleep, None);
    }

    #[test]
    fn descendants_of_walks_tree_and_handles_cycles() {
        let links = vec![(10, 1), (20, 10), (30, 10), (40, 20), (10, 40), (99, 1)];
        let tree = descendants_of(10, &links);
        assert_eq!(tree, vec![10, 20, 30, 40]);
    }

    #[test]
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn sampling_the_process_tree_includes_current_process() {
        let me = std::process::id();
        let samples = sample_process_tree(me).expect("sample current process tree");
        let self_sample = samples.iter().find(|s| s.pid == me).expect("self in tree");
        assert!(self_sample.resident_bytes > 0);
    }

    #[test]
    #[should_panic(expected = "sampler: network")]
    fn the_network_stream_is_a_stub_tagged_for_stage_13() {
        let _ = NetworkStream::start();
    }

    #[test]
    #[should_panic(expected = "sampler: gpu")]
    fn polling_the_gpu_is_a_stub_tagged_for_stage_13() {
        let _ = poll_gpu();
    }

    #[test]
    #[should_panic(expected = "sampler: containers")]
    fn sampling_containers_is_a_stub_tagged_for_stage_13() {
        let _ = sample_containers(&[]);
    }
}
