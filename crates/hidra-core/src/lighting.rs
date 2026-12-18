//! Lighting effects as pure functions of time. Sending the frames is the
//! app's job.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// Don't touch the lights.
    #[default]
    #[serde(alias = "mouse")]
    Own,
    Off,
    Static,
    /// The chosen colours fading in and out.
    Breathing,
    /// All LEDs go through the rainbow together.
    Cycle,
    /// The rainbow from the first to the last LED, or from left to right over a
    /// keyboard, moving.
    Rainbow,
    /// The chosen colours, as bright as the sound playing. Over a keyboard, a bar from
    /// left to right.
    Music,
    /// The colours on the screen, from left to right over a keyboard.
    Screen,
}

impl Effect {
    pub fn animated(self) -> bool {
        matches!(self, Self::Breathing | Self::Cycle | Self::Rainbow | Self::Music | Self::Screen)
    }

    /// Whether the chosen colours matter.
    pub fn uses_colors(self) -> bool {
        matches!(self, Self::Static | Self::Breathing | Self::Music)
    }

    /// Whether it follows what the computer plays or shows, as [`Live`] says.
    pub fn live(self) -> bool {
        matches!(self, Self::Music | Self::Screen)
    }
}

/// What the music and screen effects follow. The same for every device, so they go
/// together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Live {
    /// How loud it is now, from 0 to 1.
    pub level: f32,
    /// The colours of the screen in columns, from left to right.
    pub screen: Vec<[u8; 3]>,
}

impl Live {
    /// The screen at `along` from the left (0 to 1), or all of it with `None`.
    fn screen_at(&self, along: Option<f32>) -> [u8; 3] {
        let n = self.screen.len();
        match along {
            _ if n == 0 => [0; 3],
            Some(a) => self.screen[((a * n as f32) as usize).min(n - 1)],
            None => {
                let sum = self.screen.iter().fold([0u32; 3], |s, c| [0, 1, 2].map(|i| s[i] + u32::from(c[i])));
                sum.map(|v| (v / n as u32) as u8)
            }
        }
    }
}

const BREATH_SECONDS: f32 = 4.0;
const CYCLE_SECONDS: f32 = 10.0;

/// Colours `t` seconds in. `None` for [`Effect::Own`].
///
/// `positions` says for each LED how far along the rainbow it is, 0 to 255;
/// empty if they are evenly spread.
pub fn frame(effect: Effect, colors: &[[u8; 3]], positions: &[u8], brightness: u8, t: f32) -> Option<Vec<[u8; 3]>> {
    frame_live(effect, colors, positions, brightness, t, &Live::default())
}

/// The same, for the effects that follow the music or the screen.
pub fn frame_live(effect: Effect, colors: &[[u8; 3]], positions: &[u8], brightness: u8, t: f32, live: &Live) -> Option<Vec<[u8; 3]>> {
    let level = f32::from(brightness.min(100)) / 100.0;
    let scale = |c: [u8; 3], k: f32| c.map(|v| (f32::from(v) * k).round() as u8);
    let n = colors.len().max(1) as f32;
    let led = |(i, &c): (usize, &[u8; 3])| match effect {
        Effect::Own | Effect::Off => [0; 3],
        Effect::Static => scale(c, level),
        Effect::Breathing => {
            let phase = t / BREATH_SECONDS * std::f32::consts::TAU;
            scale(c, level * (0.5 + 0.5 * phase.cos()))
        }
        Effect::Cycle => scale(hue(t / CYCLE_SECONDS), level),
        Effect::Rainbow => {
            let along = positions.get(i).map_or(i as f32 / n, |&p| f32::from(p) / 256.0);
            scale(hue(t / CYCLE_SECONDS + along), level)
        }
        // A keyboard is a bar that fills from the left; other devices glow.
        Effect::Music => match positions.get(i) {
            Some(&p) => {
                let lit = f32::from(p) / 256.0 < live.level;
                scale(c, level * if lit { 1.0 } else { 0.08 })
            }
            None => scale(c, level * (0.08 + 0.92 * live.level.clamp(0.0, 1.0))),
        },
        // A mouse has no left and right that match the screen's, so it takes all of it.
        Effect::Screen => scale(live.screen_at(positions.get(i).map(|&p| f32::from(p) / 256.0)), level),
    };
    (effect != Effect::Own).then(|| colors.iter().enumerate().map(led).collect())
}

