// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/Ipmi.cs).

//! Server motherboards have a second computer (BMC) that watches them. Windows' IPMI driver
//! passes messages to it.

use crate::sensors::Kind;

/// A sensor that the BMC describes in its list ("SDR").
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub name: String,
    pub kind: Kind,
    pub number: u8,
    signed: bool,
    factor: f64,
    offset: f64,
}

impl Record {
    /// None for anything but a voltage, a temperature or a fan with a straight scale.
    pub fn parse(record: &[u8]) -> Option<Self> {
        const FULL_RECORD: u8 = 1;
        let data: &[u8; 48] = record.first_chunk()?;
        if data[3] != FULL_RECORD || data[23] != 0 {
            return None;
        }
        let kind = match data[12] {
            1 => Kind::Temperature,
            2 => Kind::Voltage,
            4 => Kind::Fan,
            _ => return None,
        };
        let name = record[48..].iter().take(16).take_while(|&&b| b != 0).map(|&b| char::from(b)).collect::<String>();
        // The scale is two 10-bit numbers and two 4-bit exponents of ten, all with a sign.
        let ten_bits = |low: u8, high: u8| (i32::from(high as i8) >> 6 << 8) | i32::from(low);
        let exponent = |bits: u8| i32::from((bits << 4) as i8 >> 4);
        let scale = 10f64.powi(exponent(data[29] >> 4));
        Some(Self {
            name: if kind == Kind::Temperature { name.replace(" Temp", "") } else { name },
            kind,
            number: data[7],
            signed: data[20] & 0xC0 != 0,
            factor: f64::from(ten_bits(data[24], data[25])) * scale,
            offset: f64::from(ten_bits(data[26], data[27])) * 10f64.powi(exponent(data[29])) * scale,
        })
    }

    pub fn value(&self, raw: u8) -> f32 {
        let raw = if self.signed { f64::from(raw as i8) } else { f64::from(raw) };
        (raw * self.factor + self.offset) as f32
    }
}

#[cfg(windows)]
pub use access::Bmc;

#[cfg(windows)]
mod access {
    use std::ffi::c_void;

