//! Qualcomm GAIA V1/V2 RFCOMM protocol stack for the Arctis Nova 7 family
//! (Nova 7, 7P, 7X, Diablo 4 Edition, 7X White, WoW Edition, Nova 7 / 7P / 7X Gen 2).
//!
//! Wire format verified LIVE on Arctis Nova 7 Gen 2:
//!   Frame: `0xFF | version | flags | payloadLen | vendorBE16(0x000A) | cmdBE16 | payload`
//!   Ack bit: `0x8000` on `cmdBE16`; ack payload byte 0 is `V1V2ErrorStatus` (`0x00` = SUCCESS).

use crate::models::device::DeviceVariant;
use crate::models::eq::{
    EqFilter, EqPeripheral, EqPresetDataDto, EqPresetDataInner, EqPresetMetadata, EqPresetRecord,
    FilterType, ParametricEq,
};
use crate::models::state::{
    BluetoothCallBehavior, ChargingStatus, ConnectionState, HeadsetState,
};
use crate::protocol::{DeviceAction, DeviceSession};
use crate::transport::rfcomm::RfcommConnection;
use crate::transport::{UUID_GAIA_LEGACY, UUID_SPP};
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch, Mutex as AsyncMutex};
use tracing::{debug, info, warn};

pub const GAIA_VENDOR_STEELSERIES: u16 = 0x000A; // 10
pub const GAIA_ACK_MASK: u16 = 0x8000;
pub const GAIA_CMD_MASK: u16 = 0x7FFF;

// Standard / Auth / Sync commands
pub const CMD_GET_API_VERSION: u16 = 0x0300; // 768
pub const CMD_AUTH: u16 = 0x0260; // 608, payload 8C 9B
pub const CMD_REGISTER_NOTIFICATION: u16 = 0x4001; // 16385
pub const CMD_EVENT_NOTIFICATION: u16 = 0x4003; // 16387

// Nova 7 Application Commands (17 IDs)
pub const CMD_SAVE_SETTINGS: u16 = 2313; // 0x0909
pub const CMD_GET_FW_VERSION: u16 = 2320; // 0x0910
pub const CMD_GET_GENERAL_SETTINGS: u16 = 2321; // 0x0911
pub const CMD_GET_SERIAL_NUMBER: u16 = 2322; // 0x0912
pub const CMD_EQ_UPDATES_COMPLETE: u16 = 2343; // 0x0927
pub const CMD_GET_EQ_SETTINGS: u16 = 2354; // 0x0932
pub const CMD_SET_EQ_SETTINGS: u16 = 2355; // 0x0933
pub const CMD_SET_MIC_VOLUME: u16 = 2359; // 0x0937
pub const CMD_SET_SIDETONE: u16 = 2361; // 0x0939
pub const CMD_SET_VOLUME_LIMITER: u16 = 2362; // 0x093A
pub const CMD_SET_INACTIVITY_TIMER: u16 = 2467; // 0x09A3
pub const CMD_GET_EQ_NAME: u16 = 2470; // 0x09A6
pub const CMD_SET_EQ_NAME: u16 = 2471; // 0x09A7
pub const CMD_SET_MUTE_BRIGHTNESS: u16 = 2478; // 0x09AE
pub const CMD_SET_BT_POWER_ON_DEFAULT: u16 = 2482; // 0x09B2
pub const CMD_SET_BT_CALL_BEHAVIOR: u16 = 2483; // 0x09B3
pub const CMD_FACTORY_RESET: u16 = 2557; // 0x09FD

