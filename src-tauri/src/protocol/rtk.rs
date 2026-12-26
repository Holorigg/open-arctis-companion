//! Realtek Bumblebee / BBPro RFCOMM SPP protocol stack for:
//! - Arctis Nova 5 / Nova 5X (no app-level sequence byte)
//! - Arctis GameBuds / GameBuds X (leading app-level sequence byte)
//! - Arctis Nova 3 Wireless / 3P / 3X (leading app-level sequence byte)
//!
//! Wire frame (`TransportLayerPacket`):
//!   `0xAA | txSeq(1..=255) | lenLE16 | cmdIdLE16(0x3000) | appData`
//!   ACK frame: `cmdId == 0x0000`, params `[toAckLo, toAckHi, status]`
//!   Sync event: `cmdId == 0x3002`, params `[opcode, ...]` (Nova5) or `[appSeq, opcode, ...]` (GameBuds/Nova3)

use crate::models::device::{DeviceFamily, DeviceVariant};
use crate::models::eq::{EqFilter, EqPeripheral, FilterType, ParametricEq};
use crate::models::state::{
    ChargingStatus, ConnectionState, GameBudsButtonMappings, HeadsetState, NoiseControlMode,
    RadioMode, WearSenseMode,
};
use crate::protocol::{DeviceAction, DeviceSession};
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
use tracing::{debug, trace, warn};

pub const RTK_SYNC_BYTE: u8 = 0xAA;
pub const RTK_CMD_ACK: u16 = 0x0000;
pub const RTK_CMD_APP: u16 = 0x3000;
pub const RTK_CMD_SYNC: u16 = 0x3002;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtkPacket {
    pub tx_seq: u8,
    pub cmd_id: u16,
    pub params: Vec<u8>,
}

pub fn encode_rtk_frame(tx_seq: u8, cmd_id: u16, params: &[u8]) -> Vec<u8> {
    let payload_len = (2 + params.len()) as u16;
    let mut out = Vec::with_capacity(4 + payload_len as usize);
    out.push(RTK_SYNC_BYTE);
    out.push(tx_seq);
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&cmd_id.to_le_bytes());
    out.extend_from_slice(params);
    out
}

pub fn encode_rtk_ack(tx_seq: u8, to_ack_cmd: u16, status: u8) -> Vec<u8> {
    let b = to_ack_cmd.to_le_bytes();
    encode_rtk_frame(tx_seq, RTK_CMD_ACK, &[b[0], b[1], status])
}

pub struct RtkFrameParser {
    buf: Vec<u8>,
}

impl RtkFrameParser {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn push(&mut self, data: &[u8]) -> Vec<RtkPacket> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            if let Some(pos) = self.buf.iter().position(|&b| b == RTK_SYNC_BYTE) {
                if pos > 0 {
                    self.buf.drain(..pos);
                }
            } else {
                self.buf.clear();
                break;
            }
            if self.buf.len() < 4 {
                break;
            }
            let tx_seq = self.buf[1];
            let payload_len = u16::from_le_bytes([self.buf[2], self.buf[3]]) as usize;
            if payload_len < 2 {
                self.buf.drain(..1);
                continue;
            }
            let total = 4 + payload_len;
            if self.buf.len() < total {
                break;
            }
            let frame: Vec<u8> = self.buf.drain(..total).collect();
            let cmd_id = u16::from_le_bytes([frame[4], frame[5]]);
            let params = frame[6..].to_vec();
            out.push(RtkPacket {
                tx_seq,
                cmd_id,
                params,
            });
        }
        out
    }
}