    use windows::Win32::Foundation::RPC_E_TOO_LATE;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoInitializeSecurity,
        CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
        SAFEARRAY,
    };
    use windows::Win32::System::Ole::{
        SafeArrayAccessData, SafeArrayCreateVector, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData,
    };
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Variant::{VARIANT, VT_ARRAY, VT_BSTR, VT_I4, VT_UI1, VariantClear};
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
        WBEM_GENERIC_FLAG_TYPE, WbemLocator,
    };
    use windows::core::{BSTR, Error, PCWSTR, Result, w};

    use super::Record;
    use crate::sensors::{Key, Kind, SensorList};

    const STORAGE: u8 = 0x0A;
    const SENSOR: u8 = 0x04;
    const SUPERMICRO: u8 = 0x30;

    pub struct Bmc {
        driver: Driver,
        records: Vec<(Record, Key)>,
        /// Supermicro's fan zones.
        zones: Vec<(u8, Key)>,
        sensors: SensorList,
    }

    impl Bmc {
        /// None on a computer without a BMC, which are nearly all.
        pub fn open(maker: &str) -> Option<Self> {
            let driver = Driver::open().ok()??;
            let mut sensors = SensorList::new("IPMI", "/lpc/ipmi/0".into());
            let mut zones = Vec::new();
            if maker == "Supermicro" {
                for (number, name) in [(0, "CPU Fan"), (1, "System Fan")] {
                    let key = sensors.add(name, number.into(), Kind::Control);
                    sensors.show(key);
                    zones.push((number, key));
                }
            }
            let found: Vec<_> = driver.list().into_iter().filter(|record| driver.reading(record).is_some()).collect();
            let mut records: Vec<(Record, Key)> = Vec::new();
            for kind in [Kind::Voltage, Kind::Temperature, Kind::Fan] {
                for (index, record) in found.iter().filter(|record| record.kind == kind).enumerate() {
                    records.push((record.clone(), sensors.add(&record.name, index, kind)));
                }
            }
            Some(Self { driver, records, zones, sensors })
        }

        pub fn read(&mut self) -> &SensorList {
            for (record, key) in &self.records {
                if let Some(value) = self.driver.reading(record) {
                    self.sensors.set(*key, value);
                }
            }
            for &(zone, key) in &self.zones {
                const FAN_LEVEL: u8 = 0x70;
                const GET: u8 = 0;
                let level = self.driver.ask(SUPERMICRO, FAN_LEVEL, &[0x66, GET, zone]);
                self.sensors.set_or_clear(key, level.and_then(|answer| answer.first().map(|&percent| percent.into())));
            }
            &self.sensors
        }
    }

    /// Microsoft's IPMI driver, which is reached through WMI.
    struct Driver {
        services: IWbemServices,
        path: BSTR,
        /// The empty form for the parameters of its only method.
        form: IWbemClassObject,
    }

    const CLASS: PCWSTR = w!("Microsoft_IPMI");
    const METHOD: PCWSTR = w!("RequestResponse");

    impl Driver {
        fn open() -> Result<Option<Self>> {
            // SAFETY: COM calls with valid arguments; everything they return is released by its type.
            unsafe {
                _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let security = CoInitializeSecurity(
                    None,
                    -1,
                    None,
                    None,
                    RPC_C_AUTHN_LEVEL_DEFAULT,
                    RPC_C_IMP_LEVEL_IMPERSONATE,
                    None,
                    EOAC_NONE,
                    None,
                );
                if let Err(error) = security
                    && error.code() != RPC_E_TOO_LATE
                {
                    return Err(error);
                }
                let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
                let empty = BSTR::new();
                let services =
                    locator.ConnectServer(&BSTR::from(r"root\WMI"), &empty, &empty, &empty, 0, &empty, None)?;
                CoSetProxyBlanket(
                    &services,
                    RPC_C_AUTHN_WINNT,
                    RPC_C_AUTHZ_NONE,
                    None,
                    RPC_C_AUTHN_LEVEL_CALL,
                    RPC_C_IMP_LEVEL_IMPERSONATE,
                    None,
                    EOAC_NONE,
                )?;

                let query = BSTR::from("SELECT * FROM Microsoft_IPMI WHERE Active='True'");
                let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
                let found = services.ExecQuery(&BSTR::from("WQL"), &query, flags, None)?;
                let mut drivers = [None];
                let mut count = 0;
                const TEN_SECONDS: i32 = 10_000;
                _ = found.Next(TEN_SECONDS, &mut drivers, &mut count);
                let [Some(driver)] = drivers else { return Ok(None) };

                let path = get(&driver, w!("__PATH"))?;
                let path = path.text().ok_or_else(Error::empty)?;
                let mut class = None;
                let name = BSTR::from_wide(CLASS.as_wide());
                services.GetObject(&name, WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
                let mut form = None;
                class.ok_or_else(Error::empty)?.GetMethod(METHOD, 0, &mut form, std::ptr::null_mut())?;
                Ok(Some(Self { services, path, form: form.ok_or_else(Error::empty)? }))
            }
        }

        /// The BMC's answer, or None when it says that something is wrong.
        fn ask(&self, function: u8, command: u8, data: &[u8]) -> Option<Vec<u8>> {
            const BMC: u8 = 0x20;
            // SAFETY: as in open.
            let answer = unsafe {
                let request = self.form.SpawnInstance(0).ok()?;
                let put = |name, value: Value| request.Put(name, 0, &value.0, 0);
                put(w!("NetworkFunction"), Value::byte(function)).ok()?;
                put(w!("Lun"), Value::byte(0)).ok()?;
                put(w!("ResponderAddress"), Value::byte(BMC)).ok()?;
                put(w!("Command"), Value::byte(command)).ok()?;
                put(w!("RequestDataSize"), Value::number(data.len() as i32)).ok()?;
                put(w!("RequestData"), Value::bytes(data)?).ok()?;
                let mut answer = None;
                let method = BSTR::from_wide(METHOD.as_wide());
                let flags = WBEM_GENERIC_FLAG_TYPE(0);
                self.services.ExecMethod(&self.path, &method, flags, None, &request, Some(&mut answer), None).ok()?;
                get(&answer?, w!("ResponseData")).ok()?.to_bytes()?
            };
            let (&status, answer) = answer.split_first()?;
            (status == 0).then(|| answer.to_vec())
        }

        fn list(&self) -> Vec<Record> {
            const LIST_INFO: u8 = 0x20;
            const GET_RECORD: u8 = 0x23;
            const WHOLE: u8 = 0xFF;
            let mut records = Vec::new();
            let info = self.ask(STORAGE, LIST_INFO, &[]);
            let Some([_, low, high, ..]) = info.as_deref() else { return records };
            let mut next = [0, 0];
            for _ in 0..u16::from_le_bytes([*low, *high]) {
                let answer = self.ask(STORAGE, GET_RECORD, &[0, 0, next[0], next[1], 0, WHOLE]);
                let Some([low, high, record @ ..]) = answer.as_deref() else { break };
                next = [*low, *high];
                records.extend(Record::parse(record));
            }
            records
        }

        fn reading(&self, record: &Record) -> Option<f32> {
            const GET_READING: u8 = 0x2D;
            let answer = self.ask(SENSOR, GET_READING, &[record.number])?;
            Some(record.value(*answer.first()?))
        }
    }

    fn get(object: &IWbemClassObject, name: PCWSTR) -> Result<Value> {
        let mut value = Value(VARIANT::default());
        // SAFETY: the value is a valid, empty VARIANT.
        unsafe { object.Get(name, 0, &mut value.0, None, None)? };
        Ok(value)
    }

    struct Value(VARIANT);

    impl Value {
        fn byte(value: u8) -> Self {
            let mut variant = VARIANT::default();
            // SAFETY: sets the member that belongs to the type.
            unsafe {
                let inner = &mut *variant.Anonymous.Anonymous;
                inner.vt = VT_UI1;
                inner.Anonymous.bVal = value;
            }
            Self(variant)
        }

        fn number(value: i32) -> Self {
            let mut variant = VARIANT::default();
            // SAFETY: as in byte.
            unsafe {
                let inner = &mut *variant.Anonymous.Anonymous;
                inner.vt = VT_I4;
                inner.Anonymous.lVal = value;
            }
            Self(variant)
        }

        fn bytes(value: &[u8]) -> Option<Self> {
            // SAFETY: the array has room for exactly these bytes, and the VARIANT owns it.
            unsafe {
                let array = SafeArrayCreateVector(VT_UI1, 0, value.len() as u32);
                if array.is_null() {
                    return None;
                }
                let mut variant = VARIANT::default();
                {
                    let inner = &mut *variant.Anonymous.Anonymous;
                    inner.vt = VT_ARRAY | VT_UI1;
                    inner.Anonymous.parray = array;
                }
                let result = Self(variant);
                let mut data: *mut c_void = std::ptr::null_mut();
                SafeArrayAccessData(array, &mut data).ok()?;
                std::ptr::copy_nonoverlapping(value.as_ptr(), data.cast(), value.len());
                SafeArrayUnaccessData(array).ok()?;
                Some(result)
            }
        }

        fn text(&self) -> Option<BSTR> {
            // SAFETY: only reads the member that belongs to the type.
            unsafe {
                let inner = &self.0.Anonymous.Anonymous;
                (inner.vt == VT_BSTR).then(|| (*inner.Anonymous.bstrVal).clone())
            }
        }

        fn to_bytes(&self) -> Option<Vec<u8>> {
            // SAFETY: as in text; the bounds say how many bytes the array has.
            unsafe {
                let inner = &self.0.Anonymous.Anonymous;
                if inner.vt != VT_ARRAY | VT_UI1 {
                    return None;
                }
                let array: *const SAFEARRAY = inner.Anonymous.parray;
                let length = SafeArrayGetUBound(array, 1).ok()? - SafeArrayGetLBound(array, 1).ok()? + 1;
                let mut data: *mut c_void = std::ptr::null_mut();
                SafeArrayAccessData(array, &mut data).ok()?;
                let bytes = std::slice::from_raw_parts(data.cast::<u8>(), length.max(0) as usize).to_vec();
                _ = SafeArrayUnaccessData(array);
                Some(bytes)
            }
        }
    }

    impl Drop for Value {
        fn drop(&mut self) {
            // SAFETY: frees what the VARIANT owns, once.
            unsafe { _ = VariantClear(&mut self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u8, scale: [u8; 4], exponents: u8, name: &str) -> Vec<u8> {
        let mut data = vec![0; 48];
        (data[3], data[7], data[12]) = (1, 0x41, kind);
        data[24..28].copy_from_slice(&scale);
        data[29] = exponents;
        data.extend(name.bytes());
        data
    }

    #[test]
    fn the_scale_of_a_sensor() {
        // 140 RPM per step
        let fan = Record::parse(&record(4, [140, 0, 0, 0], 0, "FAN1")).unwrap();
        assert_eq!((fan.name.as_str(), fan.number, fan.value(10)), ("FAN1", 0x41, 1400.0));
        // 0.063 V per step
        let volts = Record::parse(&record(2, [63, 0, 0, 0], 0xD0, "12V")).unwrap();
        assert!((volts.value(190) - 11.97).abs() < 0.001);
        // -2 per step from 100 on; the exponent of the offset is 1
        let negative = Record::parse(&record(1, [0xFE, 0xC0, 10, 0], 0x01, "CPU Temp")).unwrap();
        assert_eq!((negative.name.as_str(), negative.value(30)), ("CPU", 40.0));

        let mut signed = record(1, [1, 0, 0, 0], 0, "System Temp");
        signed[20] = 0x80;
        assert_eq!(Record::parse(&signed).unwrap().value(0xF6), -10.0);
    }

    #[test]
    fn other_records_are_left_out() {
        assert_eq!(Record::parse(&record(3, [1, 0, 0, 0], 0, "Current")), None);
        assert_eq!(Record::parse(&[0; 20]), None);
    }
}
