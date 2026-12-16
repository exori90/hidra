//! The app icon, drawn in code: a mouse with its side buttons. `assets/app.ico`
//! is this drawing, for the exes and the installer.

const BODY: [u8; 3] = [0x2F, 0x7D, 0xE1];
const LIGHT: [u8; 3] = [255, 255, 255];

/// RGBA pixels, `size` by `size`.
pub fn app_icon(size: u32) -> Vec<u8> {
    const N: u32 = 4; // samples per pixel side, for smooth edges
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0u32; 4];
            for s in 0..N * N {
                let at = |p: u32, i: u32| (p as f32 + (i as f32 + 0.5) / N as f32) / size as f32;
                if let Some(c) = color_at(at(x, s % N), at(y, s / N)) {
                    for i in 0..3 {
                        sum[i] += u32::from(c[i]);
                    }
                    sum[3] += 1;
                }
            }
            let hit = sum[3].max(1);
            px.extend([(sum[0] / hit) as u8, (sum[1] / hit) as u8, (sum[2] / hit) as u8, (sum[3] * 255 / (N * N)) as u8]);
        }
    }
    px
}

/// The colour at a point, both 0..1, or nothing outside the mouse.
fn color_at(x: f32, y: f32) -> Option<[u8; 3]> {
    let rounded = |cx: f32, cy: f32, w: f32, h: f32, r: f32| {
        let dx = ((x - cx).abs() - (w / 2.0 - r)).max(0.0);
        let dy = ((y - cy).abs() - (h / 2.0 - r)).max(0.0);
        dx * dx + dy * dy <= r * r
    };
    if !rounded(0.5, 0.5, 0.66, 0.96, 0.33) {
        return None;
    }
    let wheel = rounded(0.5, 0.25, 0.11, 0.22, 0.055);
    let side = [0.45, 0.60, 0.75].iter().any(|&cy| rounded(0.30, cy, 0.14, 0.10, 0.03));
    Some(if wheel || side { LIGHT } else { BODY })
}

/// An .ico file with the usual sizes, uncompressed.
pub fn ico() -> Vec<u8> {
    const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 128];
    let mut head = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
    let mut data = Vec::new();
    for size in SIZES {
        let mask = vec![0u8; (size.div_ceil(32) * 4 * size) as usize]; // unused with alpha
        let len = 40 + size * size * 4 + mask.len() as u32;
        let offset = 6 + 16 * SIZES.len() as u32 + data.len() as u32;
        head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        head.extend(len.to_le_bytes());
        head.extend(offset.to_le_bytes());
        // BITMAPINFOHEADER; the height counts the mask too.
        for v in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            data.extend(v.to_le_bytes());
        }
        for row in app_icon(size).chunks((size * 4) as usize).rev() {
            data.extend(row.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
        }
        data.extend(mask);
    }
    head.extend(data);
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/app.ico");

    #[test]
    fn the_icon_file_is_this_drawing() {
        assert!(std::fs::read(FILE).unwrap() == ico(), "run: cargo test -p corsair-core -- --ignored write_icon");
    }

    #[test]
    #[ignore = "writes assets/app.ico"]
    fn write_icon() {
        std::fs::write(FILE, ico()).unwrap();
    }
}
