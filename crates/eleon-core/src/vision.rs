//! Turns raw screen pixels into decisions: where is the "!" marker, does this
//! direction look like grass, and how much did the view change.

use crate::rng::Rng;

/// Eight directions around the character as (right, down).
pub const WAYS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// A screen image in BGRA order, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub bgra: Vec<u8>,
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Self {
        Frame {
            width,
            height,
            bgra: vec![0; width * height * 4],
        }
    }

    #[inline]
    pub fn pixel(&self, x: usize, y: usize) -> (u8, u8, u8) {
        let i = (y * self.width + x) * 4;
        (self.bgra[i + 2], self.bgra[i + 1], self.bgra[i]) // r, g, b
    }

    /// Crop a rectangle. Coordinates are clamped to the frame; the result may
    /// be empty when the rectangle lies outside the frame.
    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> Frame {
        let x0 = x.clamp(0, self.width as i32);
        let y0 = y.clamp(0, self.height as i32);
        let x1 = (x + w).clamp(0, self.width as i32);
        let y1 = (y + h).clamp(0, self.height as i32);
        let cw = (x1 - x0).max(0) as usize;
        let ch = (y1 - y0).max(0) as usize;
        let mut out = Frame::new(cw, ch);
        for row in 0..ch {
            let src = ((y0 as usize + row) * self.width + x0 as usize) * 4;
            let dst = row * cw * 4;
            out.bgra[dst..dst + cw * 4].copy_from_slice(&self.bgra[src..src + cw * 4]);
        }
        out
    }

    /// Nearest-neighbour resize.
    pub fn resized(&self, width: usize, height: usize) -> Frame {
        let mut out = Frame::new(width, height);
        if self.width == 0 || self.height == 0 || width == 0 || height == 0 {
            return out;
        }
        for y in 0..height {
            let sy = (y * self.height / height).min(self.height - 1);
            for x in 0..width {
                let sx = (x * self.width / width).min(self.width - 1);
                let s = (sy * self.width + sx) * 4;
                let d = (y * width + x) * 4;
                out.bgra[d..d + 4].copy_from_slice(&self.bgra[s..s + 4]);
            }
        }
        out
    }

    /// Scale the image up by an integer factor (used before reading text).
    pub fn upscaled(&self, factor: u32) -> Frame {
        self.resized(self.width * factor as usize, self.height * factor as usize)
    }

    /// Light pixels become black and dark pixels become white. OCR reads dark
    /// text on a light background best, so this helps with white UI lettering.
    pub fn thresholded(&self, level: u8) -> Frame {
        let mut out = self.clone();
        for px in out.bgra.chunks_exact_mut(4) {
            let lum = (px[2] as u32 * 299 + px[1] as u32 * 587 + px[0] as u32 * 114) / 1000;
            let v = if lum > level as u32 { 0 } else { 255 };
            px[0] = v;
            px[1] = v;
            px[2] = v;
            px[3] = 255;
        }
        out
    }

    pub fn luminance(&self, x: usize, y: usize) -> u8 {
        let i = (y * self.width + x) * 4;
        ((self.bgra[i + 2] as u32 * 299 + self.bgra[i + 1] as u32 * 587 + self.bgra[i] as u32 * 114)
            / 1000) as u8
    }
}

/// Hue in degrees (0..360), saturation and value in 0..255.
#[inline]
fn hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let mut h = if delta == 0.0 {
        0.0
    } else if max == rf {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if max == gf {
        60.0 * ((bf - rf) / delta + 2.0)
    } else {
        60.0 * ((rf - gf) / delta + 4.0)
    };
    if h < 0.0 {
        h += 360.0;
    }
    let s = if max == 0.0 { 0.0 } else { delta / max * 255.0 };
    (h, s, max * 255.0)
}

fn is_orange(r: u8, g: u8, b: u8) -> bool {
    let (h, s, v) = hsv(r, g, b);
    (10.0..=46.0).contains(&h) && s >= 180.0 && v >= 180.0
}

fn is_green(r: u8, g: u8, b: u8) -> bool {
    let (h, s, v) = hsv(r, g, b);
    (70.0..=220.0).contains(&h) && s >= 60.0 && (10.0..=230.0).contains(&v)
}

struct Blob {
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    area: u32,
}

