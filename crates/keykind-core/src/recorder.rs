//! Key record: the last few thousand key events, kept in memory to find glitches like a layer that stays active
//! without its modifier being held. The user saves it from the settings window when something went wrong.
//!
//! Keys that produce text are only recorded as "letter key", without which one. Modifiers and special keys are named,
//! so the record shows layer changes without revealing what was typed.

use std::collections::VecDeque;
use std::fmt::Write;

use crate::keys::{vk, ModKind, Scancode};

/// About 7 minutes of steady typing (two events per key)
pub const CAPACITY: usize = 4096;
/// Callbacks this slow are marked: Windows passes an event on without Keykind once the hook takes too long
pub const SLOW_TOOK_US: u32 = 50_000;
/// Events that waited this long before Keykind saw them are marked
pub const LATE_WAITED_MS: u32 = 100;

/// Modifiers the record shows, with their bit in [`KeyEntry::held`]
pub const SHOWN_MODIFIERS: [(ModKind, &str); 5] =
    [(ModKind::Shift, "Shift"), (ModKind::Ctrl, "Ctrl"), (ModKind::Alt, "Alt"), (ModKind::Mod3, "Mod3"), (ModKind::Mod4, "Mod4")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A modifier or special key, by virtual key and scancode
    Named { vk: u16, scan: Scancode },
    /// A key that types text: not recorded which one
    Letter,
}

