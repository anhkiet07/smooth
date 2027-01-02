//! Words written by hand: the way of the pen, letter after letter in one line.

pub type Point = (f32, f32);
/// Two points the pen is drawn towards, and the one where it arrives.
type Curve = [f32; 6];

/// A letter. Small letters stand between 194 and 300; the pen arrives at the left, at 0.
struct Letter {
    /// Where the letter itself begins, and which way the pen goes there.
    from: (Point, Point),
    /// What is written only when the pen comes from below.
    lead: &'static [Curve],
    /// The same for a pen that comes from above, as after an o, with what it writes first, and how much closer it is then.
    high: (Point, Point, &'static [Curve], f32),
    way: &'static [Curve],
    /// Which way the pen leaves, and whether it does so above.
    out: Point,
    above: bool,
    /// What is added when the word is complete.
    mark: Option<(Point, Point)>,
}

/// How far the next letter stays away from the one before, unless it is a round one, which has its room already.
const ROOM: f32 = 52.0;
/// How far an e reaches over the place where the pen leaves it.
const OVER: f32 = 24.0;
const LOW: Point = (1.0, 0.0);
/// The left side of a round letter, up to its top.
const ROUND: &[Curve] = &[[40.0, 216.0, 60.0, 194.0, 92.0, 194.0]];
const TOP: (Point, Point, &[Curve], f32) = ((92.0, 194.0), LOW, &[], 14.0);
/// Of those with a stem, where the top reaches it.
const BOWL: &[Curve] = &[[40.0, 214.0, 62.0, 188.0, 110.0, 206.0]];
const STEM: (Point, Point, &[Curve], f32) = ((110.0, 206.0), (1.0, 0.35), &[], 14.0);
const SIDE: (Point, Point) = ((34.0, 252.0), (0.15, -1.0));

fn letter(c: char) -> Option<Letter> {
    let plain = |from: (Point, Point), way| Letter { from, lead: &[], high: (from.0, from.1, &[], 0.0), way, out: LOW, above: false, mark: None };
    let round = |way| Letter { lead: ROUND, high: TOP, ..plain(SIDE, way) };
    let bowl = |way| Letter { lead: BOWL, high: STEM, ..plain(SIDE, way) };
    Some(match c {
        'a' => bowl(&[
            [62.0, 188.0, 40.0, 214.0, 34.0, 252.0],
            [30.0, 280.0, 42.0, 300.0, 62.0, 300.0],
            [84.0, 300.0, 98.0, 276.0, 104.0, 246.0],
            [107.0, 229.0, 109.0, 213.0, 112.0, 196.0],
            [109.0, 213.0, 107.0, 229.0, 104.0, 246.0],
            [98.0, 280.0, 106.0, 300.0, 128.0, 300.0],
        ]),
        'd' => bowl(&[
            [62.0, 188.0, 40.0, 214.0, 34.0, 252.0],
            [30.0, 280.0, 42.0, 300.0, 62.0, 300.0],
            [86.0, 300.0, 100.0, 280.0, 106.0, 250.0],
            [113.0, 180.0, 120.0, 110.0, 126.0, 42.0],
            [120.0, 110.0, 113.0, 180.0, 106.0, 250.0],
            [100.0, 284.0, 108.0, 300.0, 130.0, 300.0],
        ]),
        'g' => Letter {
            out: (0.85, -0.5),
            ..bowl(&[
                [62.0, 188.0, 40.0, 214.0, 34.0, 252.0],
                [30.0, 280.0, 42.0, 300.0, 62.0, 300.0],
                [84.0, 300.0, 98.0, 276.0, 104.0, 246.0],
                [107.0, 229.0, 109.0, 213.0, 112.0, 196.0],
                [105.0, 247.0, 98.0, 300.0, 91.0, 350.0],
                [84.0, 396.0, 58.0, 410.0, 42.0, 396.0],
                [22.0, 374.0, 80.0, 330.0, 130.0, 292.0],
            ])
        },
        'o' => Letter {
            above: true,
            out: (1.0, -0.25),
            ..round(&[
                [122.0, 194.0, 136.0, 220.0, 132.0, 250.0],
                [128.0, 280.0, 108.0, 300.0, 84.0, 300.0],
                [50.0, 300.0, 30.0, 282.0, 34.0, 250.0],
                [39.0, 216.0, 60.0, 194.0, 92.0, 194.0],
                [116.0, 194.0, 132.0, 214.0, 160.0, 206.0],
            ])
        },
        'e' => Letter {
            high: ((40.0, 262.0), (1.0, -0.15), &[[70.0, 257.0, 92.0, 244.0, 92.0, 222.0]], 6.0),
            ..plain(((92.0, 222.0), (0.0, -1.0)), &[[92.0, 202.0, 80.0, 192.0, 66.0, 192.0], [38.0, 192.0, 22.0, 222.0, 22.0, 252.0], [22.0, 282.0, 40.0, 300.0, 68.0, 300.0]])
        },
        'h' => plain(
            ((104.0, 92.0), (0.15, -1.0)),
            &[
                [109.0, 58.0, 95.0, 36.0, 76.0, 42.0],
                [50.0, 50.0, 40.0, 110.0, 34.0, 170.0],
                [30.0, 212.0, 25.0, 258.0, 20.0, 300.0],
                [28.0, 250.0, 52.0, 194.0, 86.0, 194.0],
                [116.0, 194.0, 112.0, 226.0, 106.0, 254.0],
                [100.0, 282.0, 108.0, 300.0, 132.0, 300.0],
            ],
        ),
        'l' => plain(((128.0, 96.0), (0.1, -1.0)), &[[132.0, 58.0, 120.0, 38.0, 104.0, 42.0], [70.0, 50.0, 64.0, 140.0, 64.0, 220.0], [64.0, 274.0, 72.0, 300.0, 98.0, 300.0]]),
        'n' => plain(
            ((36.0, 196.0), LOW),
            &[
                [56.0, 196.0, 52.0, 222.0, 46.0, 250.0],
                [42.0, 270.0, 38.0, 285.0, 36.0, 300.0],
                [44.0, 250.0, 62.0, 194.0, 92.0, 194.0],
                [120.0, 194.0, 116.0, 226.0, 110.0, 254.0],
                [104.0, 282.0, 112.0, 300.0, 134.0, 300.0],
            ],
        ),
        'm' => plain(
            ((36.0, 196.0), LOW),
            &[
                [56.0, 196.0, 52.0, 222.0, 46.0, 250.0],
                [42.0, 270.0, 38.0, 285.0, 36.0, 300.0],
                [44.0, 250.0, 58.0, 194.0, 84.0, 194.0],
                [108.0, 194.0, 104.0, 224.0, 98.0, 252.0],
                [94.0, 270.0, 90.0, 286.0, 88.0, 300.0],
                [96.0, 250.0, 112.0, 194.0, 140.0, 194.0],
                [166.0, 194.0, 162.0, 226.0, 156.0, 254.0],
                [150.0, 282.0, 158.0, 300.0, 180.0, 300.0],
            ],
        ),
        'i' => Letter { mark: Some(((47.0, 146.0), (47.5, 145.0))), ..plain(((40.0, 196.0), (0.3, -1.0)), &[[37.0, 215.0, 34.0, 234.0, 32.0, 252.0], [28.0, 284.0, 36.0, 300.0, 58.0, 300.0]]) },
        'r' => Letter { high: ((34.0, 186.0), (0.7, -0.5), &[], 0.0), ..plain(((34.0, 186.0), (0.25, -1.0)), &[[36.0, 206.0, 52.0, 210.0, 74.0, 203.0], [66.0, 232.0, 50.0, 300.0, 88.0, 300.0]]) },
        't' => Letter { mark: Some(((32.0, 172.0), (104.0, 166.0))), ..plain(((74.0, 96.0), (0.15, -1.0)), &[[68.0, 148.0, 62.0, 200.0, 56.0, 250.0], [51.0, 286.0, 60.0, 300.0, 82.0, 300.0]]) },
        'f' => plain(
            ((98.0, 92.0), (0.1, -1.0)),
            &[
                [102.0, 58.0, 91.0, 36.0, 75.0, 42.0],
                [53.0, 50.0, 49.0, 120.0, 45.0, 190.0],
                [41.0, 260.0, 35.0, 330.0, 33.0, 370.0],
                [32.0, 404.0, 56.0, 408.0, 61.0, 376.0],
                [66.0, 344.0, 58.0, 314.0, 46.0, 296.0],
                [60.0, 302.0, 74.0, 300.0, 92.0, 300.0],
            ],
        ),
        'v' => Letter {
            above: true,
            out: (1.0, -0.25),
            ..plain(
                ((48.0, 198.0), LOW),
                &[[68.0, 198.0, 60.0, 240.0, 66.0, 272.0], [72.0, 304.0, 92.0, 304.0, 105.0, 276.0], [116.0, 252.0, 122.0, 226.0, 120.0, 198.0], [124.0, 214.0, 140.0, 214.0, 158.0, 206.0]],
            )
        },
        _ => return None,
    })
}

/// One movement of the pen, from where it is set down to where it is lifted.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub start: Point,
    pub curves: Vec<[Point; 3]>,
}
impl Stroke {
    /// Points along it, close to each other.
    fn points(&self) -> Vec<Point> {
        let mut all = vec![self.start];
        for c in &self.curves {
            let a = all[all.len() - 1];
            all.extend((1..=12).map(|i| {
                let (t, u) = (i as f32 / 12.0, 1.0 - i as f32 / 12.0);
                let mix = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                (mix(a.0, c[0].0, c[1].0, c[2].0), mix(a.1, c[0].1, c[1].1, c[2].1))
            }));
        }
        all
    }
    pub fn length(&self) -> f32 {
        self.points().windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum()
    }
}

