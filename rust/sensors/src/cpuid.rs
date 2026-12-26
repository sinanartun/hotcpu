// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/CpuId.cs).

//! What the processor says about itself.

use std::arch::x86_64::{__cpuid, __cpuid_count};

const EXTENDED: u32 = 0x8000_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Intel,
    Amd,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreType {
    Performance,
    Efficient,
    Unknown,
}

/// One logical processor, as seen from itself.
#[derive(Debug, Clone)]
pub struct CpuInfo {
    pub vendor: Vendor,
    pub name: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    /// CPUID leaf 6: bit 0 is a sensor per core, bit 6 one for the package.
    pub thermal: u32,
    pub core_type: CoreType,
    pub has_tsc: bool,
    /// The time stamp counter runs at the same speed whatever the core does.
    pub invariant_tsc: bool,
    /// The first Athlon 64s say here whether they have a temperature sensor.
    pub amd_thermal_sensor: bool,
    /// Leaf 0x8000001E of an AMD CPU: which core and which node this is.
    pub amd_core: u32,
    pub amd_node: u32,
    /// The package and the core in it that this thread belongs to.
    pub package: u32,
    pub core: u32,
}

impl CpuInfo {
    /// Describes the logical processor this runs on.
    pub fn read() -> Self {
        let zero = __cpuid(0);
        let vendor = match (zero.ebx, zero.edx, zero.ecx) {
            (0x756E_6547, 0x4965_6E69, 0x6C65_746E) => Vendor::Intel, // "GenuineIntel"
            (0x6874_7541, 0x6974_6E65, 0x444D_4163) => Vendor::Amd,   // "AuthenticAMD"
            _ => Vendor::Other,
        };
        let highest_extended = __cpuid(EXTENDED).eax;
        let leaf = |number: u32| {
            let exists = number <= if number < EXTENDED { zero.eax } else { highest_extended };
            exists.then(|| __cpuid_count(number, 0))
        };

        let one = __cpuid(1);
        let (family, model) = family_and_model(one.eax);
        let ids = match vendor {
            Vendor::Intel => intel_id_bits((one.ebx >> 16) & 0xFF, leaf(4).map(|l| l.eax)),
            Vendor::Amd => (0, amd_core_bits(family, leaf(EXTENDED + 8).map(|l| l.ecx))),
            Vendor::Other => (0, 0),
        };
        let (package, core) = package_and_core(one.ebx >> 24, ids);
        let power = leaf(EXTENDED + 7).map_or(0, |l| l.edx);
        let amd = leaf(EXTENDED + 0x1E).filter(|_| vendor == Vendor::Amd);
        Self {
            vendor,
            name: short_name(&brand(highest_extended)),
            family,
            model,
            stepping: one.eax & 0xF,
            thermal: leaf(6).map_or(0, |l| l.eax),
            core_type: match leaf(0x1A).filter(|_| vendor == Vendor::Intel).map(|l| l.eax >> 24) {
                Some(0x40) => CoreType::Performance,
                Some(0x20) => CoreType::Efficient,
                _ => CoreType::Unknown,
            },
            has_tsc: one.edx & 0x10 != 0,
            invariant_tsc: power & 0x100 != 0,
            amd_thermal_sensor: power & 1 != 0,
            amd_core: amd.map_or(0, |l| l.ebx & 0xFF),
            amd_node: amd.map_or(0, |l| l.ecx & 0xFF),
            package,
            core,
        }
    }
}

fn family_and_model(eax: u32) -> (u32, u32) {
    let family = ((eax & 0x0FF0_0000) >> 20) + ((eax & 0x0F00) >> 8);
    let model = ((eax & 0x0F_0000) >> 12) + ((eax & 0xF0) >> 4);
    (family, model)
}

/// How many bits of the APIC number tell the threads of a core apart, and how many the cores.
fn intel_id_bits(threads_per_package: u32, cache: Option<u32>) -> (u32, u32) {
    let cores = cache.map_or(1, |eax| ((eax >> 26) & 0x3F) + 1);
    (bits_for(threads_per_package / cores), bits_for(cores))
}

/// AMD's threads are counted as cores here; the core number then comes from leaf 0x8000001E.
fn amd_core_bits(family: u32, sizes: Option<u32>) -> u32 {
    let Some(ecx) = sizes else { return 0 };
    match (ecx >> 12) & 0xF {
        size @ 4..=6 if family == 0x17 || family == 0x19 => size,
        _ => bits_for((ecx & 0xFF) + 1),
    }
}

fn package_and_core(apic: u32, (thread_bits, core_bits): (u32, u32)) -> (u32, u32) {
    let package = apic >> (core_bits + thread_bits);
    (package, (apic >> thread_bits) - (package << core_bits))
}

fn bits_for(count: u32) -> u32 {
    count.checked_next_power_of_two().map_or(32, u32::trailing_zeros)
}

fn brand(highest_extended: u32) -> String {
    if highest_extended < EXTENDED + 4 {
        return String::new();
    }
    let bytes: Vec<u8> = (EXTENDED + 2..=EXTENDED + 4)
        .flat_map(|leaf| {
            let r = __cpuid(leaf);
            [r.eax, r.ebx, r.ecx, r.edx]
        })
        .flat_map(u32::to_le_bytes)
        .take_while(|&b| b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// "Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz" becomes "Intel Core i7-8700K".
fn short_name(brand: &str) -> String {
    let mut name = brand.to_owned();
    for clutter in ["(R)", "(TM)", "(tm)", "CPU"] {
        name = name.replace(clutter, "");
    }
    // Longer numbers first: "6-Core Processor" is also the end of "16-Core Processor".
    for count in ["Dual", "Triple", "Quad", "Six", "Eight", "64", "32", "24", "16", "12", "8", "6"] {
        name = name.replace(&format!("{count}-Core Processor"), "");
    }
    let name = name.rsplit_once('@').map_or(name.as_str(), |(before, _)| before);
    name.split_whitespace().collect::<Vec<_>>().join(" ")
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

    #[test]
    fn names_lose_what_every_cpu_says() {
        assert_eq!(short_name("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz"), "Intel Core i7-8700K");
        assert_eq!(short_name("AMD Ryzen 9 9950X3D 16-Core Processor          "), "AMD Ryzen 9 9950X3D");
        assert_eq!(short_name("13th Gen Intel(R) Core(TM) i9-13900K"), "13th Gen Intel Core i9-13900K");
        assert_eq!(short_name("AMD Ryzen 7 2700X Eight-Core Processor"), "AMD Ryzen 7 2700X");
    }

    #[test]
    fn apic_numbers_are_split_into_package_and_core() {
        // 16 threads in 8 possible cores: the lowest bit is the thread.
        let intel = intel_id_bits(16, Some(7 << 26));
        assert_eq!(intel, (1, 3));
        assert_eq!(package_and_core(5, intel), (0, 2));
        assert_eq!(package_and_core(21, intel), (1, 2));

        // A 16-core Ryzen 9000 has 32 threads.
        let amd = (0, amd_core_bits(0x1A, Some(0x501F)));
        assert_eq!(amd, (0, 5));
        assert_eq!(package_and_core(31, amd), (0, 31));
        // A 6-core Ryzen leaves gaps in its numbers.
        assert_eq!(amd_core_bits(0x17, Some(0x400B)), 4);
    }
}
