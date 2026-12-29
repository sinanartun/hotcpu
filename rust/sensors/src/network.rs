// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Network).

//! Traffic of each network connection.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_ALL_INTERFACES, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GAA_FLAG_SKIP_UNICAST, GetAdaptersAddresses, GetIfEntry2, IF_TYPE_OTHER, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL,
    IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2, MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE, NotifyIpInterfaceChange,
};
use windows::Win32::NetworkManagement::Ndis::NIIF_FILTER_INTERFACE;
use windows::Win32::Networking::WinSock::AF_UNSPEC;

use crate::sensors::{Key, Kind, SensorList, escape};
use crate::{Hardware, names};

const ICON: &str = "🌐";

/// Set by Windows when a connection appears, disappears or changes.
static CHANGED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_change(_: *const c_void, _: *const MIB_IPINTERFACE_ROW, _: MIB_NOTIFICATION_TYPE) {
    CHANGED.store(true, Ordering::Relaxed);
}

#[derive(Clone, Copy)]
struct Counters {
    sent: u64,
    received: u64,
    at: Instant,
}

struct Adapter {
    /// Its GUID, in braces.
    id: String,
    name: String,
    index: u32,
}

struct Connection {
    adapter: Adapter,
    last: Option<Counters>,
    sensors: SensorList,
    uploaded: Key,
    downloaded: Key,
    upload_speed: Key,
    download_speed: Key,
    utilization: Key,
}

pub struct Network {
    connections: Vec<Connection>,
    /// Whether Windows tells about changes. Otherwise the connections are listed every time.
    notified: bool,
}

impl Network {
    pub fn open() -> Self {
        let mut handle = HANDLE::default();
        // SAFETY: the callback only sets a flag. It stays registered until the process ends.
        let result = unsafe { NotifyIpInterfaceChange(AF_UNSPEC, Some(on_change), None, 0, &mut handle) };
        let mut network = Self { connections: Vec::new(), notified: result == ERROR_SUCCESS };
        network.refresh();
        network
    }

    pub fn read(&mut self) -> Vec<Hardware> {
        if CHANGED.swap(false, Ordering::Relaxed) || !self.notified {
            self.refresh();
        }
        self.read_connections(interface)
    }

    fn read_connections(&mut self, read: impl Fn(u32) -> Option<MIB_IF_ROW2>) -> Vec<Hardware> {
        let mut devices = Vec::with_capacity(self.connections.len());
        self.connections.retain_mut(|connection| {
            // A failed query is temporary. Keep the connection and try again next time.
            let Some(row) = read(connection.adapter.index) else { return true };
            // NDIS filters (QoS, WFP, Native WiFi) repeat the adapter's traffic. Drop them
            // until the next interface change, regardless of their name or interface type.
            if u32::from(row.InterfaceAndOperStatusFlags._bitfield) & NIIF_FILTER_INTERFACE != 0 {
                return false;
            }
            connection.update(&row);
            devices.push(connection.sensors.hardware(ICON, "Network"));
            true
        });
        devices
    }

    /// New connections go to the end, the ones that are already shown keep their place.
    fn refresh(&mut self) {
        let Some(mut adapters) = adapters() else { return };
        adapters.sort_by(|a, b| names::compare(&a.name, &b.name));
        self.connections.retain_mut(|connection| match adapters.iter().position(|a| a.id == connection.adapter.id) {
            Some(place) => {
                connection.adapter.index = adapters.remove(place).index;
                true
            }
            None => false,
        });
        self.connections.extend(adapters.into_iter().map(Connection::new));
    }
}

impl Connection {
    fn new(adapter: Adapter) -> Self {
        let mut sensors = SensorList::new(&adapter.name, format!("/nic/{}", escape(&adapter.id)));
        let uploaded = sensors.add("Data Uploaded", 2, Kind::Data);
        let downloaded = sensors.add("Data Downloaded", 3, Kind::Data);
        let upload_speed = sensors.add("Upload Speed", 7, Kind::Throughput);
        let download_speed = sensors.add("Download Speed", 8, Kind::Throughput);
        let utilization = sensors.add("Network Utilization", 1, Kind::Load);
        Self { adapter, last: None, sensors, uploaded, downloaded, upload_speed, download_speed, utilization }
    }

    fn update(&mut self, row: &MIB_IF_ROW2) {
        const GIGABYTE: f64 = (1024 * 1024 * 1024) as f64;
        let now = Counters { sent: row.OutOctets, received: row.InOctets, at: Instant::now() };
        // The first successful sample establishes the baseline for this connection.
        let (upload, download) = match self.last.replace(now) {
            Some(last) if now.at > last.at => {
                let seconds = (now.at - last.at).as_secs_f64();
                let (sent, received) = traffic(last, now);
                (sent as f64 / seconds, received as f64 / seconds)
            }
            _ => (0.0, 0.0),
        };

        self.sensors.set(self.uploaded, (now.sent as f64 / GIGABYTE) as f32);
        self.sensors.set(self.downloaded, (now.received as f64 / GIGABYTE) as f32);
        self.sensors.set(self.upload_speed, upload as f32);
        self.sensors.set(self.download_speed, download as f32);
        self.sensors.set(self.utilization, utilization(upload + download, row.ReceiveLinkSpeed));
    }
}