// Sync event bytes (12 events in exact Nova7BTService order)
pub const SYNC_EVENTS: &[u8] = &[
    57,   // 0x39 sidetone
    0xA3, // -93 inactivity timer
    69,   // 0x45 chatmix
    0xB3, // -77 bt call behavior
    0xB2, // -78 bt power-on default
    58,   // 0x3A volume limiter
    55,   // 0x37 mic volume
    0xAE, // -82 mute brightness
    0xB9, // -71 2.4GHz connection status
    0xB7, // -73 battery level
    0xBB, // -69 charging status
    82,   // 0x52 mic mute
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GaiaPacket {
    pub version: u8,
    pub vendor: u16,
    pub command: u16,
    pub is_ack: bool,
    pub payload: Vec<u8>,
}

/// Encode a GAIA V1/V2 RFCOMM frame (BIG-ENDIAN vendor & command, verified live).
pub fn encode_gaia_frame(version: u8, vendor: u16, command: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.push(0xFF);
    out.push(version);
    out.push(0x00); // flags = 0 (no checksum, no length extension for <=254B)
    out.push(payload.len() as u8);
    out.extend_from_slice(&vendor.to_be_bytes());
    out.extend_from_slice(&command.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Streaming RFCOMM frame parser for GAIA V1/V2.
pub struct GaiaFrameParser {
    buf: Vec<u8>,
}

impl GaiaFrameParser {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn push(&mut self, data: &[u8]) -> Vec<GaiaPacket> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            // Sync to 0xFF SOF
            if let Some(sof) = self.buf.iter().position(|&b| b == 0xFF) {
                if sof > 0 {
                    self.buf.drain(..sof);
                }
            } else {
                self.buf.clear();
                break;
            }
            if self.buf.len() < 4 {
                break;
            }
            let version = self.buf[1];
            let flags = self.buf[2];
            let has_checksum = (flags & 0x01) != 0;
            let has_len_ext = (flags & 0x02) != 0;

            let (header_len, payload_len) = if has_len_ext {
                if self.buf.len() < 5 {
                    break;
                }
                (5usize, u16::from_be_bytes([self.buf[3], self.buf[4]]) as usize)
            } else {
                (4usize, self.buf[3] as usize)
            };

            let total_len = header_len + 4 + payload_len + if has_checksum { 1 } else { 0 };
            if self.buf.len() < total_len {
                break;
            }

            let frame: Vec<u8> = self.buf.drain(..total_len).collect();
            let pdu = &frame[header_len..header_len + 4 + payload_len];
            let vendor = u16::from_be_bytes([pdu[0], pdu[1]]);
            let raw_cmd = u16::from_be_bytes([pdu[2], pdu[3]]);
            let is_ack = (raw_cmd & GAIA_ACK_MASK) != 0;
            let command = raw_cmd & GAIA_CMD_MASK;
            let payload = pdu[4..].to_vec();

            out.push(GaiaPacket {
                version,
                vendor,
                command,
                is_ack,
                payload,
            });
        }
        out
    }
}

/// Encode a single Nova 7 filter into 6 bytes (exact smali recovery from `Nova7BTService.smali`).
pub fn encode_nova7_filter(f: &EqFilter) -> [u8; 6] {
    let freq = f.frequency.clamp(20.0, 20001.0) as i32 as i16;
    let ftype: u8 = if !f.enabled {
        0
    } else {
        f.r#type.to_wire_code(true)
    };
    let clamped_gain = f.gain.clamp(-12.0, 12.0);
    let gain_i8: i8 = if clamped_gain >= 0.0 {
        (clamped_gain * 10.0 + 0.5) as i32 as i8
    } else {
        ((clamped_gain * 10.0 - 0.5) as i32) as i8
    };
    let clamped_q = f.q_factor.clamp(0.2, 10.0) as f64;
    let q_u16 = (clamped_q * 1000.0) as i32 as u16; // truncates toward zero per smali

    let f_bytes = freq.to_le_bytes();
    let q_bytes = q_u16.to_le_bytes();
    [f_bytes[0], f_bytes[1], ftype, gain_i8 as u8, q_bytes[0], q_bytes[1]]
}

/// Decode a single 6-byte Nova 7 filter (matches `getEQParametricFilterFromPayload`).
pub fn decode_nova7_filter(b: &[u8]) -> Option<EqFilter> {
    if b.len() < 6 {
        return None;
    }
    let freq = i16::from_le_bytes([b[0], b[1]]) as f32;
    if !(20.0..=20001.0).contains(&freq) {
        return None;
    }
    let ftype_byte = b[2];
    let enabled = ftype_byte != 0;
    let ftype = FilterType::from_wire_code(ftype_byte);
    let gain_raw = b[3] as i8;
    let gain = if gain_raw <= 120 {
        gain_raw as f32 / 10.0
    } else {
        -((gain_raw as f32 - 136.0) / 10.0)
    };
    if !(-12.0..=12.0).contains(&gain) {
        return None;
    }
    let q = i16::from_le_bytes([b[4], b[5]]) as f32 / 1000.0;
    if !(0.2..=10.0).contains(&q) {
        return None;
    }
    Some(EqFilter {
        enabled,
        q_factor: q,
        frequency: freq,
        gain,
        r#type: ftype,
    })
}

fn nova7_color_name(b: u8) -> &'static str {
    match b {
        0 => "BLACK",
        1 => "WHITE",
        2 => "MAGENTA",
        _ => "BLACK",
    }
}

