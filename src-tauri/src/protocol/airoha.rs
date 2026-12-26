//! Airoha BLE GATT + RFCOMM SPP protocol stack for:
//! - Arctis Nova Elite / Arctis Nova Elite S&G
//! - Arctis Nova Pro Omni
//!
//! Wire frame (`AirohaDevicePayloadHelper`):
//!   `0x05 | type(0x5A req/sync, 0x5B resp) | lenLo(data.len+3) | lenHi(0) | cmdId | 0x81 | packetIndex | data`
//!   No CRC; multi-frame RX splitter computes `frameLen = payload[2] + payload[3] + 4`.

use crate::models::device::{DeviceFamily, DeviceVariant};
use crate::models::eq::{EqPeripheral, EqPresetRecord, ParametricEq};
use crate::models::state::{
    BluetoothCallBehavior, ChargingStatus, ConnectionState, HeadsetState, NoiseControlMode,
    RadioMode,
};
use crate::protocol::rtk::encode_rtk_eq_blob;
use crate::protocol::{DeviceAction, DeviceSession};
use crate::transport::ble::AirohaBleConnection;
use crate::transport::rfcomm::RfcommConnection;
use crate::transport::UUID_SPP;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch, Mutex as AsyncMutex};
use tracing::{debug, info, trace, warn};

pub const AIROHA_HEADER: u8 = 0x05;
pub const AIROHA_TYPE_SYNC_OR_REQ: u8 = 0x5A;
pub const AIROHA_TYPE_RESPONSE: u8 = 0x5B;
pub const AIROHA_DIR_FLAG: u8 = 0x81;

// Command IDs
pub const CMD_SAVE_PROFILE: u8 = 0x09;
pub const CMD_GET_FW: u8 = 0x10;
pub const CMD_GET_STATUS: u8 = 0x11;
pub const CMD_GET_SERIAL: u8 = 0x12;
pub const CMD_GET_CUSTOM_EQ_NAME: u8 = 0x18;
pub const CMD_GET_24G_EQ: u8 = 0x1A;
pub const CMD_SET_24G_EQ: u8 = 0x1B;
pub const CMD_GET_MIC_EQ: u8 = 0x1C;
pub const CMD_SET_MIC_EQ: u8 = 0x1D;
pub const CMD_GET_BT_EQ: u8 = 0x1E;
pub const CMD_SET_BT_EQ: u8 = 0x1F;
pub const CMD_GET_AUDIO_SETTINGS: u8 = 0x20;
pub const CMD_SET_VOLUME_LIMITER: u8 = 0x27;
pub const CMD_SET_MIC_VOLUME: u8 = 0x37;
pub const CMD_SET_BOOM_SIDETONE: u8 = 0x38;
pub const CMD_SET_ON_EAR_SIDETONE: u8 = 0x39;
pub const CMD_SET_MIC_NOISE_REDUCTION: u8 = 0x3C;
pub const CMD_GET_HEADSET_SETTINGS: u8 = 0xB0;
pub const CMD_SET_BT_POWER_ON_DEFAULT: u8 = 0xB2;
pub const CMD_SET_BT_CALL_BEHAVIOR: u8 = 0xB3;
pub const CMD_SET_ANC_LEVEL: u8 = 0xB8;
pub const CMD_SET_TRANSPARENCY_LEVEL: u8 = 0xB9;
pub const CMD_SET_NOISE_CONTROL: u8 = 0xBD;
pub const CMD_SET_MUTE_BRIGHTNESS: u8 = 0xBF;
pub const CMD_SET_INACTIVITY_TIMER: u8 = 0xC1;
pub const CMD_FACTORY_RESET: u8 = 0xFD;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirohaFrame {
    pub frame_type: u8,
    pub command_id: u8,
    pub packet_index: u8,
    pub data: Vec<u8>,
}

impl AirohaFrame {
    pub fn is_sync(&self) -> bool {
        self.frame_type == AIROHA_TYPE_SYNC_OR_REQ
    }
}