/// Find the "!" above a wild Eleon. Returns the ground point under the closest
/// one as fractions of the screen (0..1), or None.
pub fn find_marker(frame: &Frame) -> Option<(f32, f32)> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return None;
    }
    let mut mask = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let (r, g, b) = frame.pixel(x, y);
            if is_orange(r, g, b) {
                mask[y * w + x] = true;
            }
        }
    }
    // Connected components (8-neighbourhood) with an explicit stack.
    let mut seen = vec![false; w * h];
    let mut blobs = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if !mask[start] || seen[start] {
            continue;
        }
        stack.push(start);
        seen[start] = true;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (w, 0usize, h, 0usize);
        let (mut sum_x, mut sum_y, mut count) = (0f64, 0f64, 0u32);
        while let Some(idx) = stack.pop() {
            let x = idx % w;
            let y = idx / w;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            sum_x += x as f64;
            sum_y += y as f64;
            count += 1;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let ni = ny as usize * w + nx as usize;
                    if mask[ni] && !seen[ni] {
                        seen[ni] = true;
                        stack.push(ni);
                    }
                }
            }
        }
        if count < 8 {
            continue;
        }
        blobs.push(Blob {
            cx: (sum_x / count as f64) as f32,
            cy: (sum_y / count as f64) as f32,
            w: (max_x - min_x + 1) as f32,
            h: (max_y - min_y + 1) as f32,
            area: count,
        });
    }
    let _ = |b: &Blob| b.area; // area is kept for debugging/extension

    let mut best: Option<(f32, f32, f32)> = None;
    for bar in &blobs {
        if bar.h < 1.6 * bar.w || !(0.08..0.92).contains(&(bar.cy / h as f32)) {
            continue;
        }
        for dot in &blobs {
            let dy = dot.cy - bar.cy;
            if (dot.cx - bar.cx).abs() <= bar.w
                && dy > 0.5 * bar.h
                && dy < 1.4 * bar.h
                && dot.h < 0.6 * bar.h
                && dot.w <= 1.3 * bar.w
            {
                let frac_x = bar.cx / w as f32;
                let frac_y = (dot.cy + bar.h) / h as f32;
                let dist = (frac_x - 0.5).powi(2) + (frac_y - 0.5).powi(2);
                if best.map(|b| dist < b.2).unwrap_or(true) {
                    best = Some((frac_x, frac_y, dist));
                }
                break;
            }
        }
    }
    best.map(|(x, y, _)| (x, y))
}

/// How grassy each of the eight ways looks, near and a bit further out (0..1).
pub fn grass_scores(frame: &Frame) -> [f32; 8] {
    let small = frame.resized(960, 540);
    let (w, h) = (small.width, small.height);
    if w < 8 || h < 8 {
        return [0.0; 8];
    }
    // Luminance gradient -> "blades".
    let mut lum = vec![0i32; w * h];
    for y in 0..h {
        for x in 0..w {
            lum[y * w + x] = small.luminance(x, y) as i32;
        }
    }
    let mut blade = vec![false; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let gx = (lum[i - w + 1] + 2 * lum[i + 1] + lum[i + w + 1])
                - (lum[i - w - 1] + 2 * lum[i - 1] + lum[i + w - 1]);
            let gy = (lum[i + w - 1] + 2 * lum[i + w] + lum[i + w + 1])
                - (lum[i - w - 1] + 2 * lum[i - w] + lum[i - w + 1]);
            if gx.abs() + gy.abs() > 150 {
                blade[i] = true;
            }
        }
    }
    // Dilate the blades by 2 pixels so thin edges count as grass texture.
    let mut dilated = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if !blade[y * w + x] {
                continue;
            }
            let y0 = y.saturating_sub(2);
            let y1 = (y + 2).min(h - 1);
            let x0 = x.saturating_sub(2);
            let x1 = (x + 2).min(w - 1);
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    dilated[yy * w + xx] = true;
                }
            }
        }
    }
    // Grass = blade texture AND green colour.
    let mut grass = vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            if !dilated[y * w + x] {
                continue;
            }
            let (r, g, b) = small.pixel(x, y);
            if is_green(r, g, b) {
                grass[y * w + x] = 1;
            }
        }
    }
    // Summed-area table for fast rectangle sums.
    let sw = w + 1;
    let mut sat = vec![0u32; sw * (h + 1)];
    for y in 0..h {
        let mut row = 0u32;
        for x in 0..w {
            row += grass[y * w + x];
            sat[(y + 1) * sw + x + 1] = sat[y * sw + x + 1] + row;
        }
    }
    let rect_mean = |x0: i32, y0: i32, x1: i32, y1: i32| -> f32 {
        let x0 = x0.clamp(0, w as i32) as usize;
        let y0 = y0.clamp(0, h as i32) as usize;
        let x1 = x1.clamp(0, w as i32) as usize;
        let y1 = y1.clamp(0, h as i32) as usize;
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let sum = sat[y1 * sw + x1] + sat[y0 * sw + x0] - sat[y0 * sw + x1] - sat[y1 * sw + x0];
        sum as f32 / ((x1 - x0) * (y1 - y0)) as f32
    };

    let mut scores = [0f32; 8];
    for (i, (right, down)) in WAYS.iter().enumerate() {
        let len = ((right * right + down * down) as f32).sqrt();
        let mut lowest = f32::MAX;
        for reach in [1.0f32, 1.5] {
            let cx = (480.0 + right.clone() as f32 / len * 140.0 * reach) as i32;
            let cy = (270.0 + down.clone() as f32 / len * 95.0 * reach) as i32;
            let mean = rect_mean(cx - 40, cy - 30, cx + 40, cy + 30);
            lowest = lowest.min(mean);
        }
        scores[i] = lowest;
    }
    scores
}

