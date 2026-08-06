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
    fn handles_multiple_independent_entries() {
        let mut sched = Scheduler::new(vec![interrupt("09:00", "Standup"), interrupt("17:00", "Checkout")]);
        assert_eq!(sched.poll(datetime!(2026-08-06 09:00:00 UTC)), vec!["Standup"]);
        assert_eq!(sched.poll(datetime!(2026-08-06 17:00:00 UTC)), vec!["Checkout"]);
    }
}
