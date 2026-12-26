use crate::models::device::DeviceFamily;
use crate::models::eq::ParametricEq;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
}

impl Default for ConnectionState {
    fn default() -> Self {
        Self::Disconnected
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RadioMode {
    TwoFourGhz = 0,
    Bluetooth = 1,
}

impl Default for RadioMode {
    fn default() -> Self {
        Self::TwoFourGhz
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChargingStatus {
    Unknown = 0,
    Charging = 1,
    NotCharging = 2,
    Discharging = 3,
}

impl Default for ChargingStatus {
    fn default() -> Self {
        Self::Unknown
    }
}

impl ChargingStatus {
    pub fn from_nova7_byte(b: u8) -> Self {
        match b {
            1 => Self::Charging,
            2 => Self::NotCharging,
            3 => Self::Discharging,
            _ => Self::Unknown,
        }
    }

    pub fn from_rtk_byte(b: u8) -> Self {
        match b {
            1 => Self::Charging,
            0 => Self::Discharging,
            2 => Self::NotCharging,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoiseControlMode {
    Off = 0,
    Transparency = 1,
    Anc = 2,
}

impl Default for NoiseControlMode {
    fn default() -> Self {
        Self::Off
    }
}

impl NoiseControlMode {
    pub fn from_byte(b: u8) -> Self {
        match b {
            1 => Self::Transparency,
            2 => Self::Anc,
            _ => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BluetoothCallBehavior {
    DoNothing = 0,
    AttenuateOtherAudio = 1,
    MuteOtherAudio = 2,
}

impl Default for BluetoothCallBehavior {
    fn default() -> Self {
        Self::DoNothing
    }
}

impl BluetoothCallBehavior {
    pub fn from_byte(b: u8) -> Self {
        match b {
            1 => Self::AttenuateOtherAudio,
            2 => Self::MuteOtherAudio,
            _ => Self::DoNothing,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WearSenseMode {
    ContinuePlaying = 0,
    AutoPause = 1,
}

impl Default for WearSenseMode {
    fn default() -> Self {
        Self::AutoPause
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameBudsButtonAction {
    Unbound = 0,
    NoiseControl = 73,
    VoiceAssistant = 81,
    RejectEndCall = 82,
    QuickSwitch = 83,
    NextTrack = 181,     // -75
    PreviousTrack = 182, // -74
    PlayPause = 205,     // -51
    MuteUnmute = 226,    // -30
    VolumeUp = 233,      // -23
    VolumeDown = 234,    // -22
}

impl GameBudsButtonAction {
    pub fn from_u8(v: u8) -> Self {
        match v {
            73 => Self::NoiseControl,
            81 => Self::VoiceAssistant,
            82 => Self::RejectEndCall,
            83 => Self::QuickSwitch,
            181 => Self::NextTrack,
            182 => Self::PreviousTrack,
            205 => Self::PlayPause,
            226 => Self::MuteUnmute,
            233 => Self::VolumeUp,
            234 => Self::VolumeDown,
            _ => Self::Unbound,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unbound => "Unbound",
            Self::NoiseControl => "Noise Control",
            Self::VoiceAssistant => "Voice Assistant",
            Self::RejectEndCall => "Reject / End Call",
            Self::QuickSwitch => "Quick Switch",
            Self::NextTrack => "Next Track",
            Self::PreviousTrack => "Previous Track",
            Self::PlayPause => "Play / Pause",
            Self::MuteUnmute => "Mute / Unmute",
            Self::VolumeUp => "Volume Up",
            Self::VolumeDown => "Volume Down",
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::Unbound,
        Self::NoiseControl,
        Self::PlayPause,
        Self::NextTrack,
        Self::PreviousTrack,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::MuteUnmute,
        Self::QuickSwitch,
        Self::VoiceAssistant,
        Self::RejectEndCall,
    ];
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameBudsButtonMappings {
    pub left_single: u8,
    pub left_double: u8,
    pub left_triple: u8,
    pub left_hold: u8,
    pub right_single: u8,
    pub right_double: u8,
    pub right_triple: u8,
    pub right_hold: u8,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EqSlotState {
    pub name: String,
    pub is_custom: bool,
    pub is_valid: bool,
    pub is_applying: bool,
    pub filters: Option<ParametricEq>,
}

/// Complete reactive state of the currently connected SteelSeries device across all 6 families.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadsetState {
    pub family: DeviceFamily,
    pub bluetooth_name: String,
    pub display_name: String,
    pub bluetooth_address: u64,
    pub connection_state: ConnectionState,
    pub is_initialized: bool,
    pub init_step_text: String,
    pub pending_changes: bool,
    pub is_saving: bool,
    pub last_updated_epoch_ms: Option<i64>,

    // Identity & appearance
    pub serial_number: String,
    pub dongle_serial_number: String,
    pub spin_color: String,
    pub model_id: u8,
    pub platform: String,
    pub firmware_versions: BTreeMap<String, String>,

    // Battery & connection
    pub battery_level: Option<u8>,
    pub charging_status: ChargingStatus,
    pub status_24ghz: u8, // 0=disconnected, 1=connected/idle, 2=connected/active
    pub left_bud_battery: Option<u8>,
    pub right_bud_battery: Option<u8>,
    pub case_battery: Option<u8>,
    pub hub_battery: Option<u8>,

    // Audio & EQ
    pub audio_mode: RadioMode,
    pub eq_sync: bool,
    pub eq_24ghz: EqSlotState,
    pub eq_bt: EqSlotState,
    pub eq_mic: EqSlotState,
    pub volume_limiter: bool,
    pub extended_range_mode: bool,
    pub bt_volume: i32,
    pub vol_24ghz: i32,
    pub chatmix_game: Option<u8>,
    pub chatmix_chat: Option<u8>,
    pub onboard_effects: bool,

    // Microphone
    pub mic_volume: i32,
    pub sidetone_level: i32,
    pub on_ear_sidetone_level: i32,
    pub mic_muted: bool,
    pub mic_jack_connected: bool,
    pub mute_led_brightness: i32,
    pub mic_nr_boom_enabled: bool,
    pub mic_nr_boom_level: i32,
    pub mic_nr_on_ear_enabled: bool,
    pub mic_nr_on_ear_level: i32,

    // Noise control (GameBuds / Elite / Omni)
    pub noise_control_mode: NoiseControlMode,
    pub anc_level: i32,
    pub transparency_level: i32,

    // Power & Bluetooth options
    pub inactivity_timer_minutes: i32,
    pub bt_power_on_default: bool,
    pub bt_call_behavior: BluetoothCallBehavior,
    pub ble_advertising_enabled: bool,
    pub le_audio_connected: bool,

    // GameBuds specific
    pub wear_sense: WearSenseMode,
    pub button_mappings: GameBudsButtonMappings,
}

impl HeadsetState {
    pub fn new(family: DeviceFamily, bt_name: String, display_name: String, bt_addr: u64) -> Self {
        Self {
            family,
            bluetooth_name: bt_name,
            display_name,
            bluetooth_address: bt_addr,
            connection_state: ConnectionState::Disconnected,
            is_initialized: false,
            init_step_text: String::new(),
            pending_changes: false,
            is_saving: false,
            last_updated_epoch_ms: None,
            serial_number: String::new(),
            dongle_serial_number: String::new(),
            spin_color: "BLACK".into(),
            model_id: 0,
            platform: "PC".into(),
            firmware_versions: BTreeMap::new(),
            battery_level: None,
            charging_status: ChargingStatus::Unknown,
            status_24ghz: 0,
            left_bud_battery: None,
            right_bud_battery: None,
            case_battery: None,
            hub_battery: None,
            audio_mode: RadioMode::Bluetooth,
            eq_sync: false,
            eq_24ghz: EqSlotState {
                name: "Flat".into(),
                ..Default::default()
            },
            eq_bt: EqSlotState {
                name: "Flat".into(),
                ..Default::default()
            },
            eq_mic: EqSlotState {
                name: "Flat".into(),
                ..Default::default()
            },
            volume_limiter: false,
            extended_range_mode: false,
            bt_volume: 10,
            vol_24ghz: 10,
            chatmix_game: None,
            chatmix_chat: None,
            onboard_effects: false,
            mic_volume: 5,
            sidetone_level: 0,
            on_ear_sidetone_level: 0,
            mic_muted: false,
            mic_jack_connected: true,
            mute_led_brightness: 1,
            mic_nr_boom_enabled: false,
            mic_nr_boom_level: 0,
            mic_nr_on_ear_enabled: false,
            mic_nr_on_ear_level: 0,
            noise_control_mode: NoiseControlMode::Off,
            anc_level: 2,
            transparency_level: 2,
            inactivity_timer_minutes: 30,
            bt_power_on_default: false,
            bt_call_behavior: BluetoothCallBehavior::DoNothing,
            ble_advertising_enabled: true,
            le_audio_connected: false,
            wear_sense: WearSenseMode::AutoPause,
            button_mappings: GameBudsButtonMappings::default(),
        }
    }

    pub fn touch_updated(&mut self) {
        self.last_updated_epoch_ms = Some(chrono::Utc::now().timestamp_millis());
    }
}
