//! Opt-in, run-bound Stay Awake (ts-0337-aw): keeps the machine from idle sleep while one or more runs are live, so a
//! long or unattended run does not stall when macOS idle-sleeps.
//!
//! - **Opt-in.** `power.stay_awake` is off by default; with it off, or with no run live, no wake process exists.
//! - **Behind a cross-OS trait.** [`WakeBackend`] holds one wake request; macOS ships first with
//!   `caffeinate -i -t <secs> -w <daemon pid>` ([`Caffeinate`]). Linux (`systemd-inhibit`) and Windows
//!   (`SetThreadExecutionState`) are [`Unsupported`] for now: the manager reports it once and does nothing.
//! - **Bounded rolling deadlines.** Each request is a lease of [`LEASE`] that the tool itself ends (`-t`), renewed
//!   [`RENEW_MARGIN`] before it runs out; the old lease is released once the new one has run [`MAX_OVERLAP`]. A
//!   stalled reconciler therefore leaves the machine awake for one lease at most, and `-w <daemon pid>` ends the
//!   request with the daemon if it crashes. The manager keeps the **earliest** deadline of what it holds as the time
//!   the machine is awake until ([`StayAwake::awake_until_ms`]), never the latest.
//! - **Battery safety floor.** On battery power under `power.battery_floor_pct` (10% at least) the manager withdraws;
//!   it takes the machine again only at the floor plus [`HYSTERESIS_PCT`], or on AC power, so it does not oscillate.
//! - **No resurrection.** A manager starts empty and only ever releases what it started: a wake request of an earlier
//!   daemon (which ended with it, through `-w`) or one the person made by hand is never taken over or remade.
//!
//! The manager is sans-IO apart from its two injected traits, and takes the time as a reading in milliseconds, so the
//! tests drive it with a fake clock, a fake wake process and a fake battery.

use collide_core::settings::MIN_BATTERY_FLOOR_PCT;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// How long one wake request lasts unless renewed.
pub const LEASE: Duration = Duration::from_secs(60);
/// How long before a lease runs out the manager takes the next one.
pub const RENEW_MARGIN: Duration = Duration::from_millis(7_500);
/// How long an old lease is kept once its successor started, so there is no gap between them.
pub const MAX_OVERLAP: Duration = Duration::from_secs(5);
/// How far over the floor the charge must climb before the manager takes the machine again.
pub const HYSTERESIS_PCT: u8 = 3;
/// How often the daemon reconciles. Shorter than [`RENEW_MARGIN`], so a renewal is never late.
pub const TICK: Duration = Duration::from_secs(2);

/// The two `power` settings, as the manager reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StayAwakeSettings {
    pub enabled: bool,
    pub battery_floor_pct: u8,
}

impl Default for StayAwakeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            battery_floor_pct: MIN_BATTERY_FLOOR_PCT,
        }
    }
}

impl StayAwakeSettings {
    /// The floor as the manager applies it: never under [`MIN_BATTERY_FLOOR_PCT`], never over 100.
    pub fn floor(&self) -> u8 {
        self.battery_floor_pct.clamp(MIN_BATTERY_FLOOR_PCT, 100)
    }
}

/// The battery as one reading saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryState {
    pub percent: u8,
    /// True when the machine draws from its battery, false on AC power.
    pub on_battery: bool,
}

/// Where battery readings come from. `None` is a machine with no battery, or a reading that failed: no floor applies.
pub trait BatteryProbe: Send {
    fn read(&mut self) -> Option<BatteryState>;
}

/// The id of one wake request a [`WakeBackend`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WakeId(pub u64);

/// Why a wake request was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakeError {
    /// This system has no backend yet.
    Unsupported { os: &'static str },
    /// The backend's process did not start.
    Spawn(String),
}

impl fmt::Display for WakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WakeError::Unsupported { os } => write!(f, "Stay Awake is not supported on {os} yet"),
            WakeError::Spawn(message) => write!(f, "the wake request did not start: {message}"),
        }
    }
}

/// One OS's way of holding the machine awake. Each request ends by itself after its lease.
pub trait WakeBackend: Send {
    /// Starts a request that lasts `lease` unless released first.
    fn acquire(&mut self, lease: Duration) -> Result<WakeId, WakeError>;
    /// Whether the request still holds; a request that ended is forgotten.
    fn alive(&mut self, id: WakeId) -> bool;
    /// Ends the request now. Releasing one that ended is harmless.
    fn release(&mut self, id: WakeId);
}

