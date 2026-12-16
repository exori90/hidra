//! Lights. Only the live ones; what is stored in the device stays as it is.

use hidra_core::lighting::Effect;
use hidra_core::model::{KeyLight, Kind};

use crate::models::{Format, LightInfo, Model};
use crate::proto::{command, Fail, Link, LIVE};

const FULL: u8 = 255;

/// `command::SET_EFFECT_2`
mod effect {
    pub const OFF: u8 = 0;
    pub const STATIC: u8 = 1;
    pub const BREATHING: u8 = 2;
    pub const SPECTRUM: u8 = 3;
    pub const WAVE: u8 = 4;
    /// Whatever the last frame showed.
    pub const FRAME: u8 = 8;
}
/// `command::EFFECT`
const OLD_SPECTRUM: u8 = 4;
const OLD_FRAME: u8 = 5;

/// The higher the slower; about a second for one round.
const WAVE_SPEED: u8 = 0x28;

/// What was there before we changed it.
#[derive(Default)]
pub struct Before {
    changed: bool,
    /// Zone and what `command::EFFECT_2` said about it.
    effects: Vec<(u8, [u8; 10])>,
    brightness: Vec<(u8, u8)>,
}

/// The number effects and brightness know a zone by.
fn zone_id(name: &str) -> Option<u8> {
    Some(match name {
        "Scroll Wheel" => 0x01,
        "Logo" => 0x04,
        "Keys" => 0x05,
        "LED Strip" | "Underglow" => 0x0A,
        "Right LED Strip" => 0x10,
        "Left LED Strip" => 0x11,
        _ => return None,
    })
}