/// Encode 10-band parametric EQ blob (`[opcode, 10 × 6B filters]` = 61 bytes)
/// honoring exact per-family rules from `protocol.md` §3.7.
pub fn encode_rtk_eq_blob(
    family: DeviceFamily,
    radio: RadioMode,
    eq: &ParametricEq,
) -> Vec<u8> {
    let opcode: u8 = match (family, radio) {
        (DeviceFamily::Nova5, RadioMode::TwoFourGhz) => 0x33,
        (DeviceFamily::Nova5, RadioMode::Bluetooth) => 0x34,
        (DeviceFamily::GameBuds, RadioMode::TwoFourGhz) => 0x33,
        (DeviceFamily::GameBuds, RadioMode::Bluetooth) => 0x36, // GameBuds BT is 0x36!
        (DeviceFamily::Nova3, RadioMode::TwoFourGhz) => 0x33,
        (DeviceFamily::Nova3, RadioMode::Bluetooth) => 0x34,
        _ => 0x33,
    };
    let mut out = Vec::with_capacity(61);
    out.push(opcode);

    for f in eq.filters() {
        let freq_u16: u16 = if !f.enabled {
            20001
        } else {
            f.frequency.clamp(20.0, 20000.0).floor() as u16
        };

        let (ftype_code, gain_byte, q_val) = match family {
            DeviceFamily::Nova5 => {
                if f.r#type == FilterType::Notch {
                    // Nova 5 maps NOTCH -> PEAKING, -10 dB (code 0), Q * 1.59
                    let q = (f.q_factor * 1.59).clamp(0.2, 10.0);
                    (1u8, 0u8, q)
                } else {
                    let g_code = ((f.gain.clamp(-10.0, 10.0) + 10.0) * 2.0) as i8 as u8;
                    (f.r#type.to_wire_code(false), g_code, f.q_factor.clamp(0.2, 10.0))
                }
            }
            DeviceFamily::GameBuds | DeviceFamily::Nova3 => {
                let g_code = (f.gain.clamp(-12.0, 12.0) / 0.1) as i8 as u8;
                (f.r#type.to_wire_code(true), g_code, f.q_factor.clamp(0.2, 10.0))
            }
            _ => (1u8, 0u8, 1.414),
        };

        let q_u16 = (q_val * 1000.0).round() as u16;
        out.extend_from_slice(&freq_u16.to_le_bytes());
        out.push(ftype_code);
        out.push(gain_byte);
        out.extend_from_slice(&q_u16.to_le_bytes());
    }
    out
}

pub fn decode_rtk_eq_blob(family: DeviceFamily, data: &[u8]) -> Option<ParametricEq> {
    if data.len() < 60 {
        return None;
    }
    let mut filters = Vec::with_capacity(10);
    for i in 0..10 {
        let b = &data[i * 6..(i + 1) * 6];
        let freq_raw = u16::from_le_bytes([b[0], b[1]]);
        let enabled = freq_raw != 20001;
        let ftype = FilterType::from_wire_code(b[2]);
        let gain = match family {
            DeviceFamily::Nova5 => (b[3] as f32 / 2.0) - 10.0,
            _ => (b[3] as i8) as f32 * 0.1,
        };
        let q = u16::from_le_bytes([b[4], b[5]]) as f32 / 1000.0;
        filters.push(EqFilter {
            enabled,
            q_factor: q.clamp(0.2, 10.0),
            frequency: if enabled { freq_raw as f32 } else { 20001.0 },
            gain,
            r#type: ftype,
        });
    }
    let arr: [EqFilter; 10] = filters.try_into().ok()?;
    Some(ParametricEq::from_array(arr))
}

fn parse_fw_block(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take_while(|&&b| b != 0)
        .filter(|&&b| b.is_ascii_graphic() || b == b'.')
        .map(|&b| b as char)
        .collect::<String>()
        .trim()
        .to_string()
}

pub struct RtkSession {
    family: DeviceFamily,
    conn: Arc<RfcommConnection>,
    tx_seq: AtomicU8,
    app_seq: AtomicU8,
    pending: Arc<Mutex<HashMap<u8, oneshot::Sender<Vec<u8>>>>>,
    cmd_lock: AsyncMutex<()>,
    state_tx: watch::Sender<HeadsetState>,
    state_rx: watch::Receiver<HeadsetState>,
}

impl RtkSession {
    fn uses_app_seq(family: DeviceFamily) -> bool {
        matches!(family, DeviceFamily::GameBuds | DeviceFamily::Nova3)
    }

    pub async fn connect(
        variant: &'static DeviceVariant,
        bt_name: String,
        bt_addr: u64,
    ) -> Result<Arc<Self>> {
        let family = variant.parsed_family();
        let initial = HeadsetState::new(
            family,
            bt_name,
            variant.display_name.clone(),
            bt_addr,
        );
        let (state_tx, state_rx) = watch::channel(initial);

        let (conn, rx) = tokio::task::spawn_blocking(move || {
            RfcommConnection::connect(bt_addr, UUID_SPP)
        })
        .await??;

        let session = Arc::new(Self {
            family,
            conn: Arc::new(conn),
            tx_seq: AtomicU8::new(1),
            app_seq: AtomicU8::new(0),
            pending: Arc::new(Mutex::new(HashMap::new())),
            cmd_lock: AsyncMutex::new(()),
            state_tx,
            state_rx,
        });

        session.update_state(|s| {
            s.connection_state = ConnectionState::Connecting;
            s.init_step_text = "Connecting via Realtek SPP...".into();
        });

        let rx_sess = session.clone();
        tokio::spawn(async move {
            rx_sess.rx_loop(rx).await;
        });

        session.initialize().await?;
        Ok(session)
    }

    fn next_tx_seq(&self) -> u8 {
        // Starts at 1, increments 1..=255, wraps back to 1 (never 0)
        loop {
            let cur = self.tx_seq.load(Ordering::Relaxed);
            let next = if cur == 255 { 1 } else { cur + 1 };
            if self
                .tx_seq
                .compare_exchange(cur, next, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return cur;
            }
        }
    }

    fn update_state<F: FnOnce(&mut HeadsetState)>(&self, f: F) {
        self.state_tx.send_modify(|s| {
            f(s);
            s.touch_updated();
        });
    }

    async fn rx_loop(&self, mut rx: mpsc::UnboundedReceiver<Vec<u8>>) {
        let mut parser = RtkFrameParser::new();
        while let Some(chunk) = rx.recv().await {
            for pkt in parser.push(&chunk) {
                trace!(
                    "RTK RX seq={} cmd=0x{:04X} params={:02X?}",
                    pkt.tx_seq,
                    pkt.cmd_id,
                    pkt.params
                );
                if pkt.cmd_id == RTK_CMD_ACK {
                    continue;
                }
                // Send transport ACK for incoming non-ACK frames (except 0x0301)
                if pkt.cmd_id != 0x0301 {
                    let ack = encode_rtk_ack(self.next_tx_seq(), pkt.cmd_id, 0);
                    let _ = self.conn.send(&ack);
                }

                if pkt.cmd_id == RTK_CMD_APP || pkt.cmd_id == RTK_CMD_SYNC {
                    let op_idx = if Self::uses_app_seq(self.family) { 1 } else { 0 };
                    if let Some(&opcode) = pkt.params.get(op_idx) {
                        self.handle_app_packet(opcode, &pkt.params);
                        if pkt.cmd_id == RTK_CMD_APP {
                            if let Some(waiter) = self.pending.lock().remove(&opcode) {
                                let _ = waiter.send(pkt.params);
                            }
                        }
                    }
                }
            }
        }
        warn!("RTK RFCOMM RX loop ended");
        self.update_state(|s| {
            s.connection_state = ConnectionState::Disconnected;
            s.is_initialized = false;
        });
    }

    async fn send_app_cmd(&self, opcode: u8, payload_after_opcode: &[u8]) -> Result<Vec<u8>> {
        let _guard = self.cmd_lock.lock().await;
        let delay_ms = if self.family == DeviceFamily::GameBuds {
            50
        } else {
            30
        };
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;

        let mut app_data = Vec::with_capacity(payload_after_opcode.len() + 2);
        if Self::uses_app_seq(self.family) {
            let seq = self.app_seq.fetch_add(1, Ordering::Relaxed);
            app_data.push(seq);
        }
        app_data.push(opcode);
        app_data.extend_from_slice(payload_after_opcode);

        let mut last_err = anyhow!("RTK opcode 0x{opcode:02X} failed");
        for attempt in 1..=3 {
            let frame = encode_rtk_frame(self.next_tx_seq(), RTK_CMD_APP, &app_data);
            let (tx, rx) = oneshot::channel();
            self.pending.lock().insert(opcode, tx);
            if let Err(e) = self.conn.send(&frame) {
                self.pending.lock().remove(&opcode);
                return Err(e);
            }
            match tokio::time::timeout(Duration::from_millis(1200), rx).await {
                Ok(Ok(params)) => return Ok(params),
                Ok(Err(_)) => {
                    last_err = anyhow!("RTK opcode 0x{opcode:02X} channel closed");
                    break;
                }
                Err(_) => {
                    self.pending.lock().remove(&opcode);
                    last_err = anyhow!("RTK opcode 0x{opcode:02X} timeout (attempt {attempt}/3)");
                }
            }
        }
        Err(last_err)
    }

    async fn initialize(&self) -> Result<()> {
        self.update_state(|s| {
            s.connection_state = ConnectionState::Connected;
            s.init_step_text = "Syncing headset status...".into();
        });

        match self.family {
            DeviceFamily::Nova5 => {
                let _ = self.send_app_cmd(0xA6, &[0]).await;
                let _ = self.send_app_cmd(0xA6, &[1]).await;
                let _ = self.send_app_cmd(0x20, &[]).await;
                let _ = self.send_app_cmd(0x22, &[]).await;
                let _ = self.send_app_cmd(0x11, &[]).await;
                let _ = self.send_app_cmd(0x10, &[]).await;
            }
            DeviceFamily::GameBuds => {
                let _ = self.send_app_cmd(0x11, &[]).await;
                let _ = self.send_app_cmd(0x10, &[]).await;
                let _ = self.send_app_cmd(0x12, &[]).await;
                let _ = self.send_app_cmd(0x18, &[0]).await;
                let _ = self.send_app_cmd(0x18, &[1]).await;
                let _ = self.send_app_cmd(0x20, &[]).await;
                let _ = self.send_app_cmd(0x22, &[]).await;
                let _ = self.send_app_cmd(0x24, &[]).await;
                let _ = self.send_app_cmd(0xC0, &[]).await;
                let _ = self.send_app_cmd(0xC4, &[]).await;
                let _ = self.send_app_cmd(0xC8, &[]).await;
            }
            DeviceFamily::Nova3 => {
                let _ = self.send_app_cmd(0x11, &[]).await;
                let _ = self.send_app_cmd(0xA6, &[0]).await;
                let _ = self.send_app_cmd(0xA6, &[1]).await;
                let _ = self.send_app_cmd(0x20, &[]).await;
                let _ = self.send_app_cmd(0x22, &[]).await;
                let _ = self.send_app_cmd(0x52, &[]).await;
                let _ = self.send_app_cmd(0xAD, &[]).await;
            }
            _ => {}
        }

        self.update_state(|s| {
            s.is_initialized = true;
            s.init_step_text.clear();
        });
        Ok(())
    }

    fn handle_app_packet(&self, opcode: u8, p: &[u8]) {
        // Value offset: 1 for Nova5, 2 for GameBuds / Nova3
        let off = if Self::uses_app_seq(self.family) { 2 } else { 1 };
        let val = |i: usize| p.get(off + i).copied();

        match (self.family, opcode) {
            // --- Nova 5 ---
            (DeviceFamily::Nova5, 0x10) => {
                if p.len() >= 25 {
                    let h = parse_fw_block(&p[1..13]);
                    let d = parse_fw_block(&p[13..25]);
                    self.update_state(|s| {
                        if !h.is_empty() {
                            s.firmware_versions.insert("HEADSET".into(), h);
                        }
                        if !d.is_empty() {
                            s.firmware_versions.insert("DONGLE".into(), d);
                        }
                    });
                }
            }
            (DeviceFamily::Nova5, 0x11) => {
                if p.len() >= 37 {
                    let h = parse_fw_block(&p[1..13]);
                    let d = parse_fw_block(&p[13..25]);
                    self.update_state(|s| {
                        if !h.is_empty() {
                            s.firmware_versions.insert("HEADSET".into(), h);
                        }
                        if !d.is_empty() {
                            s.firmware_versions.insert("DONGLE".into(), d);
                        }
                        s.extended_range_mode = p[25] == 0;
                        s.inactivity_timer_minutes = p[26] as i32;
                        s.mute_led_brightness = p[27] as i32;
                        s.spin_color = if p[28] == 1 { "WHITE" } else { "BLACK" }.into();
                        s.eq_sync = p[29] != 0;
                        s.status_24ghz = p[30];
                        if p[32] <= 100 {
                            s.battery_level = Some(p[32]);
                        }
                        s.charging_status = ChargingStatus::from_rtk_byte(p[33]);
                        s.chatmix_game = Some(p[34]);
                        s.chatmix_chat = Some(p[35]);
                        s.audio_mode = if p[36] == 1 {
                            RadioMode::Bluetooth
                        } else {
                            RadioMode::TwoFourGhz
                        };
                        if p.len() >= 57 {
                            s.serial_number = String::from_utf8_lossy(&p[38..57])
                                .trim_matches('\0')
                                .to_string();
                        }
                    });
                }
            }
            (DeviceFamily::Nova5, 0x20) => {
                if p.len() >= 64 {
                    let eq = decode_rtk_eq_blob(DeviceFamily::Nova5, &p[1..61]);
                    self.update_state(|s| {
                        s.eq_24ghz.filters = eq;
                        s.mic_volume = p[61] as i32;
                        s.sidetone_level = p[62] as i32;
                        s.volume_limiter = p[63] != 0;
                    });
                }
            }
            (DeviceFamily::Nova5, 0x22) => {
                if p.len() >= 61 {
                    let eq = decode_rtk_eq_blob(DeviceFamily::Nova5, &p[1..61]);
                    self.update_state(|s| s.eq_bt.filters = eq);
                }
            }

            // --- Nova 3 ---
            (DeviceFamily::Nova3, 0x11) => {
                if p.len() >= 38 {
                    let h = parse_fw_block(&p[2..14]);
                    let d = parse_fw_block(&p[14..26]);
                    self.update_state(|s| {
                        if !h.is_empty() {
                            s.firmware_versions.insert("HEADSET".into(), h);
                        }
                        if !d.is_empty() {
                            s.firmware_versions.insert("DONGLE".into(), d);
                        }
                        s.extended_range_mode = p[26] == 0;
                        s.inactivity_timer_minutes = p[27] as i32;
                        s.spin_color = match p[29] {
                            1 => "WHITE",
                            2 => "AQUA",
                            3 => "LAVENDER",
                            4 => "FORTNITE",
                            _ => "BLACK",
                        }
                        .into();
                        s.eq_sync = p[30] != 0;
                        s.status_24ghz = p[31];
                        if p[33] <= 100 {
                            s.battery_level = Some(p[33]);
                        }
                        s.charging_status = ChargingStatus::from_rtk_byte(p[34]);
                        s.audio_mode = if p[37] == 1 {
                            RadioMode::Bluetooth
                        } else {
                            RadioMode::TwoFourGhz
                        };
                        if p.len() > 38 {
                            s.ble_advertising_enabled = p[38] != 0;
                        }
                        if p.len() >= 58 {
                            s.serial_number = String::from_utf8_lossy(&p[39..58])
                                .trim_matches('\0')
                                .to_string();
                        }
                        if p.len() >= 77 {
                            s.dongle_serial_number = String::from_utf8_lossy(&p[58..77])
                                .trim_matches('\0')
                                .to_string();
                        }
                        if p.len() > 77 {
                            s.model_id = p[77];
                        }
                        if p.len() > 79 {
                            s.mic_jack_connected = p[79] != 0;
                        }
                        if p.len() > 80 {
                            s.le_audio_connected = p[80] != 0;
                        }
                        if p.len() > 81 {
                            s.mic_muted = p[81] != 0;
                        }
                    });
                }
            }
            (DeviceFamily::Nova3, 0x20) => {
                if p.len() >= 65 {
                    let eq = decode_rtk_eq_blob(DeviceFamily::Nova3, &p[2..62]);
                    self.update_state(|s| {
                        s.eq_24ghz.filters = eq;
                        s.mic_volume = p[62] as i32;
                        s.sidetone_level = p[63] as i32;
                        s.volume_limiter = p[64] != 0;
                    });
                }
            }
            (DeviceFamily::Nova3, 0x22) => {
                if p.len() >= 62 {
                    let eq = decode_rtk_eq_blob(DeviceFamily::Nova3, &p[2..62]);
                    self.update_state(|s| s.eq_bt.filters = eq);
                }
            }
            (DeviceFamily::Nova3, 0x52) => {
                self.update_state(|s| {
                    if let Some(j) = val(0) {
                        s.mic_jack_connected = j != 0;
                    }
                    if let Some(m) = val(1) {
                        s.mic_muted = m != 0;
                    }
                });
            }
            (DeviceFamily::Nova3, 0x53) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.le_audio_connected = v != 0);
                }
            }
            (DeviceFamily::Nova3, 0xAD) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.ble_advertising_enabled = v != 0);
                }
            }

            // --- GameBuds ---
            (DeviceFamily::GameBuds, 0x10) => {
                self.update_state(|s| {
                    if p.len() >= 14 {
                        let v = parse_fw_block(&p[2..14]);
                        if !v.is_empty() {
                            s.firmware_versions.insert("DONGLE".into(), v);
                        }
                    }
                    if p.len() >= 26 {
                        let v = parse_fw_block(&p[14..26]);
                        if !v.is_empty() {
                            s.firmware_versions.insert("LEFT_BUD".into(), v);
                        }
                    }
                    if p.len() >= 38 {
                        let v = parse_fw_block(&p[26..38]);
                        if !v.is_empty() {
                            s.firmware_versions.insert("RIGHT_BUD".into(), v);
                        }
                    }
                    if p.len() >= 50 {
                        let v = parse_fw_block(&p[38..50]);
                        if !v.is_empty() {
                            s.firmware_versions.insert("CASE".into(), v);
                        }
                    }
                });
            }
            (DeviceFamily::GameBuds, 0x12) => {
                if p.len() > 2 {
                    let serial = String::from_utf8_lossy(&p[2..])
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !serial.is_empty() {
                        self.update_state(|s| s.serial_number = serial);
                    }
                }
            }
            (DeviceFamily::GameBuds, 0x22) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.bt_volume = v as i32);
                }
            }
            (DeviceFamily::GameBuds, 0x24) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.vol_24ghz = v as i32);
                }
            }
            (DeviceFamily::GameBuds, 0xB7) => {
                // GameBuds battery sync: left, right, case
                self.update_state(|s| {
                    if let Some(l) = val(0) {
                        if l <= 100 {
                            s.left_bud_battery = Some(l);
                            s.battery_level = Some(l);
                        }
                    }
                    if let Some(r) = val(1) {
                        if r <= 100 {
                            s.right_bud_battery = Some(r);
                        }
                    }
                    if let Some(c) = val(2) {
                        if c <= 100 {
                            s.case_battery = Some(c);
                        }
                    }
                });
            }
            (DeviceFamily::GameBuds, 0xBD) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.noise_control_mode = NoiseControlMode::from_byte(v));
                }
            }
            (DeviceFamily::GameBuds, 0xB8) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.anc_level = (v as i32).clamp(1, 3));
                }
            }
            (DeviceFamily::GameBuds, 0xB9) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.transparency_level = (v as i32).clamp(1, 3));
                }
            }
            (DeviceFamily::GameBuds, 0xC0) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.inactivity_timer_minutes = v as i32);
                }
            }
            (DeviceFamily::GameBuds, 0xC4 | 0xC6) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| {
                        s.wear_sense = if v != 0 {
                            WearSenseMode::AutoPause
                        } else {
                            WearSenseMode::ContinuePlaying
                        };
                    });
                }
            }
            (DeviceFamily::GameBuds, 0xC8) => {
                if p.len() >= off + 8 {
                    let slice = &p[off..];
                    self.update_state(|s| {
                        s.button_mappings = GameBudsButtonMappings {
                            left_single: slice[0],
                            left_double: slice[1],
                            left_triple: slice[2],
                            left_hold: slice[3],
                            right_single: slice[4],
                            right_double: slice[5],
                            right_triple: slice[6],
                            right_hold: slice[7],
                            raw: slice.to_vec(),
                        };
                    });
                }
            }

            // --- Shared RTK opcodes ---
            (_, 0xA6 | 0x18) => {
                // EQ preset name: [radioIdx, presetClass, name UTF-8...]
                if p.len() > off + 2 {
                    let radio_idx = p[off];
                    let is_custom = p[off + 1] != 0;
                    let name_raw = &p[off + 2..];
                    let nul = name_raw
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(name_raw.len());
                    let name = String::from_utf8_lossy(&name_raw[..nul]).trim().to_string();
                    if !name.is_empty() {
                        self.update_state(|s| {
                            let slot = if radio_idx == 1 {
                                &mut s.eq_bt
                            } else {
                                &mut s.eq_24ghz
                            };
                            slot.name = name;
                            slot.is_custom = is_custom;
                            slot.is_valid = true;
                        });
                    }
                }
            }
            (_, 0x26) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.volume_limiter = v != 0);
                }
            }
            (_, 0x36) if self.family != DeviceFamily::GameBuds => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.extended_range_mode = v == 0);
                }
            }
            (_, 0x38) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.mic_volume = v as i32);
                }
            }
            (_, 0x4A) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.sidetone_level = v as i32);
                }
            }
            (_, 0xA4) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.inactivity_timer_minutes = v as i32);
                }
            }
            (_, 0xA8) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.eq_sync = v != 0);
                }
            }
            (_, 0xAB) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| {
                        s.audio_mode = if v == 1 {
                            RadioMode::Bluetooth
                        } else {
                            RadioMode::TwoFourGhz
                        };
                    });
                }
            }
            (_, 0xAF) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.mute_led_brightness = v as i32);
                }
            }
            (_, 0xB7) => {
                if let Some(v) = val(0) {
                    if v <= 100 {
                        self.update_state(|s| s.battery_level = Some(v));
                    }
                }
            }
            (_, 0xB9) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.status_24ghz = v);
                }
            }
            (_, 0xBB) => {
                if let Some(v) = val(0) {
                    self.update_state(|s| s.charging_status = ChargingStatus::from_rtk_byte(v));
                }
            }
            _ => {
                debug!(
                    "Unhandled RTK packet family={:?} opcode=0x{:02X} len={}",
                    self.family,
                    opcode,
                    p.len()
                );
            }
        }
    }
}