fn nova7_model_display(model_id: u8, color: &str) -> &'static str {
    match model_id {
        0 => "Arctis Nova 7",
        1 => {
            if color == "WHITE" {
                "Arctis Nova 7X White"
            } else {
                "Arctis Nova 7X"
            }
        }
        2 => "Arctis Nova 7P",
        3 => "Arctis Nova 7 Diablo IV Edition",
        4 => "Arctis Nova 7 WOW Edition",
        5 => "Arctis Nova 7 Gen 2",
        6 => "Arctis Nova 7X Gen 2",
        7 => "Arctis Nova 7P Gen 2",
        _ => "Arctis Nova 7",
    }
}

pub struct GaiaSession {
    conn: Arc<RfcommConnection>,
    protocol_version: AtomicU8,
    pending: Arc<Mutex<HashMap<u16, oneshot::Sender<GaiaPacket>>>>,
    cmd_lock: AsyncMutex<()>,
    state_tx: watch::Sender<HeadsetState>,
    state_rx: watch::Receiver<HeadsetState>,
}

impl GaiaSession {
    pub async fn connect(
        variant: &'static DeviceVariant,
        bt_name: String,
        bt_addr: u64,
    ) -> Result<Arc<Self>> {
        let mut last_err = anyhow!("Failed to connect to {bt_name}");
        for attempt in 1..=2 {
            match Self::connect_once(variant, bt_name.clone(), bt_addr).await {
                Ok(sess) => return Ok(sess),
                Err(e) => {
                    let msg = e.to_string();
                    let transient_abort =
                        msg.contains("WSAError=10053") || msg.contains("WSAError=10054");
                    if attempt == 1 && transient_abort {
                        warn!(
                            "GAIA RFCOMM aborted on attempt 1 ({msg}) — retrying after 450ms..."
                        );
                        tokio::time::sleep(Duration::from_millis(450)).await;
                        last_err = e;
                        continue;
                    }
                    if transient_abort {
                        return Err(anyhow!(
                            "Bluetooth SPP link was closed by the headset (WSAError=10053). Make sure no other companion app (phone or another PC app) is currently connected to the headset."
                        ));
                    }
                    return Err(e);
                }
            }
        }
        Err(last_err)
    }

    async fn connect_once(
        variant: &'static DeviceVariant,
        bt_name: String,
        bt_addr: u64,
    ) -> Result<Arc<Self>> {
        let initial = HeadsetState::new(
            variant.parsed_family(),
            bt_name.clone(),
            variant.display_name.clone(),
            bt_addr,
        );
        let (state_tx, state_rx) = watch::channel(initial);

        // Connect RFCOMM (prefer SPP, fallback GAIA Legacy) on blocking thread
        let (conn, rx) = tokio::task::spawn_blocking(move || {
            RfcommConnection::connect(bt_addr, UUID_SPP)
                .or_else(|_| RfcommConnection::connect(bt_addr, UUID_GAIA_LEGACY))
        })
        .await??;

        let session = Arc::new(Self {
            conn: Arc::new(conn),
            protocol_version: AtomicU8::new(1),
            pending: Arc::new(Mutex::new(HashMap::new())),
            cmd_lock: AsyncMutex::new(()),
            state_tx,
            state_rx,
        });

        session.update_state(|s| {
            s.connection_state = ConnectionState::Connecting;
            s.init_step_text = "Connecting to headset...".into();
        });

        // Spawn RX pump task
        let rx_session = session.clone();
        tokio::spawn(async move {
            rx_session.rx_loop(rx).await;
        });

        // Handshake & initialize
        if let Err(e) = session.handshake_and_init().await {
            session.conn.close();
            return Err(e);
        }

        Ok(session)
    }

    fn update_state<F: FnOnce(&mut HeadsetState)>(&self, f: F) {
        self.state_tx.send_modify(|s| {
            f(s);
            s.touch_updated();
        });
    }

    async fn rx_loop(&self, mut rx: mpsc::UnboundedReceiver<Vec<u8>>) {
        let mut parser = GaiaFrameParser::new();
        while let Some(chunk) = rx.recv().await {
            for pkt in parser.push(&chunk) {
                if pkt.command == CMD_EVENT_NOTIFICATION && !pkt.is_ack {
                    self.handle_sync_notification(&pkt.payload);
                    continue;
                }
                if pkt.is_ack {
                    let waiter = self.pending.lock().remove(&pkt.command);
                    if let Some(tx) = waiter {
                        let _ = tx.send(pkt);
                    }
                }
            }
        }
        warn!("GAIA RFCOMM RX loop ended — marking disconnected");
        self.update_state(|s| {
            s.connection_state = ConnectionState::Disconnected;
            s.is_initialized = false;
        });
    }

