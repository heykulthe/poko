//! A tiny anti-aliased RGBA drawing kit for the control panel (macOS look):
//! rounded rectangles, soft shadows, circles, polygons, strokes and text.
//! Coordinates are logical points; `s` is the HiDPI scale.

use crate::art::{rgba, Canvas};
use crate::text::{self, Weight};

pub struct Ui {
    pub w: usize,
    pub h: usize,
    pub s: f32,
    pub px: Vec<u32>,
    /// Dry run: draw calls only hash their parameters into `sig` (no pixels).
    /// Running the same page code dry tells cheaply whether a redraw would
    /// change anything.
    pub dry: bool,
    pub sig: u64,
    /// opacity multiplier for everything drawn (fades)
    pub alpha: f32,
    /// only these pixels are drawn (x0, y0, x1, y1), for partial redraws
    pub clip: (i32, i32, i32, i32),
}

#[inline]
fn mix(dst: u32, src: u32, a: f32) -> u32 {
    if a >= 0.999 {
        return src;
    }
    let ch = |sh: u32| -> u32 {
        let d = ((dst >> sh) & 0xff) as f32;
        let s = ((src >> sh) & 0xff) as f32;
        ((d + (s - d) * a).round() as u32) << sh
    };
    ch(16) | ch(8) | ch(0)
}

impl Ui {
    pub fn new(lw: usize, lh: usize, s: f32) -> Ui {
        let (w, h) = ((lw as f32 * s) as usize, (lh as f32 * s) as usize);
        Ui { w, h, s, px: vec![0xffffff; w * h], dry: false, sig: 0, alpha: 1.0, clip: (0, 0, w as i32, h as i32) }
    }

    /// Draw only inside this logical rectangle (expanded to whole pixels); `None` = everywhere.
    pub fn set_clip(&mut self, r: Option<(f32, f32, f32, f32)>) {
        self.clip = match r {
            Some((x, y, w, h)) => {
                let s = self.s;
                (
                    ((x * s).floor() as i32).clamp(0, self.w as i32),
                    ((y * s).floor() as i32).clamp(0, self.h as i32),
                    (((x + w) * s).ceil() as i32).clamp(0, self.w as i32),
                    (((y + h) * s).ceil() as i32).clamp(0, self.h as i32),
                )
            }
            None => (0, 0, self.w as i32, self.h as i32),
        };
    }

    /// FNV-1a over the bytes of a draw call (dry runs).
    #[inline]
    fn mix_sig(&mut self, bytes: &[u8]) {
        let mut h = self.sig ^ 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        self.sig = h;
    }

    #[inline]
    fn mix_f(&mut self, tag: u8, v: &[f32], c: u32) {
        let mut b = Vec::with_capacity(v.len() * 4 + 5);
        b.push(tag);
        for x in v {
            b.extend_from_slice(&x.to_bits().to_le_bytes());
        }
        b.extend_from_slice(&c.to_le_bytes());
        self.mix_sig(&b);
    }

    /// Start a dry run (hash only) or a real one.
    pub fn begin(&mut self, dry: bool) {
        self.dry = dry;
        self.sig = 0;
    }

    #[inline]
    fn put(&mut self, x: i32, y: i32, c: u32, a: f32) {
        let a = a * self.alpha;
        let (cx0, cy0, cx1, cy1) = self.clip;
        if self.dry || a <= 0.0 || x < cx0 || y < cy0 || x >= cx1 || y >= cy1 {
            return;
        }
        let i = y as usize * self.w + x as usize;
        self.px[i] = mix(self.px[i], c, a.min(1.0));
    }

    pub fn fill(&mut self, c: u32) {
        if self.dry {
            return self.mix_f(0, &[], c);
        }
        let (x0, y0, x1, y1) = self.clip;
        if (x0, y0, x1, y1) == (0, 0, self.w as i32, self.h as i32) {
            self.px.fill(c);
            return;
        }
        for y in y0..y1 {
            let r = y as usize * self.w;
            self.px[r + x0 as usize..r + x1 as usize].fill(c);
        }
    }

