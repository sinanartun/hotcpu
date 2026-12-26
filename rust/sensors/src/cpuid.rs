// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/CpuId.cs).

//! What the processor says about itself.

use std::arch::x86_64::{__cpuid, __cpuid_count};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Intel,
    Amd,
    Other,
}

#[derive(Debug, Clone)]
pub struct CpuInfo {
    pub vendor: Vendor,
    pub name: String,
    pub family: u32,
    pub model: u32,
    /// CPUID leaf 6: bit 0 is a sensor per core, bit 6 one for the package.
    pub thermal: u32,
}

impl CpuInfo {
    pub fn read() -> Self {
        let zero = __cpuid(0);
        let vendor = match (zero.ebx, zero.edx, zero.ecx) {
            (0x756E_6547, 0x4965_6E69, 0x6C65_746E) => Vendor::Intel, // "GenuineIntel"
            (0x6874_7541, 0x6974_6E65, 0x444D_4163) => Vendor::Amd,   // "AuthenticAMD"
            _ => Vendor::Other,
        };
        let (family, model) = family_and_model(__cpuid(1).eax);
        let thermal = if zero.eax >= 6 { __cpuid_count(6, 0).eax } else { 0 };
        Self { vendor, name: brand(), family, model, thermal }
    }
}

fn family_and_model(eax: u32) -> (u32, u32) {
    let family = ((eax & 0x0FF0_0000) >> 20) + ((eax & 0x0F00) >> 8);
    let model = ((eax & 0x0F_0000) >> 12) + ((eax & 0xF0) >> 4);
    (family, model)
}

fn brand() -> String {
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return String::new();
    }
    let bytes: Vec<u8> = (0x8000_0002..=0x8000_0004u32)
        .flat_map(|leaf| {
            let r = __cpuid(leaf);
            [r.eax, r.ebx, r.ecx, r.edx]
        })
        .flat_map(u32::to_le_bytes)
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_and_model_include_the_extended_bits() {
        assert_eq!(family_and_model(0x00A6_0F12), (0x19, 0x61)); // Ryzen 7000
        assert_eq!(family_and_model(0x00B4_0F40), (0x1A, 0x44)); // Ryzen 9000
        assert_eq!(family_and_model(0x000B_0671), (0x06, 0xB7)); // Core 13th generation
    }
}
