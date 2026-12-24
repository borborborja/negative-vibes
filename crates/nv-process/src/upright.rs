//! Conservative, local quarter-turn detection on a small developed positive.
//! A quarter turn is a change to the frame, never a change to the scan.
//! All four positions get the same tests, without a portrait/landscape prior.
//! The masks below are hand-drawn geometry, with no training or face IDs.

use crate::{ImageType, Orientation, Proxy};

/// Keep the same reduction for a scan in memory and one read from disk.
pub const PROXY_PIXELS: usize = 72_000;

/// Clockwise quarter turns from the original scan, or None if the evidence
/// is weak. Use a small linear proxy and the frame's film type. In particular
/// an inverted sky, the holder, IR, and the user's mask overlay must not vote.
pub fn estimate(proxy: &Proxy, film: ImageType) -> Option<u8> {
    let (w, h) = (proxy.width, proxy.height);
    if w.min(h) < 40 || w.max(h) > 384 || proxy.pixels.len() != w * h * 3 || proxy.factor == 0 {
        return None;
    }
    let cut;
    // A broad featureless strip may belong to the scene. Keep the whole
    // picture if removing a border would cut off that much of a face.
    let picture = if let Some([x, y, x1, y1]) = crate::aperture::proxy_window(proxy)
        && x.max(w - 1 - x1) * 6 <= w
        && y.max(h - 1 - y1) * 6 <= h
        && (x > 0 || y > 0 || x1 + 1 < w || y1 + 1 < h)
    {
        cut = proxy.cropped(x, y, x1 - x + 1, y1 - y + 1);
        &cut
    } else {
        proxy
    };
    // A plain positive for measurement only. Density is logarithmic on
    // negatives. Stretching each channel on its own cancels the colour
    // of the film base without applying the user's creative adjustments.
    let mut positive = picture.pixels.clone();
    if !film.is_positive() {
        for t in &mut positive {
            *t = -t.max(0.0001).ln();
        }
    }
    for c in 0..3 {
        let mut channel: Vec<_> = positive.chunks_exact(3).map(|p| p[c]).collect();
        let k = channel.len() / 500;
        let end = channel.len() - 1 - k;
        let lo = *channel.select_nth_unstable_by(k, f32::total_cmp).1;
        let hi = *channel.select_nth_unstable_by(end, f32::total_cmp).1;
        let span = (hi - lo).max(0.05);
        for px in positive.chunks_exact_mut(3) {
            px[c] = ((px[c] - lo) / span).clamp(0.0, 1.0);
        }
    }
    let rgb = crate::encode_output(&positive, film == ImageType::BwNegative);
    detect(picture.width, picture.height, &rgb)
}

fn detect(w: usize, h: usize, rgb: &[u8]) -> Option<u8> {
    if w.min(h) < 40 || w.max(h) > 384 || rgb.len() != w * h * 3 {
        return None;
    }
    // Severely clipped scans and colour bars can look like a bright sky
    // above a horizon. Require useful tones in most of the picture.
    let clipped = rgb.as_chunks::<3>().0.iter().filter(|p| p.iter().filter(|v| !(6..249).contains(*v)).count() >= 2).count();
    if clipped * 2 > w * h {
        return None;
    }
    choose(&scores(w, h, rgb))
}

/// A summed-area table for comparing rectangular patches at many scales.
/// The largest input is 384 × 384, so every sum fits comfortably in u32.
struct Plane {
    stride: usize,
    sum: Vec<u32>,
}

impl Plane {
    fn new(w: usize, h: usize, value: impl Fn(usize, usize) -> u8) -> Self {
        let stride = w + 1;
        let mut sum = vec![0; stride * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += u32::from(value(x, y));
                sum[(y + 1) * stride + x + 1] = sum[y * stride + x + 1] + row;
            }
        }
        Self { stride, sum }
    }

    #[inline]
    fn at(&self, x: usize, y: usize, rx: usize, ry: usize) -> f32 {
        let a = (y - ry) * self.stride + x - rx;
        let b = (y + ry + 1) * self.stride + x - rx;
        let width = rx * 2 + 1;
        let s = &self.sum;
        (s[b + width] - s[b] - (s[a + width] - s[a])) as f32 / (width * (2 * ry + 1)) as f32
    }
}