/// What the manager is doing after a reconcile, for the daemon's log and the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StayAwakeState {
    /// `power.stay_awake` is off.
    Disabled,
    /// On, but no run is live.
    Idle,
    /// Holding the machine awake for `live_runs` runs, until `until_ms` at the earliest.
    Holding { live_runs: usize, until_ms: u64 },
    /// Withdrawn: on battery under the floor (or not yet back over floor plus hysteresis).
    BatteryLow { percent: u8, floor: u8 },
    /// The backend could not hold the machine.
    Failed { message: String },
}

impl fmt::Display for StayAwakeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StayAwakeState::Disabled => f.write_str("stay awake: off"),
            StayAwakeState::Idle => f.write_str("stay awake: on, no run is live"),
            StayAwakeState::Holding { live_runs, .. } => {
                write!(
                    f,
                    "stay awake: holding the machine awake for {live_runs} live run(s)"
                )
            }
            StayAwakeState::BatteryLow { percent, floor } => write!(
                f,
                "stay awake: withdrawn, battery at {percent}% is under the {floor}% floor"
            ),
            StayAwakeState::Failed { message } => write!(f, "stay awake: {message}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    id: WakeId,
    started_ms: u64,
    deadline_ms: u64,
}

/// The run-bound Stay Awake manager. [`StayAwake::reconcile`] once per [`TICK`]; [`StayAwake::shutdown`] (or drop)
/// releases everything it holds.
pub struct StayAwake {
    backend: Box<dyn WakeBackend>,
    battery: Box<dyn BatteryProbe>,
    held: Vec<Held>,
    battery_hold: Option<BatteryState>,
}

impl StayAwake {
    pub fn new(backend: Box<dyn WakeBackend>, battery: Box<dyn BatteryProbe>) -> Self {
        Self {
            backend,
            battery,
            held: Vec::new(),
            battery_hold: None,
        }
    }

    /// How many wake requests the manager holds now.
    pub fn held(&self) -> usize {
        self.held.len()
    }

    /// The earliest deadline among the requests held: the conservative time the machine is awake until.
    pub fn awake_until_ms(&self) -> Option<u64> {
        self.held.iter().map(|held| held.deadline_ms).min()
    }

    /// Brings what is held in line with the settings, the live runs and the battery at `now_ms` (a monotonic reading
    /// that does not stop in sleep).
    pub fn reconcile(
        &mut self,
        now_ms: u64,
        live_runs: usize,
        settings: StayAwakeSettings,
    ) -> StayAwakeState {
        // Forget what ended by itself; a lease past its deadline is released whatever the process says.
        let backend = &mut self.backend;
        self.held.retain(|held| {
            if held.deadline_ms <= now_ms {
                backend.release(held.id);
                false
            } else {
                backend.alive(held.id)
            }
        });

        if !settings.enabled {
            self.battery_hold = None;
            self.release_all();
            return StayAwakeState::Disabled;
        }
        if live_runs == 0 {
            self.release_all();
            return StayAwakeState::Idle;
        }

        let floor = settings.floor();
        match self.battery.read() {
            Some(state) if state.on_battery => {
                let held_back = self.battery_hold.is_some();
                let resume_at = floor.saturating_add(HYSTERESIS_PCT);
                if state.percent < floor || (held_back && state.percent < resume_at) {
                    self.battery_hold = Some(state);
                } else {
                    self.battery_hold = None;
                }
            }
            // On AC power, or no battery: no floor.
            _ => self.battery_hold = None,
        }
        if let Some(state) = self.battery_hold {
            self.release_all();
            return StayAwakeState::BatteryLow {
                percent: state.percent,
                floor,
            };
        }

        let lease_ms = duration_ms(LEASE);
        let needs_new = match self.newest() {
            None => true,
            Some(newest) => newest.deadline_ms.saturating_sub(now_ms) <= duration_ms(RENEW_MARGIN),
        };
        if needs_new {
            match self.backend.acquire(LEASE) {
                Ok(id) => self.held.push(Held {
                    id,
                    started_ms: now_ms,
                    deadline_ms: now_ms.saturating_add(lease_ms),
                }),
                Err(error) => {
                    if self.held.is_empty() {
                        return StayAwakeState::Failed {
                            message: error.to_string(),
                        };
                    }
                }
            }
        }

        // Older leases go once the newest has overlapped them long enough.
        if let Some(newest) = self.newest() {
            let overlap_over = now_ms >= newest.started_ms.saturating_add(duration_ms(MAX_OVERLAP));
            let backend = &mut self.backend;
            self.held.retain(|held| {
                if held.id == newest.id || !overlap_over {
                    true
                } else {
                    backend.release(held.id);
                    false
                }
            });
        }

        StayAwakeState::Holding {
            live_runs,
            until_ms: self.awake_until_ms().unwrap_or(now_ms),
        }
    }

