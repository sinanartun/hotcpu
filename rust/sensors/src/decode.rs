// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/Amd17Cpu.cs and IntelCpu.cs).

//! Turns raw register values into readings. No hardware access, so it can be tested anywhere.

/// THM_TCON_CUR_TMP of a Ryzen: the control temperature in °C.
pub fn amd_tctl(raw: u32) -> f32 {
    const OFFSET_FLAG: u32 = 0x80000;
    let t = ((raw >> 21) * 125) as f32 / 1000.0;
    if raw & OFFSET_FLAG != 0 { t - 49.0 } else { t }
}

/// How far a CPU's control temperature is above the real one. Only early Ryzens have this.
pub fn amd_tctl_offset(cpu_name: &str) -> f32 {
    let has = |names: &[&str]| names.iter().any(|n| cpu_name.contains(n));
    if has(&["1600X", "1700X", "1800X"]) {
        -20.0
    } else if has(&["Threadripper 19", "Threadripper 29"]) {
        -27.0
    } else if has(&["2700X"]) {
        -10.0
    } else {
        0.0
    }
}

/// Temperature of one core chiplet, or None when there is none at this address.
pub fn amd_ccd(raw: u32) -> Option<f32> {
    let raw = (raw & 0xFFF) as i32;
    let t = (raw * 125 - 305_000) as f32 / 1000.0;
    (raw > 0 && t < 125.0).then_some(t)
}

/// Address of the first chiplet's temperature, for the models that have one.
pub fn amd_ccd_base(model: u32) -> Option<u32> {
    match model {
        0x31 | 0x71 | 0x21 => Some(0x0005_9954),
        0x61 | 0x44 => Some(0x0005_9B08),
        _ => None,
    }
}

/// Where the core's and the SoC's voltage are, after the start of the voltage registers.
pub fn amd_voltage_planes(model: u32) -> (u32, u32) {
    match model {
        0x31 => (0x14, 0x10),
        0x71 | 0x21 | 0x61 | 0x44 => (0x10, 0xC),
        _ => (0xC, 0x10),
    }
}

/// Volts from a voltage number, of which only the lowest eight bits count.
pub fn amd_voltage(raw: u32) -> f32 {
    (1.55 - 0.00625 * f64::from(raw & 0xFF)) as f32
}

/// Times 100 MHz, from the register that describes a performance state.
pub fn amd_multiplier(family: u32, raw: u32) -> f64 {
    if family == 0x1A {
        f64::from((raw & 0xFFF) * 5) / 100.0
    } else {
        2.0 * f64::from(raw & 0xFF) / f64::from((raw >> 8) & 0x3F)
    }
}

/// IA32_THERM_STATUS or IA32_PACKAGE_THERM_STATUS: °C, or None when the reading is not valid.
pub fn intel_temperature(raw: u32, tj_max: f32) -> Option<f32> {
    (raw & 0x8000_0000 != 0).then_some(tj_max - ((raw & 0x007F_0000) >> 16) as f32)
}

/// Joules per step of the energy counters.
pub fn energy_unit(raw: u32) -> f64 {
    0.5f64.powi(((raw >> 8) & 0x1F) as i32)
}

/// Joules per step of an Intel CPU's energy counters, or None for the ones without counters.
pub fn intel_energy_unit(family: u32, model: u32, raw: u32) -> Option<f64> {
    if family != 6 {
        return None;
    }
    let bits = ((raw >> 8) & 0x1F) as i32;
    match model {
        // Core 2, the first Atoms and the first Core i.
        0x0F | 0x17 | 0x1C | 0x36 | 0x1A | 0x1E | 0x1F | 0x25 | 0x2C | 0x2E | 0x2F => None,
        // Silvermont and Airmont count in microjoules.
        0x37 | 0x4A | 0x4D | 0x5A | 0x5D | 0x4C => Some(1.0e-6 * 2f64.powi(bits)),
        _ => Some(energy_unit(raw)),
    }
}

/// Watts between two readings of a 32-bit energy counter that may have wrapped around.
pub fn watts(last: u32, now: u32, unit: f64, seconds: f64) -> Option<f32> {
    (seconds > 0.0).then(|| (now.wrapping_sub(last) as f64 * unit / seconds) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tctl_uses_eighths_of_a_degree_and_the_offset_flag() {
        assert_eq!(amd_tctl(480 << 21), 60.0);
        assert_eq!(amd_tctl((872 << 21) | 0x80000), 60.0);
    }

    #[test]
    fn early_ryzens_have_an_offset() {
        assert_eq!(amd_tctl_offset("AMD Ryzen 7 2700X"), -10.0);
        assert_eq!(amd_tctl_offset("AMD Ryzen 9 9950X"), 0.0);
    }

    #[test]
    fn a_missing_chiplet_has_no_temperature() {
        assert_eq!(amd_ccd(0), None);
        assert_eq!(amd_ccd(2840), Some(50.0));
        assert_eq!(amd_ccd(0xFFF), None); // 206.9 °C
    }

    #[test]
    fn amd_clock_and_voltage_numbers() {
        assert_eq!(amd_multiplier(0x1A, 860), 43.0);
        assert_eq!(amd_multiplier(0x19, 0x0AAF), 35.0);
        assert_eq!(amd_voltage(0xFF20), 1.35);
    }

    #[test]
    fn intel_counts_down_from_the_limit() {
        assert_eq!(intel_temperature(0x8000_0000 | (40 << 16), 100.0), Some(60.0));
        assert_eq!(intel_temperature(40 << 16, 100.0), None);
    }

    #[test]
    fn intel_energy_units_depend_on_the_model() {
        assert_eq!(intel_energy_unit(6, 0xB7, 14 << 8), Some(1.0 / 16384.0));
        assert_eq!(intel_energy_unit(6, 0x4C, 5 << 8), Some(32.0e-6));
        assert_eq!(intel_energy_unit(6, 0x1E, 14 << 8), None);
    }

    #[test]
    fn energy_counter_may_wrap() {
        let unit = energy_unit(16 << 8);
        assert_eq!(unit, 1.0 / 65536.0);
        assert_eq!(watts(u32::MAX - 65535, 65536 * 9, unit, 1.0), Some(10.0));
        assert_eq!(watts(0, 1, unit, 0.0), None);
    }
}
