use time::{Date, OffsetDateTime, Time};

use crate::config::Interrupt;

/// Fires each configured interrupt when local time matches its `HH:MM`,
/// at most once per entry per calendar day (FR-2). Takes `now` as a
/// parameter rather than reading the clock itself, so it stays pure and
/// testable — the caller is responsible for polling on a timer with the
/// real local time.
pub struct Scheduler {
    interrupts: Vec<(Time, String)>,
    last_fired: Vec<Option<Date>>,
}

impl Scheduler {
    pub fn new(interrupts: Vec<Interrupt>) -> Self {
        let last_fired = vec![None; interrupts.len()];
        let interrupts = interrupts.into_iter().map(|i| (i.time, i.message)).collect();
        Scheduler { interrupts, last_fired }
    }

    /// Returns the messages of any interrupts whose scheduled time matches
    /// `now` and haven't already fired today.
    pub fn poll(&mut self, now: OffsetDateTime) -> Vec<&str> {
        let today = now.date();
        let now_time = now.time();
        let mut triggered = Vec::new();
        for (i, (time, message)) in self.interrupts.iter().enumerate() {
            let already_fired_today = self.last_fired[i] == Some(today);
            let matches = now_time.hour() == time.hour() && now_time.minute() == time.minute();
            if matches && !already_fired_today {
                self.last_fired[i] = Some(today);
                triggered.push(message.as_str());
            }
        }
        triggered
    }

    /// The interrupt that fires next after `now`: the earliest one still
    /// due today, otherwise the earliest one tomorrow.
    pub fn next_after(&self, now: OffsetDateTime) -> Option<(Time, &str)> {
        let today = now.date();
        let minute = (now.hour(), now.minute());
        let entries = || self.interrupts.iter().zip(&self.last_fired);
        entries()
            .filter(|((time, _), fired)| **fired != Some(today) && (time.hour(), time.minute()) >= minute)
            .map(|((time, message), _)| (*time, message.as_str()))
            .min_by_key(|(time, _)| *time)
            .or_else(|| entries().map(|((time, message), _)| (*time, message.as_str())).min_by_key(|(time, _)| *time))
    }

    /// Swaps in a reloaded config. Entries that didn't change keep their
    /// fired-today state, so reloading can't fire one twice in a day.
    pub fn replace(&mut self, interrupts: Vec<Interrupt>) {
        let last_fired = interrupts
            .iter()
            .map(|new| {
                self.interrupts
                    .iter()
                    .position(|(time, message)| *time == new.time && *message == new.message)
                    .and_then(|old| self.last_fired[old])
            })
            .collect();
        *self = Scheduler::new(interrupts);
        self.last_fired = last_fired;
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn interrupt(time: &str, message: &str) -> Interrupt {
        Interrupt {
            time: Time::parse(time, time::macros::format_description!("[hour repr:24]:[minute]")).unwrap(),
            message: message.to_string(),
        }
    }

    #[test]
    fn triggers_on_matching_minute() {
        let mut sched = Scheduler::new(vec![interrupt("12:30", "Lunch")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:30:00 UTC)), vec!["Lunch"]);
    }

    #[test]
    fn does_not_trigger_twice_same_day() {
        let mut sched = Scheduler::new(vec![interrupt("12:30", "Lunch")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:30:00 UTC)), vec!["Lunch"]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:30:30 UTC)), Vec::<&str>::new());
        assert_eq!(sched.poll(datetime!(2026-08-06 18:00:00 UTC)), Vec::<&str>::new());
    }

    #[test]
    fn triggers_again_next_day() {
        let mut sched = Scheduler::new(vec![interrupt("12:30", "Lunch")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:30:00 UTC)), vec!["Lunch"]);
        assert_eq!(sched.poll(datetime!(2026-08-07 12:30:00 UTC)), vec!["Lunch"]);
    }

    #[test]
    fn ignores_non_matching_time() {
        let mut sched = Scheduler::new(vec![interrupt("12:30", "Lunch")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:31:00 UTC)), Vec::<&str>::new());
    }

    #[test]
    fn next_is_earliest_still_due_today() {
        let mut sched = Scheduler::new(vec![interrupt("17:00", "Checkout"), interrupt("09:00", "Standup")]);
        assert_eq!(sched.next_after(datetime!(2026-08-06 08:00:00 UTC)).map(|n| n.1), Some("Standup"));
        assert_eq!(sched.next_after(datetime!(2026-08-06 10:00:00 UTC)).map(|n| n.1), Some("Checkout"));
        sched.poll(datetime!(2026-08-06 17:00:00 UTC));
        // Fired today: next is tomorrow's earliest.
        assert_eq!(sched.next_after(datetime!(2026-08-06 17:00:30 UTC)).map(|n| n.1), Some("Standup"));
        assert_eq!(Scheduler::new(vec![]).next_after(datetime!(2026-08-06 10:00:00 UTC)), None);
    }

    #[test]
    fn replace_keeps_fired_state_of_unchanged_entries() {
        let mut sched = Scheduler::new(vec![interrupt("12:30", "Lunch")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:30:00 UTC)), vec!["Lunch"]);
        sched.replace(vec![interrupt("12:30", "Lunch"), interrupt("12:30", "Stretch")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 12:30:30 UTC)), vec!["Stretch"]);
    }

    #[test]
    fn handles_multiple_independent_entries() {
        let mut sched = Scheduler::new(vec![interrupt("09:00", "Standup"), interrupt("17:00", "Checkout")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 09:00:00 UTC)), vec!["Standup"]);
        assert_eq!(sched.poll(datetime!(2026-08-06 17:00:00 UTC)), vec!["Checkout"]);
    }
}
