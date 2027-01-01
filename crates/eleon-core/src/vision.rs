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

/// Green ground (grass, both tall and short). Purple stone, tan paths, water
/// and flowers do not count.
fn is_grass_color(r: u8, g: u8, b: u8) -> bool {
    let (h, s, v) = hsv(r, g, b);
    (65.0..=165.0).contains(&h) && s >= 65.0 && v >= 25.0
}

/// White (a clock or countdown digit) or orange (a countdown digit drawn in
/// the same colour as the "!" marker).
fn is_timer_color(r: u8, g: u8, b: u8) -> bool {
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    if mn >= 175 && mx - mn <= 55 {
        return true;
    }
    let (h, s, v) = hsv(r, g, b);
    (6.0..=48.0).contains(&h) && s >= 140.0 && v >= 160.0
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

/// How grassy the ground looks in each of the eight ways around the
/// character (0..1), checked near the feet and a bit further out.
pub fn grass_scores(frame: &Frame) -> [f32; 8] {
    let small = frame.resized(960, 540);
    let (w, h) = (small.width, small.height);
    if w < 8 || h < 8 {
        return [0.0; 8];
    }
    // Summed-area table of green ground pixels for fast rectangle sums.
    let sw = w + 1;
    let mut sat = vec![0u32; sw * (h + 1)];
    for y in 0..h {
        let mut row = 0u32;
        for x in 0..w {
            let (r, g, b) = small.pixel(x, y);
            if is_grass_color(r, g, b) {
                row += 1;
            }
            sat[(y + 1) * sw + x + 1] = sat[y * sw + x + 1] + row;
        }
    }
    let rect_mean = |x0: f32, y0: f32, x1: f32, y1: f32| -> f32 {
        let x0 = ((x0 * w as f32).round() as i32).clamp(0, w as i32) as usize;
        let y0 = ((y0 * h as f32).round() as i32).clamp(0, h as i32) as usize;
        let x1 = ((x1 * w as f32).round() as i32).clamp(0, w as i32) as usize;
        let y1 = ((y1 * h as f32).round() as i32).clamp(0, h as i32) as usize;
        if x1 <= x0 || y1 <= y0 {
            return 0.0;
        }
        let sum = sat[y1 * sw + x1] + sat[y0 * sw + x0] - sat[y0 * sw + x1] - sat[y1 * sw + x0];
        sum as f32 / ((x1 - x0) * (y1 - y0)) as f32
    };

    let mut scores = [0f32; 8];
    for (i, (right, down)) in WAYS.iter().enumerate() {
        let (r, d) = (*right as f32, *down as f32);
        let mut lowest = f32::MAX;
        for reach in [1.0f32, 1.5] {
            // The far check is skipped toward the camera, where the party
            // HUD sits at the bottom of the screen.
            if reach > 1.0 && d > 0.0 {
                continue;
            }
            let cx = 0.50 + r * 0.155 * reach;
            let cy = 0.52 + d * 0.125 * reach;
            lowest = lowest.min(rect_mean(cx - 0.045, cy - 0.035, cx + 0.045, cy + 0.035));
        }
        scores[i] = lowest;
    }
    scores
}

/// Find a small clock or countdown marker over the grass: the marker that
/// shows how long until a wild Eleon spot turns back into an "!". Returns
/// the ground point under the closest one as fractions of the screen, or None.
pub fn find_timer(frame: &Frame) -> Option<(f32, f32)> {
    let small = frame.resized(960, 540);
    let (w, h) = (small.width, small.height);
    if w < 8 || h < 8 {
        return None;
    }
    let hf = h as f32;
    let (min_h, max_h) = (0.022 * hf, 0.060 * hf);
    let (min_w, max_w) = (0.012 * hf, 0.075 * hf);
    // White or orange pixels in the play area only (not the top bar, the
    // bottom HUD or the top corner panels).
    let mut mask = vec![false; w * h];
    for y in 0..h {
        let fy = y as f32 / hf;
        if !(0.12..=0.60).contains(&fy) {
            continue;
        }
        for x in 0..w {
            let fx = x as f32 / w as f32;
            if !(0.06..=0.94).contains(&fx) {
                continue;
            }
            if fy < 0.26 && (fx < 0.18 || fx > 0.78) {
                continue;
            }
            let (r, g, b) = small.pixel(x, y);
            if is_timer_color(r, g, b) {
                mask[y * w + x] = true;
            }
        }
    }
    // Connected components (8-neighbourhood) with an explicit stack.
    let mut seen = vec![false; w * h];
    let mut best: Option<(f32, f32, f32)> = None;
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if !mask[start] || seen[start] {
            continue;
        }
        stack.push(start);
        seen[start] = true;
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (w, 0usize, h, 0usize);
        let mut count = 0u32;
        while let Some(idx) = stack.pop() {
            let x = idx % w;
            let y = idx / w;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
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
        if count < 20 {
            continue;
        }
        let bw = (max_x - min_x + 1) as f32;
        let bh = (max_y - min_y + 1) as f32;
        let aspect = bw / bh;
        if bh < min_h || bh > max_h || bw < min_w || bw > max_w {
            continue;
        }
        if !(0.30..=1.8).contains(&aspect) {
            continue;
        }
        let fill = (count as f32) / (bw * bh);
        // A clock or digit is a solid little shape, not a ragged edge of
        // other white game art (clothes, banners).
        if fill < 0.22 || (aspect > 0.55 && fill < 0.35) {
            continue;
        }
        // It must float over grass: the ground right under it is green.
        let y0 = max_y + 1;
        let y1 = (max_y + 1 + (bh as usize * 3) / 2).min(h);
        let (mut green, mut total) = (0u32, 0u32);
        for yy in y0..y1 {
            for xx in min_x..=max_x {
                total += 1;
                let (r, g, b) = small.pixel(xx, yy);
                if is_grass_color(r, g, b) {
                    green += 1;
                }
            }
        }
        if total == 0 || (green as f32) / (total as f32) < 0.45 {
            continue;
        }
        let fx = (min_x + max_x) as f32 / 2.0 / w as f32;
        let fy = (min_y + max_y) as f32 / 2.0 / hf;
        let dist = (fx - 0.5).powi(2) + (fy - 0.5).powi(2);
        if best.map(|b| dist < b.2).unwrap_or(true) {
            let ground = ((max_y + 1) as f32 + 0.8 * bh) / hf;
            best = Some((fx, ground, dist));
        }
    }
    best.map(|(x, y, _)| (x, y))
}

/// True when a clock marker's ground point is close to the character (the
/// middle of the screen), so the hunter stands there and taps A and D in
/// place until the countdown starts.
pub fn on_spot(x: f32, y: f32) -> bool {
    (x - 0.5).abs() <= 0.13 && y >= 0.53
}

/// Keys for one diagonal pacing step (0 = up-right, 1 = down-right,
/// 2 = down-left, 3 = up-left). Empty when that way is not grassy, so the
/// hunter steps toward thicker grass instead.
pub fn diagonal_keys(scores: &[f32; 8], grass_level: f32, dir: usize) -> Vec<char> {
    let way = [1usize, 3, 5, 7][dir % 4];
    if scores[way] < grass_level {
        return Vec::new();
    }
    let (right, down) = WAYS[way];
    let mut keys = Vec::new();
    if right != 0 {
        keys.push(if right > 0 { 'd' } else { 'a' });
    }
    if down != 0 {
        keys.push(if down > 0 { 's' } else { 'w' });
    }
    keys.sort_unstable();
    keys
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

/// Pick movement keys for pacing on the spot, staying inside the grass.
/// Returns no keys when there is no grass to step on, so the hunter waits
/// instead of walking off the patch.
pub fn wander_keys(scores: &[f32; 8], grass_level: f32, rng: &mut Rng) -> Vec<char> {
    let best = scores.iter().copied().fold(0.0f32, f32::max);
    if best < grass_level {
        return Vec::new();
    }
    // Only use ways with good grass (not the thin edge of the patch).
    let keep = (best * 0.6).max(grass_level);
    let grassy: Vec<(i32, i32)> = WAYS
        .iter()
        .zip(scores.iter())
        .filter(|(_, score)| **score >= keep)
        .map(|(way, _)| *way)
        .collect();
    let right: i32 = grassy.iter().map(|w| w.0).sum();
    let down: i32 = grassy.iter().map(|w| w.1).sum();
    if grassy.len() <= 5 && (right != 0 || down != 0) {
        // Near an edge of the patch: step back toward the thick grass.
        return towards(0.5 + right as f32 / 16.0, 0.5 + down as f32 / 9.0);
    }
    if grassy.is_empty() {
        return Vec::new();
    }
    // Random direction from the best grass ways. One step is undone by the
    // next random step, and the timing is random, so no pattern forms.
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
    fn grass_scores_need_green_ground() {
        // Flat green ground counts as grass, blades or not.
        let lawn = filled(960, 540, 65, 175, 60);
        for score in grass_scores(&lawn) {
            assert!(score > 0.9, "lawn score {score}");
        }
        // Tall grass with blades counts as well.
        let mut grass = filled(960, 540, 60, 160, 50);
        for y in 0..540 {
            for x in (0..960).step_by(6) {
                fill_rect(&mut grass, x, y, x + 2, y + 1, 20, 60, 25);
            }
        }
        for score in grass_scores(&grass) {
            assert!(score > 0.5, "grass score {score}");
        }
        // Grey stone and purple walls are not grass.
        let concrete = filled(960, 540, 120, 120, 120);
        let wall = filled(960, 540, 120, 80, 160);
        let path = filled(960, 540, 185, 156, 76);
        for frame in [&concrete, &wall, &path] {
            for score in grass_scores(frame) {
                assert_eq!(score, 0.0);
            }
        }
        // Grass on the right only: the right side scores, the left does not.
        let mut edge = filled(960, 540, 120, 80, 160);
        fill_rect(&mut edge, 480, 0, 960, 540, 65, 175, 60);
        let scores = grass_scores(&edge);
        assert!(scores[2] > 0.5, "right {}", scores[2]);
        assert!(scores[6] < 0.1, "left {}", scores[6]);
    }

    #[test]
    fn finds_clock_over_grass() {
        // Green ground with a small white clock floating over it.
        let mut f = filled(960, 540, 65, 175, 60);
        fill_rect(&mut f, 596, 236, 620, 260, 240, 240, 240);
        let timer = find_timer(&f).expect("timer");
        assert!((timer.0 - 608.0 / 960.0).abs() < 0.02, "x {}", timer.0);
        assert!(timer.1 > 260.0 / 540.0, "y {}", timer.1);
        // A small orange digit (a countdown) is also a timer.
        let mut g = filled(960, 540, 65, 175, 60);
        fill_rect(&mut g, 400, 190, 412, 216, 255, 140, 0);
        assert!(find_timer(&g).is_some());
    }

    #[test]
    fn ignores_other_white_and_orange_blobs() {
        // Over grey stone, not grass.
        let mut stone = filled(960, 540, 120, 120, 120);
        fill_rect(&mut stone, 596, 236, 620, 260, 240, 240, 240);
        assert!(find_timer(&stone).is_none());
        // Tiny white flower.
        let mut flower = filled(960, 540, 65, 175, 60);
        fill_rect(&mut flower, 600, 236, 607, 243, 240, 240, 240);
        assert!(find_timer(&flower).is_none());
        // Player hair: big white blob over the character, not grass below.
        let mut hair = filled(960, 540, 65, 175, 60);
        fill_rect(&mut hair, 420, 250, 540, 340, 240, 240, 240);
        assert!(find_timer(&hair).is_none());
        // White UI text in the top right corner panel.
        let mut ui = filled(960, 540, 65, 175, 60);
        fill_rect(&mut ui, 820, 100, 844, 124, 240, 240, 240);
        assert!(find_timer(&ui).is_none());
    }

    #[test]
    fn finds_when_the_clock_is_on_the_spot() {
        assert!(on_spot(0.5, 0.6));
        assert!(on_spot(0.58, 0.54));
        assert!(!on_spot(0.80, 0.6));
        assert!(!on_spot(0.5, 0.4));
    }

    #[test]
    fn diagonal_keys_follow_the_grass() {
        let all = [0.9f32; 8];
        assert_eq!(diagonal_keys(&all, 0.2, 0), vec!['d', 'w']);
        assert_eq!(diagonal_keys(&all, 0.2, 1), vec!['d', 's']);
        assert_eq!(diagonal_keys(&all, 0.2, 2), vec!['a', 's']);
        assert_eq!(diagonal_keys(&all, 0.2, 3), vec!['a', 'w']);
        // Opposite directions: a+s flips to d+w.
        let a = diagonal_keys(&all, 0.2, 2);
        let b = diagonal_keys(&all, 0.2, 0);
        assert_eq!(a.len(), 2);
        assert_eq!(b.len(), 2);
        // No grass in that way: empty.
        let none = [0f32; 8];
        assert!(diagonal_keys(&none, 0.2, 2).is_empty());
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
        // No grass anywhere: stand still, never step blindly.
        let none = [0f32; 8];
        assert!(wander_keys(&none, 0.2, &mut rng).is_empty());
        // Only weak grass at the very edge: also stay still.
        let mut weak = [0f32; 8];
        weak[0] = 0.1;
        assert!(wander_keys(&weak, 0.2, &mut rng).is_empty());
        // Grass all around: one step in some direction.
        let all = [0.9f32; 8];
        let keys = wander_keys(&all, 0.2, &mut rng);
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
