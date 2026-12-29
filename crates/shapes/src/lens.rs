//! Cuts letters out of thick, clear glass: every pixel shows the picture behind from where the slope of the glass sends
//! the eye, and the edges catch light. Worked out on the processor, so it is for things that seldom change.

#[derive(Clone, Copy, Debug)]
pub struct Cut {
    /// How far from the edge the glass goes on rising, in pixels.
    pub bezel: f32,
    /// How far the steepest part moves the picture, in pixels.
    pub depth: f32,
    /// How wide the bright line along the edge is.
    pub line: f32,
    /// How milky it is: 0 is clear.
    pub milk: f32,
    /// A colour in the glass, and how much of it.
    pub tone: ([f32; 3], f32),
    /// How hazy it is where it is flat, as the radius of the blur; 0 is clear.
    pub haze: usize,
    /// How far the shadow reaches.
    pub shadow: f32,
}

/// Average over a square, twice, which is close to a soft round blur.
pub fn soften(v: &mut [f32], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let mut line = vec![0.0; w.max(h)];
    let mut pass = |start: usize, step: usize, n: usize| {
        for (i, x) in line[..n].iter_mut().enumerate() {
            *x = v[start + i * step];
        }
        let at = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
        let r = radius as isize;
        let mut sum: f32 = (-r..=r).map(at).sum();
        for i in 0..n as isize {
            v[start + i as usize * step] = sum / (2 * r + 1) as f32;
            sum += at(i + r + 1) - at(i - r);
        }
    };
    for _ in 0..2 {
        (0..h).for_each(|y| pass(y * w, 1, w));
        (0..w).for_each(|x| pass(x, w, h));
    }
}

/// How far each pixel inside is from the nearest one outside (Felzenszwalb and Huttenlocher).
fn depth_inside(mask: &[f32], w: usize, h: usize) -> Vec<f32> {
    const FAR: f32 = 1e12;
    let mut d: Vec<f32> = mask.iter().map(|a| if *a < 0.5 { 0.0 } else { FAR }).collect();
    let most = w.max(h);
    let (mut f, mut v, mut z) = (vec![0.0f32; most], vec![0usize; most], vec![0.0f32; most + 1]);
    let mut pass = |start: usize, step: usize, n: usize| {
        for (i, x) in f[..n].iter_mut().enumerate() {
            *x = d[start + i * step];
        }
        let mut k = 0;
        (v[0], z[0], z[1]) = (0, -FAR, FAR);
        for q in 1..n {
            let meet = |p: usize| ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
            let mut s = meet(v[k]);
            while k > 0 && s <= z[k] {
                k -= 1;
                s = meet(v[k]);
            }
            if s > z[k] {
                k += 1;
            }
            (v[k], z[k], z[k + 1]) = (q, s.max(-FAR), FAR);
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let far = q as f32 - v[k] as f32;
            d[start + q * step] = far * far + f[v[k]];
        }
    };
    (0..w).for_each(|x| pass(x, w, h));
    (0..h).for_each(|y| pass(y * w, 1, w));
    d.iter().map(|x| x.sqrt()).collect()
}