struct View<'a> {
    w: usize,
    h: usize,
    rgb: &'a [u8],
    light: Plane,
    detail: Plane,
}

impl<'a> View<'a> {
    fn new(w: usize, h: usize, rgb: &'a [u8]) -> Self {
        let grey: Vec<u8> = rgb.as_chunks::<3>().0.iter().map(|p| ((u16::from(p[0]) * 2 + u16::from(p[1]) * 5 + u16::from(p[2])) / 8) as u8).collect();
        let light = Plane::new(w, h, |x, y| grey[y * w + x]);
        let detail = Plane::new(w, h, |x, y| {
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                return 0;
            }
            let i = y * w + x;
            grey[i + 1].abs_diff(grey[i - 1]).saturating_add(grey[i + w].abs_diff(grey[i - w]))
        });
        Self { w, h, rgb, light, detail }
    }
}
/// A contrast stencil, from the bridge outwards, mirrored left to right.
/// Eye centres are at (-3, 0) and (3, 0). The corners beside the mouth
/// and chin carry no vote: they may already be outside the face.
const LAYOUT: [[i8; 6]; 11] = [
    [2, 2, 2, 2, 1, 0],     // forehead
    [2, 0, -1, -1, -1, 0],  // brow
    [2, -1, -4, -5, -3, 0], // eyes
    [2, 0, 0, -1, 0, 1],
    [2, 1, 2, 2, 2, 1], // cheekbones
    [2, 1, 1, 2, 2, 1],
    [-1, -2, 0, 1, 2, 0], // base of nose
    [0, 0, 0, 0, 0, 0],
    [-1, -2, -2, -1, 0, 0], // mouth
    [0, 0, -1, -1, 0, 0],
    [1, 1, 1, 0, 0, 0], // chin
];

/// Scale the stencil to an eye separation of 2r and eye to mouth distance
/// d. A little tilt lets a person lean without straightening the picture.
#[derive(Clone, Copy)]
struct Pose {
    r: usize,
    d: usize,
    tilt: isize,
}

impl Pose {
    fn offset(self, i: isize, j: isize) -> (isize, isize) {
        ((i * self.r as isize + 1).div_euclid(3) - (j * self.tilt + 1).div_euclid(3), (j * self.d as isize + 3).div_euclid(6) + (i * self.tilt + 1).div_euclid(3))
    }
}

/// All positions in the picture share these offsets. Computing them once
/// also lets us check the footprint once per candidate, before any reads.
struct Stencil {
    pose: Pose,
    points: Vec<(isize, isize, f32, f32)>,
    bounds: [usize; 4],
}

impl Stencil {
    fn new(pose: Pose) -> Self {
        let mut points = Vec::with_capacity(108);
        let mut bounds = [0; 4];
        for (row, pattern) in LAYOUT.iter().enumerate() {
            let reach = match row {
                0..=5 => 5,
                6 => 4,
                7..=8 => 3,
                _ => 2,
            };
            for i in -reach..=reach {
                let (dx, dy) = pose.offset(i, row as isize - 2);
                for (v, b) in [(-dx, 0), (-dy, 1), (dx, 2), (dy, 3)] {
                    bounds[b] = bounds[b].max(v.max(0) as usize);
                }
                points.push((dx, dy, i as f32, f32::from(pattern[i.unsigned_abs()])));
            }
        }
        Self { pose, points, bounds }
    }

    /// Normalised correlation, discounting side lighting and very low contrast.
    /// The upper face is less affected by expression, beards and smiles.
    fn fit(&self, view: &View, x: usize, y: usize) -> f32 {
        let (rx, ry) = ((self.pose.r + 2) / 6, (self.pose.d + 4) / 12);
        let [left, top, right, bottom] = self.bounds;
        if x < left + rx || y < top + ry || x + right + rx >= view.w || y + bottom + ry >= view.h {
            return 0.0;
        }
        let (mut value, mut pattern, mut slope) = (0.0, 0.0, 0.0);
        let (mut v2, mut p2, mut s2) = (0.0, 0.0, 0.0);
        let (mut cross, mut upper) = (0.0, 0.0);
        let mut score = 0.0;
        for (idx, &(dx, dy, i, p)) in self.points.iter().enumerate() {
            let v = view.light.at(x.wrapping_add_signed(dx), y.wrapping_add_signed(dy), rx, ry);
            cross += v * p;
            value += v;
            pattern += p;
            slope += v * i;
            v2 += v * v;
            p2 += p * p;
            s2 += i * i;
            let n = idx + 1;
            if n == 66 || n == self.points.len() {
                let count = n as f32;
                let variance = v2 - value * value / count - slope * slope / s2;
                score = (cross - value * pattern / count) / ((variance + 7.0 * 7.0 * count) * (p2 - pattern * pattern / count)).sqrt();
                if n == 66 {
                    upper = score;
                }
            }
        }
        0.75 * score + 0.25 * upper
    }
}