#[async_trait]
impl DeviceSession for RtkSession {
    fn state_receiver(&self) -> watch::Receiver<HeadsetState> {
        self.state_rx.clone()
    }

    fn current_state(&self) -> HeadsetState {
        self.state_rx.borrow().clone()
    }

    async fn execute(&self, action: DeviceAction) -> Result<()> {
        match action {
            DeviceAction::SetAudioMode(mode) => {
                let _ = self.send_app_cmd(0xAA, &[mode as u8]).await?;
                self.update_state(|s| s.audio_mode = mode);
            }
            DeviceAction::SetEqPreset { peripheral, preset } => {
                let radio = match peripheral {
                    EqPeripheral::SpeakerBt => RadioMode::Bluetooth,
                    _ => RadioMode::TwoFourGhz,
                };
                let eq = preset
                    .parse_parametric()
                    .map(|d| d.data.parametric_eq)
                    .unwrap_or_else(ParametricEq::flat_default);
                let blob = encode_rtk_eq_blob(self.family, radio, &eq);
                let _ = self.send_app_cmd(blob[0], &blob[1..]).await?;

                // Write EQ preset name (Nova 5 / Nova 3 use opcode 0xA5, 64-byte packet)
                if matches!(self.family, DeviceFamily::Nova5 | DeviceFamily::Nova3) {
                    let mut name_payload = [0u8; 63];
                    name_payload[0] = radio as u8;
                    name_payload[1] = if preset.is_custom { 1 } else { 0 };
                    let bytes = preset.name.as_bytes();
                    let n = bytes.len().min(61);
                    name_payload[2..2 + n].copy_from_slice(&bytes[..n]);
                    let _ = self.send_app_cmd(0xA5, &name_payload).await;
                }
                let _ = self.send_app_cmd(0x09, &[]).await; // SAVE_PROFILE

                self.update_state(|s| {
                    let slot = match radio {
                        RadioMode::Bluetooth => &mut s.eq_bt,
                        RadioMode::TwoFourGhz => &mut s.eq_24ghz,
                    };
                    slot.name = preset.name.clone();
                    slot.is_custom = preset.is_custom;
                    slot.is_valid = true;
                    slot.filters = Some(eq);
                });
            }
            DeviceAction::SetEqSync(en) => {
                let _ = self.send_app_cmd(0xA7, &[if en { 1 } else { 0 }]).await?;
                self.update_state(|s| s.eq_sync = en);
            }
            DeviceAction::SetMicVolume(v) => {
                let clamped = match self.family {
                    DeviceFamily::GameBuds => v.clamp(1, 10),
                    _ => v.clamp(0, 15),
                };
                let _ = self.send_app_cmd(0x37, &[clamped as u8]).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.mic_volume = clamped);
            }
            DeviceAction::SetSidetone(v) => {
                let wire_val = match self.family {
                    DeviceFamily::GameBuds => match v.clamp(0, 3) {
                        0 => 0,
                        1 => 3,
                        2 => 6,
                        _ => 10,
                    },
                    _ => v.clamp(0, 10) as u8,
                };
                let _ = self.send_app_cmd(0x39, &[wire_val]).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.sidetone_level = v);
            }
            DeviceAction::SetMicMute(muted) if self.family == DeviceFamily::GameBuds => {
                let _ = self.send_app_cmd(0xBB, &[if muted { 1 } else { 0 }]).await?;
                self.update_state(|s| s.mic_muted = muted);
            }
            DeviceAction::SetMuteLedBrightness(v) if self.family == DeviceFamily::Nova5 => {
                let c = v.clamp(0, 3);
                let _ = self.send_app_cmd(0xAE, &[c as u8]).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.mute_led_brightness = c);
            }
            DeviceAction::SetVolumeLimiter(en) => {
                let _ = self.send_app_cmd(0x27, &[if en { 1 } else { 0 }]).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.volume_limiter = en);
            }
            DeviceAction::SetExtendedRangeMode(en)
                if matches!(self.family, DeviceFamily::Nova5 | DeviceFamily::Nova3) =>
            {
                // Extended range: save profile first, then rate=0 (extended) / 1 (normal)
                let _ = self.send_app_cmd(0x09, &[]).await;
                let rate: u8 = if en { 0 } else { 1 };
                let _ = self.send_app_cmd(0x35, &[rate]).await?;
                self.update_state(|s| s.extended_range_mode = en);
            }
            DeviceAction::SetBtVolume(v) if self.family == DeviceFamily::GameBuds => {
                let c = v.clamp(0, 15);
                let _ = self.send_app_cmd(0x23, &[c as u8]).await?;
                self.update_state(|s| s.bt_volume = c);
            }
            DeviceAction::Set24GhzVolume(v) if self.family == DeviceFamily::GameBuds => {
                let c = v.clamp(0, 15);
                let _ = self.send_app_cmd(0x25, &[c as u8]).await?;
                self.update_state(|s| s.vol_24ghz = c);
            }
            DeviceAction::SetNoiseControlMode(mode) if self.family == DeviceFamily::GameBuds => {
                let _ = self.send_app_cmd(0xBD, &[mode as u8]).await?;
                self.update_state(|s| s.noise_control_mode = mode);
            }
            DeviceAction::SetAncLevel(lvl) if self.family == DeviceFamily::GameBuds => {
                let c = lvl.clamp(1, 3);
                let _ = self.send_app_cmd(0xB8, &[c as u8]).await?;
                self.update_state(|s| s.anc_level = c);
            }
            DeviceAction::SetTransparencyLevel(lvl) if self.family == DeviceFamily::GameBuds => {
                let c = lvl.clamp(1, 3);
                let _ = self.send_app_cmd(0xB9, &[c as u8]).await?;
                self.update_state(|s| s.transparency_level = c);
            }
            DeviceAction::SetInactivityTimer(minutes) => {
                let op = if self.family == DeviceFamily::GameBuds {
                    0xC1
                } else {
                    0xA3
                };
                let _ = self.send_app_cmd(op, &[minutes.clamp(0, 255) as u8]).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.inactivity_timer_minutes = minutes);
            }
            DeviceAction::SetWearSense(mode) if self.family == DeviceFamily::GameBuds => {
                let _ = self.send_app_cmd(0xC5, &[mode as u8]).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.wear_sense = mode);
            }
            DeviceAction::SetButtonMappings(m) if self.family == DeviceFamily::GameBuds => {
                let payload = [
                    m.left_single,
                    m.left_double,
                    m.left_triple,
                    m.left_hold,
                    m.right_single,
                    m.right_double,
                    m.right_triple,
                    m.right_hold,
                ];
                let _ = self.send_app_cmd(0xC9, &payload).await?;
                let _ = self.send_app_cmd(0x09, &[]).await;
                self.update_state(|s| s.button_mappings = m);
            }
            DeviceAction::SetOnboardEffects(en) if self.family == DeviceFamily::GameBuds => {
                let _ = self.send_app_cmd(0x3B, &[if en { 1 } else { 0 }]).await?;
                self.update_state(|s| s.onboard_effects = en);
            }
            DeviceAction::SetBleAdvertising(en) if self.family == DeviceFamily::Nova3 => {
                let _ = self.send_app_cmd(0xAC, &[if en { 1 } else { 0 }]).await?;
                self.update_state(|s| s.ble_advertising_enabled = en);
            }
            DeviceAction::SaveProfile => {
                let _ = self.send_app_cmd(0x09, &[]).await?;
                self.update_state(|s| s.pending_changes = false);
            }
            DeviceAction::FactoryReset => {
                let _ = self.send_app_cmd(0xFD, &[]).await?;
            }
            DeviceAction::RefreshState => {
                let _ = self.send_app_cmd(0x11, &[]).await;
                let _ = self.send_app_cmd(0x20, &[]).await;
            }
            _ => {
                debug!("Ignoring unsupported action on RTK {:?}: {:?}", self.family, action);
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
    fn encodes_rtk_frames_matching_spec() {
        // Nova 5 GET Firmware: AA 01 03 00 00 30 10
        assert_eq!(
            encode_rtk_frame(1, RTK_CMD_APP, &[0x10]),
            vec![0xAA, 0x01, 0x03, 0x00, 0x00, 0x30, 0x10]
        );
        // GameBuds / Nova 3 GET Firmware (appSeq 0): AA 01 04 00 00 30 00 10
        assert_eq!(
            encode_rtk_frame(1, RTK_CMD_APP, &[0x00, 0x10]),
            vec![0xAA, 0x01, 0x04, 0x00, 0x00, 0x30, 0x00, 0x10]
        );
    }

    #[test]
    fn encodes_rtk_eq_blobs_per_family() {
        let eq = ParametricEq::flat_default();
        let n5_bt = encode_rtk_eq_blob(DeviceFamily::Nova5, RadioMode::Bluetooth, &eq);
        assert_eq!(n5_bt.len(), 61);
        assert_eq!(n5_bt[0], 0x34);
        assert_eq!(n5_bt[4], 20); // 0 dB -> (0+10)*2 = 20

        let gb_bt = encode_rtk_eq_blob(DeviceFamily::GameBuds, RadioMode::Bluetooth, &eq);
        assert_eq!(gb_bt.len(), 61);
        assert_eq!(gb_bt[0], 0x36); // GameBuds BT opcode is 0x36!
        assert_eq!(gb_bt[4], 0); // 0 dB -> 0
    }
}
