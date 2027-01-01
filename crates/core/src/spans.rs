//! Things by when they came: the parts of today, yesterday, then day by day.
use crate::date::{minutes, Date};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Before five.
    Night,
    Morning,
    Afternoon,
    Evening,
    Yesterday,
    Day(Date),
}

/// Both in seconds of local time.
pub fn part(at: i64, now: i64) -> Part {
    let (day, today) = (Date::of(at), Date::of(now));
    if day == today.add(-1) {
        return Part::Yesterday;
    }
    // A clock that was set back must not make a day of its own.
    if day.days() < today.days() {
        return Part::Day(day);
    }
    match minutes(at) / 60 {
        0..=4 => Part::Night,
        5..=11 => Part::Morning,
        12..=17 => Part::Afternoon,
        _ => Part::Evening,
    }
}

/// Everything in its part, in the order in which it is met.
pub fn gather<T>(all: &[T], at: impl Fn(&T) -> i64, now: i64) -> Vec<(Part, Vec<&T>)> {
    let mut v: Vec<(Part, Vec<&T>)> = vec![];
    for t in all {
        let p = part(at(t), now);
        match v.iter_mut().find(|x| x.0 == p) {
            Some(x) => x.1.push(t),
            None => v.push((p, vec![t])),
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn today_has_parts_and_other_days_do_not() {
        let d = Date::new(2026, 12, 31);
        let now = d.at(20 * 60);
        assert_eq!([4 * 60 + 59, 5 * 60, 12 * 60, 18 * 60].map(|m| part(d.at(m), now)), [Part::Night, Part::Morning, Part::Afternoon, Part::Evening]);
        assert_eq!(part(d.at(0) - 1, now), Part::Yesterday);
        assert_eq!(part(d.add(-2).at(700), now), Part::Day(d.add(-2)));
    }
    #[test]
    fn what_belongs_together_is_together() {
        let d = Date::new(2027, 1, 1);
        let all = [d.at(800), d.at(790), d.at(500), d.at(0) - 60, d.at(0) - 3600];
        let v = gather(&all, |t| *t, d.at(900));
        assert_eq!(v.iter().map(|x| (x.0, x.1.len())).collect::<Vec<_>>(), [(Part::Afternoon, 2), (Part::Morning, 1), (Part::Yesterday, 2)]);
    }
}
