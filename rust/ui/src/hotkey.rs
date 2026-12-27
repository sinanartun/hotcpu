//! A keyboard shortcut that works in every program.

use hotcpu_core::hotkey::Hotkey;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const ID: i32 = 1;
const TRIAL: i32 = 2;

/// The window that gets WM_HOTKEY.
pub struct GlobalHotkey {
    window: HWND,
    active: Option<Hotkey>,
}

impl GlobalHotkey {
    pub fn new(window: HWND) -> Self {
        Self { window, active: None }
    }

    /// The shortcut that works now; nothing when it is off or taken by another program.
    pub fn active(&self) -> Option<Hotkey> {
        self.active
    }

    /// False when another program already uses the shortcut.
    pub fn set(&mut self, wanted: Option<Hotkey>) -> bool {
        if wanted == self.active {
            return true;
        }
        self.clear();
        let is_free = wanted.is_none_or(|hotkey| self.register(ID, hotkey));
        self.active = wanted.filter(|_| is_free);
        is_free
    }

    /// Whether the shortcut is ours already, or no other program has it.
    pub fn is_available(&self, hotkey: Hotkey) -> bool {
        if Some(hotkey) == self.active {
            return true;
        }
        let is_free = self.register(TRIAL, hotkey);
        if is_free {
            // SAFETY: registered just now.
            let _ = unsafe { UnregisterHotKey(Some(self.window), TRIAL) };
        }
        is_free
    }

    fn register(&self, id: i32, hotkey: Hotkey) -> bool {
        let mut modifiers = MOD_NOREPEAT;
        for (is_needed, modifier) in [(hotkey.alt, MOD_ALT), (hotkey.ctrl, MOD_CONTROL), (hotkey.shift, MOD_SHIFT)] {
            if is_needed {
                modifiers |= modifier;
            }
        }
        // SAFETY: no preconditions.
        unsafe { RegisterHotKey(Some(self.window), id, modifiers, hotkey.key.into()) }.is_ok()
    }

    fn clear(&mut self) {
        if self.active.take().is_some() {
            // SAFETY: registered by `set`.
            let _ = unsafe { UnregisterHotKey(Some(self.window), ID) };
        }
    }
}

impl Drop for GlobalHotkey {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Ctrl+Alt is AltGr: on a Turkish keyboard Ctrl+Alt+Q types "@". Whether one of the installed
/// keyboards uses the combination.
pub fn types_character(hotkey: &Hotkey) -> bool {
    let mut keys = [0u8; 256];
    let mut hold = |held: &[VIRTUAL_KEY]| held.iter().for_each(|key| keys[usize::from(key.0)] = 0x80);
    hold(&[VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU]);
    if hotkey.shift {
        hold(&[VK_SHIFT, VK_LSHIFT]);
    }
    /// Asking must not change what the next key types.
    const KEEP_STATE: u32 = 4;
    let key = u32::from(hotkey.key);
    let mut layouts = [HKL::default(); 32];
    // SAFETY: the lengths of all buffers are those of the slices.
    unsafe {
        let count = GetKeyboardLayoutList(Some(&mut layouts)).max(0) as usize;
        layouts.iter().take(count).any(|&layout| {
            let mut typed = [0u16; 8];
            let scan_code = MapVirtualKeyExW(key, MAPVK_VK_TO_VSC, Some(layout));
            let length = ToUnicodeEx(key, scan_code, &keys, &mut typed, KEEP_STATE, Some(layout));
            // Negative: a dead key, such as an accent. Control characters are not text.
            length < 0 || (length > 0 && !char::from_u32(typed[0].into()).is_some_and(char::is_control))
        })
    }
}