/// Full-strength colour at `turn` around the colour wheel (0 = red).
fn hue(turn: f32) -> [u8; 3] {
    let h = turn.rem_euclid(1.0) * 6.0;
    let channel = |offset: f32| {
        let d = (h - offset).rem_euclid(6.0);
        let d = d.min(6.0 - d);
        ((2.0 - d).clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [channel(0.0), channel(2.0), channel(4.0)]
}

/// "#rrggbb" (the # is optional).
pub fn parse_color(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub fn color_text([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_and_screen() {
        let red = [[200, 0, 0]; 3];
        let quiet = Live::default();
        let loud = Live { level: 1.0, ..Live::default() };
        assert_eq!(frame_live(Effect::Music, &red, &[], 100, 0.0, &loud).unwrap(), vec![[200, 0, 0]; 3]);
        assert_eq!(frame_live(Effect::Music, &red, &[], 100, 0.0, &quiet).unwrap()[0], [16, 0, 0]);
        // Half as loud: a bar over the left half of a keyboard.
        let half = Live { level: 0.5, ..Live::default() };
        assert_eq!(frame_live(Effect::Music, &red, &[0, 100, 200], 100, 0.0, &half).unwrap(), vec![[200, 0, 0], [200, 0, 0], [16, 0, 0]]);
        let screen = Live { screen: vec![[100, 0, 0], [0, 0, 200]], ..Live::default() };
        assert_eq!(frame_live(Effect::Screen, &red[..2], &[0, 200], 100, 0.0, &screen).unwrap(), vec![[100, 0, 0], [0, 0, 200]]);
        assert_eq!(frame_live(Effect::Screen, &red[..1], &[], 50, 0.0, &screen).unwrap(), vec![[25, 0, 50]]);
        assert_eq!(frame_live(Effect::Screen, &red[..1], &[], 100, 0.0, &quiet).unwrap(), vec![[0, 0, 0]]);
        assert!(Effect::Music.live() && Effect::Screen.animated() && !Effect::Screen.uses_colors());
    }

    #[test]
    fn frames() {
        let c = [[200, 100, 0], [0, 0, 255]];
        assert_eq!(frame(Effect::Own, &c, &[], 100, 0.0), None);
        assert_eq!(frame(Effect::Off, &c, &[], 100, 0.0).unwrap(), [[0; 3]; 2]);
        assert_eq!(frame(Effect::Static, &c, &[], 50, 9.0).unwrap(), [[100, 50, 0], [0, 0, 128]]);
        assert_eq!(frame(Effect::Breathing, &c, &[], 100, 2.0).unwrap(), [[0; 3]; 2]);
        assert_eq!(frame(Effect::Cycle, &c, &[], 100, 0.0).unwrap(), [[255, 0, 0]; 2]);
        assert_eq!(frame(Effect::Rainbow, &c, &[], 100, 0.0).unwrap(), [[255, 0, 0], [0, 255, 255]]);
        assert_eq!(frame(Effect::Rainbow, &c, &[128, 0], 100, 0.0).unwrap(), [[0, 255, 255], [255, 0, 0]]);
    }

    #[test]
    fn hues_and_text() {
        assert_eq!(hue(1.0 / 3.0), [0, 255, 0]);
        assert_eq!(hue(2.0 / 3.0), [0, 0, 255]);
        assert_eq!(parse_color("#FF8000"), Some([255, 128, 0]));
        assert_eq!(parse_color("#+f8000"), None);
        assert_eq!(parse_color("red"), None);
        assert_eq!(color_text([255, 128, 0]), "#ff8000");
    }
}
