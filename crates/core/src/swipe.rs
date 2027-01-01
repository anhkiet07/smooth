//! Two fingers on a touchpad: when they mean the next page. The steps go on for a while after the fingers have left.
use std::time::{Duration, Instant};

/// How far they have to go, where a notch of a wheel is 120.
const FAR: f32 = 60.0;
/// So long without a step, and it was another swipe.
const REST: Duration = Duration::from_millis(140);
/// No hand is quicker than that between two swipes.
const AGAIN: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Swipe {
    x: f32,
    y: f32,
    last: Option<Instant>,
    /// When it turned a page and which way, how fast it was at most and how slow it has become since.
    done: Option<(Instant, f32)>,
    most: f32,
    least: f32,
}
impl Swipe {
    /// Another step. Returns 1 for the page to the right, -1 for the one to the left, once for each swipe.
    pub fn feed(&mut self, x: f32, y: f32, now: Instant) -> Option<i32> {
        if self.last.is_none_or(|t| now - t > REST) {
            *self = Swipe::default();
        }
        self.last = Some(now);
        if let Some((since, way)) = self.done.filter(|_| x != 0.0) {
            let v = x.abs();
            // It only gets slower by itself. Faster again, or back, is a new one.
            let pushed = self.least < self.most * 0.5 && v > self.least * 2.0 + 10.0;
            let back = x * way < 0.0 && v > 8.0;
            if now - since > AGAIN && (pushed || back) {
                (self.x, self.y, self.done) = (0.0, 0.0, None);
            } else {
                self.least = if v > self.most { v } else { self.least.min(v) };
                self.most = self.most.max(v);
            }
        }
        if self.done.is_some() {
            return None;
        }
        (self.x, self.y) = (self.x + x, self.y + y);
        if self.x.abs() < FAR || self.x.abs() < self.y.abs() * 1.3 {
            return None;
        }
        (self.done, self.most, self.least) = (Some((now, self.x.signum())), x.abs(), x.abs());
        Some(self.x.signum() as i32)
    }
    /// Whether the fingers are on their way to the side, so that what they do up and down is not meant.
    pub fn sideways(&self, now: Instant) -> bool {
        self.last.is_some_and(|t| now - t <= REST) && (self.done.is_some() || self.x.abs() > 12.0 && self.x.abs() > self.y.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Steps 10 ms apart.
    fn run(s: &mut Swipe, from: Instant, steps: &[f32]) -> Vec<i32> {
        steps.iter().enumerate().filter_map(|(i, x)| s.feed(*x, 0.0, from + Duration::from_millis(10 * i as u64))).collect()
    }
    /// Quicker, then slower and slower, the way a touchpad does it.
    fn flick() -> Vec<f32> {
        let rise = [4.0, 12.0, 26.0, 44.0, 60.0];
        rise.into_iter().chain((0..60).map(|i| 58.0 * 0.92f32.powi(i))).collect()
    }
    #[test]
    fn one_swipe_is_one_page() {
        let (mut s, t) = (Swipe::default(), Instant::now());
        assert_eq!(run(&mut s, t, &flick()), [1]);
        let left: Vec<f32> = flick().iter().map(|x| -x).collect();
        assert_eq!(run(&mut s, t + Duration::from_secs(3), &left), [-1]);
    }
    #[test]
    fn a_new_one_need_not_wait_for_the_end_of_the_last() {
        let (mut s, t) = (Swipe::default(), Instant::now());
        let mut v = flick()[..40].to_vec();
        v.extend(flick());
        assert_eq!(run(&mut s, t, &v), [1, 1]);
        let mut v = flick()[..40].to_vec();
        v.extend(flick().iter().map(|x| -x));
        assert_eq!(run(&mut s, t + Duration::from_secs(5), &v), [1, -1]);
    }
    #[test]
    fn up_and_down_is_not_sideways() {
        let (mut s, t) = (Swipe::default(), Instant::now());
        for i in 0..50 {
            assert_eq!(s.feed(6.0, 14.0, t + Duration::from_millis(10 * i)), None);
        }
        assert!(!s.sideways(t + Duration::from_millis(495)));
        let t = t + Duration::from_secs(1);
        run(&mut s, t, &[20.0, 30.0, 30.0]);
        assert!(s.sideways(t + Duration::from_millis(30)) && !s.sideways(t + Duration::from_secs(1)));
    }
}