/// What happened to the event
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Swallowed by Keykind (it sent its own output instead)
    Eaten,
    /// Passed on to Windows
    Passed,
    /// Passed on without Keykind looking at it: Keykind is paused, bypassed or blacklisted
    Off,
    /// Passed on without Keykind looking at it because its state was busy (the hook was re-entered)
    Missed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEntry {
    pub key: Key,
    pub down: bool,
    pub injected: bool,
    pub outcome: Outcome,
    /// Time between the event and Keykind's callback, in milliseconds
    pub waited_ms: u32,
    /// Time Keykind took to handle it, in microseconds
    pub took_us: u32,
    /// Modifiers Keykind believes held after the event, a bit per entry of [`SHOWN_MODIFIERS`]
    pub held: u8,
    /// Active layer after the event (1-based), 0 if unknown
    pub layer: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Key(KeyEntry),
    /// Something else that matters for the key state, e.g. "hook registered again"
    Note(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    at_ms: u64,
    event: Event,
}

#[derive(Debug, Default)]
pub struct Recorder {
    entries: VecDeque<Entry>,
}

impl Recorder {
    /// Adds an event; `at_ms` is the time since Keykind started. The oldest event goes once the record is full.
    pub fn record(&mut self, at_ms: u64, event: Event) {
        if self.entries.len() == CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry { at_ms, event });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The record as text. `header` comes first (date, version); `timeout` is Windows' LowLevelHooksTimeout in
    /// milliseconds if it's set.
    pub fn format(&self, header: &str, timeout: Option<u32>) -> String {
        let marked = self.entries.iter().filter(|e| matches!(&e.event, Event::Key(k) if is_marked(k))).count();
        let missed = self.entries.iter().filter(|e| matches!(&e.event, Event::Key(k) if k.outcome == Outcome::Missed)).count();
        let mut out = String::new();
        let _ = writeln!(out, "{header}");
        let _ = writeln!(out, "Letter keys appear as \"letter key\"; only modifiers and special keys are named.");
        let _ = writeln!(out, "Time: seconds since Keykind started. Waited: until Keykind saw the event. Took: Keykind's handling.");
        match timeout {
            Some(ms) => {
                let _ = writeln!(out, "Windows passes an event on without Keykind after {ms} ms (LowLevelHooksTimeout).");
            }
            None => {
                let _ = writeln!(out, "LowLevelHooksTimeout is not set (Windows default).");
            }
        }
        let _ = writeln!(out, "{} events, {marked} slow or late (marked !), {missed} missed by Keykind.", self.entries.len());
        let _ = writeln!(out);
        let _ = writeln!(out, "      time    key                     result  waited      took  held                     layer");
        for entry in &self.entries {
            let time = entry.at_ms as f64 / 1000.0;
            match &entry.event {
                Event::Note(note) => {
                    let _ = writeln!(out, "{time:10.3}  -- {note}");
                }
                Event::Key(key) => {
                    let name = match key.key {
                        Key::Letter => "letter key".to_string(),
                        Key::Named { vk: code, scan } => {
                            let extended = if scan.extended { "E0 " } else { "" };
                            format!("{} ({extended}{:02X})", vk::name(code).unwrap_or("?"), scan.code)
                        }
                    };
                    let direction = if key.down { "down" } else { "up  " };
                    let injected = if key.injected { "*" } else { " " };
                    let result = match key.outcome {
                        Outcome::Eaten => "eaten",
                        Outcome::Passed => "passed",
                        Outcome::Off => "off",
                        Outcome::Missed => "MISSED",
                    };
                    let held: Vec<&str> = SHOWN_MODIFIERS.iter().enumerate().filter(|(i, _)| key.held & (1 << i) != 0).map(|(_, (_, n))| *n).collect();
                    let layer = if key.layer == 0 { "-".to_string() } else { key.layer.to_string() };
                    let mark = if is_marked(key) { "!" } else { " " };
                    let _ = writeln!(
                        out,
                        "{time:10.3} {mark}{injected}{direction} {name:<22} {result:<6} {:>5} ms {:>6.2} ms  {:<24} {layer}",
                        key.waited_ms,
                        f64::from(key.took_us) / 1000.0,
                        held.join(" "),
                    );
                }
            }
        }
        out
    }
}

fn is_marked(key: &KeyEntry) -> bool {
    key.took_us >= SLOW_TOOK_US || key.waited_ms >= LATE_WAITED_MS || key.outcome == Outcome::Missed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, down: bool, outcome: Outcome, held: u8, layer: u8) -> Event {
        Event::Key(KeyEntry { key, down, injected: false, outcome, waited_ms: 1, took_us: 30, held, layer })
    }

    #[test]
    fn keeps_the_latest_events() {
        let mut recorder = Recorder::default();
        for i in 0..CAPACITY as u64 + 10 {
            recorder.record(i, Event::Note(format!("event {i}")));
        }
        assert_eq!(recorder.len(), CAPACITY);
        let text = recorder.format("", None);
        assert!(!text.contains("-- event 9\n") && text.contains(&format!("-- event {}\n", CAPACITY + 9)));
    }

    #[test]
    fn names_modifiers_but_not_letters() {
        let mod3 = 1 << 3;
        let mut recorder = Recorder::default();
        recorder.record(1000, key(Key::Named { vk: vk::CAPITAL, scan: Scancode::new(0x3A, false) }, true, Outcome::Eaten, mod3, 3));
        recorder.record(1100, key(Key::Letter, true, Outcome::Eaten, mod3, 3));
        recorder.record(1200, key(Key::Letter, false, Outcome::Missed, 0, 1));
        recorder.record(1300, Event::Note("hook registered again".into()));
        let text = recorder.format("Keykind key record", Some(300));
        assert!(text.starts_with("Keykind key record\n"), "{text}");
        assert!(text.contains("CAPITAL (3A)") && text.contains("letter key") && text.contains("Mod3"), "{text}");
        assert!(text.contains("after 300 ms") && text.contains("1 missed by Keykind"), "{text}");
        assert!(text.contains("     1.300  -- hook registered again"), "{text}");
        // The missed event is marked
        assert!(text.lines().any(|l| l.contains("MISSED") && l.contains('!')), "{text}");
    }

    #[test]
    fn marks_slow_and_late_events() {
        let mut recorder = Recorder::default();
        let slow = KeyEntry { key: Key::Letter, down: true, injected: false, outcome: Outcome::Eaten, waited_ms: 0, took_us: SLOW_TOOK_US, held: 0, layer: 1 };
        recorder.record(0, Event::Key(slow));
        recorder.record(1, Event::Key(KeyEntry { took_us: 10, waited_ms: LATE_WAITED_MS, ..slow }));
        recorder.record(2, Event::Key(KeyEntry { took_us: 10, ..slow }));
        let text = recorder.format("", None);
        assert!(text.contains("3 events, 2 slow or late"), "{text}");
    }
}