    fn handle_sync_notification(&self, payload: &[u8]) {
        if payload.is_empty() {
            return;
        }
        let event_id = payload[0];
        let v1 = payload.get(1).copied();
        let v2 = payload.get(2).copied();
        debug!("GAIA sync event 0x{event_id:02X}: {:02X?}", payload);
        self.update_state(|s| match event_id {
            57 => {
                if let Some(v) = v1 {
                    s.sidetone_level = v as i32;
                }
            }
            0xA3 => {
                if let Some(v) = v1 {
                    s.inactivity_timer_minutes = v as i32;
                }
            }
            69 => {
                if let (Some(g), Some(c)) = (v1, v2) {
                    s.chatmix_game = Some(g);
                    s.chatmix_chat = Some(c);
                }
            }
            0xB3 => {
                if let Some(v) = v1 {
                    s.bt_call_behavior = BluetoothCallBehavior::from_byte(v);
                }
            }
            0xB2 => {
                if let Some(v) = v1 {
                    s.bt_power_on_default = v != 0;
                }
            }
            58 => {
                if let Some(v) = v1 {
                    s.volume_limiter = v != 0;
                }
            }
            55 => {
                if let Some(v) = v1 {
                    s.mic_volume = v as i32;
                }
            }
            0xAE => {
                if let Some(v) = v1 {
                    s.mute_led_brightness = v as i32;
                }
            }
            0xB9 => {
                if let Some(v) = v1 {
                    s.status_24ghz = v;
                }
            }
            0xB7 => {
                if let Some(v) = v1 {
                    if v <= 100 {
                        s.battery_level = Some(v);
                    }
                }
            }
            0xBB => {
                if let Some(v) = v1 {
                    s.charging_status = ChargingStatus::from_nova7_byte(v);
                }
            }
            82 => {
                // Nova7BTService.java:2104 reads bArr[2] (or fallback bArr[1])
                if let Some(v) = v2.or(v1) {
                    s.mic_muted = v != 0;
                }
            }
            _ => {}
        });
    }

    /// Send a GAIA command with 300ms timeout × 3 attempts (exact `QualcommGaiaClientImpl` contract).
    /// Returns the raw V1V2 ack payload (index 0 is status byte `0x00`, data starts at index 1).
    async fn send_command(&self, cmd: u16, payload: &[u8], timeout_ms: u64) -> Result<Vec<u8>> {
        let _guard = self.cmd_lock.lock().await;
        let ver = self.protocol_version.load(Ordering::Relaxed);
        let frame = encode_gaia_frame(ver, GAIA_VENDOR_STEELSERIES, cmd, payload);

        let mut last_err = anyhow!("GAIA command 0x{cmd:04X} failed");
        for attempt in 1..=3 {
            let (tx, rx) = oneshot::channel();
            self.pending.lock().insert(cmd, tx);
            if let Err(e) = self.conn.send(&frame) {
                self.pending.lock().remove(&cmd);
                return Err(e);
            }
            match tokio::time::timeout(Duration::from_millis(timeout_ms), rx).await {
                Ok(Ok(pkt)) => {
                    let status = pkt.payload.first().copied().unwrap_or(0xFF);
                    if status == 0 {
                        return Ok(pkt.payload);
                    }
                    return Err(anyhow!(
                        "GAIA cmd 0x{cmd:04X} returned error status 0x{status:02X}"
                    ));
                }
                Ok(Err(_)) => {
                    last_err = anyhow!("GAIA cmd 0x{cmd:04X} channel closed");
                    break;
                }
                Err(_) => {
                    self.pending.lock().remove(&cmd);
                    last_err = anyhow!(
                        "GAIA cmd 0x{cmd:04X} timed out (attempt {attempt}/3)"
                    );
                }
            }
        }
        Err(last_err)
    }