/// Keys that walk from the middle of the screen toward (x, y), diagonals included.
pub fn towards(x: f32, y: f32) -> Vec<char> {
    let dx = (x - 0.5) * 16.0;
    let dy = (y - 0.5) * 9.0;
    let big = dx.abs().max(dy.abs());
    let mut keys = Vec::new();
    if dx.abs() > 0.4 * big {
        keys.push(if dx > 0.0 { 'd' } else { 'a' });
    }
    if dy.abs() > 0.4 * big {
        keys.push(if dy > 0.0 { 's' } else { 'w' });
    }
    keys
}

/// Pick movement keys for pacing on the spot, preferring grass.
pub fn wander_keys(scores: &[f32; 8], grass_level: f32, rng: &mut Rng) -> Vec<char> {
    let grassy: Vec<(i32, i32)> = WAYS
        .iter()
        .zip(scores.iter())
        .filter(|(_, score)| **score >= grass_level)
        .map(|(way, _)| *way)
        .collect();
    let right: i32 = grassy.iter().map(|w| w.0).sum();
    let down: i32 = grassy.iter().map(|w| w.1).sum();
    if grassy.len() <= 5 && (right != 0 || down != 0) {
        // Clearly at an edge of the patch: step back in.
        return towards(0.5 + right as f32 / 16.0, 0.5 + down as f32 / 9.0);
    }
    // Random direction, mostly staying inside grass. One step is undone by the
    // next random step, and the timing is random, so no pattern forms.
    if !grassy.is_empty() && rng.below(4) != 0 {
        let (r, d) = *rng.pick(&grassy).unwrap();
        let horizontal = if d == 0 {
            true
        } else if r == 0 {
            false
        } else {
            rng.below(2) == 0
        };
        if horizontal {
            vec![if r >= 0 { 'd' } else { 'a' }]
        } else {
            vec![if d >= 0 { 's' } else { 'w' }]
        }
    } else {
        let keys = ['w', 'a', 's', 'd'];
        vec![*rng.pick(&keys).unwrap()]
    }
}

/// Small greyscale copy of the screen for spot-the-difference checks.
pub fn thumbnail(frame: &Frame) -> Vec<i32> {
    let small = frame.resized(96, 54);
    small
        .bgra
        .chunks_exact(4)
        .map(|px| {
            ((px[2] as u32 * 299 + px[1] as u32 * 587 + px[0] as u32 * 114) / 1000) as i32
        })
        .collect()
}