impl View<'_> {
    // The light and dark parts of the forehead and cheeks usually have
    // similar chroma. A warm tint is a small extra cue. No tint is required.
    fn colour_cue(&self, x: usize, y: usize, r: usize) -> f32 {
        let (mut rg, mut gb, mut squares) = (0.0, 0.0, 0.0);
        for v in [y - r * 2 / 3, y + r * 5 / 6] {
            for u in [x - r, x - r / 2, x, x + r / 2, x + r] {
                let p = &self.rgb[(v * self.w + u) * 3..][..3];
                let a = f32::from(p[0]) - f32::from(p[1]);
                let b = f32::from(p[1]) - f32::from(p[2]);
                rg += a;
                gb += b;
                squares += a * a + b * b;
            }
        }
        let spread = ((squares - (rg * rg + gb * gb) / 10.0).max(0.0) / 10.0).sqrt();
        // A gradual fall from red through green to blue is more useful
        // than a red object against a cold background. Highly saturated
        // colours and patches of very different hues reduce confidence.
        let warmth = ((rg + gb) / 340.0).clamp(-1.0, 1.0);
        let coherent = (rg / 200.0).clamp(0.0, 1.0) * ((gb + 15.0) / 90.0).clamp(0.0, 1.0);
        let vivid = ((rg.abs() + gb.abs()) / 10.0 - 110.0).max(0.0);
        0.085 * warmth + 0.035 * coherent - 0.006 * (spread - 10.0).max(0.0) - 0.002 * vivid
    }

    /// Look for more structure at the eyes and mouth than across the
    /// forehead and cheeks. A pair of windows can match the light test.
    fn texture_cue(&self, x: usize, y: usize, pose: Pose) -> Option<f32> {
        let (a, b) = (pose.r / 2, pose.r / 3);
        let at = |i, j| {
            let (dx, dy) = pose.offset(i, j);
            let px = x.checked_add_signed(dx)?;
            let py = y.checked_add_signed(dy)?;
            (px >= a && py >= b && px + a < self.w && py + b < self.h).then(|| self.detail.at(px, py, a, b))
        };
        let eyes = at(-3, 0)?.min(at(3, 0)?);
        let cheeks = 0.25 * (at(-3, 2)? + at(3, 2)? + at(0, -2)? + at(0, 2)?);
        let lips = at(0, 6)?;
        if cheeks < 3.0 || eyes < 0.8 * cheeks || lips < 0.6 * cheeks {
            return None;
        }
        let relative = |v: f32| ((v + 5.0) / (cheeks + 5.0)).log2();
        Some(0.05 * relative(eyes).clamp(-1.0, 1.3) + 0.018 * relative(lips).clamp(-1.0, 1.0))
    }

    fn portrait(&self) -> f32 {
        let (w, h) = (self.w, self.h);
        let light = &self.light;
        let mut best = 0.0_f32;
        // Very small pairs are too easily confused with grain and texture.
        for r in [4usize, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 19, 22, 26, 30, 35, 40, 46, 54, 64] {
            if r * 28 < w.max(h) {
                continue;
            }
            if w.min(h) < 4 * r {
                break;
            }
            let step = (r / 7).max(1);
            let (rx, ry) = ((r + 1) / 3, (r + 2) / 5);
            let side = (11 * r).div_ceil(6);
            let brow = (4 * r + 2) / 5;
            let cheek = (5 * r + 3) / 6;
            let lip = r.div_ceil(2);
            let start = (8 * r + 2) / 5;
            let tilt = (r as isize + 3) / 6;
            let radial = (r / 7).max(1);
            // The common case is a level face. Only try a lean if the
            // level stencil already found some agreement.
            let stencils: Vec<_> =
                (start..=5 * r / 2).step_by(step).map(|d| [0, tilt, -tilt].map(|tilt| [r, r + radial, r - radial].map(|r| Stencil::new(Pose { r, d, tilt })))).collect();
            for y in (brow + ry..h - start - lip - ry).step_by(step) {
                for x in (side..w - side).step_by(step) {
                    let left = light.at(x - r, y, rx, ry);
                    let right = light.at(x + r, y, rx, ry);
                    let bridge = light.at(x, y, ry, rx);
                    let eyes = (left + right) * 0.5;
                    if bridge < eyes + 6.0 || bridge + 12.0 < left.max(right) {
                        continue;
                    }
                    // Both eye sockets should be darker than the forehead
                    // and the cheek on their own side.
                    let a = light.at(x - r, y + cheek, rx, ry);
                    let b = light.at(x + r, y + cheek, rx, ry);
                    let c = light.at(x - r, y - brow, rx, ry);
                    let d = light.at(x + r, y - brow, rx, ry);
                    if ((a + c) * 0.5 - left).min((b + d) * 0.5 - right) < 9.0 || (a - left).min(b - right).min(c - left).min(d - right) < -5.0 {
                        continue;
                    }
                    let nose = light.at(x, y + cheek, ry, ry);
                    if nose.min(light.at(x, y - brow, rx, ry)) < eyes + 5.0 {
                        continue;
                    }
                    let edge = (x.abs_diff(w / 2) as f32 / w as f32).max(y.abs_diff(h / 3) as f32 / h as f32);
                    let size = (r as f32 / w.max(h) as f32 * 16.0).min(1.0);
                    let cue = self.colour_cue(x, y, r) - 0.16 * edge - 0.34 * (1.0 - size);
                    for row in &stencils {
                        let my = y + row[0][0].pose.d;
                        if my + lip + ry >= h {
                            break;
                        }
                        let mouth = light.at(x, my, lip, ry);
                        let chin = light.at(x, my + lip, lip, ry);
                        if mouth + 3.0 > nose.max((a + b) * 0.5).max(chin) {
                            continue;
                        }
                        let mut fit = row[0][0].fit(self, x, y);
                        if fit < 0.36 {
                            continue;
                        }
                        let mut chosen = &row[0];
                        for shape in &row[1..] {
                            let s = shape[0].fit(self, x, y);
                            if s > fit {
                                fit = s;
                                chosen = shape;
                            }
                        }
                        if fit < 0.46 {
                            continue;
                        }
                        let Some(texture) = self.texture_cue(x, y, chosen[0].pose) else { continue };
                        // Isolated coincidences often disappear with a
                        // slightly different distance between the eyes.
                        let near = 0.5 * (chosen[1].fit(self, x, y) + chosen[2].fit(self, x, y));
                        best = best.max(0.68 * fit + 0.32 * near + cue + texture);
                    }
                }
            }
        }
        best
    }
}