    async fn handshake_and_init(&self) -> Result<()> {
        // 1. GET_API_VERSION (0x0300)
        if let Ok(resp) = self.send_command(CMD_GET_API_VERSION, &[], 500).await {
            if resp.len() >= 4 {
                let negotiated = resp[1].clamp(1, 2);
                self.protocol_version.store(negotiated, Ordering::Relaxed);
                info!(
                    "GAIA API version: protocol={} api={}.{}",
                    resp[1], resp[2], resp[3]
                );
            }
        }

        // 2. Static AUTH (0x0260, payload 8C 9B)
        self.send_command(CMD_AUTH, &[0x8C, 0x9B], 500).await?;
        info!("GAIA authenticated with headset");

        self.update_state(|s| {
            s.connection_state = ConnectionState::Connected;
            s.init_step_text = "Reading headset configuration...".into();
        });

        // 3. Full initialization matching Nova7BTService.initializeHeadset
        let _ = self.read_serial_number().await;
        self.read_general_settings().await?;
        let _ = self.read_firmware_version().await;
        let _ = self.read_eq(EqPeripheral::Speaker24Ghz).await;
        let _ = self.read_eq(EqPeripheral::SpeakerBt).await;
        let _ = self.read_eq(EqPeripheral::Mic).await;

        // 4. Subscribe all 12 sync events
        for &ev in SYNC_EVENTS {
            if let Err(e) = self.send_command(CMD_REGISTER_NOTIFICATION, &[ev], 350).await {
                debug!("GAIA sync subscribe 0x{ev:02X} skipped: {e}");
            }
        }

        self.update_state(|s| {
            s.is_initialized = true;
            s.init_step_text.clear();
        });
        Ok(())
    }

    async fn read_serial_number(&self) -> Result<()> {
        let resp = self.send_command(CMD_GET_SERIAL_NUMBER, &[], 400).await?;
        if resp.len() >= 2 {
            let end = resp.len().min(20);
            let serial = String::from_utf8_lossy(&resp[1..end])
                .trim_matches('\0')
                .trim()
                .to_string();
            if !serial.is_empty() {
                self.update_state(|s| s.serial_number = serial);
            }
        }
        Ok(())
    }

    async fn read_firmware_version(&self) -> Result<()> {
        let resp = self.send_command(CMD_GET_FW_VERSION, &[], 400).await?;
        self.update_state(|s| {
            if resp.len() >= 5 {
                let v = String::from_utf8_lossy(&resp[1..5]).trim_matches('\0').to_string();
                if !v.is_empty() && v != "0.00" {
                    s.firmware_versions.insert("HEADSET_24GHZ".into(), v);
                }
            }
            if resp.len() >= 9 {
                let v = String::from_utf8_lossy(&resp[5..9]).trim_matches('\0').to_string();
                if !v.is_empty() && v != "0.00" {
                    s.firmware_versions.insert("HEADSET_BT".into(), v);
                }
            }
            if resp.len() >= 13 {
                let v = String::from_utf8_lossy(&resp[9..13]).trim_matches('\0').to_string();
                if !v.is_empty() && v != "0.00" {
                    s.firmware_versions.insert("DONGLE".into(), v);
                }
            }
            if resp.len() >= 17 {
                let v = String::from_utf8_lossy(&resp[13..17]).trim_matches('\0').to_string();
                if !v.is_empty() && v != "0.00" {
                    s.firmware_versions.insert("XBOX".into(), v);
                }
            }
        });
        Ok(())
    }

    async fn read_general_settings(&self) -> Result<()> {
        let resp = self
            .send_command(CMD_GET_GENERAL_SETTINGS, &[], 500)
            .await?;
        self.update_state(|s| {
            if let Some(&v) = resp.get(1) {
                if v <= 7 {
                    s.mic_volume = v as i32;
                }
            }
            if let Some(&v) = resp.get(2) {
                if v <= 3 {
                    s.sidetone_level = v as i32;
                }
            }
            if let Some(&v) = resp.get(3) {
                s.volume_limiter = v != 0;
            }
            if let Some(&v) = resp.get(5) {
                s.inactivity_timer_minutes = v as i32;
            }
            if let Some(&v) = resp.get(6) {
                if v <= 3 {
                    s.mute_led_brightness = v as i32;
                }
            }
            if let Some(&col) = resp.get(9) {
                s.spin_color = nova7_color_name(col).to_string();
            }
            if let Some(&mid) = resp.get(10) {
                s.model_id = mid;
                s.display_name = nova7_model_display(mid, &s.spin_color).to_string();
            }
            if let Some(&v) = resp.get(11) {
                s.status_24ghz = v;
            }
            if let Some(&v) = resp.get(12) {
                if v <= 100 {
                    s.battery_level = Some(v);
                }
            }
            if let Some(&v) = resp.get(13) {
                s.charging_status = ChargingStatus::from_nova7_byte(v);
            }
            if let Some(&v) = resp.get(14) {
                if v <= 100 {
                    s.chatmix_game = Some(v);
                }
            }
            if let Some(&v) = resp.get(15) {
                if v <= 100 {
                    s.chatmix_chat = Some(v);
                }
            }
            if let Some(&v) = resp.get(16) {
                s.bt_power_on_default = v != 0;
            }
            if let Some(&v) = resp.get(17) {
                s.bt_call_behavior = BluetoothCallBehavior::from_byte(v);
            }
            if let Some(&v) = resp.get(18) {
                s.mic_muted = v != 0;
            }
        });
        Ok(())
    }