pub fn encode_airoha_frame(command_id: u8, packet_index: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(7 + data.len());
    out.push(AIROHA_HEADER);
    out.push(AIROHA_TYPE_SYNC_OR_REQ);
    out.push((data.len() + 3) as u8);
    out.push(0x00);
    out.push(command_id);
    out.push(AIROHA_DIR_FLAG);
    out.push(packet_index);
    out.extend_from_slice(data);
    out
}

/// Multi-frame splitter matching `NovaEliteAirohaDevicePayloadHelper.splitMultiplePayloadsReceivedFromHeadset`.
pub struct AirohaFrameParser {
    buf: Vec<u8>,
}

impl AirohaFrameParser {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn push(&mut self, chunk: &[u8]) -> Vec<AirohaFrame> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        loop {
            if let Some(pos) = self.buf.iter().position(|&b| b == AIROHA_HEADER) {
                if pos > 0 {
                    self.buf.drain(..pos);
                }
            } else {
                self.buf.clear();
                break;
            }
            if self.buf.len() < 7 {
                break;
            }
            let frame_len = (self.buf[2] as usize) + (self.buf[3] as usize) + 4;
            if frame_len < 7 {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < frame_len {
                break;
            }
            let slice: Vec<u8> = self.buf.drain(..frame_len).collect();
            out.push(AirohaFrame {
                frame_type: slice[1],
                command_id: slice[4],
                packet_index: slice[6],
                data: slice[7..].to_vec(),
            });
        }
        out
    }
}

fn inactivity_minutes_to_airoha_enum(minutes: i32) -> u8 {
    match minutes {
        0 => 0,
        1 => 1,
        5 => 2,
        10 => 3,
        15 => 4,
        30 => 5,
        _ => 6, // 60 minutes
    }
}

fn airoha_enum_to_minutes(code: u8) -> i32 {
    match code {
        0 => 0,
        1 => 1,
        2 => 5,
        3 => 10,
        4 => 15,
        5 => 30,
        6 => 60,
        _ => 30,
    }
}

enum AirohaTransport {
    Ble(AirohaBleConnection),
    Spp(RfcommConnection),
}

impl AirohaTransport {
    fn write(&self, data: &[u8]) -> Result<()> {
        match self {
            Self::Ble(b) => b.write(data),
            Self::Spp(s) => s.send(data),
        }
    }

    fn close(&self) {
        if let Self::Spp(s) = self {
            s.close();
        }
    }
}

pub struct AirohaSession {
    family: DeviceFamily,
    transport: Arc<AirohaTransport>,
    packet_index: AtomicU8,
    pending: Arc<Mutex<HashMap<u8, oneshot::Sender<Vec<u8>>>>>,
    cmd_lock: AsyncMutex<()>,
    prev_boom_sidetone: AtomicU8,
    prev_on_ear_sidetone: AtomicU8,
    state_tx: watch::Sender<HeadsetState>,
    state_rx: watch::Receiver<HeadsetState>,
}

impl AirohaSession {
    pub async fn connect(
        variant: &'static DeviceVariant,
        bt_name: String,
        bt_addr: u64,
        prefer_ble: bool,
    ) -> Result<Arc<Self>> {
        let family = variant.parsed_family();
        let initial = HeadsetState::new(
            family,
            bt_name,
            variant.display_name.clone(),
            bt_addr,
        );
        let (state_tx, state_rx) = watch::channel(initial);

        let (transport, rx) = tokio::task::spawn_blocking(move || -> Result<_> {
            if prefer_ble {
                match AirohaBleConnection::connect(bt_addr) {
                    Ok((ble, rx)) => Ok((AirohaTransport::Ble(ble), rx)),
                    Err(ble_err) => {
                        warn!("Airoha BLE connect failed ({ble_err}); trying RFCOMM SPP fallback");
                        let (spp, rx) = RfcommConnection::connect(bt_addr, UUID_SPP)?;
                        Ok((AirohaTransport::Spp(spp), rx))
                    }
                }
            } else {
                let (spp, rx) = RfcommConnection::connect(bt_addr, UUID_SPP)?;
                Ok((AirohaTransport::Spp(spp), rx))
            }
        })
        .await??;

        let session = Arc::new(Self {
            family,
            transport: Arc::new(transport),
            packet_index: AtomicU8::new(0),
            pending: Arc::new(Mutex::new(HashMap::new())),
            cmd_lock: AsyncMutex::new(()),
            prev_boom_sidetone: AtomicU8::new(5),
            prev_on_ear_sidetone: AtomicU8::new(5),
            state_tx,
            state_rx,
        });

        session.update_state(|s| {
            s.connection_state = ConnectionState::Connecting;
            s.init_step_text = "Connecting via Airoha BLE/SPP...".into();
        });

        let rx_sess = session.clone();
        tokio::spawn(async move {
            rx_sess.rx_loop(rx).await;
        });

        session.initialize().await?;
        Ok(session)
    }

