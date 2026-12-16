//! The DPI of a mouse, set live and not stored.

use crate::hidpp::{be16, feature, Fail, Link};

/// From here on a value in the list is a step between its neighbours.
const STEP: u16 = 0xE000;
/// Messages with parts of the list to read at most.
const PAGES: u8 = 16;

pub struct Dpi {
    newer: bool,
    /// The vertical axis is set on its own.
    has_y: bool,
    /// Ascending, not empty.
    values: Vec<u16>,
}

/// All values from a list like 100, step 50, 25600.
fn expand(list: &[u16]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    let mut step = None;
    for &v in list {
        if v >= STEP {
            step = Some(v - STEP).filter(|s| *s > 0);
            continue;
        }
        if let (Some(s), Some(&from)) = (step.take(), out.last()) {
            out.extend((from..v).step_by(s.into()).skip(1));
        }
        out.push(v);
    }
    out.sort_unstable();
    out.dedup();
    out
}

impl Dpi {
    pub fn read(link: &Link) -> Result<Option<Self>, Fail> {
        let newer = link.has(feature::DPI_2)?;
        if !newer && !link.has(feature::DPI)? {
            return Ok(None);
        }
        let mut list = Vec::new();
        let has_y = newer && link.call(feature::DPI_2, 1, &[0])?[2] & 1 != 0;
        if newer {
            // The list goes on over several messages, and a value may too.
            let mut bytes = Vec::new();
            for page in 0..PAGES {
                bytes.extend_from_slice(&link.call(feature::DPI_2, 2, &[0, 0, page])?[3..15]);
                if bytes.as_chunks::<2>().0.contains(&[0, 0]) {
                    break;
                }
            }
            list.extend(bytes.as_chunks::<2>().0.iter().map(|v| be16(v)));
        } else {
            list.extend(link.call(feature::DPI, 1, &[0])?[1..15].as_chunks::<2>().0.iter().map(|v| be16(v)));
        }
        let end = list.iter().position(|v| *v == 0).unwrap_or(list.len());
        let values = expand(&list[..end]);
        Ok((values.len() > 1).then_some(Self { newer, has_y, values }))
    }

    pub fn range(&self) -> (u16, u16) {
        (self.values[0], self.values[self.values.len() - 1])
    }

    pub fn get(&self, link: &Link) -> Result<(u16, u16), Fail> {
        // A value of 0 means the default, which comes right after it.
        let value = |r: &[u8], at: usize| Some(be16(&r[at..])).filter(|v| *v != 0).unwrap_or(be16(&r[at + 2..]));
        if !self.newer {
            let x = value(&link.call(feature::DPI, 2, &[0])?, 1);
            return Ok((x, x));
        }
        let r = link.call(feature::DPI_2, 5, &[0])?;
        let x = value(&r, 1);
        Ok((x, if self.has_y { value(&r, 5) } else { x }))
    }

    /// Set the nearest value the sensor can do.
    pub fn set(&self, link: &Link, (x, y): (u16, u16)) -> Result<(), Fail> {
        let near = |v: u16| *self.values.iter().min_by_key(|o| o.abs_diff(v)).unwrap_or(&v);
        let [xh, xl] = near(x).to_be_bytes();
        if !self.newer {
            return link.call(feature::DPI, 3, &[0, xh, xl]).map(|_| ());
        }
        let [yh, yl] = if self.has_y { near(y).to_be_bytes() } else { [0; 2] };
        let lift_off = link.call(feature::DPI_2, 5, &[0])?[9];
        link.call(feature::DPI_2, 6, &[0, xh, xl, yh, yl, lift_off]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;
    use std::sync::Arc;

    #[test]
    fn lists() {
        assert_eq!(expand(&[100, 0xE032, 250]), [100, 150, 200, 250]);
        assert_eq!(expand(&[400, 800, 1600]), [400, 800, 1600]);
        assert_eq!(expand(&[100, 0xE000, 200]), [100, 200]);
    }

    #[test]
    fn one_axis() {
        let fake = Fake::default().on(feature::DPI, 1, &[], &[0, 0, 100, 0xE0, 50, 0x64, 0]).on(feature::DPI, 2, &[], &[0, 0, 0, 3, 32]).takes(feature::DPI, &[3]);
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        let d = Dpi::read(&link).unwrap().unwrap();
        assert_eq!(d.range(), (100, 25600));
        assert_eq!(d.get(&link), Ok((800, 800)));
        d.set(&link, (1510, 1510)).unwrap();
        assert_eq!(log.lock().unwrap().last().unwrap().2[..3], [0, 5, 220]);
    }

    #[test]
    fn two_axes_and_a_long_list() {
        let fake = Fake::default()
            .on(feature::DPI_2, 1, &[], &[0, 1, 3])
            .on(feature::DPI_2, 2, &[0, 0, 0], &[0, 0, 0, 0, 100, 0xE0, 1, 0, 200, 0xE0, 2, 1, 0xF4, 0xE0, 5])
            .on(feature::DPI_2, 2, &[0, 0, 1], &[0, 0, 1, 3, 0xE8])
            .on(feature::DPI_2, 5, &[], &[0, 3, 32, 3, 32, 1, 144, 3, 32, 2])
            .takes(feature::DPI_2, &[6]);
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        let d = Dpi::read(&link).unwrap().unwrap();
        assert_eq!(d.range(), (100, 1000));
        assert_eq!(d.get(&link), Ok((800, 400)));
        d.set(&link, (900, 902)).unwrap();
        assert_eq!(log.lock().unwrap().last().unwrap().2[..6], [0, 3, 132, 3, 132, 2]);
    }
}