    async fn read_eq(&self, peripheral: EqPeripheral) -> Result<()> {
        let Some(target) = peripheral.nova7_target_byte() else {
            return Ok(());
        };
        // Read 4×16-byte preset name chunks
        let mut name_bytes = Vec::with_capacity(64);
        let mut is_custom = false;
        for chunk in 0u8..4 {
            match self
                .send_command(CMD_GET_EQ_NAME, &[target, chunk], 400)
                .await
            {
                Ok(resp) => {
                    if chunk == 0 && resp.len() >= 2 {
                        is_custom = resp[1] != 0;
                    }
                    if resp.len() >= 3 {
                        name_bytes.extend_from_slice(&resp[2..resp.len().min(18)]);
                    }
                }
                Err(_) => break,
            }
        }
        let nul_pos = name_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(name_bytes.len());
        let preset_name = String::from_utf8_lossy(&name_bytes[..nul_pos])
            .trim()
            .to_string();

        // Read 4 filter chunks (3+3+3+1 = 10 filters, each 6 bytes)
        let mut filters = Vec::with_capacity(10);
        for chunk in 0u8..4 {
            if let Ok(resp) = self
                .send_command(CMD_GET_EQ_SETTINGS, &[target, chunk], 400)
                .await
            {
                let count = if chunk < 3 { 3 } else { 1 };
                for idx in 0..count {
                    let off = 1 + idx * 6;
                    if resp.len() >= off + 6 {
                        if let Some(f) = decode_nova7_filter(&resp[off..off + 6]) {
                            filters.push(f);
                        }
                    }
                }
            }
        }

        let eq_opt = if filters.len() == 10 {
            let arr: [EqFilter; 10] = filters.try_into().ok().unwrap();
            Some(ParametricEq::from_array(arr))
        } else {
            None
        };

        self.update_state(|s| {
            let slot = match peripheral {
                EqPeripheral::Speaker24Ghz => &mut s.eq_24ghz,
                EqPeripheral::SpeakerBt => &mut s.eq_bt,
                EqPeripheral::Mic => &mut s.eq_mic,
                EqPeripheral::SpeakerChat => return,
            };
            if !preset_name.is_empty() {
                slot.name = preset_name;
            }
            slot.is_custom = is_custom;
            slot.is_valid = eq_opt.is_some();
            slot.filters = eq_opt;
        });
        Ok(())
    }