    fn update_state<F: FnOnce(&mut HeadsetState)>(&self, f: F) {
        self.state_tx.send_modify(|s| {
            f(s);
            s.touch_updated();
        });
    }

    async fn rx_loop(&self, mut rx: mpsc::UnboundedReceiver<Vec<u8>>) {
        let mut parser = AirohaFrameParser::new();
        while let Some(chunk) = rx.recv().await {
            for frame in parser.push(&chunk) {
                trace!(
                    "Airoha RX type=0x{:02X} cmd=0x{:02X} idx={} len={}",
                    frame.frame_type,
                    frame.command_id,
                    frame.packet_index,
                    frame.data.len()
                );
                if frame.is_sync() {
                    self.handle_sync_event(frame.command_id, &frame.data);
                } else {
                    if let Some(tx) = self.pending.lock().remove(&frame.packet_index) {
                        let _ = tx.send(frame.data);
                    }
                }
            }
        }
        warn!("Airoha RX loop ended");
        self.update_state(|s| {
            s.connection_state = ConnectionState::Disconnected;
            s.is_initialized = false;
        });
    }

    /// Send Airoha command with 100ms pacing and 1s × 3 retry (exact `AirohaClientImpl` contract).
    async fn send_command(&self, cmd_id: u8, data: &[u8]) -> Result<Vec<u8>> {
        let _guard = self.cmd_lock.lock().await;
        tokio::time::sleep(Duration::from_millis(100)).await;

        let idx = self.packet_index.fetch_add(1, Ordering::Relaxed);
        let frame = encode_airoha_frame(cmd_id, idx, data);

        let mut last_err = anyhow!("Airoha cmd 0x{cmd_id:02X} failed");
        for attempt in 1..=3 {
            let (tx, rx) = oneshot::channel();
            self.pending.lock().insert(idx, tx);
            if let Err(e) = self.transport.write(&frame) {
                self.pending.lock().remove(&idx);
                return Err(e);
            }
            match tokio::time::timeout(Duration::from_millis(1000), rx).await {
                Ok(Ok(resp)) => return Ok(resp),
                Ok(Err(_)) => {
                    last_err = anyhow!("Airoha cmd 0x{cmd_id:02X} channel closed");
                    break;
                }
                Err(_) => {
                    self.pending.lock().remove(&idx);
                    last_err = anyhow!("Airoha cmd 0x{cmd_id:02X} timed out (attempt {attempt}/3)");
                }
            }
        }
        Err(last_err)
    }