    /// Releases everything held. The daemon calls it when it stops.
    pub fn shutdown(&mut self) {
        self.release_all();
    }

    fn newest(&self) -> Option<Held> {
        self.held.iter().copied().max_by_key(|held| held.started_ms)
    }

    fn release_all(&mut self) {
        for held in self.held.drain(..) {
            self.backend.release(held.id);
        }
    }
}

impl Drop for StayAwake {
    fn drop(&mut self) {
        self.release_all();
    }
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// macOS: each request is one `caffeinate -i -t <lease secs> -w <daemon pid>`. `-i` prevents idle sleep only (the
/// display may sleep), `-t` ends the assertion by itself, and `-w` ends it with the daemon.
pub struct Caffeinate {
    program: PathBuf,
    daemon_pid: u32,
    children: BTreeMap<WakeId, Child>,
    next: u64,
}

impl Caffeinate {
    pub fn new(daemon_pid: u32) -> Self {
        Self::with_program(PathBuf::from("/usr/bin/caffeinate"), daemon_pid)
    }

    /// A stand-in program, for the tests.
    pub fn with_program(program: PathBuf, daemon_pid: u32) -> Self {
        Self {
            program,
            daemon_pid,
            children: BTreeMap::new(),
            next: 0,
        }
    }

    /// The arguments of one request.
    pub fn args(&self, lease: Duration) -> Vec<String> {
        vec![
            "-i".to_string(),
            "-t".to_string(),
            lease.as_secs().max(1).to_string(),
            "-w".to_string(),
            self.daemon_pid.to_string(),
        ]
    }
}

impl WakeBackend for Caffeinate {
    fn acquire(&mut self, lease: Duration) -> Result<WakeId, WakeError> {
        let child = Command::new(&self.program)
            .args(self.args(lease))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| WakeError::Spawn(format!("{}: {error}", self.program.display())))?;
        self.next += 1;
        let id = WakeId(self.next);
        self.children.insert(id, child);
        Ok(id)
    }

    fn alive(&mut self, id: WakeId) -> bool {
        let Some(child) = self.children.get_mut(&id) else {
            return false;
        };
        match child.try_wait() {
            Ok(None) => true,
            _ => {
                self.children.remove(&id);
                false
            }
        }
    }