    async fn write_eq_preset(
        &self,
        peripheral: EqPeripheral,
        preset: &EqPresetRecord,
    ) -> Result<()> {
        let Some(target) = peripheral.nova7_target_byte() else {
            return Err(anyhow!("SPEAKER_CHAT EQ not supported on Nova 7"));
        };
        let dto: EqPresetDataDto = preset
            .parse_parametric()
            .unwrap_or_else(|| EqPresetDataDto {
                data: EqPresetDataInner {
                    parametric_eq: ParametricEq::flat_default(),
                },
                metadata: EqPresetMetadata {
                    virtual_audio_device: None,
                    short_name: preset.short_name(),
                    schema_version: 1,
                    data_schema_version: 4,
                },
            });
        let filters = dto.data.parametric_eq.filters();

        self.update_state(|s| {
            let slot = match peripheral {
                EqPeripheral::Speaker24Ghz => &mut s.eq_24ghz,
                EqPeripheral::SpeakerBt => &mut s.eq_bt,
                EqPeripheral::Mic => &mut s.eq_mic,
                EqPeripheral::SpeakerChat => return,
            };
            slot.is_applying = true;
        });

        // 1. Send 4 filter chunks (cmd 2355, 20 bytes: [target, chunkIndex, 3*6B])
        for chunk in 0usize..4 {
            let mut payload = [0u8; 20];
            payload[0] = target;
            payload[1] = chunk as u8;
            for slot_idx in 0..3 {
                let fi = chunk * 3 + slot_idx;
                if fi < 10 {
                    let encoded = encode_nova7_filter(filters[fi]);
                    payload[2 + slot_idx * 6..2 + (slot_idx + 1) * 6].copy_from_slice(&encoded);
                }
            }
            self.send_command(CMD_SET_EQ_SETTINGS, &payload, 500)
                .await?;
        }

        // 2. Send 4 preset name chunks (cmd 2471, 19 bytes: [target, isCustom, chunkIndex, 16B UTF-8])
        let mut padded_name = [0u8; 64];
        let truncated: String = preset.name.chars().take(64).collect();
        let bytes = truncated.as_bytes();
        let copy_len = bytes.len().min(64);
        padded_name[..copy_len].copy_from_slice(&bytes[..copy_len]);

        for chunk in 0usize..4 {
            let mut payload = [0u8; 19];
            payload[0] = target;
            payload[1] = if preset.is_custom { 1 } else { 0 };
            payload[2] = chunk as u8;
            payload[3..19].copy_from_slice(&padded_name[chunk * 16..(chunk + 1) * 16]);
            self.send_command(CMD_SET_EQ_NAME, &payload, 500).await?;
        }

        // 3. Commit EQ updates (cmd 2343) + Save settings (cmd 2313)
        self.send_command(CMD_EQ_UPDATES_COMPLETE, &[], 500).await?;
        let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;

        self.update_state(|s| {
            let slot = match peripheral {
                EqPeripheral::Speaker24Ghz => &mut s.eq_24ghz,
                EqPeripheral::SpeakerBt => &mut s.eq_bt,
                EqPeripheral::Mic => &mut s.eq_mic,
                EqPeripheral::SpeakerChat => return,
            };
            slot.name = preset.name.clone();
            slot.is_custom = preset.is_custom;
            slot.is_valid = true;
            slot.is_applying = false;
            slot.filters = Some(dto.data.parametric_eq);
            s.pending_changes = false;
        });

        Ok(())
    }
}

#[async_trait]
impl DeviceSession for GaiaSession {
    fn state_receiver(&self) -> watch::Receiver<HeadsetState> {
        self.state_rx.clone()
    }

    fn current_state(&self) -> HeadsetState {
        self.state_rx.borrow().clone()
    }

    async fn execute(&self, action: DeviceAction) -> Result<()> {
        match action {
            DeviceAction::SetAudioMode(mode) => {
                // Nova 7 selects 2.4GHz vs BT locally for EQ editing
                self.update_state(|s| s.audio_mode = mode);
            }
            DeviceAction::SetEqPreset { peripheral, preset } => {
                self.write_eq_preset(peripheral, &preset).await?;
            }
            DeviceAction::SetMicVolume(v) => {
                let v = v.clamp(0, 7);
                self.send_command(CMD_SET_MIC_VOLUME, &[v as u8], 400)
                    .await?;
                self.update_state(|s| {
                    s.mic_volume = v;
                    s.pending_changes = true;
                });
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
                self.update_state(|s| s.pending_changes = false);
            }
            DeviceAction::SetSidetone(v) => {
                let v = v.clamp(0, 3);
                self.send_command(CMD_SET_SIDETONE, &[v as u8], 400).await?;
                self.update_state(|s| {
                    s.sidetone_level = v;
                    s.pending_changes = true;
                });
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
                self.update_state(|s| s.pending_changes = false);
            }
            DeviceAction::SetVolumeLimiter(en) => {
                self.send_command(CMD_SET_VOLUME_LIMITER, &[if en { 1 } else { 0 }], 400)
                    .await?;
                self.update_state(|s| s.volume_limiter = en);
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
            }
            DeviceAction::SetMuteLedBrightness(v) => {
                let v = v.clamp(0, 3);
                self.send_command(CMD_SET_MUTE_BRIGHTNESS, &[v as u8], 400)
                    .await?;
                self.update_state(|s| s.mute_led_brightness = v);
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
            }
            DeviceAction::SetInactivityTimer(minutes) => {
                let m = minutes.clamp(0, 255) as u8;
                self.send_command(CMD_SET_INACTIVITY_TIMER, &[m], 400)
                    .await?;
                self.update_state(|s| s.inactivity_timer_minutes = minutes);
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
            }
            DeviceAction::SetBtPowerOnDefault(on) => {
                self.send_command(CMD_SET_BT_POWER_ON_DEFAULT, &[if on { 1 } else { 0 }], 400)
                    .await?;
                self.update_state(|s| s.bt_power_on_default = on);
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
            }
            DeviceAction::SetBtCallBehavior(beh) => {
                self.send_command(CMD_SET_BT_CALL_BEHAVIOR, &[beh as u8], 400)
                    .await?;
                self.update_state(|s| s.bt_call_behavior = beh);
                let _ = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
            }
            DeviceAction::SaveProfile => {
                self.update_state(|s| s.is_saving = true);
                let res = self.send_command(CMD_SAVE_SETTINGS, &[], 1000).await;
                self.update_state(|s| {
                    s.is_saving = false;
                    s.pending_changes = false;
                });
                res?;
            }
            DeviceAction::FactoryReset => {
                self.send_command(CMD_FACTORY_RESET, &[], 1000).await?;
                tokio::time::sleep(Duration::from_millis(500)).await;
                let _ = self.read_general_settings().await;
            }
            DeviceAction::RefreshState => {
                self.read_general_settings().await?;
                let _ = self.read_eq(EqPeripheral::Speaker24Ghz).await;
                let _ = self.read_eq(EqPeripheral::SpeakerBt).await;
                let _ = self.read_eq(EqPeripheral::Mic).await;
            }
            _ => {
                debug!("Ignoring unsupported action on Nova 7 GAIA: {:?}", action);
            }
        }
        Ok(())
    }

