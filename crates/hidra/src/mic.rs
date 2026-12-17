//! The recording level of a headset's microphone, which Windows has and the headset doesn't.

use hidra_core::settings::{Control, Owner, Setting, Settings, Values};
use hidra_core::TransportError;
use windows::core::Result;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eCapture, IDeviceTopology, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

const ID: &str = "mic_volume";

/// The level of the microphone that belongs to this USB device.
fn find(vid: u16, pid: u16) -> Result<Option<IAudioEndpointVolume>> {
    let usb = format!("usb#vid_{vid:04x}&pid_{pid:04x}");
    // SAFETY: COM calls on pointers that the crate keeps alive. The device name is ours to free.
    unsafe {
        // Fails if this thread chose another kind before, which is fine too.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let microphones = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for i in 0..microphones.GetCount()? {
            let m = microphones.Item(i)?;
            let Ok(name) = m.Activate::<IDeviceTopology>(CLSCTX_ALL, None).and_then(|t| t.GetConnector(0)).and_then(|c| c.GetDeviceIdConnectedTo()) else { continue };
            let is_it = name.to_string().is_ok_and(|n| n.to_ascii_lowercase().contains(&usb));
            CoTaskMemFree(Some(name.0.cast()));
            if is_it {
                return m.Activate(CLSCTX_ALL, None).map(Some);
            }
        }
    }
    Ok(None)
}

fn fail(e: windows::core::Error) -> TransportError {
    TransportError(format!("microphone volume: {e}"))
}

/// A headset's own settings and its recording level.
struct WithMic<'a> {
    headset: Box<dyn Settings + 'a>,
    level: IAudioEndpointVolume,
}

/// Add the recording level, if this device has a microphone that Windows knows.
pub fn with_mic<'a>(device: Box<dyn Settings + 'a>) -> Box<dyn Settings + 'a> {
    let Some((vid, pid)) = device.microphone() else { return device };
    match find(vid, pid) {
        Ok(Some(level)) => Box::new(WithMic { headset: device, level }),
        Ok(None) => device,
        Err(e) => {
            tracing::warn!("{}", fail(e).0);
            device
        }
    }
}

impl Settings for WithMic<'_> {
    fn owner(&self) -> Owner {
        self.headset.owner()
    }

    fn list(&self) -> Vec<Setting> {
        let mut list = self.headset.list();
        list.insert(1.min(list.len()), Setting::new(ID, "microphone volume", "How loud Windows records you, in percent.", 80, Control::Level(100)));
        list
    }

    fn read(&mut self) -> std::result::Result<Values, TransportError> {
        let mut now = self.headset.read()?;
        // SAFETY: a plain COM call.
        if let Ok(level) = unsafe { self.level.GetMasterVolumeLevelScalar() } {
            now.insert(ID.into(), (level * 100.0).round() as u16);
        }
        Ok(now)
    }

    fn set(&mut self, id: &str, value: u16) -> std::result::Result<(), TransportError> {
        if id != ID {
            return self.headset.set(id, value);
        }
        // SAFETY: as above; Windows takes 0 to 1.
        unsafe { self.level.SetMasterVolumeLevelScalar(f32::from(value.min(100)) / 100.0, std::ptr::null()) }.map_err(fail)
    }

    fn keep(&mut self) -> std::result::Result<(), TransportError> {
        self.headset.keep()
    }

    fn anytime(&self) -> bool {
        self.headset.anytime()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs an Arctis Pro Wireless; only reads"]
    fn arctis_pro_wireless() {
        let level = find(0x1038, 0x1294).unwrap().expect("no such microphone");
        println!("{}", unsafe { level.GetMasterVolumeLevelScalar() }.unwrap());
    }

    #[test]
    fn unknown_devices_have_no_microphone() {
        // Build machines may have no sound at all, which is an error.
        assert!(!matches!(find(0xFFFF, 0xFFFF), Ok(Some(_))));
    }
}
