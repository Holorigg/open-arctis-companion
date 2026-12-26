pub mod airoha;
pub mod gaia;
pub mod rtk;

use crate::models::device::{DeviceFamily, DeviceVariant, ProtocolStack};
use crate::models::eq::{EqPeripheral, EqPresetRecord};
use crate::models::state::{
    BluetoothCallBehavior, GameBudsButtonMappings, HeadsetState, NoiseControlMode, RadioMode,
    WearSenseMode,
};
use anyhow::Result;
use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::watch;

#[derive(Debug, Clone)]
pub enum DeviceAction {
    SetAudioMode(RadioMode),
    SetEqPreset {
        peripheral: EqPeripheral,
        preset: EqPresetRecord,
    },
    SetEqSync(bool),
    SetMicVolume(i32),
    SetSidetone(i32),
    SetOnEarSidetone(i32),
    SetMicMute(bool),
    SetMuteLedBrightness(i32),
    SetMicNoiseReduction {
        boom_enabled: bool,
        boom_level: i32,
        on_ear_enabled: bool,
        on_ear_level: i32,
    },
    SetVolumeLimiter(bool),
    SetExtendedRangeMode(bool),
    SetBtVolume(i32),
    Set24GhzVolume(i32),
    SetNoiseControlMode(NoiseControlMode),
    SetAncLevel(i32),
    SetTransparencyLevel(i32),
    SetInactivityTimer(i32),
    SetBtPowerOnDefault(bool),
    SetBtCallBehavior(BluetoothCallBehavior),
    SetWearSense(WearSenseMode),
    SetButtonMappings(GameBudsButtonMappings),
    SetOnboardEffects(bool),
    SetBleAdvertising(bool),
    SaveProfile,
    FactoryReset,
    RefreshState,
}

#[async_trait]
pub trait DeviceSession: Send + Sync {
    fn state_receiver(&self) -> watch::Receiver<HeadsetState>;
    fn current_state(&self) -> HeadsetState;
    async fn execute(&self, action: DeviceAction) -> Result<()>;
    async fn disconnect(&self);
}

pub async fn connect_device_session(
    variant: &'static DeviceVariant,
    bt_name: String,
    bt_addr: u64,
    prefer_ble: bool,
) -> Result<Arc<dyn DeviceSession>> {
    let family = variant.parsed_family();
    match family.protocol_stack() {
        ProtocolStack::GaiaV1V2 => {
            let sess = gaia::GaiaSession::connect(variant, bt_name, bt_addr).await?;
            Ok(sess)
        }
        ProtocolStack::RtkBbpro => {
            let sess = rtk::RtkSession::connect(variant, bt_name, bt_addr).await?;
            Ok(sess)
        }
        ProtocolStack::Airoha => {
            let sess = airoha::AirohaSession::connect(variant, bt_name, bt_addr, prefer_ble).await?;
            Ok(sess)
        }
    }
}

pub fn family_default_display_name(family: DeviceFamily, bt_name: &str) -> String {
    if !bt_name.is_empty() {
        bt_name.to_string()
    } else {
        family.family_label().to_string()
    }
}