    async fn initialize(&self) -> Result<()> {
        self.update_state(|s| {
            s.connection_state = ConnectionState::Connected;
            s.init_step_text = "Reading headset status...".into();
        });

        // Firmware versions (5 × 12-char blocks)
        if let Ok(fw) = self.send_command(CMD_GET_FW, &[]).await {
            self.parse_fw_versions(&fw);
        }
        // Serial number
        if let Ok(sn) = self.send_command(CMD_GET_SERIAL, &[]).await {
            let serial = String::from_utf8_lossy(&sn)
                .trim_matches('\0')
                .trim()
                .to_string();
            if !serial.is_empty() {
                self.update_state(|s| s.serial_number = serial);
            }
        }
        // Status & Settings
        if let Ok(st) = self.send_command(CMD_GET_STATUS, &[]).await {
            self.parse_status(&st);
        }
        if let Ok(hs) = self.send_command(CMD_GET_HEADSET_SETTINGS, &[]).await {
            self.parse_headset_settings(&hs);
        }
        let _ = self.send_command(CMD_GET_AUDIO_SETTINGS, &[]).await;
        // Custom EQ names: 0=2.4GHz, 1=BT, 3=MIC
        for idx in [0u8, 1u8, 3u8] {
            if let Ok(resp) = self.send_command(CMD_GET_CUSTOM_EQ_NAME, &[idx]).await {
                let nul = resp.iter().position(|&b| b == 0).unwrap_or(resp.len());
                let name = String::from_utf8_lossy(&resp[..nul]).trim().to_string();
                if !name.is_empty() {
                    self.update_state(|s| match idx {
                        0 => s.eq_24ghz.name = name,
                        1 => s.eq_bt.name = name,
                        3 => s.eq_mic.name = name,
                        _ => {}
                    });
                }
            }
        }

        info!("Airoha {:?} initialized", self.family);
        self.update_state(|s| {
            s.is_initialized = true;
            s.init_step_text.clear();
        });
        Ok(())
    }

    fn parse_fw_versions(&self, data: &[u8]) {
        let keys = match self.family {
            DeviceFamily::NovaProOmni => [
                "RECEIVER_BLUETOOTH",
                "RECEIVER_MCU",
                "TRANSMITTER_DSP",
                "TRANSMITTER_MCU_1",
                "TRANSMITTER_MCU_2",
            ],
            _ => ["HEADSET_24GHZ", "HEADSET_BT", "DONGLE", "TRANSMITTER_MCU_1", "TRANSMITTER_MCU_2"],
        };
        self.update_state(|s| {
            for (i, key) in keys.iter().enumerate() {
                let start = i * 12;
                let end = start + 12;
                if data.len() >= end {
                    let v: String = data[start..end]
                        .iter()
                        .take_while(|&&b| b != 0)
                        .filter(|&&b| b.is_ascii_graphic() || b == b'.')
                        .map(|&b| b as char)
                        .collect();
                    let v = v.trim().to_string();
                    if !v.is_empty() {
                        s.firmware_versions.insert((*key).to_string(), v);
                    }
                }
            }
        });
    }

    fn parse_status(&self, data: &[u8]) {
        self.update_state(|s| {
            if let Some(&b) = data.first() {
                if b <= 100 {
                    s.battery_level = Some(b);
                }
            }
            if let Some(&c) = data.get(1) {
                s.charging_status = ChargingStatus::from_nova7_byte(c);
            }
        });
    }

    fn parse_headset_settings(&self, data: &[u8]) {
        self.update_state(|s| {
            if let Some(&nc) = data.first() {
                s.noise_control_mode = NoiseControlMode::from_byte(nc);
            }
            if let Some(&anc) = data.get(1) {
                s.anc_level = (anc as i32).clamp(1, 3);
            }
            if let Some(&tr) = data.get(2) {
                s.transparency_level = (tr as i32).clamp(1, 10);
            }
        });
    }