/// `mask` says how much of each pixel is glass, `behind` which colour is at a point, from 0 to 1, given how
/// steep the glass is there, 1 at the most. The result is
/// premultiplied BGRA of the same size, with a shadow around the glass.
pub fn carve(mask: &[f32], w: usize, h: usize, cut: Cut, behind: impl Fn(f32, f32, f32) -> [f32; 3]) -> Vec<u8> {
    let far = depth_inside(mask, w, h);
    let mut rise: Vec<f32> = far
        .iter()
        .map(|d| {
            let out = 1.0 - (d / cut.bezel).min(1.0);
            (1.0 - out * out).max(0.0).sqrt()
        })
        .collect();
    soften(&mut rise, w, h, (cut.bezel * 0.14).round().max(1.0) as usize);
    let mut shade = mask.to_vec();
    soften(&mut shade, w, h, cut.shadow.round() as usize);
    let drop = (cut.shadow * 0.35) as usize;
    let light = (-0.55, -0.835);
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let a = mask[i].clamp(0.0, 1.0);
            let under = if y >= drop { shade[i - drop * w] * 0.42 * (1.0 - a) } else { 0.0 };
            if a <= 0.0 {
                out[i * 4 + 3] = (under * 255.0).round() as u8;
                continue;
            }
            let slope = |a: usize, b: usize| (rise[b] - rise[a]) * 0.5 * cut.bezel;
            let (gx, gy) = (slope(i - (x > 0) as usize, i + (x + 1 < w) as usize), slope(if y > 0 { i - w } else { i }, if y + 1 < h { i + w } else { i }));
            let steep = gx.hypot(gy);
            // Never beyond a full turn, however sharp the edge is.
            let k = 1.0 / (1.0 + steep * steep * 0.35).sqrt();
            let bent = (steep * k / 1.7).min(1.0);
            let see = |c: usize, far: f32| behind(x as f32 + 0.5 + gx * k * cut.depth * far, y as f32 + 0.5 + gy * k * cut.depth * far, bent)[c];
            // Glass bends blue a little more than red.
            let mut col = [see(0, 0.93), see(1, 1.0), see(2, 1.07)];
            let facing = if steep > 1e-3 { -(gx * light.0 + gy * light.1) / steep } else { 0.0 };
            let (lit, back) = (facing.max(0.0).powi(2), (-facing).max(0.0).powi(2));
            let line = (1.0 - (far[i] - 0.5).max(0.0) / cut.line).clamp(0.0, 1.0);
            let shine = (line * (0.38 + 0.62 * (lit + back * 0.7)) + bent * bent * (0.34 * lit + 0.12 * back)).min(1.0);
            let dim = 1.0 - 0.22 * bent * (1.0 - lit);
            for (c, tone) in col.iter_mut().zip(cut.tone.0) {
                let v = (*c * 1.08 * dim).min(1.0);
                let v = v + (tone - v) * cut.tone.1;
                let v = v + (1.0 - v) * cut.milk;
                *c = v + (1.0 - v) * shine;
            }
            for (n, c) in [col[2], col[1], col[0]].into_iter().enumerate() {
                out[i * 4 + n] = (c * a * 255.0).round() as u8;
            }
            out[i * 4 + 3] = ((a + under) * 255.0).round().min(255.0) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUT: Cut = Cut { bezel: 8.0, depth: 6.0, line: 2.0, milk: 0.0, tone: ([0.0; 3], 0.0), haze: 0, shadow: 4.0 };
    fn block(n: usize, edge: usize) -> Vec<f32> {
        (0..n * n).map(|i| ((edge..n - edge).contains(&(i % n)) && (edge..n - edge).contains(&(i / n))) as u8 as f32).collect()
    }

    #[test]
    fn distance_counts_from_the_edge() {
        let d = depth_inside(&block(40, 10), 40, 40);
        let at = |x: usize, y: usize| d[y * 40 + x];
        assert_eq!((at(5, 20), at(10, 20), at(14, 20), at(29, 20)), (0.0, 1.0, 5.0, 1.0));
        assert_eq!(at(19, 19), 10.0);
    }
    #[test]
    fn flat_glass_shows_what_is_behind_and_edges_look_inwards() {
        let n = 80;
        // A picture that is brighter to the right.
        let px = carve(&block(n, 10), n, n, CUT, |x, _, _| [x / 160.0; 3]);
        let red = |x: usize, y: usize| px[(y * n + x) * 4 + 2] as f32 / 255.0;
        assert!((red(40, 40) - 40.5 / 160.0 * 1.08).abs() < 0.01);
        // Behind the line on the edge, the right side shows something from further left.
        assert!(red(64, 40) < 64.5 / 160.0 * 1.08);
        assert_eq!(px[3], 0);
        assert_eq!(px[(40 * n + 40) * 4 + 3], 255);
        // Premultiplied: no colour is stronger than its alpha.
        assert!(px.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
    }
    #[test]
    fn softening_keeps_the_sum_and_an_empty_mask_is_nothing() {
        let mut v = vec![0.0; 400];
        v[210] = 1.0;
        soften(&mut v, 20, 20, 2);
        assert!((v.iter().sum::<f32>() - 1.0).abs() < 1e-3);
        assert!(carve(&[0.0; 100], 10, 10, CUT, |_, _, _| [1.0; 3]).iter().all(|b| *b == 0));
    }
}
