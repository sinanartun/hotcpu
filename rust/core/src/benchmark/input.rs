//! The models of the mice and keyboards. Only wired ones and those with a receiver of their own say
//! what they are.

use regex_lite::Regex;

use crate::text;

/// A part of a mouse or keyboard, with the names that its maker put into it.
#[derive(Clone, Debug, PartialEq)]
pub struct InputDevice {
    pub path: String,
    pub is_keyboard: bool,
    pub maker: String,
    pub product: String,
}

/// Without those that only have a general name.
pub fn models(devices: &[InputDevice], keyboards: bool) -> Vec<String> {
    // Bluetooth devices carry a name that their owner can change ("Anna's mouse"), and have no USB
    // path. Built-in keyboards and touchpads have none either.
    let usb = Regex::new(r"(?i)^\\\\\?\\hid#(vid_[0-9a-f]{4}&pid_[0-9a-f]{4})").expect("a valid pattern");
    let model = |device: &InputDevice| Some(text::fold(usb.captures(&device.path)?.get(1)?.as_str()));

    // A gaming mouse is also a keyboard to Windows, for its macro keys, and the other way around. The
    // first part of a device is what it really is.
    let mut first: Vec<(String, &InputDevice)> = Vec::new();
    for device in devices {
        let Some(model) = model(device) else { continue };
        match first.iter_mut().find(|(other, _)| *other == model) {
            Some((_, known)) if text::fold(&device.path) < text::fold(&known.path) => *known = device,
            Some(_) => {}
            None => first.push((model, device)),
        }
    }
    let mut names: Vec<String> = Vec::new();
    for (_, device) in first.iter().filter(|(_, device)| device.is_keyboard == keyboards) {
        if let Some(name) = name(device)
            && !names.iter().any(|other| text::same(other, &name))
        {
            names.push(name);
        }
    }
    names
}

fn name(device: &InputDevice) -> Option<String> {
    let (maker, product) = (device.maker.trim(), device.product.trim());
    let pattern = |pattern: &str| Regex::new(pattern).expect("a valid pattern");
    // A receiver does not say which mouse or keyboard is behind it.
    if pattern("(?i)receiver|dongle|cordless device|virtual|bluetooth").is_match(product) {
        return None;
    }
    let general = pattern(
        r"(?i)\b(usb|hid|2\.4g(hz)?|compliant|composite|standard|generic|wired|wireless|optical|gaming|mouse|keyboard|input|device)\b",
    );
    if !general.replace_all(product, "").chars().any(char::is_alphanumeric) {
        return None;
    }
    Some(if text::starts_with(product, maker) { product.into() } else { format!("{maker} {product}") })
}

#[cfg(windows)]
pub fn read() -> Vec<InputDevice> {
    use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetManufacturerString, HidD_GetProductString};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::UI::Input::*;
    use windows::core::{HSTRING, Owned};

    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // SAFETY: the first call only counts, and the list is as long as said in the second one.
    let list = unsafe {
        if GetRawInputDeviceList(None, &mut count, size) != 0 || count == 0 {
            return Vec::new();
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let found = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, size);
        if found == u32::MAX {
            return Vec::new();
        }
        list.truncate(found as usize);
        list
    };

    let read = |entry: &RAWINPUTDEVICELIST| {
        let mut path = [0u16; 512];
        let mut length = path.len() as u32;
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: the buffers are as long as said, and the handle is closed by `Owned`.
        unsafe {
            let buffer = Some(path.as_mut_ptr().cast());
            let copied = GetRawInputDeviceInfoW(Some(entry.hDevice), RIDI_DEVICENAME, buffer, &mut length);
            if copied == 0 || copied == u32::MAX {
                return None;
            }
            let path = until_zero(&path);
            // No read or write access, so nothing that is typed can be seen.
            let flags = FILE_FLAGS_AND_ATTRIBUTES(0);
            let device = CreateFileW(&HSTRING::from(&path), 0, share, None, OPEN_EXISTING, flags, None).ok()?;
            let device: Owned<HANDLE> = Owned::new(device);
            // USB texts have at most 126 characters.
            let mut buffer = [0u16; 127];
            let bytes = size_of_val(&buffer) as u32;
            let maker = HidD_GetManufacturerString(*device, buffer.as_mut_ptr().cast(), bytes);
            let maker = if maker != 0 { until_zero(&buffer) } else { String::new() };
            let product = HidD_GetProductString(*device, buffer.as_mut_ptr().cast(), bytes);
            let product = if product != 0 { until_zero(&buffer) } else { String::new() };
            Some(InputDevice { path, is_keyboard: entry.dwType == RIM_TYPEKEYBOARD, maker, product })
        }
    };
    list.iter()
        .filter(|entry| entry.dwType == RIM_TYPEMOUSE || entry.dwType == RIM_TYPEKEYBOARD)
        .filter_map(read)
        .collect()
}

#[cfg(windows)]
fn until_zero(units: &[u16]) -> String {
    String::from_utf16_lossy(units.split(|&unit| unit == 0).next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_model_names_stay() {
        let device = |path: &str, is_keyboard: bool, maker: &str, product: &str| InputDevice {
            path: format!(r"\\?\HID#{path}#8&1&0&0000#{{0}}"),
            is_keyboard,
            maker: maker.into(),
            product: product.into(),
        };
        let devices = [
            // One mouse with a part for macro keys, one keyboard with one for its wheel.
            device("VID_046D&PID_C092&MI_01&Col01", true, "Logitech", "G203 LIGHTSYNC Gaming Mouse"),
            device("VID_046D&PID_C092&MI_00", false, "Logitech", "G203 LIGHTSYNC Gaming Mouse"),
            device("VID_1B1C&PID_1B49&MI_00", true, "Corsair", "Corsair K70 RGB MK.2"),
            device("VID_1B1C&PID_1B49&MI_01&Col02", false, "Corsair", "Corsair K70 RGB MK.2"),
            device("VID_046D&PID_C52B&MI_00", true, "Logitech", "USB Receiver"),
            device("VID_046D&PID_C52C&MI_02", true, "Logitech", "Cordless Device"),
            device("VID_0000&PID_0001", false, "PixArt", "USB Optical Mouse"),
            device("{00001124-0000-1000-8000-00805F9B34FB}_VID&0002046D_PID&B342", true, "", "Anna's keyboard"),
            device("ELAN0001&Col01", false, "", "Touchpad"),
        ];
        assert_eq!(models(&devices, false), ["Logitech G203 LIGHTSYNC Gaming Mouse"]);
        assert_eq!(models(&devices, true), ["Corsair K70 RGB MK.2"]);
    }
}