    fn release(&mut self, id: WakeId) {
        if let Some(mut child) = self.children.remove(&id) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Caffeinate {
    fn drop(&mut self) {
        let ids: Vec<WakeId> = self.children.keys().copied().collect();
        for id in ids {
            self.release(id);
        }
    }
}

/// Windows: each request is a power request of this process (`PowerCreateRequest`), which keeps the system from
/// sleeping and lets the display go off. It ends with the daemon, whose handle it is, and at the first look after its
/// lease.
#[cfg(windows)]
#[derive(Default)]
pub struct PowerRequests {
    held: BTreeMap<WakeId, (crate::os::system::StayAwake, std::time::Instant)>,
    next: u64,
}

#[cfg(windows)]
impl WakeBackend for PowerRequests {
    fn acquire(&mut self, lease: Duration) -> Result<WakeId, WakeError> {
        let request = crate::os::system::StayAwake::new("Collide has a run in progress")
            .map_err(|error| WakeError::Spawn(format!("the power request: {error}")))?;
        self.next += 1;
        let id = WakeId(self.next);
        self.held
            .insert(id, (request, std::time::Instant::now() + lease));
        Ok(id)
    }

    fn alive(&mut self, id: WakeId) -> bool {
        let now = std::time::Instant::now();
        self.held.retain(|_, (_, until)| *until > now);
        self.held.contains_key(&id)
    }

    fn release(&mut self, id: WakeId) {
        self.held.remove(&id);
    }
}

/// Battery readings from Windows.
#[cfg(windows)]
pub struct PowerStatus;

#[cfg(windows)]
impl BatteryProbe for PowerStatus {
    fn read(&mut self) -> Option<BatteryState> {
        let (on_battery, percent) = crate::os::system::battery()?;
        Some(BatteryState {
            percent,
            on_battery,
        })
    }
}

/// A system with no backend yet (Linux `systemd-inhibit`): every request is
/// refused, so the manager reports it and holds nothing.
pub struct Unsupported {
    pub os: &'static str,
}

impl WakeBackend for Unsupported {
    fn acquire(&mut self, _lease: Duration) -> Result<WakeId, WakeError> {
        Err(WakeError::Unsupported { os: self.os })
    }

    fn alive(&mut self, _id: WakeId) -> bool {
        false
    }

    fn release(&mut self, _id: WakeId) {}
}

/// macOS battery readings from `pmset -g batt`.
pub struct Pmset;

impl BatteryProbe for Pmset {
    fn read(&mut self) -> Option<BatteryState> {
        let output = Command::new("/usr/bin/pmset")
            .args(["-g", "batt"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_pmset_batt(&String::from_utf8_lossy(&output.stdout))
    }
}

/// A machine with no battery to read.
pub struct NoBattery;

impl BatteryProbe for NoBattery {
    fn read(&mut self) -> Option<BatteryState> {
        None
    }
}

/// Reads `pmset -g batt`: the power source from the first line (`Now drawing from 'Battery Power'`), and the charge
/// from the first `NN%` of the internal battery's line. `None` when there is no internal battery (a desktop Mac).
pub fn parse_pmset_batt(text: &str) -> Option<BatteryState> {
    let on_battery = text.lines().next()?.contains("'Battery Power'");
    let line = text.lines().find(|line| line.contains("InternalBattery"))?;
    let at = line.find('%')?;
    let digits: String = line[..at]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let percent = digits.parse::<u8>().ok()?.min(100);
    Some(BatteryState {
        percent,
        on_battery,
    })
}

/// The system's backend and battery probe: a power request and the power status.
#[cfg(windows)]
pub fn system_backend(_daemon_pid: u32) -> (Box<dyn WakeBackend>, Box<dyn BatteryProbe>) {
    (Box::new(PowerRequests::default()), Box::new(PowerStatus))
}

/// The system's backend and battery probe: `caffeinate` and `pmset` on macOS, [`Unsupported`] and [`NoBattery`]
/// elsewhere.
#[cfg(unix)]
pub fn system_backend(daemon_pid: u32) -> (Box<dyn WakeBackend>, Box<dyn BatteryProbe>) {
    if cfg!(target_os = "macos") {
        (Box::new(Caffeinate::new(daemon_pid)), Box::new(Pmset))
    } else if cfg!(target_os = "linux") {
        (Box::new(Unsupported { os: "Linux" }), Box::new(NoBattery))
    } else {
        (
            Box::new(Unsupported { os: "this system" }),
            Box::new(NoBattery),
        )
    }
}

#[derive(Deserialize, Default)]
struct UserFile {
    power: Option<UserPower>,
}

#[derive(Deserialize, Default)]
struct UserPower {
    stay_awake: Option<bool>,
    battery_floor_pct: Option<u8>,
}

/// `power.stay_awake` and `power.battery_floor_pct` in `$home/.config/collide/config.yaml`. A missing home, file or
/// key, or a file that does not read, is the default: off. Staying awake is never turned on by a fault.
pub fn read_settings(home: Option<&str>) -> StayAwakeSettings {
    let Some(home) = home.filter(|home| !home.is_empty()) else {
        return StayAwakeSettings::default();
    };
    let path = crate::settings_files::user_config_dir(Path::new(home)).join("config.yaml");
    let Ok(file) = collide_core::yaml::load_yaml_file::<UserFile>(&path) else {
        return StayAwakeSettings::default();
    };
    let power = file.power.unwrap_or_default();
    StayAwakeSettings {
        enabled: power.stay_awake.unwrap_or(false),
        battery_floor_pct: power.battery_floor_pct.unwrap_or(MIN_BATTERY_FLOOR_PCT),
    }
}

/// The system's backend for a daemon under `root`, or `None` for a daemon under an overridden root (the tests' and a
/// second daemon's), which never holds the machine awake.
pub fn for_root(
    root: Option<&str>,
    daemon_pid: u32,
) -> Option<(Box<dyn WakeBackend>, Box<dyn BatteryProbe>)> {
    match root {
        Some(_) => None,
        None => Some(system_backend(daemon_pid)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Log {
        acquired: Vec<(WakeId, Duration)>,
        released: Vec<WakeId>,
        live: Vec<WakeId>,
        fail: bool,
    }

    #[derive(Clone, Default)]
    struct FakeBackend(Arc<Mutex<Log>>);

    impl WakeBackend for FakeBackend {
        fn acquire(&mut self, lease: Duration) -> Result<WakeId, WakeError> {
            let mut log = self.0.lock().unwrap();
            if log.fail {
                return Err(WakeError::Spawn("no caffeinate".into()));
            }
            let id = WakeId(log.acquired.len() as u64 + 1);
            log.acquired.push((id, lease));
            log.live.push(id);
            Ok(id)
        }
        fn alive(&mut self, id: WakeId) -> bool {
            self.0.lock().unwrap().live.contains(&id)
        }
        fn release(&mut self, id: WakeId) {
            let mut log = self.0.lock().unwrap();
            log.live.retain(|live| *live != id);
            log.released.push(id);
        }
    }

    #[derive(Clone, Default)]
    struct FakeBattery(Arc<Mutex<Option<BatteryState>>>);

    impl FakeBattery {
        fn set(&self, percent: u8, on_battery: bool) {
            *self.0.lock().unwrap() = Some(BatteryState {
                percent,
                on_battery,
            });
        }
    }

    impl BatteryProbe for FakeBattery {
        fn read(&mut self) -> Option<BatteryState> {
            *self.0.lock().unwrap()
        }
    }

    fn manager() -> (StayAwake, FakeBackend, FakeBattery) {
        let backend = FakeBackend::default();
        let battery = FakeBattery::default();
        let manager = StayAwake::new(Box::new(backend.clone()), Box::new(battery.clone()));
        (manager, backend, battery)
    }

    const ON: StayAwakeSettings = StayAwakeSettings {
        enabled: true,
        battery_floor_pct: 10,
    };

    #[test]
    fn disabled_or_idle_spawns_nothing() {
        let (mut m, backend, _) = manager();
        assert_eq!(
            m.reconcile(0, 3, StayAwakeSettings::default()),
            StayAwakeState::Disabled
        );
        assert_eq!(m.reconcile(2_000, 0, ON), StayAwakeState::Idle);
        assert!(backend.0.lock().unwrap().acquired.is_empty());
        assert_eq!(m.held(), 0);
        assert_eq!(m.awake_until_ms(), None);
    }

    #[test]
    fn a_live_run_acquires_and_renews_on_a_rolling_deadline_with_bounded_overlap() {
        let (mut m, backend, _) = manager();
        let state = m.reconcile(1_000, 1, ON);
        assert_eq!(
            state,
            StayAwakeState::Holding {
                live_runs: 1,
                until_ms: 61_000
            }
        );
        assert_eq!(backend.0.lock().unwrap().acquired, [(WakeId(1), LEASE)]);

        // Ticks before the renewal margin take nothing new.
        for now in (3_000..=53_000).step_by(2_000) {
            m.reconcile(now, 1, ON);
        }
        assert_eq!(backend.0.lock().unwrap().acquired.len(), 1);

        // Within 7.5 s of the deadline the next lease starts; the old one stays for the overlap.
        m.reconcile(54_000, 1, ON);
        assert_eq!(backend.0.lock().unwrap().acquired.len(), 2);
        assert_eq!(m.held(), 2);
        // The earliest deadline is the one reported.
        assert_eq!(m.awake_until_ms(), Some(61_000));
        m.reconcile(56_000, 1, ON);
        assert_eq!(m.held(), 2, "still within the 5 s overlap");
        m.reconcile(59_000, 1, ON);
        assert_eq!(m.held(), 1, "the old lease went once the overlap was over");
        assert_eq!(backend.0.lock().unwrap().released, [WakeId(1)]);
        assert_eq!(m.awake_until_ms(), Some(114_000));
    }

    #[test]
    fn a_stalled_reconciler_never_holds_past_one_lease() {
        let (mut m, backend, _) = manager();
        m.reconcile(0, 1, ON);
        // The reconciler stalls past the deadline: the lease the backend holds is released, not trusted.
        backend.0.lock().unwrap().live.clear(); // `caffeinate -t` ended by itself
        let state = m.reconcile(70_000, 1, ON);
        assert!(
            matches!(
                state,
                StayAwakeState::Holding {
                    until_ms: 130_000,
                    ..
                }
            ),
            "{state:?}"
        );
        assert_eq!(m.held(), 1);
    }

    #[test]
    fn a_wake_process_that_died_is_replaced() {
        let (mut m, backend, _) = manager();
        m.reconcile(0, 1, ON);
        backend.0.lock().unwrap().live.clear();
        m.reconcile(2_000, 1, ON);
        assert_eq!(backend.0.lock().unwrap().acquired.len(), 2);
        assert_eq!(m.held(), 1);
    }

    #[test]
    fn the_battery_floor_withdraws_and_needs_hysteresis_before_reacquiring() {
        let (mut m, backend, battery) = manager();
        battery.set(50, true);
        assert!(matches!(
            m.reconcile(0, 1, ON),
            StayAwakeState::Holding { .. }
        ));

        battery.set(9, true);
        assert_eq!(
            m.reconcile(2_000, 1, ON),
            StayAwakeState::BatteryLow {
                percent: 9,
                floor: 10
            }
        );
        assert_eq!(m.held(), 0);
        assert_eq!(backend.0.lock().unwrap().released, [WakeId(1)]);

        // Back over the floor but under floor + 3%: still withdrawn.
        for pct in [10, 11, 12] {
            battery.set(pct, true);
            assert!(
                matches!(m.reconcile(4_000, 1, ON), StayAwakeState::BatteryLow { .. }),
                "{pct}%"
            );
        }
        assert_eq!(backend.0.lock().unwrap().acquired.len(), 1);
        battery.set(13, true);
        assert!(matches!(
            m.reconcile(6_000, 1, ON),
            StayAwakeState::Holding { .. }
        ));
        assert_eq!(backend.0.lock().unwrap().acquired.len(), 2);
    }

    #[test]
    fn ac_power_or_no_battery_lifts_the_floor() {
        let (mut m, _, battery) = manager();
        battery.set(5, false);
        assert!(matches!(
            m.reconcile(0, 1, ON),
            StayAwakeState::Holding { .. }
        ));
        battery.set(5, true);
        assert!(matches!(
            m.reconcile(2_000, 1, ON),
            StayAwakeState::BatteryLow { .. }
        ));
        battery.set(5, false);
        assert!(matches!(
            m.reconcile(4_000, 1, ON),
            StayAwakeState::Holding { .. }
        ));
        *battery.0.lock().unwrap() = None;
        assert!(matches!(
            m.reconcile(6_000, 1, ON),
            StayAwakeState::Holding { .. }
        ));
    }

    #[test]
    fn the_floor_is_never_under_ten_percent() {
        let (mut m, _, battery) = manager();
        let low = StayAwakeSettings {
            enabled: true,
            battery_floor_pct: 2,
        };
        assert_eq!(low.floor(), 10);
        battery.set(8, true);
        assert_eq!(
            m.reconcile(0, 1, low),
            StayAwakeState::BatteryLow {
                percent: 8,
                floor: 10
            }
        );
    }

    #[test]
    fn run_completion_disabling_and_shutdown_release_every_process() {
        let (mut m, backend, _) = manager();
        m.reconcile(0, 2, ON);
        assert_eq!(m.reconcile(2_000, 0, ON), StayAwakeState::Idle);
        assert_eq!(backend.0.lock().unwrap().live, Vec::<WakeId>::new());

        m.reconcile(4_000, 1, ON);
        assert_eq!(
            m.reconcile(6_000, 1, StayAwakeSettings::default()),
            StayAwakeState::Disabled
        );
        assert!(backend.0.lock().unwrap().live.is_empty());

        m.reconcile(8_000, 1, ON);
        m.reconcile(62_000, 1, ON); // renewal: two held
        assert_eq!(backend.0.lock().unwrap().live.len(), 2);
        m.shutdown();
        assert!(backend.0.lock().unwrap().live.is_empty());
        assert_eq!(m.held(), 0);

        m.reconcile(64_000, 1, ON);
        drop(m);
        assert!(
            backend.0.lock().unwrap().live.is_empty(),
            "drop releases too"
        );
    }

    #[test]
    fn a_new_manager_never_resurrects_an_earlier_request() {
        let (mut m, backend, _) = manager();
        // A fresh daemon with runs not yet live and the setting on holds nothing, whatever ran before it.
        assert_eq!(m.reconcile(0, 0, ON), StayAwakeState::Idle);
        assert!(backend.0.lock().unwrap().acquired.is_empty());
    }

    #[test]
    fn a_backend_that_fails_is_reported_and_holds_nothing() {
        let (mut m, backend, _) = manager();
        backend.0.lock().unwrap().fail = true;
        assert!(matches!(
            m.reconcile(0, 1, ON),
            StayAwakeState::Failed { .. }
        ));
        assert_eq!(m.held(), 0);
        let mut unsupported =
            StayAwake::new(Box::new(Unsupported { os: "Linux" }), Box::new(NoBattery));
        assert_eq!(
            unsupported.reconcile(0, 1, ON),
            StayAwakeState::Failed {
                message: "Stay Awake is not supported on Linux yet".into()
            }
        );
    }

    #[test]
    fn caffeinate_is_bounded_and_tied_to_the_daemon() {
        let caffeinate = Caffeinate::with_program(PathBuf::from("/usr/bin/caffeinate"), 4242);
        assert_eq!(caffeinate.args(LEASE), ["-i", "-t", "60", "-w", "4242"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_power_request_is_held_until_it_is_released_or_its_lease_ends() {
        let mut backend = PowerRequests::default();
        let id = backend.acquire(LEASE).unwrap();
        let short = backend.acquire(Duration::ZERO).unwrap();
        assert!(backend.alive(id));
        assert!(!backend.alive(short), "its lease is over");
        backend.release(id);
        assert!(!backend.alive(id));
    }

    #[cfg(unix)]
    #[test]
    fn caffeinate_children_are_released_and_reaped() {
        // `sleep` stands in for `caffeinate`: it takes the arguments and lives until killed.
        let script =
            std::env::temp_dir().join(format!("collide-fake-caffeinate-{}", std::process::id()));
        std::fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
        crate::os::fs::set_mode(&script, 0o755).unwrap();
        let mut backend = Caffeinate::with_program(script.clone(), std::process::id());
        let id = backend.acquire(LEASE).unwrap();
        assert!(backend.alive(id));
        backend.release(id);
        assert!(!backend.alive(id));
        let other = backend.acquire(LEASE).unwrap();
        drop(backend);
        let _ = other;
        let _ = std::fs::remove_file(script);
    }

    #[test]
    fn pmset_output_is_read() {
        let battery = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1234567)\t85%; discharging; 3:12 remaining present: true\n";
        assert_eq!(
            parse_pmset_batt(battery),
            Some(BatteryState {
                percent: 85,
                on_battery: true
            })
        );
        let ac = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged; 0:00 remaining present: true\n";
        assert_eq!(
            parse_pmset_batt(ac),
            Some(BatteryState {
                percent: 100,
                on_battery: false
            })
        );
        assert_eq!(
            parse_pmset_batt("Now drawing from 'AC Power'\n"),
            None,
            "a desktop Mac"
        );
        assert_eq!(parse_pmset_batt(""), None);
    }

    #[test]
    fn settings_are_read_from_the_users_file_and_default_to_off() {
        assert_eq!(read_settings(None), StayAwakeSettings::default());
        let home =
            std::env::temp_dir().join(format!("collide-stay-awake-home-{}", std::process::id()));
        let dir = home.join(".config/collide");
        std::fs::create_dir_all(&dir).unwrap();
        let home_str = home.to_string_lossy().into_owned();
        assert_eq!(read_settings(Some(&home_str)), StayAwakeSettings::default());
        std::fs::write(
            dir.join("config.yaml"),
            "power: { stay_awake: true, battery_floor_pct: 25 }\nask: { timeout_s: 60 }\n",
        )
        .unwrap();
        assert_eq!(
            read_settings(Some(&home_str)),
            StayAwakeSettings {
                enabled: true,
                battery_floor_pct: 25
            }
        );
        std::fs::write(dir.join("config.yaml"), "power: [not, a, map]\n").unwrap();
        assert_eq!(read_settings(Some(&home_str)), StayAwakeSettings::default());
        let _ = std::fs::remove_dir_all(home);
        assert!(for_root(Some("/tmp/x"), 1).is_none());
    }
}
