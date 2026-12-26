use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceFamily {
    Nova5,
    GameBuds,
    Nova3,
    Nova7,
    NovaElite,
    NovaProOmni,
}

impl DeviceFamily {
    pub fn from_str_name(s: &str) -> Option<Self> {
        match s {
            "Nova5" => Some(Self::Nova5),
            "GameBuds" => Some(Self::GameBuds),
            "Nova3" => Some(Self::Nova3),
            "Nova7" => Some(Self::Nova7),
            "NovaElite" => Some(Self::NovaElite),
            "NovaProOmni" => Some(Self::NovaProOmni),
            _ => None,
        }
    }

    pub fn protocol_stack(self) -> ProtocolStack {
        match self {
            Self::Nova5 | Self::GameBuds | Self::Nova3 => ProtocolStack::RtkBbpro,
            Self::Nova7 => ProtocolStack::GaiaV1V2,
            Self::NovaElite | Self::NovaProOmni => ProtocolStack::Airoha,
        }
    }

    pub fn uses_ble_transport(self) -> bool {
        matches!(self, Self::NovaElite | Self::NovaProOmni)
    }

    pub fn family_label(self) -> &'static str {
        match self {
            Self::Nova5 => "Arctis Nova 5",
            Self::GameBuds => "Arctis GameBuds",
            Self::Nova3 => "Arctis Nova 3",
            Self::Nova7 => "Arctis Nova 7",
            Self::NovaElite => "Arctis Nova Elite",
            Self::NovaProOmni => "Arctis Nova Pro Omni",
        }
    }

    pub fn pairing_image_stem(self) -> &'static str {
        match self {
            Self::Nova5 => "nova_5_pairing",
            Self::GameBuds => "gamebuds_device_black_pc",
            Self::Nova3 => "nova_3_device_black_pc",
            Self::Nova7 => "nova_7_pairing",
            Self::NovaElite => "nova_elite_pairing",
            Self::NovaProOmni => "nova_pro_omni_selection",
        }
    }

    pub fn default_image_stem(self) -> &'static str {
        match self {
            Self::Nova5 => "nova_5_device_black_pc",
            Self::GameBuds => "gamebuds_device_black_pc",
            Self::Nova3 => "nova_3_device_black_pc",
            Self::Nova7 => "nova_7_device_black",
            Self::NovaElite => "nova_elite_device_black",
            Self::NovaProOmni => "nova_pro_omni_black",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProtocolStack {
    RtkBbpro,
    GaiaV1V2,
    Airoha,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SliderLimit {
    #[serde(default)]
    pub min: i32,
    #[serde(default)]
    pub max: i32,
    #[serde(default = "default_step")]
    pub step: i32,
}

fn default_step() -> i32 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceLimits {
    pub mic_volume: Option<SliderLimit>,
    pub sidetone: Option<SliderLimit>,
    pub mute_brightness: Option<SliderLimit>,
    pub master_volume: Option<SliderLimit>,
    pub anc_level: Option<SliderLimit>,
    pub transparency_level: Option<SliderLimit>,
    pub boom_sidetone: Option<SliderLimit>,
    pub on_ear_sidetone: Option<SliderLimit>,
    pub mic_noise_reduction: Option<SliderLimit>,
    #[serde(default)]
    pub inactivity_timer_minutes: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceVariant {
    pub family: String,
    pub id: Option<String>,
    pub bluetooth_name: String,
    pub display_name: String,
    pub friendly_name_key: Option<String>,
    pub engine_product_id: Option<i64>,
    pub engine_name: Option<String>,
    pub variant_group: Option<String>,
    #[serde(default)]
    pub additional_classic_match_names: Vec<String>,
    #[serde(default)]
    pub image_resources: Vec<String>,
    #[serde(default)]
    pub ble_advertised_service_uuids: Vec<String>,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub capabilities: serde_json::Value,
    #[serde(default)]
    pub limits: DeviceLimits,
}

impl DeviceVariant {
    pub fn parsed_family(&self) -> DeviceFamily {
        DeviceFamily::from_str_name(&self.family).unwrap_or(DeviceFamily::Nova7)
    }

    pub fn cap_bool(&self, key: &str) -> bool {
        self.capabilities
            .get(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub fn matches_bt_name(&self, name: &str) -> bool {
        let trimmed = name.trim();
        if self.bluetooth_name.eq_ignore_ascii_case(trimmed)
            || self.display_name.eq_ignore_ascii_case(trimmed)
        {
            return true;
        }
        self.additional_classic_match_names
            .iter()
            .any(|n| n.eq_ignore_ascii_case(trimmed))
    }

    pub fn matches_ble_uuid(&self, uuid: &str) -> bool {
        self.ble_advertised_service_uuids
            .iter()
            .any(|u| u.eq_ignore_ascii_case(uuid))
    }

    pub fn default_image(&self) -> &str {
        self.image_resources
            .first()
            .map(|s| s.as_str())
            .unwrap_or_else(|| self.parsed_family().default_image_stem())
    }
}

#[derive(Debug, Deserialize)]
struct DevicesRegistryFile {
    variants: Vec<DeviceVariant>,
}

static REGISTRY: OnceLock<Vec<DeviceVariant>> = OnceLock::new();

pub fn all_device_variants() -> &'static [DeviceVariant] {
    REGISTRY.get_or_init(|| {
        let raw = include_str!("../../assets/data/devices.json");
        let parsed: DevicesRegistryFile =
            serde_json::from_str(raw).expect("valid embedded devices.json");
        parsed.variants
    })
}

pub fn match_device_by_name(bt_name: &str) -> Option<&'static DeviceVariant> {
    let trimmed = bt_name.trim();
    // Exact match first
    if let Some(v) = all_device_variants()
        .iter()
        .find(|v| v.bluetooth_name.eq_ignore_ascii_case(trimmed))
    {
        return Some(v);
    }
    // Display or alias match
    if let Some(v) = all_device_variants()
        .iter()
        .find(|v| v.matches_bt_name(trimmed))
    {
        return Some(v);
    }
    // Fallback strip "Hands-Free" / "Avrcp" suffixes if passed from OS enumeration
    let cleaned = trimmed
        .trim_end_matches(" Hands-Free AG")
        .trim_end_matches(" Hands-Free")
        .trim_end_matches(" Avrcp Transport")
        .trim_end_matches(" Stereo")
        .trim();
    all_device_variants()
        .iter()
        .find(|v| v.matches_bt_name(cleaned))
}

pub fn match_device_by_ble_uuid(uuid: &str) -> Option<&'static DeviceVariant> {
    all_device_variants()
        .iter()
        .find(|v| v.matches_ble_uuid(uuid))
}

pub fn all_ble_discovery_uuids() -> Vec<String> {
    let mut seen = HashMap::new();
    let mut out = Vec::new();
    for v in all_device_variants() {
        for u in &v.ble_advertised_service_uuids {
            let lower = u.to_ascii_lowercase();
            if seen.insert(lower.clone(), ()).is_none() {
                out.push(lower);
            }
        }
    }
    out
}

/// Resolve best image stem for a device given its family, color string, and variant name.
pub fn resolve_device_image_stem(
    family: DeviceFamily,
    bt_name: &str,
    color: Option<&str>,
    platform: Option<&str>,
) -> String {
    let col = color.unwrap_or("BLACK").to_ascii_uppercase();
    let plat = platform.unwrap_or("PC").to_ascii_uppercase();
    match family {
        DeviceFamily::Nova7 => match col.as_str() {
            "WHITE" => "nova_7_device_white".into(),
            "MAGENTA" => "nova_7_device_magenta".into(),
            _ => {
                if bt_name.to_ascii_lowercase().contains("white") {
                    "nova_7_device_white".into()
                } else {
                    "nova_7_device_black".into()
                }
            }
        },
        DeviceFamily::Nova5 => {
            if col == "WHITE" {
                "nova_5_device_white".into()
            } else if plat == "XBOX" || bt_name.contains("5X") {
                "nova_5_device_black_xbox".into()
            } else if plat == "PLAYSTATION" {
                "nova_5_device_black_playstation".into()
            } else {
                "nova_5_device_black_pc".into()
            }
        }
        DeviceFamily::Nova3 => match col.as_str() {
            "WHITE" => "nova_3_device_white".into(),
            "AQUA" => "nova_3_device_aqua".into(),
            "LAVENDER" => "nova_3_device_lavender".into(),
            "FORTNITE" => "nova_3_device_fortnite".into(),
            _ => "nova_3_device_black_pc".into(),
        },
        DeviceFamily::GameBuds => {
            let is_xbox = bt_name.contains(" X") || plat == "XBOX";
            match col.as_str() {
                "WHITE" => "gamebuds_device_white_pc".into(),
                "ORANGE" | "GLORANGE" => "gamebuds_device_glorange".into(),
                "MATCHA" => {
                    if is_xbox {
                        "gamebuds_device_matcha_xbox".into()
                    } else {
                        "gamebuds_device_matcha".into()
                    }
                }
                "YUZU" => {
                    if is_xbox {
                        "gamebuds_device_yuzu_xbox".into()
                    } else {
                        "gamebuds_device_yuzu".into()
                    }
                }
                "FORTNITE" => "gamebuds_device_fortnite".into(),
                _ => {
                    if is_xbox {
                        "gamebuds_device_black_xbox".into()
                    } else {
                        "gamebuds_device_black_pc".into()
                    }
                }
            }
        }
        DeviceFamily::NovaElite => {
            if col == "SAGE_AND_GOLD" || bt_name.contains("S&G") {
                "nova_elite_device_sg".into()
            } else {
                "nova_elite_device_black".into()
            }
        }
        DeviceFamily::NovaProOmni => match col.as_str() {
            "WHITE" => "nova_pro_omni_white".into(),
            "MIDNIGHT" => "nova_pro_omni_midnight".into(),
            "GRAPHITE" => "nova_pro_omni_graphite".into(),
            _ => "nova_pro_omni_black".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_19_device_variants() {
        let all = all_device_variants();
        assert_eq!(all.len(), 19);
        let n7g2 = match_device_by_name("Arctis Nova 7 Gen 2").expect("Nova 7 Gen 2 present");
        assert_eq!(n7g2.parsed_family(), DeviceFamily::Nova7);
        assert_eq!(
            n7g2.id.as_deref(),
            Some("71A7FAC4-CDED-4E49-8B9B-AC01C5EC0B99")
        );
    }
}
