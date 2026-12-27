//! Clean-room, std-only model of `flash.utils.Timer` and
//! `flash.events.TimerEvent` for later AVM2 integration.
//!
//! ## Integration notes (for `src/avm2.rs`)
//! * `TimerScheduler` is the host-facing hub. AVM2 native methods map
//!   to it as follows:
//!   - `new Timer(delay, repeatCount)` -> `create_timer` (validates
//!     delay: non-finite or negative raises RangeError #2066
//!     "The Timer delay specified is out of range.").
//!   - `Timer.start()` / `stop()` / `reset()` / `running` ->
//!     `start` / `stop` / `reset` / `Timer.running`. `reset()` zeroes
//!     `currentCount` AND stops, matching `Timer.as`.
//!   - `Timer.delay` setter -> `set_delay` (same #2066 validation;
//!     while running it reschedules the native timer with a fresh
//!     sequence number).
//!   - `Timer.repeatCount` setter -> `set_repeat_count` (stops the
//!     timer when `repeatCount != 0 && repeatCount <= currentCount`).
//!   - The `onUpdateClosure` tick -> `TimerScheduler::tick` /
//!     `tick_to`: `currentCount += 1`, dispatch `TimerEvent(TIMER)`,
//!     then if `repeatCount != 0 && currentCount >= repeatCount`
//!     clear the timer (`running == false` inside the
//!     `timerComplete` handler) and dispatch `TimerEvent(TIMER_COMPLETE)`.
//!   - The native timer queue -> the scheduler's `BTreeMap` keyed by
//!     `(tick_time, sequence)`: minimum native interval 10 ms
//!     (`MIN_INTERVAL`), timers are due when `tick_time < now`
//!     (strict), fire at most once per tick in creation (sequence)
//!     order, missed intervals are skipped, and a delay change
//!     re-sequences the timer.
//! * `TimerEvent` carries `event_type` (`"timer"` / `"timerComplete"`),
//!   `target` (timer id) and a `current_count` snapshot. Like the real
//!   `TimerEvent` it has no `bytesLoaded`/`bytesTotal` (those belong
//!   to `ProgressEvent`).
//! * Listeners receive a `TimerControl` handle so they can call
//!   `stop`/`reset`/`start`/`set_delay`/`set_repeat_count` reentrantly
//!   during dispatch, mirroring Flash semantics (e.g. `reset()` inside
//!   a `timer` listener prevents `timerComplete`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerError {
    /// #2066 (RangeError): the Timer delay is out of range.
    InvalidDelay,
    /// Host-specific: unknown timer id.
    UnknownTimer,
}

impl TimerError {
    pub fn error_id(&self) -> u32 {
        match self {
            TimerError::InvalidDelay => 2066,
            TimerError::UnknownTimer => 0,
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            TimerError::InvalidDelay => "The Timer delay specified is out of range.",
            TimerError::UnknownTimer => "Unknown timer.",
        }
    }
}

impl fmt::Display for TimerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = self.error_id();
        if id == 0 {
            write!(f, "{}", self.message())
        } else {
            write!(f, "Error #{}: {}", id, self.message())
        }
    }
}

impl std::error::Error for TimerError {}

// ---------------------------------------------------------------------------
// TimerEvent
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerEventType {
    Timer,
    TimerComplete,
}

impl TimerEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            TimerEventType::Timer => "timer",
            TimerEventType::TimerComplete => "timerComplete",
        }
    }
}

/// `flash.events.TimerEvent`. Like the real event it carries no
/// `bytesLoaded`/`bytesTotal`; `current_count` is a model snapshot of
/// the timer's `currentCount` at dispatch time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimerEvent {
    pub event_type: TimerEventType,
    pub target: u64,
    pub current_count: u32,
}

impl TimerEvent {
    pub fn new(event_type: TimerEventType, target: u64, current_count: u32) -> TimerEvent {
        TimerEvent {
            event_type,
            target,
            current_count,
        }
    }

    pub fn type_str(&self) -> &'static str {
        self.event_type.as_str()
    }
}

// ---------------------------------------------------------------------------
// Timer (flash.utils.Timer object state)
// ---------------------------------------------------------------------------

/// A listener callback. Receives a `TimerControl` handle for
/// reentrant timer operations plus the event being dispatched.
pub type TimerListener = Box<dyn FnMut(&mut TimerControl, &TimerEvent)>;

