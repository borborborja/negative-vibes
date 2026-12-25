//! Front-panel input is sampled on the acquisition thread. The UI only
//! receives completed gestures and can discard events from an old window.
use std::time::{Duration, Instant};

use async_channel::Sender;
use nv_sane::{ScannerBackend, ScannerHandle};

use crate::event::{ButtonPress, ButtonSource, ButtonWatch, ScanButton, ScanEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sample {
    Idle,
    #[cfg(target_os = "linux")]
    Down(ScanButton),
    /// Unknown sensor implementations may repeat a high level while held.
    Pulse(ScanButton),
    /// A discrete portal signal or a known read-and-clear sensor.
    Event(ScanButton),
    /// Two discrete signals queued together by the scanner portal.
    Pair(ScanButton),
    Conflict,
}

impl Sample {
    fn with_event(self, key: ScanButton) -> Self {
        match self {
            Self::Idle => Self::Event(key),
            Self::Event(first) if first == key => Self::Pair(key),
            _ => Self::Conflict,
        }
    }
}

#[derive(Default)]
struct Gate {
    quiet: u8,
    armed: bool,
    held: Option<ScanButton>,
    candidate: Option<ScanButton>,
}

impl Gate {
    // The GPIO reports a level. Require two samples down, two up and a
    // longer quiet period on open. A SANE sensor reports a complete press.
    fn edge(&mut self, sample: Sample) -> Option<ScanButton> {
        if sample == Sample::Idle {
            self.quiet = self.quiet.saturating_add(1);
            self.candidate = None;
            if self.quiet >= 2 {
                self.held = None;
            }
            if self.quiet >= 4 {
                self.armed = true;
            }
            return None;
        }
        let was_quiet = self.quiet > 0;
        self.quiet = 0;
        if !self.armed {
            return None;
        }
        match sample {
            Sample::Event(key) => Some(key),
            Sample::Pulse(key) if was_quiet => Some(key),
            #[cfg(target_os = "linux")]
            Sample::Down(key) if self.held.is_none() && self.candidate.replace(key) == Some(key) => {
                self.held = Some(key);
                Some(key)
            }
            _ => None,
        }
    }
}

struct Pending {
    button: ScanButton,
    started: u64,
    deadline: Option<u64>,
    double: bool,
}

struct Sequence {
    gate: Gate,
    pending: Option<Pending>,
    quiet_until: u64,
    window: u64,
}

impl Sequence {
    fn new(double_ms: u32) -> Self {
        Self { gate: Gate::default(), pending: None, quiet_until: 0, window: u64::from(double_ms.clamp(350, 900)) }
    }

    fn discard(&mut self, now: u64) {
        self.gate = Gate::default();
        self.pending = None;
        self.quiet_until = now + 400;
    }

    /// Monotonic milliseconds. The first release starts the interval. Keep
    /// waiting if the second edge is being debounced at the deadline.
    fn read(&mut self, now: u64, sample: Sample) -> Option<(ScanButton, ButtonPress)> {
        let key = match sample {
            Sample::Pair(key) => {
                let ready = self.gate.armed && self.pending.is_none() && now >= self.quiet_until;
                self.discard(now);
                return ready.then_some((key, ButtonPress::Double));
            }
            Sample::Conflict => {
                self.discard(now);
                return None;
            }
            Sample::Idle => None,
            Sample::Pulse(k) | Sample::Event(k) => Some(k),
            #[cfg(target_os = "linux")]
            Sample::Down(k) => Some(k),
        };
        if self.pending.as_ref().is_some_and(|p| key.is_some_and(|k| k != p.button) || now - p.started > 12_000) {
            self.discard(now);
            return None;
        }
        let edge = self.gate.edge(sample);
        if now < self.quiet_until {
            return None;
        }
        let held = self.gate.held.is_some();
        let Some(p) = self.pending.as_mut() else {
            self.pending = Some(Pending { button: edge?, started: now, deadline: (!held).then_some(now + self.window), double: false });
            return None;
        };
        if let Some(end) = p.deadline {
            // Hardware levels are debounced. A portal or read-and-clear
            // sensor already records distinct presses, even on adjacent polls.
            let distinct = matches!(sample, Sample::Event(_)) || now - p.started >= 75;
            if edge.is_some() && distinct && (now <= end || (held && now <= end + 50)) {
                p.double = true;
            }
            if held || (!p.double && (now < end || (self.gate.candidate.is_some() && now <= end + 50))) {
                return None;
            }
        } else {
            if !held {
                p.deadline = Some(now + self.window);
            }
            return None;
        }
        let gesture = (p.button, if p.double { ButtonPress::Double } else { ButtonPress::Single });
        self.discard(now);
        Some(gesture)
    }
}

enum Input {
    Sensors {
        handle: Box<dyn ScannerHandle>,
        sensors: Vec<(ScanButton, nv_sane::OptionDescriptor)>,
        latched: bool,
    },
    #[cfg(target_os = "linux")]
    Gl845(crate::gl845::Panel),
}

impl Input {
    fn open(session: &dyn ScannerBackend, config: &ButtonWatch) -> Result<Self, String> {
        match config.source {
            ButtonSource::Sane => {
                let handle = crate::worker::open_retrying(session, &config.device_name).map_err(|e| e.to_string())?;
                let sensors: Vec<_> = handle
                    .all_options()
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .filter(|d| d.is_hardware_select() && d.is_soft_detect() && d.is_active() && d.kind == nv_sane::OptionKind::Bool)
                    .filter_map(|d| ScanButton::from_option_name(&d.name).map(|key| (key, d)))
                    .collect();
                if sensors.is_empty() {
                    return Err("no supported button sensors".into());
                }
                // The GL128 backend consumes each interrupt exactly once.
                // A short double press may span two consecutive 50 ms reads.
                let latched = handle.reports_button_events() || config.device_name.starts_with("plustek8200i:");
                Ok(Self::Sensors { handle, sensors, latched })
            }
            #[cfg(target_os = "linux")]
            ButtonSource::Gl845 => crate::gl845::Panel::open(&config.device_name).map(Self::Gl845).map_err(|e| e.to_string()),
        }
    }

    fn sample(&self) -> Result<Sample, String> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Gl845(panel) => panel.sample().map_err(|e| e.to_string()),
            Self::Sensors { handle, sensors, latched } => {
                let mut sample = Sample::Idle;
                if handle.reports_button_events() {
                    while let Some(press) = handle.next_button(Duration::ZERO) {
                        if let Some(key) = ScanButton::from_option_name(&press.option) {
                            sample = sample.with_event(key);
                        }
                    }
                } else {
                    for (key, desc) in sensors {
                        if let nv_sane::OptionValue::Bool(true) = handle.get_option(desc).map_err(|e| e.to_string())? {
                            sample = if sample != Sample::Idle {
                                Sample::Conflict
                            } else if *latched {
                                Sample::Event(*key)
                            } else {
                                Sample::Pulse(*key)
                            };
                        }
                    }
                }
                Ok(sample)
            }
        }
    }
}

