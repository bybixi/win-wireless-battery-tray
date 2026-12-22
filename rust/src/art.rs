type C = u32;
fn boxd(x: f32, y: f32, cx: f32, cy: f32, w: f32, h: f32, r: f32) -> f32 {
    let u = (x - cx).abs() - w / 2. + r;
    let v = (y - cy).abs() - h / 2. + r;
    (u.max(0.).powi(2) + v.max(0.).powi(2)).sqrt() + u.max(v).min(0.) - r
}
fn dot(x: f32, y: f32, r: f32) -> bool {
    x * x + y * y < r * r
}
// Coordinates in a 24-unit design square. Simplify details at notification size.
pub fn shape(i: usize, x: f32, y: f32, small: bool) -> bool {
    let a = (x - 12.).abs();
    match i {
        0 => {
            let d = boxd(x, y, 12., 12., 15.8, 21.4, 7.55);
            d.abs() < if small { 1.33 } else { 1.02 }
                || boxd(x, y, 12., 7.7, if small { 3. } else { 2.3 }, 5.4, 1.1) < 0.
                || (!small && a < 0.8 && y > 1.4 && y < 5.6)
        }
        1 => {
            let arch = (((x - 12.).powi(2) + (y - 11.7).powi(2)).sqrt() - 10.).abs();
            let cup = boxd(a, y, 8.25, 16.85, 5.9, 10.1, 2.45);
            (y <= 11.8 && arch < if small { 1.4 } else { 1.05 })
                || (y > 11.5 && y < 16.6 && (a - 10.).abs() < 1.1)
                || (cup < 0. && (small || cup > -1.85))
        }
        _ => {
            let yy = y - 12.;
            let d = boxd(a - 0.18 * yy, yy, 0., 0., 20.6, 15., 4.9)
                .max(yy - 3.25 - (a - 3.1).max(0.) * 0.97);
            let sw = if small { 1.18 } else { 0.94 };
            let plus = (x - 7.55).abs().max((y - 11.).abs()) < 3.
                && (x - 7.55).abs().min((y - 11.).abs()) < sw;
            d.abs() < sw
                || plus
                || if small {
                    dot(x - 16.5, y - 11., 1.75)
                } else {
                    dot(x - 15.2, y - 12.2, 1.22) || dot(x - 17.9, y - 9.7, 1.22)
                }
        }
    }
}
// Premultiplied BGRA, ready for CreateIconIndirect.
pub fn raster(n: usize, mut paint: impl FnMut(f32, f32) -> C) -> Vec<C> {
    let mut px = vec![0; n * n];
    let s = if n > 64 { 3 } else { 6 };
    for (j, p) in px.iter_mut().enumerate() {
        let mut sum = [0u32; 4];
        for b in 0..s {
            for a in 0..s {
                let x = (j % n) as f32 + (a as f32 + 0.5) / s as f32;
                let y = (j / n) as f32 + (b as f32 + 0.5) / s as f32;
                let c = paint(x, y);
                let alpha = c >> 24;
                for (k, v) in sum.iter_mut().enumerate().take(3) {
                    *v += ((c >> (k * 8)) & 255) * alpha
                }
                sum[3] += alpha * 255;
            }
        }
        for (k, v) in sum.iter().enumerate() {
            *p |= ((v + 127 * s * s) / (255 * s * s)) << (k * 8)
        }
    }
    px
}
pub fn tray(
    n: usize,
    i: usize,
    level: Option<u64>,
    charge: bool,
    style: &str,
    dark: bool,
) -> Vec<C> {
    let ink = if dark { 0xfff7faff } else { 0xff202733 };
    let muted = if dark { 0x67ffffff } else { 0x5a142238 };
    let accent = match (charge, level, dark) {
        (_, None, _) => muted,
        (true, _, true) => 0xff72efad,
        (true, _, false) => 0xff007741,
        (_, Some(0..=20), true) => 0xffff8486,
        (_, Some(0..=20), false) => 0xffc02636,
        (_, Some(21..=35), true) => 0xffffc761,
        (_, Some(21..=35), false) => 0xffab5900,
        (_, _, true) => 0xff53dfc3,
        (_, _, false) => 0xff00816c,
    };
    let f = level.unwrap_or(0).min(100) as f32 / 100.;
    let fg = if level.is_none() { muted } else { ink };
    let side = n as f32;
    let bar = (side * 0.20).round();
    let gap = (side * 0.075).round();
    let h = (side * 0.82).round();
    let w = side - bar - gap;
    raster(n, |x, y| match style {
        "bt_single" => {
            if boxd(x, y, side - bar / 2., side / 2., bar, h, bar / 2.) <= 0. {
                if y >= (side + h) / 2. - (h * f).round().max(if f > 0. { 1. } else { 0. }) {
                    accent
                } else {
                    muted
                }
            } else {
                let size = if i == 0 { w * 1.13 } else { w };
                if shape(
                    i,
                    (x - w / 2.) * 24. / size + 12.,
                    (y - side / 2.) * 24. / size + 12.,
                    true,
                ) {
                    fg
                } else {
                    0
                }
            }
        }
        "dev_pct" => {
            let size = side
                * if i == 0 {
                    0.51
                } else if i == 1 {
                    0.56
                } else {
                    0.68
                };
            if shape(
                i,
                (x - side / 2.) * 24. / size + 12.,
                (y - side * 0.25) * 24. / size + 12.,
                true,
            ) {
                if charge || f <= 0.2 {
                    accent
                } else {
                    fg
                }
            } else {
                0
            }
        }
        "bat_pct" => {
            let x = x * 16. / side;
            let y = y * 16. / side;
            let d = boxd(x, y, 7.35, 4., 12.6, 6.7, 1.75);
            if d.abs() < 0.55 || boxd(x, y, 15., 4., 1.25, 2.9, 0.6) < 0. {
                fg
            } else if boxd(x, y, 7.35, 4., 10.3, 4.4, 0.72) < 0. && x < 2.2 + 10.3 * f {
                accent
            } else {
                0
            }
        }
        _ => 0,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha() {
        for n in [16, 20, 24, 32, 48, 64] {
            for i in 0..3 {
                for style in ["dev_pct", "bt_single", "bat_pct"] {
                    let a = tray(n, i, Some(72), false, style, true);
                    assert!(a.iter().any(|p| *p > 0));
                    for p in a {
                        for shift in [0, 8, 16] {
                            assert!((p >> shift) & 255 <= p >> 24)
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn states() {
        let a = |p| tray(24, 0, Some(p), false, "bt_single", true);
        assert_ne!(a(0), a(20));
        assert_ne!(a(20), a(100));
    }
}