    async fn disconnect(&self) {
        self.conn.close();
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
    fn encodes_and_parses_live_gaia_frames() {
        let frame = encode_gaia_frame(1, GAIA_VENDOR_STEELSERIES, CMD_GET_API_VERSION, &[]);
        assert_eq!(frame, vec![0xFF, 0x01, 0x00, 0x00, 0x00, 0x0A, 0x03, 0x00]);

        let mut parser = GaiaFrameParser::new();
        let live_reply = [
            0xFF, 0x01, 0x00, 0x04, 0x00, 0x0A, 0x83, 0x00, 0x00, 0x01, 0x02, 0x05,
        ];
        let pkts = parser.push(&live_reply);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].vendor, 0x000A);
        assert_eq!(pkts[0].command, 0x0300);
        assert!(pkts[0].is_ack);
        assert_eq!(pkts[0].payload, vec![0x00, 0x01, 0x02, 0x05]);
    }

    #[test]
    fn nova7_filter_roundtrip_matches_live_bytes() {
        // From live Nova 7 Gen 2: 20-00-01-00-86-05 -> 32Hz, PEAKING, 0.0dB, Q=1.414
        let raw = [0x20, 0x00, 0x01, 0x00, 0x86, 0x05];
        let f = decode_nova7_filter(&raw).unwrap();
        assert!(f.enabled);
        assert_eq!(f.frequency, 32.0);
        assert_eq!(f.r#type, FilterType::Peaking);
        assert_eq!(f.gain, 0.0);
        assert!((f.q_factor - 1.414).abs() < 0.001);
        assert_eq!(encode_nova7_filter(&f), raw);

        // Negative gain -1.0 dB -> 0xF6 (-10)
        let f_neg = EqFilter {
            enabled: true,
            frequency: 1000.0,
            gain: -1.0,
            q_factor: 1.414,
            r#type: FilterType::Peaking,
        };
        let enc = encode_nova7_filter(&f_neg);
        assert_eq!(enc[3], 0xF6);
        let dec = decode_nova7_filter(&enc).unwrap();
        assert!((dec.gain - (-1.0)).abs() < 0.01);
    }

    #[tokio::test]
    #[ignore]
    async fn live_nova7_session_connect_and_read() {
        let devs = crate::transport::enumerate_classic_paired_devices();
        let n7 = devs
            .into_iter()
            .find(|d| d.variant.parsed_family() == crate::models::device::DeviceFamily::Nova7)
            .expect("No paired Nova 7 found on Windows");
        let sess = GaiaSession::connect(n7.variant, n7.name.clone(), n7.address)
            .await
            .expect("GaiaSession connect failed");
        let st = sess.current_state();
        println!(
            "LIVE HEADSET: name={:?} color={} serial={} batt={:?}% charging={:?} fw={:?} eq24={:?} eqBT={:?} eqMic={:?} micVol={} sidetone={} muteLed={} limiter={} inact={}m",
            st.display_name,
            st.spin_color,
            st.serial_number,
            st.battery_level,
            st.charging_status,
            st.firmware_versions,
            st.eq_24ghz.name,
            st.eq_bt.name,
            st.eq_mic.name,
            st.mic_volume,
            st.sidetone_level,
            st.mute_led_brightness,
            st.volume_limiter,
            st.inactivity_timer_minutes,
        );
        assert!(st.is_initialized);
        assert!(st.battery_level.is_some());
        assert!(!st.serial_number.is_empty());
        sess.disconnect().await;
    }
}