/// Bytes sent and received since the last reading. The counters start again at zero after
/// sleep, for example.
fn traffic(last: Counters, now: Counters) -> (u64, u64) {
    if now.sent < last.sent || now.received < last.received {
        (now.sent, now.received)
    } else {
        (now.sent - last.sent, now.received - last.received)
    }
}

/// Percent of the link's speed. A connection without a cable has none, or an "unknown" one.
fn utilization(bytes_per_second: f64, bits_per_second: u64) -> f32 {
    if bits_per_second == 0 || bits_per_second == u64::MAX {
        return 0.0;
    }
    (bytes_per_second * 8.0 / bits_per_second as f64 * 100.0).min(100.0) as f32
}

fn interface(index: u32) -> Option<MIB_IF_ROW2> {
    let mut row = MIB_IF_ROW2 { InterfaceIndex: index, ..Default::default() };
    // SAFETY: the row says which interface is meant, the rest is filled in.
    let result = unsafe { GetIfEntry2(&mut row) };
    (result == ERROR_SUCCESS).then_some(row)
}

/// All interfaces except loopback, tunnels and those of an unknown kind.
fn adapters() -> Option<Vec<Adapter>> {
    // Everything but the names is skipped.
    let flags = GAA_FLAG_INCLUDE_ALL_INTERFACES
        | GAA_FLAG_SKIP_UNICAST
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 32 * 1024u32;
    // The list can grow between two calls.
    for _ in 0..5 {
        let mut buffer = vec![0u64; size.div_ceil(8) as usize]; // u64 for the alignment.
        let first = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: the buffer is as large as `size` says.
        let result = unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(first), &mut size) };
        if result == ERROR_BUFFER_OVERFLOW.0 {
            continue;
        }
        if result != ERROR_SUCCESS.0 {
            return None;
        }
        let mut found = Vec::new();
        let mut next = first.cast_const();
        // SAFETY: Windows filled a linked list whose nodes and texts all lie in the buffer.
        while let Some(adapter) = unsafe { next.as_ref() } {
            next = adapter.Next;
            if [IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IF_TYPE_OTHER].contains(&adapter.IfType) {
                continue;
            }
            // SAFETY: as above; every field of the union is a plain number.
            unsafe {
                found.push(Adapter {
                    id: adapter.AdapterName.to_string().unwrap_or_default(),
                    name: String::from_utf16_lossy(adapter.FriendlyName.as_wide()),
                    index: adapter.Anonymous1.Anonymous.IfIndex,
                });
            }
        }
        return Some(found);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::NetworkManagement::IpHelper::{IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211};
    use windows::Win32::NetworkManagement::Ndis::NIIF_HARDWARE_INTERFACE;

    fn network(count: u32) -> Network {
        let connections = (1..=count)
            .map(|index| Connection::new(Adapter { id: index.to_string(), name: format!("Link {index}"), index }))
            .collect();
        Network { connections, notified: true }
    }

    #[test]
    fn wifi_and_ethernet_each_appear_once_despite_filter_layers() {
        let mut network = network(9);
        let devices = network.read_connections(|index| {
            // Wi-Fi with four filters, Ethernet with three. Filters have the same type as their adapter.
            let kind = if index <= 5 { IF_TYPE_IEEE80211 } else { IF_TYPE_ETHERNET_CSMACD };
            let mut row = MIB_IF_ROW2 { Type: kind, ..Default::default() };
            row.InterfaceAndOperStatusFlags._bitfield = match index {
                1 | 6 => NIIF_HARDWARE_INTERFACE,
                9 => NIIF_FILTER_INTERFACE | NIIF_HARDWARE_INTERFACE,
                _ => NIIF_FILTER_INTERFACE,
            } as u8;
            Some(row)
        });
        assert_eq!(devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Link 1", "Link 6"]);
        let next = network.read_connections(|index| {
            assert!(matches!(index, 1 | 6));
            Some(MIB_IF_ROW2::default())
        });
        assert_eq!(next.len(), 2);
    }

    #[test]
    fn failed_first_read_is_retried_without_counting_past_traffic() {
        let mut network = network(1);
        assert!(network.read_connections(|_| None).is_empty());
        let devices = network.read_connections(|_| {
            Some(MIB_IF_ROW2 { InOctets: 8_000_000_000, OutOctets: 125_000, ..Default::default() })
        });
        assert_eq!(devices.len(), 1);
        let speeds = devices[0].sensors.iter().filter(|s| s.kind == "Throughput").map(|s| s.value);
        assert_eq!(speeds.collect::<Vec<_>>(), [0.0, 0.0]);
    }

    #[test]
    fn counters_may_start_again() {
        let at = Instant::now();
        let last = Counters { sent: 100, received: 1000, at };
        assert_eq!(traffic(last, Counters { sent: 150, received: 1000, at }), (50, 0));
        assert_eq!(traffic(last, Counters { sent: 10, received: 2000, at }), (10, 2000));
    }

    #[test]
    fn a_connection_without_speed_is_idle() {
        assert_eq!(utilization(0.0, 0), 0.0);
        assert_eq!(utilization(0.0, u64::MAX), 0.0);
        assert_eq!(utilization(12_500_000.0, 1_000_000_000), 10.0);
        assert_eq!(utilization(f64::INFINITY, 1_000_000_000), 100.0);
    }
}
