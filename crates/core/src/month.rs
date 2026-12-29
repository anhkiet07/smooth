//! The month as a strip of weeks that can be pulled up and down. `pull` is how many weeks it hangs below its place.
use crate::date::Date;

/// Weeks on show, always as many, so that nothing jumps between a short month and a long one.
pub const WEEKS: usize = 6;

/// The first day of the week with the first of the month.
pub fn first(day: Date, monday: bool) -> Date {
    Date::new(day.y, day.m, 1).week_start(monday)
}
/// A day in the month that fills the view.
pub fn seen(day: Date, monday: bool, pull: f32) -> Date {
    // Whatever the first of a month is, the middle of the third week belongs to it.
    first(day, monday).add(17 - 7 * pull.round() as i64)
}
/// How far it hangs once it is about another month, without anything having moved.
pub fn turn(day: Date, to: Date, monday: bool, pull: f32) -> f32 {
    pull + ((first(to, monday).days() - first(day, monday).days()) / 7) as f32
}
/// Let go of: the same day of the month that is seen, and how far that still has to go.
pub fn land(day: Date, monday: bool, pull: f32) -> (Date, f32) {
    let s = seen(day, monday, pull);
    let to = day.add_months((s.y - day.y) * 12 + s.m as i32 - day.m as i32);
    (to, turn(day, to, monday, pull))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_rest_every_month_sees_itself() {
        let mut d = Date::new(2024, 1, 31);
        for _ in 0..60 {
            for monday in [true, false] {
                let s = seen(d, monday, 0.0);
                assert_eq!((s.y, s.m), (d.y, d.m));
                assert_eq!(land(d, monday, 0.4), (d, 0.4));
            }
            d = d.add_months(1);
        }
    }
    #[test]
    fn pulled_far_enough_it_is_another_month() {
        let d = Date::new(2026, 12, 29);
        // December starts on 30 November, January on 28 December: four weeks later.
        let (to, left) = land(d, true, -3.5);
        assert_eq!((to, left), (Date::new(2027, 1, 29), 0.5));
        assert_eq!(land(d, true, 3.0).0, Date::new(2026, 11, 29));
    }
    #[test]
    fn turning_moves_nothing() {
        let (a, b) = (Date::new(2026, 12, 29), Date::new(2027, 3, 1));
        let pull = turn(a, b, true, -1.25);
        // The row of a day, seen from either month.
        let row = |from: Date, pull: f32| (Date::new(2027, 1, 4).days() - first(from, true).days()) as f32 / 7.0 + pull;
        assert_eq!(row(a, -1.25), row(b, pull));
    }
}