pub(crate) struct Watch {
    config: ButtonWatch,
    input: Input,
    started: Instant,
    sequence: Sequence,
    notified: bool,
}

impl Watch {
    /// Reuse a claim on a settings change but discard any half-gesture.
    pub fn update(current: Option<Self>, session: &dyn ScannerBackend, next: Option<ButtonWatch>, tx: &Sender<ScanEvent>) -> Option<Self> {
        let config = next?;
        let generation = config.generation;
        let input = match current {
            Some(watch) if watch.config.device_name == config.device_name && watch.config.source == config.source => watch.input,
            other => {
                drop(other);
                match Input::open(session, &config) {
                    Ok(input) => input,
                    Err(e) => {
                        eprintln!("nv-acquire: cannot watch buttons on {}: {e}", config.device_name);
                        let _ = tx.send_blocking(ScanEvent::ButtonWatchStatus { generation, ready: false });
                        return None;
                    }
                }
            }
        };
        let sequence = Sequence::new(config.double_ms);
        Some(Self { config, input, started: Instant::now(), sequence, notified: false })
    }

    /// Moving out only the configuration closes the handle before acquisition.
    pub fn suspend(self) -> ButtonWatch {
        self.config
    }

    pub fn interval(&self) -> Duration {
        Duration::from_millis(match self.input {
            Input::Sensors { .. } => 50,
            #[cfg(target_os = "linux")]
            Input::Gl845(_) => 20,
        })
    }