    /// Signed-distance rounded rectangle with a coverage callback.
    fn sdf_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, pad: f32, mut f: impl FnMut(f32) -> f32, c: u32) {
        if self.dry {
            // the coverage function differs per caller; sample it to tell them apart
            let probe = [f(-1.0), f(0.0), f(0.7), f(3.0)];
            return self.mix_f(1, &[x, y, w, h, r, pad, probe[0], probe[1], probe[2], probe[3]], c);
        }
        let s = self.s;
        let (x0, y0) = (((x - pad) * s).floor() as i32, ((y - pad) * s).floor() as i32);
        let (x1, y1) = (((x + w + pad) * s).ceil() as i32, ((y + h + pad) * s).ceil() as i32);
        let (cx, cy) = ((x + w / 2.0) * s, (y + h / 2.0) * s);
        let (hx, hy) = (w / 2.0 * s, h / 2.0 * s);
        let rr = (r * s).min(hx).min(hy);
        for py in y0.max(self.clip.1)..y1.min(self.clip.3) {
            for px in x0.max(self.clip.0)..x1.min(self.clip.2) {
                let qx = ((px as f32 + 0.5) - cx).abs() - (hx - rr);
                let qy = ((py as f32 + 0.5) - cy).abs() - (hy - rr);
                // the sqrt only matters near the rounded corners and edges
                let out = if qx > 0.0 || qy > 0.0 { (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - rr } else { qx.max(qy) - rr };
                let a = f(out);
                if a > 0.0 {
                    self.put(px, py, c, a);
                }
            }
        }
    }

    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        if self.dry {
            return self.sdf_rect(x, y, w, h, r, 1.0, |d| (0.5 - d).clamp(0.0, 1.0), c);
        }
        // Opaque fast path: in rows away from the rounded corners the fully
        // covered middle is an exact span, filled with one memset; only the
        // anti-aliased rim goes through the distance function.
        let s = self.s;
        let (cx, cy) = ((x + w / 2.0) * s, (y + h / 2.0) * s);
        let (hx, hy) = (w / 2.0 * s, h / 2.0 * s);
        let rr = (r * s).min(hx).min(hy);
        let m = (rr - 0.5).min(0.0);
        let (x0, x1) = (((x - 1.0) * s).floor() as i32, ((x + w + 1.0) * s).ceil() as i32);
        let (y0, y1) = (((y - 1.0) * s).floor() as i32, ((y + h + 1.0) * s).ceil() as i32);
        for py in y0.max(self.clip.1)..y1.min(self.clip.3) {
            let qy = ((py as f32 + 0.5) - cy).abs() - (hy - rr);
            // interior columns for this row (if the row is clear of the corners)
            let (ia, ib) = if qy <= m {
                let half = hx - rr + m;
                (((cx - half) - 0.5).ceil() as i32, ((cx + half) - 0.5).floor() as i32)
            } else {
                (1, 0)
            };
            let row = py as usize * self.w;
            for px in x0.max(self.clip.0)..x1.min(self.clip.2) {
                if px >= ia && px <= ib {
                    continue;
                }
                let qx = ((px as f32 + 0.5) - cx).abs() - (hx - rr);
                let out = if qx > 0.0 || qy > 0.0 { (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - rr } else { qx.max(qy) - rr };
                let a = (0.5 - out).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.put(px, py, c, a);
                }
            }
            let (a0, b0) = (ia.max(x0).max(self.clip.0), ib.min(x1 - 1).min(self.clip.2 - 1));
            if a0 <= b0 {
                if self.alpha >= 0.999 {
                    self.px[row + a0 as usize..=row + b0 as usize].fill(c);
                } else {
                    // fading in: the inside fades with the rim (it used to pop in solid)
                    let a = self.alpha;
                    for v in &mut self.px[row + a0 as usize..=row + b0 as usize] {
                        *v = mix(*v, c, a);
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn rrect_a(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, alpha: f32) {
        self.sdf_rect(x, y, w, h, r, 1.0, |d| (0.5 - d).clamp(0.0, 1.0) * alpha, c);
    }

    pub fn rstroke(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, width: f32) {
        let ws = width * self.s;
        let cov = move |d: f32| ((0.5 - d).clamp(0.0, 1.0) - (0.5 - d - ws).clamp(0.0, 1.0)).max(0.0);
        if self.dry {
            return self.sdf_rect(x, y, w, h, r, 1.0, cov, c);
        }
        // Only the rim: rows away from the top/bottom edges skip their middle
        // (a card border used to evaluate the distance for every pixel inside).
        let s = self.s;
        let (cx, cy) = ((x + w / 2.0) * s, (y + h / 2.0) * s);
        let (hx, hy) = (w / 2.0 * s, h / 2.0 * s);
        let rr = (r * s).min(hx).min(hy);
        let band = ws + 2.0;
        let (x0, x1) = (((x - 1.0) * s).floor() as i32, ((x + w + 1.0) * s).ceil() as i32);
        let (y0, y1) = (((y - 1.0) * s).floor() as i32, ((y + h + 1.0) * s).ceil() as i32);
        for py in y0.max(self.clip.1)..y1.min(self.clip.3) {
            let dy = ((py as f32 + 0.5) - cy).abs();
            let qy = dy - (hy - rr);
            let (ia, ib) = if dy < hy - rr.max(band) - 1.0 { ((cx - hx + band).ceil() as i32, (cx + hx - band).floor() as i32) } else { (1, 0) };
            for px in x0.max(self.clip.0)..x1.min(self.clip.2) {
                if px >= ia && px <= ib {
                    continue;
                }
                let qx = ((px as f32 + 0.5) - cx).abs() - (hx - rr);
                let out = if qx > 0.0 || qy > 0.0 { (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - rr } else { qx.max(qy) - rr };
                let a = cov(out);
                if a > 0.0 {
                    self.put(px, py, c, a);
                }
            }
        }
    }

    /// Soft drop shadow (like NSView shadows).
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, alpha: f32) {
        let b = blur * self.s;
        self.sdf_rect(x, y + blur * 0.35, w, h, r, blur * 1.5, |d| {
            if d <= 0.0 {
                alpha
            } else {
                let t = (1.0 - d / b).clamp(0.0, 1.0);
                alpha * t * t
            }
        }, 0x000000);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: u32) {
        self.rrect(cx - r, cy - r, r * 2.0, r * 2.0, r, c);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, c: u32, width: f32) {
        self.rstroke(cx - r, cy - r, r * 2.0, r * 2.0, r, c, width);
    }

    /// Anti-aliased polygon (4x4 supersampling).
    pub fn poly(&mut self, pts: &[(f32, f32)], c: u32) {
        if self.dry {
            let v: Vec<f32> = pts.iter().flat_map(|p| [p.0, p.1]).collect();
            return self.mix_f(2, &v, c);
        }
        let s = self.s;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let inside = |x: f32, y: f32| {
            let mut ins = false;
            let n = pts.len();
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = (pts[i].0 * s, pts[i].1 * s);
                let (xj, yj) = (pts[j].0 * s, pts[j].1 * s);
                if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                    ins = !ins;
                }
                j = i;
            }
            ins
        };
        for py in ((y0 * s).floor() as i32).max(self.clip.1)..((y1 * s).ceil() as i32).min(self.clip.3) {
            for px in ((x0 * s).floor() as i32).max(self.clip.0)..((x1 * s).ceil() as i32).min(self.clip.2) {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        if inside(px as f32 + (sx as f32 + 0.5) / 4.0, py as f32 + (sy as f32 + 0.5) / 4.0) {
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    self.put(px, py, c, n as f32 / 16.0);
                }
            }
        }
    }

    /// Round-capped line segment.
    pub fn seg(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: u32) {
        if self.dry {
            return self.mix_f(3, &[a.0, a.1, b.0, b.1, width], c);
        }
        let s = self.s;
        let (ax, ay, bx, by) = (a.0 * s, a.1 * s, b.0 * s, b.1 * s);
        let r = width * s / 2.0;
        let (x0, x1) = ((ax.min(bx) - r - 1.0) as i32, (ax.max(bx) + r + 1.0) as i32);
        let (y0, y1) = ((ay.min(by) - r - 1.0) as i32, (ay.max(by) + r + 1.0) as i32);
        let (dx, dy) = (bx - ax, by - ay);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        for py in y0.max(self.clip.1)..y1.min(self.clip.3) {
            for px in x0.max(self.clip.0)..x1.min(self.clip.2) {
                let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
                let t = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
                let (qx, qy) = (ax + dx * t - x, ay + dy * t - y);
                let d = (qx * qx + qy * qy).sqrt() - r;
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.put(px, py, c, a);
                }
            }
        }
    }

    pub fn hline(&mut self, x: f32, y: f32, w: f32, c: u32) {
        if self.dry {
            return self.mix_f(4, &[x, y, w], c);
        }
        let s = self.s;
        let py = (y * s).round() as i32;
        for px in ((x * s) as i32)..(((x + w) * s) as i32) {
            self.put(px, py, c, 1.0);
        }
    }

    pub fn text(&mut self, t: &str, x: f32, y: f32, size: f32, w: Weight, c: u32) {
        if self.dry {
            self.mix_sig(t.as_bytes());
            return self.mix_f(5, &[x, y, size, w as u8 as f32], c);
        }
        let s = self.s;
        let mut buf: Vec<(i32, i32, u8)> = Vec::new();
        text::draw(t, x * s, y * s, size * s, w, |px, py, cov| buf.push((px, py, cov)));
        for (px, py, cov) in buf {
            self.put(px, py, c, cov as f32 / 255.0);
        }
    }

    /// `t`, shortened with "…" to fit `maxw`.
    pub fn fit(&self, t: &str, size: f32, w: Weight, maxw: f32) -> String {
        if self.text_w(t, size, w) <= maxw {
            return t.to_string();
        }
        let mut v: Vec<char> = t.chars().collect();
        while !v.is_empty() {
            v.pop();
            let c: String = v.iter().collect::<String>().trim_end().to_string() + "…";
            if self.text_w(&c, size, w) <= maxw {
                return c;
            }
        }
        "…".into()
    }

    pub fn text_w(&self, t: &str, size: f32, w: Weight) -> f32 {
        text::width(t, size * self.s, w) / self.s
    }

    /// Text vertically centred in a box of height `h` starting at y.
    pub fn text_mid(&mut self, t: &str, x: f32, y: f32, h: f32, size: f32, w: Weight, c: u32) {
        let (_, lh) = text::metrics(size * self.s, w);
        self.text(t, x, y + (h - lh / self.s) / 2.0, size, w, c);
    }

    /// Draw an ARGB image (straight alpha) at real-pixel size, top-left at (x, y).
    pub fn image(&mut self, img: &[u32], iw: usize, x: f32, y: f32) {
        if self.dry {
            let b: Vec<u8> = img.iter().step_by(7).flat_map(|v| v.to_le_bytes()).collect();
            self.mix_sig(&b);
            return self.mix_f(7, &[x, y, self.alpha], iw as u32);
        }
        let (ox, oy) = ((x * self.s).round() as i32, (y * self.s).round() as i32);
        for (j, row) in img.chunks(iw.max(1)).enumerate() {
            for (i, &v) in row.iter().enumerate() {
                let a = (v >> 24) as f32 / 255.0;
                if a > 0.0 {
                    self.put(ox + i as i32, oy + j as i32, v & 0xff_ffff, a);
                }
            }
        }
    }

    /// Copy a palette canvas (e.g. a Poko render) at real-pixel scale, skipping transparency.
    pub fn blit_canvas(&mut self, cv: &Canvas, x: f32, y: f32) {
        if self.dry {
            self.mix_sig(&cv.px);
            return self.mix_f(6, &[x, y], 0);
        }
        let (ox, oy) = ((x * self.s) as i32, (y * self.s) as i32);
        for j in 0..cv.h {
            for i in 0..cv.w {
                let c = cv.px[j * cv.w + i];
                if c == b'.' {
                    continue;
                }
                let v = rgba(c);
                self.put(ox + i as i32, oy + j as i32, (v[0] as u32) << 16 | (v[1] as u32) << 8 | v[2] as u32, 1.0);
            }
        }
    }
}

/// Simple white glyph icons drawn with vector shapes, centred at (cx, cy), size ~`r`.
pub fn icon(ui: &mut Ui, name: &str, cx: f32, cy: f32, r: f32, c: u32) {
    let p = |dx: f32, dy: f32| (cx + dx * r, cy + dy * r);
    match name {
        "home" => {
            ui.poly(&[p(0.0, -0.75), p(0.8, 0.0), p(-0.8, 0.0)], c);
            ui.rrect(cx - 0.55 * r, cy - 0.05 * r, 1.1 * r, 0.75 * r, 0.1 * r, c);
        }
        "paw" => {
            ui.circle(cx, cy + 0.25 * r, 0.42 * r, c);
            for (dx, dy) in [(-0.55, -0.2), (-0.2, -0.55), (0.2, -0.55), (0.55, -0.2)] {
                ui.circle(cx + dx * r, cy + dy * r, 0.18 * r, c);
            }
        }
        "heart" => {
            ui.circle(cx - 0.32 * r, cy - 0.2 * r, 0.36 * r, c);
            ui.circle(cx + 0.32 * r, cy - 0.2 * r, 0.36 * r, c);
            ui.poly(&[p(-0.66, -0.08), p(0.66, -0.08), p(0.0, 0.7)], c);
        }
        "spark" => {
            ui.poly(&[p(0.0, -0.8), p(0.18, -0.18), p(0.8, 0.0), p(0.18, 0.18), p(0.0, 0.8), p(-0.18, 0.18), p(-0.8, 0.0), p(-0.18, -0.18)], c);
        }
        "brush" => {
            // paintbrush
            ui.seg(p(0.55, -0.6), p(-0.05, 0.05), 0.22 * r, c);
            ui.poly(&[p(-0.05, -0.05), p(0.12, 0.12), p(-0.2, 0.7), p(-0.7, 0.65), p(-0.4, 0.2)], c);
        }
        "gear" => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                ui.seg(p(a.cos() * 0.35, a.sin() * 0.35), p(a.cos() * 0.72, a.sin() * 0.72), 0.26 * r, c);
            }
            ui.ring(cx, cy, 0.42 * r, c, 0.22 * r);
        }
        "drop" => {
            ui.circle(cx, cy + 0.2 * r, 0.45 * r, c);
            ui.poly(&[p(0.0, -0.75), p(0.42, 0.05), p(-0.42, 0.05)], c);
        }
        "clock" => {
            ui.ring(cx, cy, 0.62 * r, c, 0.16 * r);
            ui.seg(p(0.0, 0.0), p(0.0, -0.38), 0.14 * r, c);
            ui.seg(p(0.0, 0.0), p(0.3, 0.12), 0.14 * r, c);
        }
        "eye" => {
            ui.poly(&[p(-0.75, 0.0), p(-0.3, -0.38), p(0.3, -0.38), p(0.75, 0.0), p(0.3, 0.38), p(-0.3, 0.38)], c);
            ui.ring(cx, cy, 0.16 * r, 0x000000, 0.0);
        }
        "music" => {
            ui.circle(cx - 0.3 * r, cy + 0.4 * r, 0.22 * r, c);
            ui.circle(cx + 0.4 * r, cy + 0.25 * r, 0.22 * r, c);
            ui.seg(p(-0.12, 0.4), p(-0.12, -0.55), 0.12 * r, c);
            ui.seg(p(0.58, 0.25), p(0.58, -0.7), 0.12 * r, c);
            ui.seg(p(-0.12, -0.55), p(0.58, -0.7), 0.16 * r, c);
        }
        "bolt" => ui.poly(&[p(0.15, -0.8), p(-0.45, 0.1), p(-0.02, 0.1), p(-0.15, 0.8), p(0.45, -0.1), p(0.02, -0.1)], c),
        "fish" => {
            ui.poly(&[p(-0.55, 0.0), p(-0.2, -0.35), p(0.35, -0.3), p(0.45, 0.0), p(0.35, 0.3), p(-0.2, 0.35)], c);
            ui.poly(&[p(0.35, 0.0), p(0.8, -0.35), p(0.8, 0.35)], c);
        }
        "box" => {
            ui.rrect(cx - 0.6 * r, cy - 0.3 * r, 1.2 * r, 0.9 * r, 0.08 * r, c);
            ui.poly(&[p(-0.6, -0.3), p(-0.85, -0.65), p(-0.2, -0.65), p(0.0, -0.3)], c);
        }
        "leaf" => {
            ui.poly(&[p(-0.6, 0.6), p(-0.5, -0.1), p(0.0, -0.55), p(0.65, -0.65), p(0.5, 0.0), p(0.0, 0.45)], c);
        }
        "moon" => {
            ui.circle(cx, cy, 0.6 * r, c);
        }
        "doc" => {
            ui.rrect(cx - 0.45 * r, cy - 0.65 * r, 0.9 * r, 1.3 * r, 0.12 * r, c);
        }
        "window" => {
            ui.rrect(cx - 0.7 * r, cy - 0.55 * r, 0.62 * r, 1.1 * r, 0.1 * r, c);
            ui.rrect(cx + 0.08 * r, cy - 0.55 * r, 0.62 * r, 1.1 * r, 0.1 * r, c);
        }
        "text" => {
            ui.seg(p(-0.55, -0.55), p(0.55, -0.55), 0.18 * r, c);
            ui.seg(p(0.0, -0.55), p(0.0, 0.6), 0.2 * r, c);
        }
        // a chip: her AI brain
        "chip" => {
            ui.rrect(cx - 0.5 * r, cy - 0.5 * r, r, r, 0.18 * r, c);
            for k in [-0.25f32, 0.0, 0.25] {
                ui.seg(p(k, -0.78), p(k, -0.5), 0.12 * r, c);
                ui.seg(p(k, 0.5), p(k, 0.78), 0.12 * r, c);
                ui.seg(p(-0.78, k), p(-0.5, k), 0.12 * r, c);
                ui.seg(p(0.5, k), p(0.78, k), 0.12 * r, c);
            }
        }
        "key" => {
            ui.rrect(cx - 0.8 * r, cy - 0.5 * r, 1.6 * r, r, 0.2 * r, c);
        }
        "clip" => {
            ui.rrect(cx - 0.55 * r, cy - 0.7 * r, 1.1 * r, 1.45 * r, 0.18 * r, c);
        }
        "shirt" => {
            ui.poly(&[p(-0.35, -0.7), p(0.35, -0.7), p(0.85, -0.35), p(0.6, 0.0), p(0.42, -0.12), p(0.42, 0.75), p(-0.42, 0.75), p(-0.42, -0.12), p(-0.6, 0.0), p(-0.85, -0.35)], c);
        }
        "send" => {
            // an arrow pointing up
            ui.seg(p(0.0, 0.55), p(0.0, -0.5), 0.2 * r, c);
            ui.seg(p(-0.45, -0.08), p(0.0, -0.55), 0.2 * r, c);
            ui.seg(p(0.45, -0.08), p(0.0, -0.55), 0.2 * r, c);
        }
        "search" => {
            ui.ring(cx - 0.12 * r, cy - 0.12 * r, 0.45 * r, c, 0.16 * r);
            ui.seg(p(0.2, 0.2), p(0.62, 0.62), 0.2 * r, c);
        }
        "wrench" => {
            ui.seg(p(-0.5, 0.5), p(0.2, -0.2), 0.28 * r, c);
            ui.ring(cx + 0.35 * r, cy - 0.35 * r, 0.3 * r, c, 0.18 * r);
        }
        _ => ui.circle(cx, cy, 0.5 * r, c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The opaque fast path must draw what the generic distance function draws.
    #[test]
    fn rrect_fast_path_matches() {
        for s in [1.0f32, 2.0, 1.5] {
            let mut a = Ui::new(120, 90, s);
            let mut b = Ui::new(120, 90, s);
            for (x, y, w, h, r) in [(3.0, 4.0, 60.0, 40.0, 8.0), (10.5, 20.25, 33.3, 12.0, 6.0), (0.0, 0.0, 120.0, 90.0, 0.0), (50.0, 50.0, 20.0, 20.0, 10.0)] {
                a.rrect(x, y, w, h, r, 0x336699);
                b.sdf_rect(x, y, w, h, r, 1.0, |d| (0.5 - d).clamp(0.0, 1.0), 0x336699);
            }
            let diff = a.px.iter().zip(&b.px).filter(|(p, q)| p != q).count();
            assert_eq!(diff, 0, "scale {s}: {diff} px differ");
        }
    }

    /// The rim-only stroke draws exactly what the full-area version drew.
    #[test]
    fn rstroke_fast_path_matches() {
        for s in [1.0f32, 2.0, 1.5] {
            let mut a = Ui::new(160, 120, s);
            let mut b = Ui::new(160, 120, s);
            for (x, y, w, h, r, wd) in [(3.0, 4.0, 100.0, 70.0, 10.0, 1.0), (10.5, 20.25, 33.3, 12.0, 6.0, 1.5), (0.0, 0.0, 160.0, 120.0, 0.0, 1.0), (50.0, 50.0, 20.0, 20.0, 10.0, 2.5)] {
                a.rstroke(x, y, w, h, r, 0x336699, wd);
                let ws = wd * s;
                b.sdf_rect(x, y, w, h, r, 1.0, |d| ((0.5 - d).clamp(0.0, 1.0) - (0.5 - d - ws).clamp(0.0, 1.0)).max(0.0), 0x336699);
            }
            let diff = a.px.iter().zip(&b.px).filter(|(p, q)| p != q).count();
            assert_eq!(diff, 0, "scale {s}: {diff} px differ");
        }
    }
}
