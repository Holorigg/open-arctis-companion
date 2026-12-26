//! Native Windows WinRT BLE GATT client (for Airoha Nova Elite / Nova Pro Omni)
//! and BLE advertisement scanner (for discovering all SteelSeries devices).

use crate::models::device::match_device_by_ble_uuid;
use crate::transport::{format_bt_address, DiscoveredDevice, UUID_AIROHA_BLE_SERVICE};
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{debug, trace, warn};

fn parse_winrt_guid(uuid_str: &str) -> Result<windows::core::GUID> {
    let hex: String = uuid_str.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return Err(anyhow!("invalid UUID: {uuid_str}"));
    }
    let data1 = u32::from_str_radix(&hex[0..8], 16)?;
    let data2 = u16::from_str_radix(&hex[8..12], 16)?;
    let data3 = u16::from_str_radix(&hex[12..16], 16)?;
    let mut data4 = [0u8; 8];
    for i in 0..8 {
        data4[i] = u8::from_str_radix(&hex[16 + i * 2..18 + i * 2], 16)?;
    }
    Ok(windows::core::GUID::from_values(data1, data2, data3, data4))
}

fn guid_to_uuid_string(g: windows::core::GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}

/// Scan BLE advertisements for `duration_ms` matching all SteelSeries service UUIDs from `devices.json`.
pub async fn scan_ble_advertisements(duration_ms: u64) -> Result<Vec<DiscoveredDevice>> {
    #[cfg(windows)]
    {
        use windows::Devices::Bluetooth::Advertisement::{
            BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
            BluetoothLEScanningMode,
        };
        use windows::Foundation::TypedEventHandler;

        let found: Arc<Mutex<HashMap<u64, DiscoveredDevice>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let found_cb = found.clone();

        let watcher = BluetoothLEAdvertisementWatcher::new()?;
        let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);

        let token = watcher.Received(&TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_sender, args| {
            if let Some(args) = args {
                if let Ok(adv) = args.Advertisement() {
                    if let Ok(uuids) = adv.ServiceUuids() {
                        if let Ok(size) = uuids.Size() {
                            for i in 0..size {
                                if let Ok(g) = uuids.GetAt(i) {
                                    let uuid_str = guid_to_uuid_string(g);
                                    if let Some(variant) = match_device_by_ble_uuid(&uuid_str) {
                                        let addr = args.BluetoothAddress().unwrap_or(0);
                                        let local_name = adv
                                            .LocalName()
                                            .map(|s| s.to_string())
                                            .unwrap_or_default();
                                        let name = if local_name.is_empty() {
                                            variant.display_name.clone()
                                        } else {
                                            local_name
                                        };
                                        let mut map = found_cb.lock();
                                        map.entry(addr).or_insert_with(|| DiscoveredDevice {
                                            name,
                                            address: addr,
                                            address_formatted: format_bt_address(addr),
                                            variant,
                                            is_connected: false,
                                            is_paired: false,
                                            via_ble: true,
                                        });
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        }))?;

        watcher.Start()?;
        tokio::time::sleep(std::time::Duration::from_millis(duration_ms)).await;
        let _ = watcher.Stop();
        let _ = watcher.RemoveReceived(token);

        let list = found.lock().values().cloned().collect();
        Ok(list)
    }
    #[cfg(not(windows))]
    {
        let _ = duration_ms;
        Ok(Vec::new())
    }
}

/// WinRT BLE GATT connection for Airoha devices (`5052494d-2dab-0341-6972-6f6861424c45`).
/// Dynamically selects the first writable characteristic and first notifiable characteristic
/// inside the Airoha service (matching `AirohaClientImpl.java`).
pub struct AirohaBleConnection {
    #[cfg(windows)]
    device: windows::Devices::Bluetooth::BluetoothLEDevice,
    #[cfg(windows)]
    write_char: windows::Devices::Bluetooth::GenericAttributeProfile::GattCharacteristic,
    #[cfg(windows)]
    notify_char: windows::Devices::Bluetooth::GenericAttributeProfile::GattCharacteristic,
    #[cfg(windows)]
    notify_token: windows::Foundation::EventRegistrationToken,
}

unsafe impl Send for AirohaBleConnection {}
unsafe impl Sync for AirohaBleConnection {}

impl AirohaBleConnection {
    pub fn connect(bt_addr: u64) -> Result<(Self, mpsc::UnboundedReceiver<Vec<u8>>)> {
        #[cfg(windows)]
        {
            use windows::Devices::Bluetooth::BluetoothLEDevice;
            use windows::Devices::Bluetooth::GenericAttributeProfile::{
                GattCharacteristic, GattCharacteristicProperties,
                GattClientCharacteristicConfigurationDescriptorValue, GattCommunicationStatus,
                GattValueChangedEventArgs,
            };
            use windows::Foundation::TypedEventHandler;
            use windows::Storage::Streams::DataReader;

            let device = BluetoothLEDevice::FromBluetoothAddressAsync(bt_addr)?.get()?;
            let svc_guid = parse_winrt_guid(UUID_AIROHA_BLE_SERVICE)?;
            let svc_res = device.GetGattServicesForUuidAsync(svc_guid)?.get()?;
            if svc_res.Status()? != GattCommunicationStatus::Success {
                return Err(anyhow!("Airoha GATT service discovery failed"));
            }
            let services = svc_res.Services()?;
            if services.Size()? == 0 {
                return Err(anyhow!(
                    "Airoha BLE service {UUID_AIROHA_BLE_SERVICE} not found on device"
                ));
            }
            let service = services.GetAt(0)?;
            let chars_res = service.GetCharacteristicsAsync()?.get()?;
            if chars_res.Status()? != GattCommunicationStatus::Success {
                return Err(anyhow!("Airoha GATT characteristics discovery failed"));
            }
            let chars = chars_res.Characteristics()?;
            let count = chars.Size()?;

            let mut write_char: Option<GattCharacteristic> = None;
            let mut notify_char: Option<GattCharacteristic> = None;

            for i in 0..count {
                let ch = chars.GetAt(i)?;
                let props = ch.CharacteristicProperties()?;
                if write_char.is_none()
                    && (props.contains(GattCharacteristicProperties::Write)
                        || props.contains(GattCharacteristicProperties::WriteWithoutResponse))
                {
                    write_char = Some(ch.clone());
                }
                if notify_char.is_none()
                    && props.contains(GattCharacteristicProperties::Notify)
                {
                    notify_char = Some(ch);
                }
            }

            let write_char =
                write_char.ok_or_else(|| anyhow!("No writable characteristic in Airoha service"))?;
            let notify_char = notify_char
                .ok_or_else(|| anyhow!("No notifiable characteristic in Airoha service"))?;

            let (tx, rx) = mpsc::unbounded_channel();
            let notify_token = notify_char.ValueChanged(&TypedEventHandler::<
                GattCharacteristic,
                GattValueChangedEventArgs,
            >::new(move |_ch, args| {
                if let Some(args) = args {
                    if let Ok(val) = args.CharacteristicValue() {
                        if let Ok(len) = val.Length() {
                            if len > 0 {
                                if let Ok(reader) = DataReader::FromBuffer(&val) {
                                    let mut buf = vec![0u8; len as usize];
                                    if reader.ReadBytes(&mut buf).is_ok() {
                                        trace!("Airoha BLE RX ({len}B): {:02X?}", &buf);
                                        let _ = tx.send(buf);
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            }))?;

            let cccd_status = notify_char
                .WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::Notify,
                )?
                .get()?;
            if cccd_status != GattCommunicationStatus::Success {
                warn!("Airoha BLE CCCD notify subscription returned {:?}", cccd_status);
            }

            debug!("Airoha BLE connected to {:012X}", bt_addr);
            Ok((
                Self {
                    device,
                    write_char,
                    notify_char,
                    notify_token,
                },
                rx,
            ))
        }
        #[cfg(not(windows))]
        {
            let _ = bt_addr;
            Err(anyhow!("BLE only supported on Windows"))
        }
    }

    pub fn write(&self, data: &[u8]) -> Result<()> {
        #[cfg(windows)]
        {
            use windows::Devices::Bluetooth::GenericAttributeProfile::{
                GattCommunicationStatus, GattWriteOption,
            };
            use windows::Storage::Streams::DataWriter;

            trace!("Airoha BLE TX ({}B): {:02X?}", data.len(), data);
            let writer = DataWriter::new()?;
            writer.WriteBytes(data)?;
            let buf = writer.DetachBuffer()?;
            let status = self
                .write_char
                .WriteValueWithOptionAsync(&buf, GattWriteOption::WriteWithResponse)?
                .get()?;
            if status != GattCommunicationStatus::Success {
                return Err(anyhow!("BLE write failed: {:?}", status));
            }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = data;
            Err(anyhow!("BLE only supported on Windows"))
        }
    }
}

impl Drop for AirohaBleConnection {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            let _ = self.notify_char.RemoveValueChanged(self.notify_token);
            let _ = self.device.Close();
        }
    }
}