/// Something written, with its upper left corner at 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub strokes: Vec<Stroke>,
    pub size: (f32, f32),
}

/// From one point to another without a corner at either.
fn swing(a: (Point, Point), b: (Point, Point)) -> [Point; 3] {
    let far = (b.0 .0 - a.0 .0).hypot(b.0 .1 - a.0 .1) * 0.42;
    let on = |(p, d): (Point, Point), by: f32| {
        let l = d.0.hypot(d.1);
        (p.0 + d.0 / l * by, p.1 + d.1 / l * by)
    };
    [on(a, far), on(b, -far), b.0]
}

/// Letters it does not know are left out.
pub fn write(text: &str) -> Script {
    let mut strokes: Vec<Stroke> = vec![];
    let mut x = 0.0;
    for word in text.split_whitespace() {
        let mut line: Option<Stroke> = None;
        let mut marks = vec![];
        let (mut pen, mut above, mut over) = (((x, 300.0), LOW), false, 0.0);
        for (n, (c, l)) in word.chars().filter_map(|c| Some((c, letter(c)?))).enumerate() {
            let x0 = pen.0 .0
                + match n {
                    0 => 0.0,
                    _ if above => -l.high.3,
                    _ if l.lead.is_empty() => (ROOM + over - l.from.0 .0).max(0.0),
                    _ => over,
                };
            over = if c == 'e' { OVER } else { 0.0 };
            let at = |p: Point| (p.0 + x0, p.1);
            let set = |c: &Curve| [at((c[0], c[1])), at((c[2], c[3])), at((c[4], c[5]))];
            if n == 0 {
                // A short way to get going; longer before a tall letter.
                let tall = l.from.0 .1 < 150.0;
                pen = if tall { ((x0 - 30.0, 262.0), (0.9, -0.4)) } else { ((x0 + 2.0, 290.0), (0.9, -0.4)) };
            }
            let s = line.get_or_insert(Stroke { start: pen.0, curves: vec![] });
            let (from, lead) = if n > 0 && above { ((l.high.0, l.high.1), l.high.2) } else { (l.from, l.lead) };
            s.curves.push(swing(pen, (at(from.0), from.1)));
            s.curves.extend(lead.iter().chain(l.way).map(set));
            marks.extend(l.mark.map(|(a, b)| (at(a), at(b))));
            (pen, above) = ((s.curves[s.curves.len() - 1][2], l.out), l.above);
        }
        x = pen.0 .0 + 70.0;
        strokes.extend(line);
        strokes.extend(marks.into_iter().map(|(a, b)| Stroke { start: a, curves: vec![[a, b, b]] }));
    }
    let all: Vec<Point> = strokes.iter().flat_map(|s| s.points()).collect();
    if all.is_empty() {
        return Script::default();
    }
    let low = all.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
    let high = all.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
    let to = |p: Point| (p.0 - low.0, p.1 - low.1);
    for s in &mut strokes {
        s.start = to(s.start);
        s.curves.iter_mut().flatten().for_each(|p| *p = to(*p));
    }
    Script { strokes, size: (high.0 - low.0, high.1 - low.1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_word_is_one_line_and_its_marks() {
        assert_eq!(write("hello").strokes.len(), 1);
        // Two words, two dots.
        assert_eq!(write("good evening").strokes.len(), 3);
        assert_eq!(write("good morning").strokes.len(), 3);
        // The bar of the t comes when the word is there.
        let s = write("good afternoon").strokes;
        assert_eq!(s.len(), 3);
        assert!(s[2].length() < 100.0 && s[1].length() > 2000.0);
    }
    #[test]
    fn it_begins_at_nothing_and_stays_in_its_size() {
        for t in ["hello", "good morning", "good afternoon", "good evening"] {
            let s = write(t);
            let all: Vec<_> = s.strokes.iter().flat_map(|s| s.points()).collect();
            assert!(all.iter().all(|p| (-0.01..=s.size.0 + 0.01).contains(&p.0) && (-0.01..=s.size.1 + 0.01).contains(&p.1)), "{t}");
            assert!(all.iter().any(|p| p.0 < 0.01) && all.iter().any(|p| p.1 < 0.01), "{t}");
        }
    }
    #[test]
    fn what_it_cannot_write_is_left_out() {
        assert_eq!(write("你好"), Script::default());
        assert_eq!(write("hé!"), write("h"));
    }
}
