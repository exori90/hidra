//! The tray icon: a battery drawn in code, filled to the lowest level.

use corsair_core::ChargeState;

pub const SIZE: u32 = 32;

/// RGBA pixels for a battery at `percent` (None = no battery device known).
pub fn battery_rgba(percent: Option<u8>, state: Option<ChargeState>, threshold: u8) -> Vec<u8> {
    let s = SIZE as i32;
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    let mut put = |x: i32, y: i32, c: [u8; 4]| {
        if (0..s).contains(&x) && (0..s).contains(&y) {
            let i = ((y * s + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&c);
        }
    };
    let outline = [235, 235, 235, 255];
    let shadow = [20, 20, 20, 255];
    // Body from x 2..27, y 8..24; terminal x 27..30, y 12..20.
    let (x0, x1, y0, y1) = (2, 27, 8, 24);
    for x in x0 - 1..=x1 + 1 {
        for y in y0 - 1..=y1 + 1 {
            let edge = x == x0 - 1 || x == x1 + 1 || y == y0 - 1 || y == y1 + 1;
            let border = x == x0 || x == x1 || y == y0 || y == y1;
            if edge {
                put(x, y, shadow);
            } else if border {
                put(x, y, outline);
            }
        }
    }
    for x in x1 + 1..x1 + 4 {
        for y in 12..=20 {
            put(x, y, if y == 12 || y == 20 || x == x1 + 3 { shadow } else { outline });
        }
    }
    let Some(p) = percent else { return px };
    let color = match state {
        Some(ChargeState::Charging) | Some(ChargeState::Full) => [80, 160, 255, 255],
        _ if p <= threshold => [230, 60, 50, 255],
        _ if p <= 40 => [240, 180, 40, 255],
        _ => [70, 200, 90, 255],
    };
    let inner = x1 - x0 - 3; // usable width inside the border
    let w = ((i32::from(p) * inner + 99) / 100).max(1);
    for x in x0 + 2..x0 + 2 + w {
        for y in y0 + 2..=y1 - 2 {
            put(x, y, color);
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(battery_rgba(None, None, 15).len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(battery_rgba(Some(100), Some(ChargeState::Discharging), 15).len(), (SIZE * SIZE * 4) as usize);
    }
}