#[derive(Default, Clone, Copy)]
struct Band {
    light: f32,
    blue: f32,
    detail: f32,
}

impl View<'_> {
    /// A patch near the top or bottom, staying clear of the film edge.
    fn band(&self, column: usize, y0: usize, y1: usize) -> Band {
        let start = self.w * (5 + 9 * column) / 100;
        let end = self.w * (14 + 9 * column) / 100;
        let mut b = Band::default();
        for y in y0..y1 {
            for x in start..end {
                let p = &self.rgb[(y * self.w + x) * 3..][..3];
                b.light += self.light.at(x, y, 0, 0);
                b.detail += self.detail.at(x, y, 0, 0).min(60.0);
                b.blue += f32::from(p[2]) - (f32::from(p[0]) * 0.65 + f32::from(p[1]) * 0.35);
            }
        }
        let count = ((end - start) * (y1 - y0)) as f32;
        Band { light: b.light / count, detail: b.detail / count, blue: b.blue / count }
    }

    /// Look for a row where many columns darken together, as opposed
    /// to a single hard edge or a gradual change across a blank surface.
    fn horizon(&self) -> f32 {
        let dh = (self.h / 72).max(1);
        let r = (self.w / 72).max(1);
        let mut best = 0.0_f32;
        for y in (self.h / 5..self.h - self.h / 5).step_by(dh) {
            let mut strength = 0.0;
            for i in 0..32 {
                let x = (self.w * (i + 2)) / 36;
                let d = self.light.at(x, y - 2 * dh, r, dh) - self.light.at(x, y + 2 * dh, r, dh);
                strength += (d / 36.0).clamp(-1.0, 1.0);
            }
            best = best.max(strength / 32.0);
        }
        best
    }

    fn landscape(&self) -> f32 {
        let h = self.h;
        let mut support = 0;
        let (mut high, mut low) = (Band::default(), Band::default());
        for i in 0..10 {
            let sky = self.band(i, h / 16, h / 4);
            let ground = self.band(i, h - h / 4, h - h / 16);
            if sky.light > 90.0 && sky.light > ground.light + 16.0 && (sky.detail < ground.detail || sky.blue > ground.blue + 20.0) {
                support += 1;
            }
            for (sum, b) in [(&mut high, sky), (&mut low, ground)] {
                sum.light += b.light / 10.0;
                sum.blue += b.blue / 10.0;
                sum.detail += b.detail / 10.0;
            }
        }
        let contrast = high.light - low.light;
        let blue = high.blue - low.blue;
        // A white backdrop or bright object on one side is not a sky.
        if support < 8
            || (support < 9 && high.detail > 8.0)
            || contrast < 23.0
            || high.light < 104.0
            || high.detail > 16.0
            || high.blue < -58.0
            || (high.light > 204.0 && high.blue.abs() < 7.0 && blue < 15.0)
            || (high.blue < -12.0 && contrast < 65.0)
        {
            return 0.0;
        }
        let texture = ((low.detail + 3.0) / (high.detail + 3.0)).log2();
        let horizon = self.horizon();
        let blue_sky = blue > 26.0 && high.blue > 0.0;
        if !blue_sky && (high.detail > 7.0 || texture < 0.6 || horizon < 0.36 || (high.light > 204.0 && horizon < 0.58)) {
            return 0.0;
        }
        let daylight = (contrast / 90.0).min(1.0);
        let clear = ((blue - 5.0) / 45.0).clamp(0.0, 1.0);
        let smooth = (texture / 1.6).clamp(0.0, 1.0);
        let line = (horizon / 0.75).clamp(0.0, 1.0);
        (support as f32 / 10.0 + daylight + clear + smooth + line) * 0.20
    }
}

