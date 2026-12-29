//! How the rim of a thick piece of glass bends what is behind it, cut into rings that each move the picture as a whole.

/// How wide the bent rim is and how far its outermost line looks inwards, in units of the interface.
pub const RIM: f32 = 13.0;
pub const REACH: f32 = 26.0;
/// Neither may take more than this of the height, or two rims would meet in something low.
pub const RIM_MAX: f32 = 0.3;
pub const REACH_MAX: f32 = 0.42;
const RINGS: usize = 14;

/// One ring, from its outer line to the next ring. All of it is a share from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    /// Where it begins: 0 is the edge of the glass, 1 where the rim ends.
    pub inset: f32,
    /// How much of the reach it moves the picture.
    pub shift: f32,
    /// How much of the haze and colour in the middle it has already.
    pub haze: f32,
}

/// From the edge inwards. The rim is a quarter of a circle, so it bends most at the very edge.
pub fn rings() -> impl Iterator<Item = Ring> {
    (0..RINGS).map(|i| {
        let at = (i as f32 + 0.5) / RINGS as f32;
        let out = 1.0 - at;
        Ring { inset: i as f32 / RINGS as f32, shift: 1.0 - (1.0 - out * out).sqrt(), haze: at * at * (3.0 - 2.0 * at) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rim_bends_most_at_the_edge_and_ends_flat() {
        let all: Vec<Ring> = rings().collect();
        assert_eq!(all[0].inset, 0.0);
        assert!(all.windows(2).all(|p| p[0].inset < p[1].inset && p[0].shift > p[1].shift && p[0].haze < p[1].haze));
        let last = all.last().unwrap();
        assert!(last.shift < 0.01 && last.haze > 0.99 && last.inset < 1.0);
        assert!(all.iter().all(|r| (0.0..=1.0).contains(&r.shift) && (0.0..=1.0).contains(&r.haze)));
    }
}