/// Mean absolute difference between two thumbnails.
pub fn mean_abs_diff(a: &[i32], b: &[i32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return f32::MAX;
    }
    let sum: i64 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| (*x as i64 - *y as i64).abs())
        .sum();
    sum as f32 / a.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(w: usize, h: usize, r: u8, g: u8, b: u8) -> Frame {
        let mut f = Frame::new(w, h);
        for px in f.bgra.chunks_exact_mut(4) {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = 255;
        }
        f
    }

    fn fill_rect(f: &mut Frame, x0: usize, y0: usize, x1: usize, y1: usize, r: u8, g: u8, b: u8) {
        for y in y0..y1.min(f.height) {
            for x in x0..x1.min(f.width) {
                let i = (y * f.width + x) * 4;
                f.bgra[i] = b;
                f.bgra[i + 1] = g;
                f.bgra[i + 2] = r;
            }
        }
    }

    #[test]
    fn hsv_matches_expected_ranges() {
        let (h, s, v) = hsv(255, 140, 0);
        assert!((h - 33.0).abs() < 2.0, "hue {h}");
        assert!(s > 200.0 && v > 200.0);
    }

    #[test]
    fn finds_exclamation_marker() {
        let mut f = filled(640, 360, 10, 10, 30);
        // orange "!" bar and its dot at x ~ 404
        fill_rect(&mut f, 400, 120, 408, 170, 255, 140, 0);
        fill_rect(&mut f, 401, 180, 407, 184, 255, 140, 0);
        let marker = find_marker(&f).expect("marker");
        assert!((marker.0 - 404.0 / 640.0).abs() < 0.01, "x {}", marker.0);
        assert!((marker.1 - (182.0 + 50.0) / 360.0).abs() < 0.02, "y {}", marker.1);
    }

    #[test]
    fn ignores_lone_orange_blob() {
        let mut f = filled(640, 360, 10, 10, 30);
        fill_rect(&mut f, 400, 120, 408, 170, 255, 140, 0);
        assert!(find_marker(&f).is_none());
    }

    #[test]
    fn picks_closest_marker() {
        let mut f = filled(640, 360, 10, 10, 30);
        // far left marker
        fill_rect(&mut f, 60, 120, 68, 170, 255, 140, 0);
        fill_rect(&mut f, 61, 180, 67, 184, 255, 140, 0);
        // one near the middle (slightly right and below)
        fill_rect(&mut f, 330, 150, 338, 200, 255, 140, 0);
        fill_rect(&mut f, 331, 210, 337, 214, 255, 140, 0);
        let marker = find_marker(&f).expect("marker");
        assert!((marker.0 - 334.0 / 640.0).abs() < 0.01);
    }

    #[test]
    fn grass_scores_need_green_and_edges() {
        // flat green: colour is right but there is no blade texture
        let flat = filled(960, 540, 40, 130, 50);
        for score in grass_scores(&flat) {
            assert_eq!(score, 0.0);
        }
        // green with vertical dark blades everywhere
        let mut grass = filled(960, 540, 40, 130, 50);
        for y in 0..540 {
            for x in (0..960).step_by(6) {
                fill_rect(&mut grass, x, y, x + 2, y + 1, 15, 45, 20);
            }
        }
        for score in grass_scores(&grass) {
            assert!(score > 0.2, "grass score {score}");
        }
        // grey with blades everywhere is not grass
        let mut concrete = filled(960, 540, 120, 120, 120);
        for y in 0..540 {
            for x in (0..960).step_by(6) {
                fill_rect(&mut concrete, x, y, x + 2, y + 1, 40, 40, 40);
            }
        }
        for score in grass_scores(&concrete) {
            assert_eq!(score, 0.0);
        }
    }

    #[test]
    fn towards_returns_expected_keys() {
        assert!(towards(0.5, 0.5).is_empty());
        assert_eq!(towards(0.9, 0.5), vec!['d']);
        assert_eq!(towards(0.1, 0.5), vec!['a']);
        assert_eq!(towards(0.5, 0.9), vec!['s']);
        assert_eq!(towards(0.5, 0.1), vec!['w']);
        assert_eq!(towards(0.95, 0.1), vec!['d', 'w']);
    }

    #[test]
    fn wander_steps_back_in_at_edges() {
        let mut rng = Rng::new(1);
        let mut scores = [0f32; 8];
        scores[2] = 0.9; // only right looks grassy
        let keys = wander_keys(&scores, 0.2, &mut rng);
        assert_eq!(keys, vec!['d']);
        let none = [0f32; 8];
        let keys = wander_keys(&none, 0.2, &mut rng);
        assert_eq!(keys.len(), 1);
        assert!("wasd".contains(keys[0]));
    }

    #[test]
    fn thumbnail_detects_change() {
        let a = filled(96, 54, 50, 50, 50);
        let mut b = a.clone();
        assert_eq!(mean_abs_diff(&thumbnail(&a), &thumbnail(&b)), 0.0);
        fill_rect(&mut b, 0, 0, 96, 27, 200, 200, 200);
        assert!(mean_abs_diff(&thumbnail(&a), &thumbnail(&b)) > 20.0);
    }

    #[test]
    fn threshold_makes_white_text_black() {
        let mut f = filled(10, 10, 20, 20, 20);
        fill_rect(&mut f, 2, 2, 4, 4, 240, 240, 240);
        let t = f.thresholded(170);
        assert_eq!(t.pixel(2, 2), (0, 0, 0));
        assert_eq!(t.pixel(8, 8), (255, 255, 255));
    }

    #[test]
    fn crop_and_resize() {
        let f = filled(200, 100, 10, 20, 30);
        let c = f.crop(-10, -10, 50, 50);
        assert_eq!((c.width, c.height), (40, 40));
        let empty = f.crop(500, 500, 10, 10);
        assert_eq!(empty.width, 0);
        let up = f.crop(0, 0, 20, 10).upscaled(3);
        assert_eq!((up.width, up.height), (60, 30));
    }
}