fn scores(w: usize, h: usize, rgb: &[u8]) -> [(f32, f32); 4] {
    std::array::from_fn(|r| {
        let (width, height, image) = Orientation { rotation: r as u8, ..Orientation::IDENTITY }.apply(rgb, w, h, 3);
        let view = View::new(width, height, &image);
        (view.portrait(), view.landscape())
    })
}

fn choose(scores: &[(f32, f32); 4]) -> Option<u8> {
    let strong = |values: [f32; 4], minimum: f32, gap: f32| {
        let mut turns = [0, 1, 2, 3];
        turns.sort_by(|&a, &b| values[b].total_cmp(&values[a]));
        let [first, second, ..] = turns;
        (values[first] > minimum && values[first] - values[second] > gap).then_some(first as u8)
    };
    let face = strong(scores.map(|s| s.0), 0.64, 0.135);
    let sky = strong(scores.map(|s| s.1), 0.62, 0.12);
    match (face, sky) {
        (Some(a), Some(b)) if a != b => None,
        _ => face.or(sky),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(rotation: u8) -> Orientation {
        Orientation { rotation, ..Orientation::IDENTITY }
    }

    /// A monochrome portrait made from smooth light and shadow, with grain.
    /// No horizon, skin colour or asymmetry in the surroundings to guide us.
    fn portrait() -> Vec<u8> {
        (0..100 * 100)
            .flat_map(|i| {
                let (x, y) = ((i % 100) as f32 - 50.0, (i / 100) as f32 - 36.0);
                let spot = |u: f32, v: f32, rx: f32, ry: f32| (-((x.abs() - u) / rx).powi(2) - ((y - v) / ry).powi(2)).exp();
                let eyes = 115.0 * spot(12.0, 0.0, 6.0, 3.5) + 35.0 * spot(12.0, -5.0, 8.0, 2.0);
                let nose = 46.0 * spot(3.0, 16.0, 3.5, 2.0);
                let mouth = 78.0 * spot(4.0, 24.0, 6.0, 2.3);
                let grain = ((i * 43 + i * i % 23) % 13) as f32 - 6.0;
                let face = 90.0 + 100.0 * spot(0.0, 6.0, 37.0, 50.0);
                [(face - eyes - nose - mouth + grain) as u8; 3]
            })
            .collect()
    }

    #[test]
    fn facial_contrast_finds_each_quarter_turn_without_colour() {
        let photo = portrait();
        for r in 0..4 {
            let (w, h, p) = turn(r).apply(&photo, 100, 100, 3);
            let evidence = scores(w, h, &p);
            assert_eq!(choose(&evidence), Some((4 - r) % 4), "{evidence:?}");
        }
    }

    #[test]
    fn ignores_ir_film_base_and_mount_on_a_sideways_negative() {
        for film in [ImageType::ColourNegative, ImageType::BwNegative, ImageType::Positive] {
            let pixels = portrait()
                .chunks_exact(3)
                .flat_map(|p| {
                    let v = (p[0] as f32 / 255.0).powf(2.2);
                    [0.8, 0.45, 0.25].map(|base| if film.is_positive() { v } else { base * (-3.0 * v).exp() })
                })
                .collect::<Vec<_>>();
            let (_, _, p) = turn(1).apply(&pixels, 100, 100, 3);
            let mut proxy = Proxy::new(108, 108, 5, vec![0.0; 108 * 108 * 3]);
            for (i, row) in p.chunks_exact(300).enumerate() {
                let j = ((i + 4) * 108 + 4) * 3;
                proxy.pixels[j..j + 300].copy_from_slice(row);
            }
            proxy.ir = Some((0..108 * 108).map(|i| f32::from(i % 108 < 54)).collect());
            let before = proxy.pixels.clone();
            assert_eq!(estimate(&proxy, film), Some(3), "{film:?}");
            assert_eq!(proxy.pixels, before);
        }
    }

    #[test]
    fn a_clear_sky_and_textured_ground_need_no_face() {
        let rgb: Vec<_> = (0..120 * 80)
            .flat_map(|i| {
                if i < 120 * 34 {
                    [118, 183, 238]
                } else {
                    let v = ((i * 43 + i / 120 * 17) % 47) as u8;
                    [v + 41, v + 84, v + 24]
                }
            })
            .collect();
        for r in 0..4 {
            let (w, h, p) = turn(r).apply(&rgb, 120, 80, 3);
            assert_eq!(detect(w, h, &p), Some((4 - r) % 4));
        }
    }

    #[test]
    fn abstains_on_ties_contradictions_and_inadequate_detail() {
        assert_eq!(choose(&[(0.0, 0.0), (0.85, 0.0), (0.80, 0.0), (0.0, 0.0)]), None);
        assert_eq!(choose(&[(0.0, 0.78), (0.85, 0.0), (0.0, 0.0), (0.0, 0.0)]), None);
        assert_eq!(detect(80, 60, &vec![120; 80 * 60 * 3]), None);
        assert_eq!(detect(90, 39, &vec![1; 90 * 39 * 3]), None);
        assert_eq!(detect(90, 60, &[]), None);
        let stripes: Vec<u8> = (0..60 * 90).flat_map(|i| [if i % 10 < 5 { 80 } else { 216 }; 3]).collect();
        assert_eq!(detect(90, 60, &stripes), None);
    }

    #[test]
    fn clipped_colour_bars_are_not_a_sky() {
        let bars: Vec<u8> = (0..90 * 60)
            .flat_map(|i| {
                if i < 90 * 24 {
                    [0, 255, 255]
                } else if i % 45 < 23 {
                    [255, 0, 255]
                } else {
                    [0, 0, 255]
                }
            })
            .collect();
        assert_eq!(detect(90, 60, &bars), None);
    }
}
