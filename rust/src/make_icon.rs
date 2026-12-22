mod art;
fn main() {
    let sizes = [32usize, 16, 20, 24, 40, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = vec![];
    for n in sizes {
        let mut data = vec![];
        for v in [40, n as u32, n as u32 * 2, 0x200001, 0, 0, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes())
        }
        let pixels = art::raster(n, |x, y| {
            let (x, y) = (x * 32. / n as f32, y * 32. / n as f32);
            let (u, v) = ((x - 16.).abs() - 7.5, (y - 16.).abs() - 7.5);
            if u.max(0.).powi(2) + v.max(0.).powi(2) > 64. {
                return 0;
            }
            let p = (x + y) / 64.;
            let bg = 0xff000000
                | ((14. + p * 19.) as u32) << 16
                | ((131. - p * 78.) as u32) << 8
                | (145. + p * 18.) as u32;
            if art::shape(0, x - 2., y - 4., true) {
                0xffffffff
            } else if (x - 25.).abs() < 1.65 && y > 7. && y < 25. {
                if y > 12. {
                    0xff74ffd1
                } else {
                    0xff6898ba
                }
            } else {
                bg
            }
        });
        for row in pixels.chunks(n).rev() {
            for &p in row {
                let a = p >> 24;
                let mut val = a << 24;
                if a > 0 {
                    for k in [0, 8, 16] {
                        val |= (((p >> k) & 255) * 255 / a) << k
                    }
                }
                data.extend(val.to_le_bytes())
            }
        }
        data.resize(data.len() + n * n.div_ceil(32) * 4, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + images.len()) as u32).to_le_bytes());
        images.extend(data);
    }
    ico.extend(images);
    std::fs::write("icon.ico", ico).unwrap();
}