    fn handle_sync_event(&self, cmd_id: u8, data: &[u8]) {
        debug!("Airoha sync cmd=0x{cmd_id:02X}: {:02X?}", data);
        self.update_state(|s| match cmd_id {
            CMD_GET_STATUS => {
                if let Some(&b) = data.first() {
                    if b <= 100 {
                        s.battery_level = Some(b);
                    }
                }
            }
            CMD_SET_MIC_VOLUME => {
                if let Some(&v) = data.first() {
                    s.mic_volume = v as i32;
                }
            }
            CMD_SET_BOOM_SIDETONE => {
                if data.len() >= 2 {
                    s.sidetone_level = if data[0] != 0 { data[1] as i32 } else { 0 };
                }
            }
            CMD_SET_ON_EAR_SIDETONE => {
                if data.len() >= 2 {
                    s.on_ear_sidetone_level = if data[0] != 0 { data[1] as i32 } else { 0 };
                }
            }
            CMD_SET_MUTE_BRIGHTNESS => {
                if let Some(&v) = data.first() {
                    s.mute_led_brightness = v as i32;
                }
            }
            CMD_SET_VOLUME_LIMITER => {
                if let Some(&v) = data.first() {
                    s.volume_limiter = v != 0;
                }
            }
            CMD_SET_NOISE_CONTROL => {
                if let Some(&v) = data.first() {
                    s.noise_control_mode = NoiseControlMode::from_byte(v);
                }
            }
            CMD_SET_ANC_LEVEL => {
                if let Some(&v) = data.first() {
                    s.anc_level = (v as i32).clamp(1, 3);
                }
            }
            CMD_SET_TRANSPARENCY_LEVEL => {
                if let Some(&v) = data.first() {
                    s.transparency_level = (v as i32).clamp(1, 10);
                }
            }
            CMD_SET_INACTIVITY_TIMER => {
                if let Some(&v) = data.first() {
                    s.inactivity_timer_minutes = airoha_enum_to_minutes(v);
                }
            }
            CMD_SET_BT_POWER_ON_DEFAULT => {
                if let Some(&v) = data.first() {
                    s.bt_power_on_default = v != 0;
                }
            }
            CMD_SET_BT_CALL_BEHAVIOR => {
                if let Some(&v) = data.first() {
                    s.bt_call_behavior = BluetoothCallBehavior::from_byte(v);
                }
            }
            _ => {}
        });
    }

    async fn write_eq_preset(
        &self,
        peripheral: EqPeripheral,
        preset: &EqPresetRecord,
    ) -> Result<()> {
        let short = preset.short_name();
        let short_bytes = short.as_bytes();
        let name_bytes = preset.name.as_bytes();

        match peripheral {
            EqPeripheral::Speaker24Ghz => {
                // 128 bytes: [slot(1)][shortName(6)][longName(61)][60B EQ data]
                let mut payload = vec![0u8; 128];
                let slot = preset
                    .ten_band
                    .as_ref()
                    .map(|t| t.slot)
                    .unwrap_or(if preset.is_custom { 4 } else { 5 });
                payload[0] = slot;
                let sn_len = short_bytes.len().min(6);
                payload[1..1 + sn_len].copy_from_slice(&short_bytes[..sn_len]);
                let ln_len = name_bytes.len().min(61);
                payload[7..7 + ln_len].copy_from_slice(&name_bytes[..ln_len]);

                let eq = preset
                    .parse_parametric()
                    .map(|d| d.data.parametric_eq)
                    .unwrap_or_else(ParametricEq::flat_default);
                let blob = encode_rtk_eq_blob(DeviceFamily::Nova3, RadioMode::TwoFourGhz, &eq);
                payload[68..128].copy_from_slice(&blob[1..61]);
                self.send_command(CMD_SET_24G_EQ, &payload).await?;
                self.update_state(|s| {
                    s.eq_24ghz.name = preset.name.clone();
                    s.eq_24ghz.is_custom = preset.is_custom;
                });
            }
            EqPeripheral::SpeakerBt | EqPeripheral::Mic => {
                // 78 bytes: [slot(1)][shortName(6)][longName(61)][10 signed int8 gains]
                let cmd = if peripheral == EqPeripheral::Mic {
                    CMD_SET_MIC_EQ
                } else {
                    CMD_SET_BT_EQ
                };
                let mut payload = vec![0u8; 78];
                let slot = preset
                    .ten_band
                    .as_ref()
                    .map(|t| t.slot)
                    .unwrap_or(if peripheral == EqPeripheral::Mic { 8 } else { 4 });
                payload[0] = slot;
                let sn_len = short_bytes.len().min(6);
                payload[1..1 + sn_len].copy_from_slice(&short_bytes[..sn_len]);
                let ln_len = name_bytes.len().min(61);
                payload[7..7 + ln_len].copy_from_slice(&name_bytes[..ln_len]);
                if let Some(tb) = &preset.ten_band {
                    for (i, &g) in tb.gains.iter().take(10).enumerate() {
                        payload[68 + i] = g as u8;
                    }
                }
                self.send_command(cmd, &payload).await?;
                self.update_state(|s| {
                    if peripheral == EqPeripheral::Mic {
                        s.eq_mic.name = preset.name.clone();
                        s.eq_mic.is_custom = preset.is_custom;
                    } else {
                        s.eq_bt.name = preset.name.clone();
                        s.eq_bt.is_custom = preset.is_custom;
                    }
                });
            }
            EqPeripheral::SpeakerChat => {
                return Err(anyhow!("SPEAKER_CHAT EQ write unsupported on Airoha"));
            }
        }
        let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
        Ok(())
    }
}