    pub fn poll(&mut self, tx: &Sender<ScanEvent>) -> bool {
        let generation = self.config.generation;
        let sample = match self.input.sample() {
            Ok(sample) => sample,
            Err(e) => {
                eprintln!("nv-acquire: button watch stopped: {e}");
                let _ = tx.send_blocking(ScanEvent::ButtonWatchStatus { generation, ready: false });
                return false;
            }
        };
        if let Some((button, press)) = self.sequence.read(self.started.elapsed().as_millis() as u64, sample) {
            let _ = tx.send_blocking(ScanEvent::ButtonPressed { button, press, generation });
        }
        if !self.notified && self.sequence.gate.armed {
            self.notified = true;
            let _ = tx.send_blocking(ScanEvent::ButtonWatchStatus { generation, ready: true });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ButtonPress::*;
    use Sample::*;
    use ScanButton::*;

    fn armed(interval: u32) -> Sequence {
        let mut s = Sequence::new(interval);
        for at in [0, 20, 40, 60] {
            assert_eq!(s.read(at, Idle), None);
        }
        s
    }

    #[test]
    fn one_action_for_latched_sane_sensors() {
        for interval in [350, 500, 700, 900] {
            for button in [Scan, IntelliScan] {
                let mut s = armed(interval);
                assert_eq!(s.read(100, Pulse(button)), None);
                assert_eq!(s.read(150, Pulse(button)), None); // held sensor
                let end = 100 + u64::from(interval);
                assert_eq!(s.read(end - 1, Idle), None);
                assert_eq!(s.read(end, Idle), Some((button, Single)));
                assert_eq!(s.read(end + 1, Idle), None);

                let mut s = armed(interval);
                assert_eq!(s.read(100, Pulse(button)), None);
                assert_eq!(s.read(150, Idle), None);
                assert_eq!(s.read(end, Pulse(button)), Some((button, Double)));
                assert_eq!(s.read(end + 100, Pulse(button)), None);
                assert_eq!(s.read(end + 1000, Idle), None);
            }
        }
    }

    #[test]
    fn adjacent_read_and_clear_events_are_distinct_but_a_held_sensor_is_one_press() {
        let mut s = armed(500);
        assert_eq!(s.read(100, Event(IntelliScan)), None);
        assert_eq!(s.read(150, Event(IntelliScan)), Some((IntelliScan, Double)));
        let mut s = armed(500);
        for at in [100, 200, 300, 400, 500] {
            assert_eq!(s.read(at, Pulse(IntelliScan)), None);
        }
        assert_eq!(s.read(600, Idle), Some((IntelliScan, Single)));
    }

    #[test]
    fn a_portal_batch_must_be_unambiguous_and_armed() {
        let pair = Idle.with_event(IntelliScan).with_event(IntelliScan);
        assert_eq!(pair, Pair(IntelliScan));
        assert_eq!(Idle.with_event(IntelliScan).with_event(Scan), Conflict);
        assert_eq!(pair.with_event(IntelliScan), Conflict);
        assert_eq!(Sequence::new(500).read(0, pair), None);
        let mut s = armed(500);
        assert_eq!(s.read(100, pair), Some((IntelliScan, Double)));
        assert_eq!(s.read(150, pair), None);
        assert_eq!(s.read(800, Idle), None);
        let mut s = armed(500);
        assert_eq!(s.read(100, Event(Scan)), None);
        assert_eq!(s.read(150, pair), None);
        assert_eq!(s.read(800, Idle), None);
    }

    #[test]
    fn ignore_stale_mixed_and_simultaneous_events() {
        let mut s = Sequence::new(500);
        assert!(s.read(0, Pulse(Scan)).is_none());
        assert!(s.read(600, Idle).is_none());
        for other in [Pulse(IntelliScan), Conflict] {
            let mut s = armed(500);
            assert!(s.read(100, Pulse(Scan)).is_none());
            assert!(s.read(200, Idle).is_none());
            assert!(s.read(300, other).is_none());
            assert!(s.read(1200, Idle).is_none());
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn holding_a_key_is_one_press_timed_from_release() {
        let mut s = armed(500);
        for (now, sample) in [(100, Down(Scan)), (120, Idle), (200, Down(Scan)), (220, Down(Scan)), (1800, Down(Scan)), (1820, Idle), (1840, Idle), (2339, Idle)] {
            assert_eq!(s.read(now, sample), None);
        }
        assert_eq!(s.read(2340, Idle), Some((Scan, Single)));
        assert_eq!(s.read(3000, Idle), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn second_press_straddling_deadline_and_release_bounce() {
        let mut s = armed(500);
        for (at, sample) in [
            (100, Down(IntelliScan)),
            (120, Down(IntelliScan)),
            (140, Idle),
            (160, Idle),
            (650, Down(IntelliScan)),
            (670, Down(IntelliScan)),
            (690, Idle),
            (710, Down(IntelliScan)),
            (730, Idle),
        ] {
            assert_eq!(s.read(at, sample), None);
        }
        assert_eq!(s.read(750, Idle), Some((IntelliScan, Double)));
        assert_eq!(s.read(1300, Idle), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn never_convert_noise_or_a_stuck_key_into_a_scan() {
        let mut s = armed(500);
        for (at, sample) in [(100, Down(Scan)), (120, Idle), (700, Idle), (800, Down(Scan)), (820, Down(Scan)), (13_000, Idle), (13_020, Idle), (14_000, Idle)] {
            assert_eq!(s.read(at, sample), None);
        }
    }
}
