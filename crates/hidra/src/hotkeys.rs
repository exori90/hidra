//! Keys that work in every program. On Linux they need X11: Wayland doesn't let programs
//! have them this way.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use hidra_core::binds::{parse_action, Action, Switch};

pub struct Hotkeys {
    /// `None` if the system has none for us.
    manager: Option<GlobalHotKeyManager>,
    /// As in the settings file.
    wanted: BTreeMap<String, String>,
    registered: Vec<HotKey>,
    actions: Arc<Mutex<BTreeMap<u32, Switch>>>,
}

/// Our names of keys in the words of the library.
fn parse(keys: &str) -> Result<HotKey, String> {
    let name = |k: &str| match k.trim().to_ascii_lowercase().as_str() {
        "win" => "super".to_string(),
        "equals" => "equal".into(),
        "return" => "enter".into(),
        "del" => "delete".into(),
        "ins" => "insert".into(),
        "pgup" => "pageup".into(),
        "pgdn" => "pagedown".into(),
        "prtsc" => "printscreen".into(),
        k => k.into(),
    };
    keys.split('+').map(name).collect::<Vec<_>>().join("+").parse().map_err(|_| format!("{keys:?} can't be a hotkey"))
}

impl Hotkeys {
    /// Needs the main loop of this thread.
    pub fn new(perform: impl Fn(Switch) + Send + Sync + 'static) -> Self {
        let actions: Arc<Mutex<BTreeMap<u32, Switch>>> = Arc::default();
        let a = Arc::clone(&actions);
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            let action = a.lock().unwrap().get(&e.id()).cloned();
            if let Some(s) = action.filter(|_| e.state() == HotKeyState::Pressed) {
                perform(s);
            }
        }));
        Self { manager: None, wanted: BTreeMap::new(), registered: Vec::new(), actions }
    }

    /// Use these from now on. Returns the ones that don't work.
    pub fn set(&mut self, wanted: &BTreeMap<String, String>) -> Vec<String> {
        if self.wanted == *wanted {
            return Vec::new();
        }
        self.wanted = wanted.clone();
        if self.manager.is_none() {
            self.manager = GlobalHotKeyManager::new().map_err(|e| tracing::warn!("no hotkeys: {e}")).ok();
        }
        let Some(manager) = &self.manager else { return wanted.keys().cloned().collect() };
        for k in self.registered.drain(..) {
            if let Err(e) = manager.unregister(k) {
                tracing::warn!("hotkey {k}: {e}");
            }
        }
        let mut actions = self.actions.lock().unwrap();
        actions.clear();
        let mut failed = Vec::new();
        for (keys, action) in wanted {
            let done = parse(keys).and_then(|k| match parse_action(action)? {
                Action::Switch(s) => manager.register(k).map(|()| (k, s)).map_err(|e| e.to_string()),
                _ => Err(format!("{action:?} can't have a hotkey")),
            });
            match done {
                Ok((k, s)) => {
                    actions.insert(k.id(), s);
                    self.registered.push(k);
                }
                Err(e) => {
                    tracing::warn!("hotkey {keys}: {e}");
                    failed.push(keys.clone());
                }
            }
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_we_know_can_be_one() {
        let named = "enter,esc,tab,space,backspace,delete,insert,home,end,pageup,pagedown,up,down,left,right,printscreen,minus,equals,comma,period,a,z,0,9,num0,num9,F1,F24";
        for k in named.split(',') {
            let keys = format!("ctrl+alt+shift+win+{k}");
            assert!(parse_action(&keys).is_ok() && parse(&keys).is_ok(), "{keys}");
        }
        assert_eq!(parse("ctrl+p").unwrap(), parse("Ctrl + P").unwrap());
        assert!(parse("ctrl").is_err());
    }

    /// Windows' message is sent by ourselves, as it keeps simulated keys from programs that
    /// run as administrator, and one may be in front.
    #[cfg(windows)]
    #[test]
    fn a_press_arrives() {
        use hidra_core::binds::Pick;
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_HOTKEY};
        let seen: Arc<Mutex<Vec<Switch>>> = Arc::default();
        let s = Arc::clone(&seen);
        let (waker, main_loop) = crate::win::main_loop();
        let mut h = Hotkeys::new(move |a| s.lock().unwrap().push(a));
        let wanted = |k: &str| BTreeMap::from([(k.to_string(), "profile:next".to_string())]);
        assert!(h.set(&wanted("ctrl+alt+shift+F23")).is_empty());
        assert_eq!(h.set(&BTreeMap::from([("ctrl+alt+shift+F24".into(), "F1".into())])), ["ctrl+alt+shift+F24"]);
        // Free again.
        assert!(h.set(&wanted("ctrl+alt+shift+F23")).is_empty());
        let class: Vec<u16> = "global_hotkey_app\0".encode_utf16().collect();
        let mut window = std::ptr::null_mut();
        // SAFETY: the class name outlives the calls.
        unsafe {
            loop {
                window = FindWindowExW(std::ptr::null_mut(), window, class.as_ptr(), std::ptr::null());
                assert!(!window.is_null());
                let mut process = 0;
                GetWindowThreadProcessId(window, &mut process);
                if process == std::process::id() {
                    break;
                }
            }
            PostMessageW(window, WM_HOTKEY, h.registered[0].id() as usize, 0x86 << 16);
        }
        waker.wake();
        main_loop.run(|| seen.lock().unwrap().is_empty());
        assert_eq!(*seen.lock().unwrap(), [Switch::Profile(Pick::Next)]);
    }
}