#[async_trait]
impl DeviceSession for AirohaSession {
    fn state_receiver(&self) -> watch::Receiver<HeadsetState> {
        self.state_rx.clone()
    }

    fn current_state(&self) -> HeadsetState {
        self.state_rx.borrow().clone()
    }

    async fn execute(&self, action: DeviceAction) -> Result<()> {
        match action {
            DeviceAction::SetAudioMode(mode) => {
                self.update_state(|s| s.audio_mode = mode);
            }
            DeviceAction::SetEqPreset { peripheral, preset } => {
                self.write_eq_preset(peripheral, &preset).await?;
            }
            DeviceAction::SetMicVolume(v) => {
                let c = v.clamp(1, 10);
                self.send_command(CMD_SET_MIC_VOLUME, &[c as u8]).await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.mic_volume = c);
            }
            DeviceAction::SetSidetone(v) => {
                let c = v.clamp(0, 10) as u8;
                let payload = if c > 0 {
                    self.prev_boom_sidetone.store(c, Ordering::Relaxed);
                    [1u8, c]
                } else {
                    [0u8, self.prev_boom_sidetone.load(Ordering::Relaxed)]
                };
                self.send_command(CMD_SET_BOOM_SIDETONE, &payload).await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.sidetone_level = c as i32);
            }
            DeviceAction::SetOnEarSidetone(v) => {
                let c = v.clamp(0, 10) as u8;
                let payload = if c > 0 {
                    self.prev_on_ear_sidetone.store(c, Ordering::Relaxed);
                    [1u8, c]
                } else {
                    [0u8, self.prev_on_ear_sidetone.load(Ordering::Relaxed)]
                };
                self.send_command(CMD_SET_ON_EAR_SIDETONE, &payload).await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.on_ear_sidetone_level = c as i32);
            }
            DeviceAction::SetMicNoiseReduction {
                boom_enabled,
                boom_level,
                on_ear_enabled,
                on_ear_level,
            } => {
                let mask: u8 = match (boom_enabled, on_ear_enabled) {
                    (false, false) => 0,
                    (true, false) => 1,
                    (false, true) => 16,
                    (true, true) => 17,
                };
                let b_lvl = boom_level.clamp(0, 3) as u8;
                let o_lvl = on_ear_level.clamp(0, 3) as u8;
                if self.family == DeviceFamily::NovaProOmni {
                    self.send_command(CMD_SET_MIC_NOISE_REDUCTION, &[mask, b_lvl])
                        .await?;
                } else {
                    self.send_command(CMD_SET_MIC_NOISE_REDUCTION, &[mask, b_lvl, o_lvl])
                        .await?;
                }
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| {
                    s.mic_nr_boom_enabled = boom_enabled;
                    s.mic_nr_boom_level = b_lvl as i32;
                    s.mic_nr_on_ear_enabled = on_ear_enabled;
                    s.mic_nr_on_ear_level = o_lvl as i32;
                });
            }
            DeviceAction::SetMuteLedBrightness(v) => {
                let c = v.clamp(0, 10);
                self.send_command(CMD_SET_MUTE_BRIGHTNESS, &[c as u8])
                    .await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.mute_led_brightness = c);
            }
            DeviceAction::SetVolumeLimiter(en) => {
                self.send_command(CMD_SET_VOLUME_LIMITER, &[if en { 1 } else { 0 }])
                    .await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.volume_limiter = en);
            }
            DeviceAction::SetNoiseControlMode(mode) => {
                self.send_command(CMD_SET_NOISE_CONTROL, &[mode as u8])
                    .await?;
                self.update_state(|s| s.noise_control_mode = mode);
            }
            DeviceAction::SetAncLevel(lvl) => {
                let c = lvl.clamp(1, 3);
                self.send_command(CMD_SET_ANC_LEVEL, &[c as u8]).await?;
                self.update_state(|s| s.anc_level = c);
            }
            DeviceAction::SetTransparencyLevel(lvl) => {
                let c = lvl.clamp(1, 10);
                self.send_command(CMD_SET_TRANSPARENCY_LEVEL, &[c as u8])
                    .await?;
                self.update_state(|s| s.transparency_level = c);
            }
            DeviceAction::SetInactivityTimer(minutes) => {
                let code = inactivity_minutes_to_airoha_enum(minutes);
                self.send_command(CMD_SET_INACTIVITY_TIMER, &[code]).await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.inactivity_timer_minutes = minutes);
            }
            DeviceAction::SetBtPowerOnDefault(on) => {
                self.send_command(CMD_SET_BT_POWER_ON_DEFAULT, &[if on { 1 } else { 0 }])
                    .await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.bt_power_on_default = on);
            }
            DeviceAction::SetBtCallBehavior(beh) => {
                self.send_command(CMD_SET_BT_CALL_BEHAVIOR, &[beh as u8])
                    .await?;
                let _ = self.send_command(CMD_SAVE_PROFILE, &[]).await;
                self.update_state(|s| s.bt_call_behavior = beh);
            }
            DeviceAction::SaveProfile => {
                self.send_command(CMD_SAVE_PROFILE, &[]).await?;
                self.update_state(|s| s.pending_changes = false);
            }
            DeviceAction::FactoryReset => {
                self.send_command(CMD_FACTORY_RESET, &[]).await?;
            }
            DeviceAction::RefreshState => {
                if let Ok(st) = self.send_command(CMD_GET_STATUS, &[]).await {
                    self.parse_status(&st);
                }
                if let Ok(hs) = self.send_command(CMD_GET_HEADSET_SETTINGS, &[]).await {
                    self.parse_headset_settings(&hs);
                }
            }
            _ => {
                debug!("Ignoring unsupported action on Airoha: {:?}", action);
            }
        }
        Ok(())
    }

    async fn disconnect(&self) {
        self.transport.close();
        self.update_state(|s| {
            s.connection_state = ConnectionState::Disconnected;
            s.is_initialized = false;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_splits_airoha_frames() {
        // Sample exact GET FW Elite/Omni command 0x10 requestId 0: 05 5A 03 00 10 81 00
        assert_eq!(
            encode_airoha_frame(CMD_GET_FW, 0, &[]),
            vec![0x05, 0x5A, 0x03, 0x00, 0x10, 0x81, 0x00]
        );
        // Set ANC 0xB8 value 3 id 2: 05 5A 04 00 B8 81 02 03
        assert_eq!(
            encode_airoha_frame(CMD_SET_ANC_LEVEL, 2, &[3]),
            vec![0x05, 0x5A, 0x04, 0x00, 0xB8, 0x81, 0x02, 0x03]
        );

        let mut parser = AirohaFrameParser::new();
        let combined = [
            0x05, 0x5B, 0x04, 0x00, 0x11, 0x81, 0x00, 0x5F, // resp 95%
            0x05, 0x5A, 0x04, 0x00, 0xB8, 0x81, 0x01, 0x02, // sync ANC=2
        ];
        let frames = parser.push(&combined);
        assert_eq!(frames.len(), 2);
        assert!(!frames[0].is_sync());
        assert_eq!(frames[0].data, vec![0x5F]);
        assert!(frames[1].is_sync());
        assert_eq!(frames[1].command_id, 0xB8);
    }
}