fn zones(l: &LightInfo) -> Vec<u8> {
    let mut ids: Vec<u8> = l.zones.iter().filter_map(|(n, _)| zone_id(n)).chain([l.led]).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The lights a keyboard model has, or the names of those of other devices.
pub fn names(m: &Model) -> Vec<String> {
    match m.lights {
        None => Vec::new(),
        Some(_) if m.kind == Kind::Keyboard => vec!["Keys".into()],
        Some(l) => l.names(),
    }
}

pub fn keys(m: &Model) -> Vec<KeyLight> {
    let Some(l) = m.lights.filter(|_| m.kind == Kind::Keyboard) else { return Vec::new() };
    let (rows, cols) = (usize::from(l.rows), usize::from(l.cols));
    let along = |c: usize| (c * 255 / (cols - 1).max(1)) as u8;
    (0..rows * cols).map(|i| KeyLight { name: l.key(i / cols, i % cols).into(), along: along(i % cols) }).collect()
}

fn send(m: &Model, link: &Link, l: &LightInfo, command: (u8, u8), size: usize, args: &[u8]) -> Result<(), Fail> {
    if m.wireless {
        // So that we notice when it has gone to sleep, and don't send more than
        // the receiver can pass on.
        link.call(l.id, command, size, args).map(|_| ())
    } else {
        link.send(l.id, command, size, args)
    }
}

pub fn show(m: &Model, link: &Link, before: &mut Before, colors: &[[u8; 3]]) -> Result<(), Fail> {
    let Some(l) = &m.lights else { return Ok(()) };
    remember(link, l, before);
    let cols = usize::from(l.cols);
    let last = l.cols - 1;
    for (row, colors) in colors.chunks(cols).enumerate() {
        let row = row as u8;
        let (command, size, head): (_, _, &[u8]) = match l.format {
            Format::Extended => (command::FRAME_2, 0, &[0, 0, row, 0, last]),
            Format::Standard => (command::FRAME, 0, &[0xFF, row, 0, last]),
            Format::Linear => (command::LINEAR_FRAME, 0x32, &[0, last]),
        };
        let args: Vec<u8> = head.iter().chain(colors.as_flattened()).copied().collect();
        send(m, link, l, command, size, &args)?;
    }
    match l.format {
        Format::Extended => send(m, link, l, command::SET_EFFECT_2, 12, &[LIVE, 0, effect::FRAME]),
        _ => send(m, link, l, command::EFFECT, 2, &[OLD_FRAME, 0]),
    }
}

/// Wireless devices play effects themselves where they can, since frames use
/// the battery. `false`: send frames.
pub fn show_effect(m: &Model, link: &Link, before: &mut Before, what: Effect, colors: &[[u8; 3]], brightness: u8) -> Result<bool, Fail> {
    if what == Effect::Own {
        return Ok(true);
    }
    let Some(l) = m.lights.as_ref().filter(|l| m.wireless && l.format == Format::Extended) else { return Ok(false) };
    let one = colors.first().copied().filter(|c| colors.iter().all(|o| o == c));
    let level = (u16::from(brightness.min(100)) * 255 / 100) as u8;
    let args: Vec<u8> = match (what, one) {
        (Effect::Off, _) => vec![effect::OFF, 0, 0, 0],
        (Effect::Cycle, _) => vec![effect::SPECTRUM, 0, 0, 0],
        (Effect::Rainbow, _) => vec![effect::WAVE, 1, WAVE_SPEED, 0],
        (Effect::Static, Some([r, g, b])) => vec![effect::STATIC, 0, 0, 1, r, g, b],
        (Effect::Breathing, Some([r, g, b])) => vec![effect::BREATHING, 1, 0, 1, r, g, b],
        _ => return Ok(false),
    };
    remember(link, l, before);
    let args = [&[LIVE, l.led], &args[..]].concat();
    match link.call(l.id, command::SET_EFFECT_2, 0, &args) {
        Err(Fail::Refused) => return Ok(false),
        r => r?,
    };
    if level < FULL {
        for id in zones(l) {
            if let Some(v) = brightness_of(link, l, id)? {
                before.brightness.extend((!before.brightness.iter().any(|(i, _)| *i == id)).then_some((id, v)));
                set_brightness(link, l, id, level)?;
            }
        }
    }
    Ok(true)
}

/// Keep what is there now, once.
fn remember(link: &Link, l: &LightInfo, before: &mut Before) {
    if std::mem::replace(&mut before.changed, true) || l.format != Format::Extended {
        return;
    }
    for id in zones(l) {
        // If it shows a frame, a crash may have left that, so take what is
        // stored in the first profile.
        let found = [LIVE, 1].into_iter().find_map(|store| {
            let r = link.call(l.id, command::EFFECT_2, 12, &[store, id]).ok().filter(|r| r[..2] == [store, id] && r[2] != effect::FRAME)?;
            r[2..12].try_into().ok()
        });
        before.effects.extend(found.map(|e| (id, e)));
    }
}

fn brightness_of(link: &Link, l: &LightInfo, id: u8) -> Result<Option<u8>, Fail> {
    let command = if l.format == Format::Extended { command::BRIGHTNESS_2 } else { command::BRIGHTNESS };
    match link.call(l.id, command, 3, &[LIVE, id]) {
        Ok(r) => Ok((r[1] == id).then_some(r[2])),
        Err(Fail::Refused) => Ok(None),
        Err(e) => Err(e),
    }
}

fn set_brightness(link: &Link, l: &LightInfo, id: u8, value: u8) -> Result<(), Fail> {
    let command = if l.format == Format::Extended { command::SET_BRIGHTNESS_2 } else { command::SET_BRIGHTNESS };
    match link.call(l.id, command, 3, &[LIVE, id, value]) {
        Ok(_) | Err(Fail::Refused) => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn ensure_full_brightness(m: &Model, link: &Link, before: &mut Before) -> Result<bool, Fail> {
    let Some(l) = &m.lights else { return Ok(false) };
    let mut raised = false;
    for id in zones(l) {
        let Some(v) = brightness_of(link, l, id)?.filter(|v| *v < FULL) else { continue };
        set_brightness(link, l, id, FULL)?;
        // Some only go to 100.
        if brightness_of(link, l, id)? != Some(v) {
            raised = true;
            before.brightness.extend((!before.brightness.iter().any(|(i, _)| *i == id)).then_some((id, v)));
        }
    }
    Ok(raised)
}

/// Put back what was there. Where the device can't tell, that is the rainbow
/// Razer ships them with; what is stored comes back when it is plugged in again.
pub fn release(m: &Model, link: &Link, before: &mut Before) {
    let Some(l) = &m.lights else { return };
    let before = std::mem::take(before);
    if before.changed {
        for (id, e) in &before.effects {
            let _ = link.call(l.id, command::SET_EFFECT_2, 12, &[&[LIVE, *id], &e[..]].concat());
        }
        let _ = match l.format {
            Format::Extended if !before.effects.is_empty() => Ok([0; 80]),
            Format::Extended => link.call(l.id, command::SET_EFFECT_2, 6, &[LIVE, l.led, effect::SPECTRUM]),
            _ => link.call(l.id, command::EFFECT, 1, &[OLD_SPECTRUM]),
        };
    }
    for (id, v) in before.brightness {
        let _ = set_brightness(link, l, id, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{sent, Fake};

    fn mouse() -> Fake {
        let stored = [1, 0, 0, 1, 9, 8, 7, 0, 0, 0];
        Fake::default()
            .on(command::EFFECT_2, &[0, 1], &[8, 0, 0])
            .on(command::EFFECT_2, &[1, 1], &stored)
            .on(command::EFFECT_2, &[0, 4], &[3, 0, 0])
            .on(command::BRIGHTNESS_2, &[0, 4], &[100])
            .takes(command::SET_EFFECT_2, 2)
            .takes(command::SET_BRIGHTNESS_2, 2)
            .takes(command::FRAME_2, 0)
    }

    #[test]
    fn frames_and_back() {
        let m = Model::find(0x0084).unwrap(); // DeathAdder V2: wheel and logo
        let fake = mouse();
        let log = fake.log.clone();
        let link = fake.link();
        let mut before = Before::default();
        assert!(!show_effect(m, &link, &mut before, Effect::Cycle, &[[1; 3]; 2], 100).unwrap(), "has a cable");
        assert!(ensure_full_brightness(m, &link, &mut before).unwrap());
        show(m, &link, &mut before, &[[1, 2, 3], [4, 5, 6]]).unwrap();
        assert_eq!(
            sent(&log),
            [(command::SET_BRIGHTNESS_2, vec![0, 4, 255]), (command::FRAME_2, vec![0, 0, 0, 0, 1, 1, 2, 3, 4, 5, 6]), (command::SET_EFFECT_2, vec![0, 0, 8])]
        );
        release(m, &link, &mut before);
        assert_eq!(
            sent(&log),
            [(command::SET_EFFECT_2, vec![0, 1, 1, 0, 0, 1, 9, 8, 7]), (command::SET_EFFECT_2, vec![0, 4, 3]), (command::SET_BRIGHTNESS_2, vec![0, 4, 100])]
        );
        release(m, &link, &mut before);
        assert!(sent(&log).is_empty());
    }

    #[test]
    fn a_wireless_mouse_plays_effects_itself() {
        let m = Model::find(0x00AB).unwrap();
        let fake = mouse();
        let log = fake.log.clone();
        let link = fake.link();
        let mut before = Before::default();
        assert!(show_effect(m, &link, &mut before, Effect::Static, &[[10, 0, 20]; 13], 50).unwrap());
        assert_eq!(sent(&log), [(command::SET_EFFECT_2, vec![0, 0, 1, 0, 0, 1, 10, 0, 20]), (command::SET_BRIGHTNESS_2, vec![0, 4, 127])]);
        let mut two = [[10, 0, 20]; 13];
        two[3] = [1; 3];
        assert!(!show_effect(m, &link, &mut before, Effect::Static, &two, 100).unwrap(), "several colours need a frame");
    }

    #[test]
    fn older_devices() {
        let m = Model::find(0x0203).unwrap(); // BlackWidow Chroma
        let fake = Fake::default().takes(command::FRAME, 2).takes(command::EFFECT, 0);
        let log = fake.log.clone();
        let link = fake.link();
        let mut before = Before::default();
        show(m, &link, &mut before, &[[7; 3]; 132]).unwrap();
        let log_now = sent(&log);
        assert_eq!((log_now.len(), &log_now[5].1[..5], log_now[5].1.len(), &log_now[6]), (7, &[255, 5, 0, 21, 7][..], 4 + 66, &(command::EFFECT, vec![5])));
        release(m, &link, &mut before);
        assert_eq!(sent(&log), [(command::EFFECT, vec![4])]);
        let keys = keys(m);
        assert_eq!((keys.len(), keys[1].name.as_str(), keys[21].along), (132, "Esc", 255));
    }
}