/// The `flash.utils.Timer` object state.
pub struct Timer {
    pub id: u64,
    /// Milliseconds between events (validated finite and >= 0).
    pub delay: f64,
    /// 0 means repeat indefinitely.
    pub repeat_count: i32,
    pub current_count: u32,
    /// True while registered with the scheduler's native queue.
    pub running: bool,
    /// Dispatched events, in order (bookkeeping for tests/host).
    pub event_log: Vec<TimerEvent>,
    timer_listeners: Vec<TimerListener>,
    complete_listeners: Vec<TimerListener>,
}

impl Timer {
    fn new(id: u64, delay: f64, repeat_count: i32) -> Timer {
        Timer {
            id,
            delay,
            repeat_count,
            current_count: 0,
            running: false,
            event_log: Vec::new(),
            timer_listeners: Vec::new(),
            complete_listeners: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListenerKind {
    Timer,
    Complete,
}

// ---------------------------------------------------------------------------
// Scheduler (native timer queue)
// ---------------------------------------------------------------------------

/// Minimum native timer interval in milliseconds (Ruffle
/// `Timers::MIN_INTERVAL`). AVM2-level delay validation allows any
/// finite `>= 0` value; the native queue clamps to this minimum.
pub const MIN_INTERVAL_MS: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TimerKey {
    tick_time: u64,
    sequence: u64,
}

#[derive(Clone, Copy, Debug)]
struct NativeTimer {
    timer_id: u64,
    interval_ms: u64,
}

/// Reentrant control handle passed to listeners. Operations map
/// directly to the AVM2 native methods (`stop`, `start`, `reset`,
/// the `delay`/`repeatCount` setters).
pub struct TimerControl<'a> {
    scheduler: &'a mut TimerScheduler,
    timer: &'a mut Timer,
    timer_id: u64,
}

impl<'a> TimerControl<'a> {
    pub fn running(&self) -> bool {
        self.timer.running
    }

    pub fn current_count(&self) -> u32 {
        self.timer.current_count
    }

    pub fn delay(&self) -> f64 {
        self.timer.delay
    }

    pub fn repeat_count(&self) -> i32 {
        self.timer.repeat_count
    }

    /// `Timer.stop()`.
    pub fn stop(&mut self) {
        self.scheduler.stop_native(self.timer_id, self.timer);
    }

    /// `Timer.start()`.
    pub fn start(&mut self) {
        self.scheduler.start_native(self.timer_id, self.timer);
    }

    /// `Timer.reset()`: zero `currentCount` and stop.
    pub fn reset(&mut self) {
        self.timer.current_count = 0;
        self.stop();
    }

    /// `Timer.delay` setter. Invalid values raise #2066; while
    /// running the native timer is rescheduled.
    pub fn set_delay(&mut self, delay: f64) -> Result<(), TimerError> {
        if !delay.is_finite() || delay < 0.0 {
            return Err(TimerError::InvalidDelay);
        }
        self.timer.delay = delay;
        if self.timer.running {
            self.scheduler.reschedule_native(self.timer_id, self.timer);
        }
        Ok(())
    }

    /// `Timer.repeatCount` setter: stops when the new count is
    /// nonzero and already reached.
    pub fn set_repeat_count(&mut self, value: i32) {
        self.timer.repeat_count = value;
        if value != 0 && value <= self.timer.current_count as i32 {
            self.stop();
        }
    }

    pub fn add_timer_listener(&mut self, listener: TimerListener) {
        self.timer.timer_listeners.push(listener);
    }

    pub fn add_complete_listener(&mut self, listener: TimerListener) {
        self.timer.complete_listeners.push(listener);
    }

    pub fn event_log(&self) -> &[TimerEvent] {
        &self.timer.event_log
    }
}

/// Deterministic timer scheduler. Ticked with a millisecond delta
/// (`tick`) or an absolute timestamp (`tick_to`); produces the due
/// `TimerEvent`s.
pub struct TimerScheduler {
    current_time_ms: u64,
    next_sequence: u64,
    next_timer_id: u64,
    /// Active native timers keyed by (tick_time, sequence).
    native: BTreeMap<TimerKey, NativeTimer>,
    /// All timer objects by id.
    timers: HashMap<u64, Timer>,
}

impl Default for TimerScheduler {
    fn default() -> Self {
        TimerScheduler::new()
    }
}

impl TimerScheduler {
    pub fn new() -> TimerScheduler {
        TimerScheduler {
            current_time_ms: 0,
            next_sequence: 0,
            next_timer_id: 0,
            native: BTreeMap::new(),
            timers: HashMap::new(),
        }
    }

    pub fn current_time_ms(&self) -> u64 {
        self.current_time_ms
    }

    fn next_sequence(&mut self) -> u64 {
        self.next_sequence += 1;
        self.next_sequence
    }

    /// `new Timer(delay, repeatCount)`. Non-finite or negative delay
    /// raises RangeError #2066.
    pub fn create_timer(&mut self, delay: f64, repeat_count: i32) -> Result<u64, TimerError> {
        if !delay.is_finite() || delay < 0.0 {
            return Err(TimerError::InvalidDelay);
        }
        self.next_timer_id += 1;
        let id = self.next_timer_id;
        self.timers
            .insert(id, Timer::new(id, delay, repeat_count));
        Ok(id)
    }

    pub fn timer(&self, id: u64) -> Option<&Timer> {
        self.timers.get(&id)
    }

    pub fn timer_mut(&mut self, id: u64) -> Option<&mut Timer> {
        self.timers.get_mut(&id)
    }

    pub fn active_count(&self) -> usize {
        self.native.len()
    }

    /// Estimated milliseconds until the next timer tick.
    pub fn next_tick_in_ms(&self) -> Option<u64> {
        self.native
            .keys()
            .next()
            .map(|key| key.tick_time.saturating_sub(self.current_time_ms))
    }

    // -- native queue operations ------------------------------------------------

    fn native_interval(delay: f64) -> u64 {
        // `delay as i32` truncates toward zero (Ruffle start());
        // the native queue clamps to MIN_INTERVAL_MS.
        (delay as i32).max(MIN_INTERVAL_MS as i32) as u64
    }

    fn start_native(&mut self, timer_id: u64, timer: &mut Timer) {
        if timer.running {
            return;
        }
        let interval = Self::native_interval(timer.delay);
        let sequence = self.next_sequence();
        let key = TimerKey {
            tick_time: self.current_time_ms + interval,
            sequence,
        };
        self.native
            .insert(key, NativeTimer { timer_id, interval_ms: interval });
        timer.running = true;
    }

    fn stop_native(&mut self, timer_id: u64, timer: &mut Timer) {
        let keys: Vec<TimerKey> = self
            .native
            .iter()
            .filter(|(_, native)| native.timer_id == timer_id)
            .map(|(key, _)| *key)
            .collect();
        for key in keys {
            self.native.remove(&key);
        }
        timer.running = false;
    }

    /// `set_delay` native behavior: remove, reschedule from now with
    /// a fresh sequence number (ordered as if re-created).
    fn reschedule_native(&mut self, timer_id: u64, timer: &mut Timer) {
        let keys: Vec<TimerKey> = self
            .native
            .iter()
            .filter(|(_, native)| native.timer_id == timer_id)
            .map(|(key, _)| *key)
            .collect();
        for key in keys {
            self.native.remove(&key);
        }
        let interval = Self::native_interval(timer.delay);
        let sequence = self.next_sequence();
        let key = TimerKey {
            tick_time: self.current_time_ms + interval,
            sequence,
        };
        self.native
            .insert(key, NativeTimer { timer_id, interval_ms: interval });
        timer.running = true;
    }

    // -- AVM2-facing methods ------------------------------------------------------

    pub fn start(&mut self, id: u64) -> Result<(), TimerError> {
        let mut timer = self.timers.remove(&id).ok_or(TimerError::UnknownTimer)?;
        self.start_native(id, &mut timer);
        self.timers.insert(id, timer);
        Ok(())
    }

    pub fn stop(&mut self, id: u64) -> Result<(), TimerError> {
        let mut timer = self.timers.remove(&id).ok_or(TimerError::UnknownTimer)?;
        self.stop_native(id, &mut timer);
        self.timers.insert(id, timer);
        Ok(())
    }

    /// `Timer.reset()`: zero `currentCount` and stop.
    pub fn reset(&mut self, id: u64) -> Result<(), TimerError> {
        let mut timer = self.timers.remove(&id).ok_or(TimerError::UnknownTimer)?;
        timer.current_count = 0;
        self.stop_native(id, &mut timer);
        self.timers.insert(id, timer);
        Ok(())
    }

    pub fn set_delay(&mut self, id: u64, delay: f64) -> Result<(), TimerError> {
        if !delay.is_finite() || delay < 0.0 {
            return Err(TimerError::InvalidDelay);
        }
        let mut timer = self.timers.remove(&id).ok_or(TimerError::UnknownTimer)?;
        timer.delay = delay;
        if timer.running {
            self.reschedule_native(id, &mut timer);
        }
        self.timers.insert(id, timer);
        Ok(())
    }

    pub fn set_repeat_count(&mut self, id: u64, value: i32) -> Result<(), TimerError> {
        let mut timer = self.timers.remove(&id).ok_or(TimerError::UnknownTimer)?;
        timer.repeat_count = value;
        if value != 0 && value <= timer.current_count as i32 {
            self.stop_native(id, &mut timer);
        }
        self.timers.insert(id, timer);
        Ok(())
    }

    pub fn add_timer_listener(&mut self, id: u64, listener: TimerListener) -> Result<(), TimerError> {
        let timer = self.timers.get_mut(&id).ok_or(TimerError::UnknownTimer)?;
        timer.timer_listeners.push(listener);
        Ok(())
    }

    pub fn add_complete_listener(
        &mut self,
        id: u64,
        listener: TimerListener,
    ) -> Result<(), TimerError> {
        let timer = self.timers.get_mut(&id).ok_or(TimerError::UnknownTimer)?;
        timer.complete_listeners.push(listener);
        Ok(())
    }

    // -- ticking -------------------------------------------------------------------

    /// Advance the clock by `dt_ms` and fire all due timers.
    pub fn tick(&mut self, dt_ms: u64) -> Vec<TimerEvent> {
        self.current_time_ms += dt_ms;
        self.run_due()
    }

    /// Advance the clock to an absolute millisecond timestamp and
    /// fire all due timers.
    pub fn tick_to(&mut self, now_ms: u64) -> Vec<TimerEvent> {
        self.current_time_ms = now_ms;
        self.run_due()
    }

    fn dispatch(
        &mut self,
        timer: &mut Timer,
        event: &TimerEvent,
        kind: ListenerKind,
    ) {
        let mut listeners = match kind {
            ListenerKind::Timer => std::mem::take(&mut timer.timer_listeners),
            ListenerKind::Complete => std::mem::take(&mut timer.complete_listeners),
        };
        let timer_id = timer.id;
        for listener in &mut listeners {
            let mut control = TimerControl {
                scheduler: self,
                timer,
                timer_id,
            };
            listener(&mut control, event);
        }
        // Keep listeners added during dispatch for future events.
        let mut restored = listeners;
        match kind {
            ListenerKind::Timer => restored.append(&mut timer.timer_listeners),
            ListenerKind::Complete => restored.append(&mut timer.complete_listeners),
        }
        match kind {
            ListenerKind::Timer => timer.timer_listeners = restored,
            ListenerKind::Complete => timer.complete_listeners = restored,
        }
    }

    fn run_due(&mut self) -> Vec<TimerEvent> {
        let mut events = Vec::new();
        let current = self.current_time_ms;
        // Due: tick_time strictly before now, fired in creation
        // (sequence) order, each at most once per tick.
        let mut due: Vec<TimerKey> = self
            .native
            .range(..TimerKey {
                tick_time: current,
                sequence: 0,
            })
            .map(|(key, _)| *key)
            .collect();
        due.sort_by_key(|key| key.sequence);
        for key in due {
            let Some(native) = self.native.get(&key).copied() else {
                continue;
            };
            let timer_id = native.timer_id;
            let Some(mut timer) = self.timers.remove(&timer_id) else {
                self.native.remove(&key);
                continue;
            };
            // An earlier callback may have removed this timer.
            if !self.native.contains_key(&key) {
                self.timers.insert(timer_id, timer);
                continue;
            }
            // onUpdateClosure: currentCount += 1, dispatch TIMER.
            timer.current_count += 1;
            let event = TimerEvent::new(TimerEventType::Timer, timer_id, timer.current_count);
            timer.event_log.push(event.clone());
            events.push(event.clone());
            self.dispatch(&mut timer, &event, ListenerKind::Timer);
            let mut cancel = false;
            // Complete check happens after listeners, so a listener's
            // reset()/repeatCount change affects it.
            if timer.repeat_count != 0 && timer.current_count >= timer.repeat_count as u32 {
                // clearTimer: running is false inside the complete
                // handler; queue removal happens via `cancel` below.
                timer.running = false;
                let complete =
                    TimerEvent::new(TimerEventType::TimerComplete, timer_id, timer.current_count);
                timer.event_log.push(complete.clone());
                events.push(complete.clone());
                self.dispatch(&mut timer, &complete, ListenerKind::Complete);
                cancel = true;
            }
            self.timers.insert(timer_id, timer);
            if cancel {
                // Remove the registration that fired, unless a
                // complete listener restarted the timer (new key).
                if self.native.get(&key).map(|n| n.timer_id) == Some(timer_id) {
                    self.native.remove(&key);
                }
            } else {
                match self
                    .native
                    .iter()
                    .find(|(_, native)| native.timer_id == timer_id)
                    .map(|(key, _)| *key)
                {
                    // Stopped during listeners: stays stopped.
                    None => {}
                    // Delay unchanged: reschedule, keeping the
                    // sequence; skip missed intervals like Flash.
                    Some(current_key) if current_key == key => {
                        let interval = self
                            .native
                            .get(&key)
                            .map(|native| native.interval_ms)
                            .unwrap_or(MIN_INTERVAL_MS);
                        let next = key.tick_time + interval;
                        let tick_time = if next < self.current_time_ms {
                            self.current_time_ms + interval
                        } else {
                            next
                        };
                        self.native.remove(&key);
                        self.native.insert(
                            TimerKey {
                                tick_time,
                                sequence: key.sequence,
                            },
                            NativeTimer {
                                timer_id,
                                interval_ms: interval,
                            },
                        );
                    }
                    // Delay changed during listeners: set_delay already
                    // rescheduled with a fresh sequence.
                    Some(_) => {}
                }
            }
        }
        events
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn types(events: &[TimerEvent]) -> Vec<&'static str> {
        events.iter().map(|e| e.type_str()).collect()
    }

    // -- construction and validation ---------------------------------------------

    #[test]
    fn create_validates_delay() {
        let mut scheduler = TimerScheduler::new();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, -0.5] {
            let err = scheduler.create_timer(bad, 0).unwrap_err();
            assert_eq!(err, TimerError::InvalidDelay);
            assert_eq!(err.error_id(), 2066);
            assert_eq!(err.message(), "The Timer delay specified is out of range.");
            assert_eq!(
                err.to_string(),
                "Error #2066: The Timer delay specified is out of range."
            );
        }
        assert!(scheduler.create_timer(0.0, 0).is_ok());
        assert!(scheduler.create_timer(4.9, 0).is_ok());
        let id = scheduler.create_timer(100.0, 3).unwrap();
        let timer = scheduler.timer(id).unwrap();
        assert_eq!(timer.delay, 100.0);
        assert_eq!(timer.repeat_count, 3);
        assert_eq!(timer.current_count, 0);
        assert!(!timer.running);
    }

    #[test]
    fn unknown_timer_errors() {
        let mut scheduler = TimerScheduler::new();
        assert_eq!(scheduler.start(999), Err(TimerError::UnknownTimer));
        assert_eq!(scheduler.stop(999), Err(TimerError::UnknownTimer));
        assert_eq!(scheduler.reset(999), Err(TimerError::UnknownTimer));
        assert_eq!(scheduler.set_delay(999, 10.0), Err(TimerError::UnknownTimer));
        assert_eq!(scheduler.set_repeat_count(999, 1), Err(TimerError::UnknownTimer));
        assert!(scheduler
            .add_timer_listener(999, Box::new(|_, _| {}))
            .is_err());
        assert_eq!(TimerError::UnknownTimer.error_id(), 0);
    }

    // -- start / stop / reset -------------------------------------------------------

    #[test]
    fn start_stop_running() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(100.0, 0).unwrap();
        assert!(!scheduler.timer(id).unwrap().running);
        scheduler.start(id).unwrap();
        assert!(scheduler.timer(id).unwrap().running);
        assert_eq!(scheduler.active_count(), 1);
        // Starting while running is a no-op.
        scheduler.start(id).unwrap();
        assert_eq!(scheduler.active_count(), 1);
        scheduler.stop(id).unwrap();
        assert!(!scheduler.timer(id).unwrap().running);
        assert_eq!(scheduler.active_count(), 0);
        scheduler.stop(id).unwrap();
    }

