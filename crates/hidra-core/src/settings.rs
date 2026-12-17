//! Settings that a device keeps by itself, such as the sidetone of a headset. The device
//! module says which there are, and the settings window shows what it is told.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Headset, TransportError};

/// [`Setting::id`] -> value.
pub type Values = BTreeMap<String, u16>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    /// Its name in the settings file.
    pub id: String,
    /// What it is called in a sentence: "sidetone".
    pub name: String,
    pub help: String,
    /// What to start with if the device can't tell how it is set.
    pub first: u16,
    pub control: Control,
    /// It can be changed as often as you like, since the device only stores it when told
    /// to ([`Settings::keep`]). Those can be different for each program.
    #[serde(default)]
    pub quick: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    /// From 0, which is off, to this.
    Level(u16),
    /// Possible values and what they are called.
    Choice(Vec<(u16, String)>),
}

impl Setting {
    pub fn new(id: &str, name: &str, help: &str, first: u16, control: Control) -> Self {
        Self { id: id.into(), name: name.into(), help: help.into(), first, control, quick: false }
    }

    pub fn quick(self) -> Self {
        Self { quick: true, ..self }
    }

    /// The nearest value the device has, going down.
    pub fn fit(&self, value: u16) -> u16 {
        match &self.control {
            Control::Level(max) => value.min(*max),
            Control::Choice(c) => c.iter().map(|c| c.0).filter(|v| *v <= value).max().or(c.first().map(|c| c.0)).unwrap_or(value),
        }
    }

    /// Whether two values are as good as the same. Fine levels, such as percent, come back
    /// rounded.
    pub fn same(&self, a: u16, b: u16) -> bool {
        match &self.control {
            Control::Level(max) => a.abs_diff(b) <= max / 50,
            Control::Choice(_) => a == b,
        }
    }

    /// Whether it can have this value.
    pub fn has(&self, value: u16) -> bool {
        self.fit(value) == value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    Headset,
    Mouse,
}

pub trait Settings {
    fn owner(&self) -> Owner;
    /// In the order to show and set them.
    fn list(&self) -> Vec<Setting>;
    /// How the device is set now, as far as it says.
    fn read(&mut self) -> Result<Values, TransportError> {
        Ok(Values::new())
    }
    fn set(&mut self, id: &str, value: u16) -> Result<(), TransportError>;
    /// Called once after changes, for devices that otherwise forget them.
    fn keep(&mut self) -> Result<(), TransportError> {
        Ok(())
    }
    /// Takes settings even while the battery says it is switched off.
    fn anytime(&self) -> bool {
        false
    }
    /// USB IDs of the sound device with its microphone, if the system sets how loud that is.
    fn microphone(&self) -> Option<(u16, u16)> {
        None
    }
}

impl<S: Settings + ?Sized> Settings for &mut S {
    fn owner(&self) -> Owner {
        (**self).owner()
    }

    fn list(&self) -> Vec<Setting> {
        (**self).list()
    }

    fn read(&mut self) -> Result<Values, TransportError> {
        (**self).read()
    }

    fn set(&mut self, id: &str, value: u16) -> Result<(), TransportError> {
        (**self).set(id, value)
    }

    fn keep(&mut self) -> Result<(), TransportError> {
        (**self).keep()
    }

    fn anytime(&self) -> bool {
        (**self).anytime()
    }

    fn microphone(&self) -> Option<(u16, u16)> {
        (**self).microphone()
    }
}

pub const SIDETONE: &str = "sidetone";
pub const AUTO_OFF: &str = "auto_off_minutes";
pub const EQUALIZER: &str = "equalizer";

pub fn sidetone(max: u16) -> Setting {
    Setting::new(SIDETONE, "sidetone", "How loud you hear your own voice.", 3.min(max).max(max / 3), Control::Level(max))
}

/// Possible times in minutes, ascending; 0 is never.
pub fn auto_off(minutes: &[u16]) -> Setting {
    let text = |m: u16| match m {
        0 => "Never".into(),
        1 => "After 1 minute".into(),
        m => format!("After {m} minutes"),
    };
    let s = Setting::new(AUTO_OFF, "switch-off time", "Saves the battery when you leave the headset on.", 30, Control::Choice(minutes.iter().map(|m| (*m, text(*m))).collect()));
    Setting { first: s.fit(30), ..s }
}

/// Most headsets: sidetone and switch-off time, and no way to ask for them.
pub struct Simple<'a>(pub &'a mut dyn Headset);

impl Settings for Simple<'_> {
    fn owner(&self) -> Owner {
        Owner::Headset
    }

    fn list(&self) -> Vec<Setting> {
        let info = self.0.info();
        let sidetone = (info.sidetone_max > 0).then(|| sidetone(info.sidetone_max.into()));
        sidetone.into_iter().chain((!info.auto_off.is_empty()).then(|| auto_off(&info.auto_off))).collect()
    }

    fn set(&mut self, id: &str, value: u16) -> Result<(), TransportError> {
        match id {
            SIDETONE => self.0.set_sidetone(value.min(255) as u8),
            AUTO_OFF => self.0.set_auto_off(value),
            _ => Err(TransportError(format!("no setting {id}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_fit() {
        assert_eq!([0, 9, 10, 200].map(|v| sidetone(9).fit(v)), [0, 9, 9, 9]);
        let off = auto_off(&[0, 5, 15, 60]);
        assert_eq!([0, 4, 20, 999].map(|v| off.fit(v)), [0, 0, 15, 60]);
        assert!(sidetone(100).same(50, 51) && !sidetone(9).same(5, 6));
        assert_eq!((off.first, auto_off(&[10, 20]).fit(3)), (15, 10));
    }
}
