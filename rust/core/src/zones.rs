//! The thermal zones that Windows itself knows. They need neither a driver nor Administrator rights.

use windows::Win32::System::Performance::*;
use windows::core::w;

use crate::reading::Sensor;
use crate::temperature::CELSIUS;

pub struct ThermalZones {
    /// The query and its counter. Nothing when Windows has no such counter.
    query: Option<(PDH_HQUERY, PDH_HCOUNTER)>,
}

// SAFETY: a query may be used from any thread, one at a time, and it has only one owner here.
unsafe impl Send for ThermalZones {}

impl ThermalZones {
    pub fn open() -> Self {
        let mut query = PDH_HQUERY::default();
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: the query is closed when the counter can't be added, or else by `drop`.
        unsafe {
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return Self { query: None };
            }
            let path = w!(r"\Thermal Zone Information(*)\High Precision Temperature");
            if PdhAddEnglishCounterW(query, path, 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return Self { query: None };
            }
        }
        Self { query: Some((query, counter)) }
    }

    pub fn read(&mut self) -> Vec<Sensor> {
        let zones = self.values().into_iter().filter_map(|(zone, value)| {
            Some(Sensor {
                value: celsius(value)?,
                kind: "Temperature".into(),
                unit: CELSIUS.into(),
                identifier: format!("Perf_TZ_{zone}"),
                name: zone,
            })
        });
        zones.collect()
    }

    fn values(&self) -> Vec<(String, f32)> {
        let Some((query, counter)) = self.query else { return Vec::new() };
        let (mut bytes, mut count) = (0, 0);
        // SAFETY: the first call only asks for the size. The items lie at the start of a buffer that
        // is aligned for them, and their names in the rest of it.
        unsafe {
            if PdhCollectQueryData(query) != 0
                || PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None) != PDH_MORE_DATA
            {
                return Vec::new();
            }
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items)) != 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|item| matches!(item.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA))
                .filter_map(|item| Some((item.szName.to_string().ok()?, item.FmtValue.Anonymous.doubleValue as f32)))
                .collect()
        }
    }
}

impl Drop for ThermalZones {
    fn drop(&mut self) {
        if let Some((query, _)) = self.query {
            // SAFETY: nobody uses it any more.
            unsafe { PdhCloseQuery(query) };
        }
    }
}

/// The counter should give tenths of a Kelvin, but some computers give whole ones or °C.
fn celsius(value: f32) -> Option<f32> {
    let celsius = match value {
        v if v <= 0.0 => return None,
        v if v > 2000.0 => v / 10.0 - 273.15,
        v if v > 200.0 => v - 273.15,
        v => v,
    };
    (celsius > -50.0 && celsius < 200.0).then_some(celsius)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_recognised() {
        assert!((celsius(3010.0).unwrap() - 27.85).abs() < 0.01);
        assert!((celsius(301.0).unwrap() - 27.85).abs() < 0.01);
        assert_eq!((celsius(45.0), celsius(0.0), celsius(9000.0)), (Some(45.0), None, None));
    }

    /// The zones of this PC, to hold against `HotCPU.RustCompare windows`.
    #[test]
    #[ignore = "shows the state of this computer"]
    fn zones_of_this_computer() {
        for zone in ThermalZones::open().read() {
            println!("zone {} {:.1}", zone.identifier, zone.value);
        }
    }
}