    #[test]
    fn reset_zeroes_count_and_stops() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        assert_eq!(scheduler.timer(id).unwrap().current_count, 1);
        scheduler.reset(id).unwrap();
        let timer = scheduler.timer(id).unwrap();
        assert_eq!(timer.current_count, 0);
        assert!(!timer.running);
        assert_eq!(scheduler.active_count(), 0);
    }

    #[test]
    fn stop_then_start_continues_count() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 3).unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        assert_eq!(scheduler.timer(id).unwrap().current_count, 1);
        scheduler.stop(id).unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        // The count continues from 1; start does not reset it.
        assert_eq!(scheduler.timer(id).unwrap().current_count, 2);
    }

    // -- repeatCount behavior ---------------------------------------------------------

    #[test]
    fn repeat_count_completes() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 2).unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(events[0].current_count, 1);
        assert!(scheduler.timer(id).unwrap().running);
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer", "timerComplete"]);
        assert_eq!(events[0].current_count, 2);
        assert_eq!(events[1].current_count, 2);
        let timer = scheduler.timer(id).unwrap();
        assert!(!timer.running);
        assert_eq!(timer.current_count, 2);
        assert_eq!(scheduler.active_count(), 0);
    }

    #[test]
    fn repeat_zero_repeats_indefinitely() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler.start(id).unwrap();
        for expected in 1..=3 {
            let events = scheduler.tick(16);
            assert_eq!(types(&events), vec!["timer"]);
            assert_eq!(events[0].current_count, expected);
            assert!(scheduler.timer(id).unwrap().running);
        }
        assert!(!scheduler
            .timer(id)
            .unwrap()
            .event_log
            .iter()
            .any(|e| e.event_type == TimerEventType::TimerComplete));
    }

    #[test]
    fn start_after_complete_ticks_once_then_stops() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 2).unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        scheduler.tick(16);
        assert!(!scheduler.timer(id).unwrap().running);
        // start() does not check currentCount vs repeatCount: it
        // ticks exactly once more, then stops.
        scheduler.start(id).unwrap();
        assert!(scheduler.timer(id).unwrap().running);
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer", "timerComplete"]);
        assert_eq!(events[0].current_count, 3);
        assert!(!scheduler.timer(id).unwrap().running);
    }

    #[test]
    fn repeat_count_setter_stops_when_reached() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 5).unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        assert_eq!(scheduler.timer(id).unwrap().current_count, 1);
        scheduler.set_repeat_count(id, 1).unwrap();
        assert!(!scheduler.timer(id).unwrap().running);
        assert_eq!(scheduler.active_count(), 0);
        // Raising the count does not stop.
        let id2 = scheduler.create_timer(10.0, 5).unwrap();
        scheduler.start(id2).unwrap();
        scheduler.tick(16);
        scheduler.set_repeat_count(id2, 10).unwrap();
        assert!(scheduler.timer(id2).unwrap().running);
    }

    // -- delay handling ----------------------------------------------------------------

    #[test]
    fn set_delay_validation() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(100.0, 0).unwrap();
        assert_eq!(scheduler.set_delay(id, f64::NAN), Err(TimerError::InvalidDelay));
        assert_eq!(scheduler.set_delay(id, -1.0), Err(TimerError::InvalidDelay));
        scheduler.set_delay(id, 50.0).unwrap();
        assert_eq!(scheduler.timer(id).unwrap().delay, 50.0);
        // Control-level validation inside listeners.
        let control_err = Rc::new(RefCell::new(None));
        let control_err_clone = control_err.clone();
        scheduler
            .add_timer_listener(
                id,
                Box::new(move |control, _event| {
                    *control_err_clone.borrow_mut() =
                        Some(control.set_delay(f64::NAN).unwrap_err());
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(200);
        assert_eq!(*control_err.borrow(), Some(TimerError::InvalidDelay));
    }

    #[test]
    fn delay_change_while_running_reschedules() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(100.0, 0).unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(50);
        assert!(events.is_empty());
        scheduler.set_delay(id, 10.0).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(scheduler.current_time_ms(), 66);
    }

    #[test]
    fn min_interval_clamp_and_strict_due() {
        let mut scheduler = TimerScheduler::new();
        // delay 1 is clamped to the 10 ms native minimum.
        let id = scheduler.create_timer(1.0, 0).unwrap();
        scheduler.start(id).unwrap();
        // Due requires tick_time strictly before now: 10 < 10 is false.
        let events = scheduler.tick(10);
        assert!(events.is_empty());
        let events = scheduler.tick(1);
        assert_eq!(types(&events), vec!["timer"]);
    }

    #[test]
    fn delay_truncates_toward_zero() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(100.9, 0).unwrap();
        scheduler.start(id).unwrap();
        // Native interval is 100 ms (100.9 truncated).
        let events = scheduler.tick(100);
        assert!(events.is_empty());
        let events = scheduler.tick(1);
        assert_eq!(types(&events), vec!["timer"]);
    }

    #[test]
    fn set_delay_inside_listener_reschedules() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler
            .add_timer_listener(
                id,
                Box::new(|control, _event| {
                    if control.current_count() == 1 {
                        control.set_delay(1000.0).unwrap();
                    }
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(scheduler.timer(id).unwrap().delay, 1000.0);
        // Rescheduled 1000 ms from the change (t=16 -> 1016).
        assert!(scheduler.tick(100).is_empty());
        let events = scheduler.tick(1000);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(events[0].current_count, 2);
    }

    // -- ticking -------------------------------------------------------------------------

    #[test]
    fn missed_ticks_are_skipped() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(100);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(events[0].current_count, 1);
        // Rescheduled to now + interval (110), not 20.
        assert!(scheduler.tick(5).is_empty());
        let events = scheduler.tick(6);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(events[0].current_count, 2);
    }

    #[test]
    fn timers_fire_in_creation_order() {
        let mut scheduler = TimerScheduler::new();
        let a = scheduler.create_timer(10.0, 0).unwrap();
        let b = scheduler.create_timer(10.0, 0).unwrap();
        scheduler.start(a).unwrap();
        scheduler.start(b).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].target, a);
        assert_eq!(events[1].target, b);
    }

    #[test]
    fn multiple_timers_independent() {
        let mut scheduler = TimerScheduler::new();
        let a = scheduler.create_timer(10.0, 0).unwrap();
        let b = scheduler.create_timer(25.0, 0).unwrap();
        scheduler.start(a).unwrap();
        scheduler.start(b).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].target, a);
        let events = scheduler.tick(16);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].target, a);
        assert_eq!(events[0].current_count, 2);
        assert_eq!(events[1].target, b);
        assert_eq!(events[1].current_count, 1);
    }

    #[test]
    fn tick_to_absolute_time() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(50.0, 0).unwrap();
        scheduler.start(id).unwrap();
        assert!(scheduler.tick_to(40).is_empty());
        let events = scheduler.tick_to(60);
        assert_eq!(types(&events), vec!["timer"]);
        assert_eq!(scheduler.current_time_ms(), 60);
    }

    #[test]
    fn next_tick_estimate() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(100.0, 0).unwrap();
        scheduler.start(id).unwrap();
        assert_eq!(scheduler.next_tick_in_ms(), Some(100));
        scheduler.tick(30);
        assert_eq!(scheduler.next_tick_in_ms(), Some(70));
        scheduler.tick(50);
        assert_eq!(scheduler.next_tick_in_ms(), Some(20));
        scheduler.tick(30);
        // Fired at 110; rescheduled to 200.
        assert_eq!(scheduler.next_tick_in_ms(), Some(90));
    }

    #[test]
    fn tick_returns_and_logs_events() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler.start(id).unwrap();
        let mut returned = Vec::new();
        for _ in 0..3 {
            returned.extend(scheduler.tick(16));
        }
        assert_eq!(returned, scheduler.timer(id).unwrap().event_log);
        assert_eq!(returned.len(), 3);
    }

    #[test]
    fn event_type_strings_and_target() {
        let event = TimerEvent::new(TimerEventType::Timer, 7, 3);
        assert_eq!(event.type_str(), "timer");
        assert_eq!(event.target, 7);
        assert_eq!(event.current_count, 3);
        let event = TimerEvent::new(TimerEventType::TimerComplete, 7, 3);
        assert_eq!(event.type_str(), "timerComplete");
        assert_eq!(TimerEventType::Timer.as_str(), "timer");
        assert_eq!(TimerEventType::TimerComplete.as_str(), "timerComplete");
    }

    // -- reentrancy -------------------------------------------------------------------------

    #[test]
    fn stop_inside_listener_prevents_future_ticks() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler
            .add_timer_listener(
                id,
                Box::new(|control, _event| {
                    control.stop();
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer"]);
        assert!(!scheduler.timer(id).unwrap().running);
        assert_eq!(scheduler.active_count(), 0);
        assert!(scheduler.tick(16).is_empty());
    }

    #[test]
    fn stop_inside_listener_still_completes_when_reached() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 1).unwrap();
        scheduler
            .add_timer_listener(
                id,
                Box::new(|control, _event| {
                    control.stop();
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        // The complete check runs after listeners, so stopping in the
        // timer listener does not suppress timerComplete.
        assert_eq!(types(&events), vec!["timer", "timerComplete"]);
        assert!(!scheduler.timer(id).unwrap().running);
    }

    #[test]
    fn reset_inside_listener_prevents_complete() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 1).unwrap();
        scheduler
            .add_timer_listener(
                id,
                Box::new(|control, _event| {
                    control.reset();
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer"]);
        let timer = scheduler.timer(id).unwrap();
        assert_eq!(timer.current_count, 0);
        assert!(!timer.running);
    }

    #[test]
    fn set_repeat_count_inside_listener_completes() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        scheduler
            .add_timer_listener(
                id,
                Box::new(|control, _event| {
                    control.set_repeat_count(1);
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer", "timerComplete"]);
        assert!(!scheduler.timer(id).unwrap().running);
    }

    #[test]
    fn start_inside_complete_listener_restarts() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 1).unwrap();
        scheduler
            .add_complete_listener(
                id,
                Box::new(|control, _event| {
                    control.start();
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer", "timerComplete"]);
        // The complete listener restarted the timer.
        assert!(scheduler.timer(id).unwrap().running);
        assert_eq!(scheduler.active_count(), 1);
        let events = scheduler.tick(16);
        assert_eq!(types(&events), vec!["timer", "timerComplete"]);
        assert_eq!(events[0].current_count, 2);
        assert!(scheduler.timer(id).unwrap().running);
    }

    #[test]
    fn running_is_false_in_complete_handler() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 1).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let seen_clone = seen.clone();
        scheduler
            .add_complete_listener(
                id,
                Box::new(move |control, _event| {
                    seen_clone.borrow_mut().push(control.running());
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        assert_eq!(seen.borrow().as_slice(), &[false]);
    }

    #[test]
    fn listeners_added_during_dispatch_wait_for_next_tick() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 0).unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        let log1 = log.clone();
        scheduler
            .add_timer_listener(
                id,
                Box::new(move |control, _event| {
                    log1.borrow_mut().push("L1");
                    if control.current_count() == 1 {
                        let log2 = log1.clone();
                        control.add_timer_listener(Box::new(move |_control, _event| {
                            log2.borrow_mut().push("L2");
                        }));
                    }
                }),
            )
            .unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        assert_eq!(log.borrow().as_slice(), &["L1"]);
        scheduler.tick(16);
        assert_eq!(log.borrow().as_slice(), &["L1", "L1", "L2"]);
    }

    #[test]
    fn delay_zero_clamps_to_min_interval() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(0.0, 0).unwrap();
        scheduler.start(id).unwrap();
        // Native interval is clamped to 10 ms; due is strict.
        assert!(scheduler.tick(10).is_empty());
        let events = scheduler.tick(1);
        assert_eq!(types(&events), vec!["timer"]);
    }

    #[test]
    fn complete_event_log_order() {
        let mut scheduler = TimerScheduler::new();
        let id = scheduler.create_timer(10.0, 1).unwrap();
        scheduler.start(id).unwrap();
        scheduler.tick(16);
        let log = &scheduler.timer(id).unwrap().event_log;
        assert_eq!(types(log), vec!["timer", "timerComplete"]);
        assert_eq!(log[0].current_count, 1);
        assert_eq!(log[1].current_count, 1);
    }

    #[test]
    fn current_time_advances_with_dt() {
        let mut scheduler = TimerScheduler::new();
        assert_eq!(scheduler.current_time_ms(), 0);
        scheduler.tick(5);
        scheduler.tick(5);
        scheduler.tick(5);
        assert_eq!(scheduler.current_time_ms(), 15);
    }

    #[test]
    fn active_count_tracks_registrations() {
        let mut scheduler = TimerScheduler::new();
        let a = scheduler.create_timer(10.0, 0).unwrap();
        let b = scheduler.create_timer(10.0, 0).unwrap();
        scheduler.start(a).unwrap();
        scheduler.start(b).unwrap();
        assert_eq!(scheduler.active_count(), 2);
        scheduler.stop(a).unwrap();
        assert_eq!(scheduler.active_count(), 1);
        scheduler.stop(b).unwrap();
        assert_eq!(scheduler.active_count(), 0);
    }
}
