pub mod ble;
pub mod rfcomm;

use crate::models::device::{match_device_by_name, DeviceVariant};
use std::collections::HashMap;
use tracing::{debug, warn};

pub const UUID_SPP: &str = "00001101-0000-1000-8000-00805F9B34FB";
pub const UUID_GAIA_LEGACY: &str = "00001107-D102-11E1-9B23-00025B00A5A5";
pub const UUID_AIROHA_BLE_SERVICE: &str = "5052494d-2dab-0341-6972-6f6861424c45";

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub name: String,
    pub address: u64,
    pub address_formatted: String,
    pub variant: &'static DeviceVariant,
    pub is_connected: bool,
    pub is_paired: bool,
    pub via_ble: bool,
}

pub fn format_bt_address(addr: u64) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (addr >> 40) & 0xFF,
        (addr >> 32) & 0xFF,
        (addr >> 24) & 0xFF,
        (addr >> 16) & 0xFF,
        (addr >> 8) & 0xFF,
        addr & 0xFF,
    )
}

pub fn parse_bt_address(s: &str) -> Option<u64> {
    let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return None;
    }
    u64::from_str_radix(&hex, 16).ok()
}

/// Enumerate paired/connected Classic Bluetooth devices on Windows using Win32 Bluetooth APIs,
/// filtering to supported SteelSeries Arctis devices.
pub fn enumerate_classic_paired_devices() -> Vec<DiscoveredDevice> {
    #[cfg(windows)]
    {
        use windows::Win32::Devices::Bluetooth::{
            BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
            BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
        };

        let mut out = Vec::new();
        let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: true.into(),
            fReturnRemembered: true.into(),
            fReturnUnknown: false.into(),
            fReturnConnected: true.into(),
            fIssueInquiry: false.into(),
            cTimeoutMultiplier: 0,
            hRadio: Default::default(),
        };

        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };

        unsafe {
            let Ok(handle) = BluetoothFindFirstDevice(&params, &mut info) else {
                return out;
            };
            loop {
                let name_len = info
                    .szName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.szName.len());
                let name = String::from_utf16_lossy(&info.szName[..name_len])
                    .trim()
                    .to_string();
                let addr = info.Address.Anonymous.ullLong;
                let is_connected = info.fConnected.as_bool();
                let is_paired = info.fAuthenticated.as_bool() || info.fRemembered.as_bool();

                debug!(
                    "Win32 BT device: name={name:?} addr={} connected={is_connected} paired={is_paired}",
                    format_bt_address(addr)
                );

                if let Some(variant) = match_device_by_name(&name) {
                    out.push(DiscoveredDevice {
                        name: name.clone(),
                        address: addr,
                        address_formatted: format_bt_address(addr),
                        variant,
                        is_connected,
                        is_paired,
                        via_ble: false,
                    });
                }

                info = BLUETOOTH_DEVICE_INFO {
                    dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                if BluetoothFindNextDevice(handle, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(handle);
        }

        // Prefer connected devices first
        out.sort_by(|a, b| b.is_connected.cmp(&a.is_connected).then(a.name.cmp(&b.name)));
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Combined discovery: Win32 paired Classic Bluetooth + optional brief WinRT BLE advertisement scan.
pub async fn discover_all_devices(ble_scan_ms: u64) -> Vec<DiscoveredDevice> {
    let mut map: HashMap<u64, DiscoveredDevice> = HashMap::new();
    for dev in enumerate_classic_paired_devices() {
        map.insert(dev.address, dev);
    }
    if ble_scan_ms > 0 {
        match ble::scan_ble_advertisements(ble_scan_ms).await {
            Ok(ble_devs) => {
                for dev in ble_devs {
                    map.entry(dev.address).or_insert(dev);
                }
            }
            Err(e) => {
                warn!("BLE advertisement scan skipped/failed: {e}");
            }
        }
    }
    let mut out: Vec<DiscoveredDevice> = map.into_values().collect();
    out.sort_by(|a, b| b.is_connected.cmp(&a.is_connected).then(a.name.cmp(&b.name)));
    out
}

/// Check whether Windows Bluetooth radio is present and enabled.
pub fn is_bluetooth_available() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Devices::Bluetooth::{
            BluetoothFindFirstRadio, BluetoothFindRadioClose, BLUETOOTH_FIND_RADIO_PARAMS,
        };
        use windows::Win32::Foundation::{CloseHandle, HANDLE};

        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut hradio = HANDLE::default();
        unsafe {
            if let Ok(find) = BluetoothFindFirstRadio(&params, &mut hradio) {
                let _ = CloseHandle(hradio);
                let _ = BluetoothFindRadioClose(find);
                return true;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}
