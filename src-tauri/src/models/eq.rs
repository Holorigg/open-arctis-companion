use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EqPeripheral {
    Speaker24Ghz,
    SpeakerBt,
    Mic,
    SpeakerChat,
}

impl EqPeripheral {
    /// Room DB `peripheral_device` integer mapping (`0=SPEAKER, 1=MICROPHONE, 2=CHAT`).
    pub fn db_peripheral_device(self) -> i32 {
        match self {
            Self::Speaker24Ghz | Self::SpeakerBt => 0,
            Self::Mic => 1,
            Self::SpeakerChat => 2,
        }
    }

    pub fn from_db_peripheral_device(v: i32) -> Self {
        match v {
            1 => Self::Mic,
            2 => Self::SpeakerChat,
            _ => Self::Speaker24Ghz,
        }
    }

    /// Nova 7 GAIA target byte: `0=2.4GHz, 1=BT, 2=MIC`.
    pub fn nova7_target_byte(self) -> Option<u8> {
        match self {
            Self::Speaker24Ghz => Some(0),
            Self::SpeakerBt => Some(1),
            Self::Mic => Some(2),
            Self::SpeakerChat => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterType {
    #[serde(rename = "peakingEQ")]
    Peaking,
    #[serde(rename = "lowPass")]
    LowPass,
    #[serde(rename = "highPass")]
    HighPass,
    #[serde(rename = "lowShelving")]
    LowShelving,
    #[serde(rename = "highShelving")]
    HighShelving,
    #[serde(rename = "notchFilter")]
    Notch,
}

impl Default for FilterType {
    fn default() -> Self {
        Self::Peaking
    }
}

impl FilterType {
    pub fn from_wire_code(code: u8) -> Self {
        match code {
            0 | 1 => Self::Peaking,
            2 => Self::LowPass,
            3 => Self::HighPass,
            4 => Self::LowShelving,
            5 => Self::HighShelving,
            6 => Self::Notch,
            _ => Self::Peaking,
        }
    }

    pub fn to_wire_code(self, allow_notch: bool) -> u8 {
        match self {
            Self::Peaking => 1,
            Self::LowPass => 2,
            Self::HighPass => 3,
            Self::LowShelving => 4,
            Self::HighShelving => 5,
            Self::Notch => {
                if allow_notch {
                    6
                } else {
                    1
                }
            }
        }
    }
}

fn deserialize_filter_type<'de, D>(deserializer: D) -> Result<FilterType, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    Ok(match s.as_str() {
        "lowPass" => FilterType::LowPass,
        "highPass" => FilterType::HighPass,
        "notchFilter" => FilterType::Notch,
        "peakingEQ" => FilterType::Peaking,
        "lowShelving" => FilterType::LowShelving,
        "highShelving" => FilterType::HighShelving,
        _ => FilterType::Peaking,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqFilter {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(rename = "qFactor", default = "default_q")]
    pub q_factor: f32,
    #[serde(default = "default_freq")]
    pub frequency: f32,
    #[serde(default)]
    pub gain: f32,
    #[serde(default, deserialize_with = "deserialize_filter_type")]
    pub r#type: FilterType,
}

fn default_true() -> bool {
    true
}
fn default_q() -> f32 {
    1.414
}
fn default_freq() -> f32 {
    1000.0
}

impl Default for EqFilter {
    fn default() -> Self {
        Self {
            enabled: false,
            q_factor: 1.414,
            frequency: 20001.0,
            gain: 0.0,
            r#type: FilterType::Peaking,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParametricEq {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub filter1: EqFilter,
    #[serde(default)]
    pub filter2: EqFilter,
    #[serde(default)]
    pub filter3: EqFilter,
    #[serde(default)]
    pub filter4: EqFilter,
    #[serde(default)]
    pub filter5: EqFilter,
    #[serde(default)]
    pub filter6: EqFilter,
    #[serde(default)]
    pub filter7: EqFilter,
    #[serde(default)]
    pub filter8: EqFilter,
    #[serde(default)]
    pub filter9: EqFilter,
    #[serde(default)]
    pub filter10: EqFilter,
}

impl ParametricEq {
    pub fn filters(&self) -> [&EqFilter; 10] {
        [
            &self.filter1,
            &self.filter2,
            &self.filter3,
            &self.filter4,
            &self.filter5,
            &self.filter6,
            &self.filter7,
            &self.filter8,
            &self.filter9,
            &self.filter10,
        ]
    }

    pub fn from_array(filters: [EqFilter; 10]) -> Self {
        let [f1, f2, f3, f4, f5, f6, f7, f8, f9, f10] = filters;
        Self {
            enabled: true,
            filter1: f1,
            filter2: f2,
            filter3: f3,
            filter4: f4,
            filter5: f5,
            filter6: f6,
            filter7: f7,
            filter8: f8,
            filter9: f9,
            filter10: f10,
        }
    }

    pub fn flat_default() -> Self {
        let freqs = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
        let arr: [EqFilter; 10] = std::array::from_fn(|i| EqFilter {
            enabled: true,
            q_factor: 1.414,
            frequency: freqs[i],
            gain: 0.0,
            r#type: FilterType::Peaking,
        });
        Self::from_array(arr)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqPresetDataInner {
    #[serde(rename = "parametricEQ")]
    pub parametric_eq: ParametricEq,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqPresetMetadata {
    #[serde(rename = "virtualAudioDevice", skip_serializing_if = "Option::is_none")]
    pub virtual_audio_device: Option<String>,
    #[serde(rename = "shortName", default)]
    pub short_name: String,
    #[serde(rename = "schemaVersion", default = "default_schema_ver")]
    pub schema_version: i32,
    #[serde(rename = "dataSchemaVersion", default = "default_data_schema_ver")]
    pub data_schema_version: i32,
}

fn default_schema_ver() -> i32 {
    1
}
fn default_data_schema_ver() -> i32 {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqPresetDataDto {
    pub data: EqPresetDataInner,
    pub metadata: EqPresetMetadata,
}

/// Persistent EQ preset row (matches Room `eq_presets` table).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EqPresetRecord {
    pub id: String,
    pub name: String,
    pub is_custom: bool,
    pub is_favorite: bool,
    pub peripheral_device: i32,
    pub data_json: String,
    /// Optional 10-band signed int8 gains + slot for Nova Elite / Nova Pro Omni built-in catalogs.
    #[serde(skip)]
    pub ten_band: Option<TenBandPreset>,
}

impl EqPresetRecord {
    pub fn is_sonar_preset(&self) -> bool {
        !self.is_custom && self.name != "Flat"
    }

    pub fn parse_parametric(&self) -> Option<EqPresetDataDto> {
        serde_json::from_str(&self.data_json).ok()
    }

    pub fn short_name(&self) -> String {
        if let Some(tb) = &self.ten_band {
            return tb.short_name.clone();
        }
        if let Some(dto) = self.parse_parametric() {
            if !dto.metadata.short_name.is_empty() {
                return dto.metadata.short_name;
            }
        }
        self.name.chars().take(6).collect()
    }
}

/// In-memory 10-band preset for Nova Elite & Nova Pro Omni (`EQPresetTenBand`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TenBandPreset {
    pub name: String,
    #[serde(rename = "shortName")]
    pub short_name: String,
    #[serde(rename = "isCustom", default)]
    pub is_custom: bool,
    pub gains: Vec<i8>,
    pub slot: u8,
}

#[derive(Debug, Deserialize)]
struct SeededPresetsFile {
    presets: Vec<SeededPresetJson>,
}

#[derive(Debug, Deserialize)]
pub struct SeededPresetJson {
    pub id: String,
    pub name: String,
    #[serde(rename = "isCustom")]
    pub is_custom: bool,
    #[serde(rename = "isFavorite")]
    pub is_favorite: bool,
    #[serde(rename = "peripheralDevice")]
    pub peripheral_device: i32,
    pub data: String,
}

#[derive(Debug, Deserialize)]
struct BuiltinCatalogGroup {
    presets: Vec<TenBandPreset>,
}

#[derive(Debug, Deserialize)]
struct BuiltinCatalogFile {
    speaker: BuiltinCatalogGroup,
    microphone: BuiltinCatalogGroup,
}

static SEEDED_PRESETS: OnceLock<Vec<SeededPresetJson>> = OnceLock::new();
static NOVA_ELITE_BUILTIN: OnceLock<BuiltinCatalogFile> = OnceLock::new();
static NOVA_PRO_OMNI_BUILTIN: OnceLock<BuiltinCatalogFile> = OnceLock::new();

pub fn seeded_eq_presets() -> &'static [SeededPresetJson] {
    SEEDED_PRESETS.get_or_init(|| {
        let raw = include_str!("../../assets/data/seeded_eq_presets_data.json");
        let parsed: SeededPresetsFile =
            serde_json::from_str(raw).expect("valid seeded_eq_presets_data.json");
        parsed.presets
    })
}

pub fn nova_elite_builtin_presets(peripheral: EqPeripheral) -> Vec<EqPresetRecord> {
    let cat = NOVA_ELITE_BUILTIN.get_or_init(|| {
        let raw = include_str!("../../assets/data/nova_elite_builtin_presets.json");
        serde_json::from_str(raw).expect("valid nova_elite_builtin_presets.json")
    });
    let list = match peripheral {
        EqPeripheral::Mic => &cat.microphone.presets,
        _ => &cat.speaker.presets,
    };
    list.iter()
        .map(|p| EqPresetRecord {
            id: format!("elite-{}-{}", peripheral.db_peripheral_device(), p.slot),
            name: p.name.clone(),
            is_custom: p.is_custom,
            is_favorite: false,
            peripheral_device: peripheral.db_peripheral_device(),
            data_json: String::new(),
            ten_band: Some(p.clone()),
        })
        .collect()
}

pub fn nova_pro_omni_builtin_presets(peripheral: EqPeripheral) -> Vec<EqPresetRecord> {
    let cat = NOVA_PRO_OMNI_BUILTIN.get_or_init(|| {
        let raw = include_str!("../../assets/data/nova_pro_omni_builtin_presets.json");
        serde_json::from_str(raw).expect("valid nova_pro_omni_builtin_presets.json")
    });
    let list = match peripheral {
        EqPeripheral::Mic => &cat.microphone.presets,
        _ => &cat.speaker.presets,
    };
    list.iter()
        .map(|p| EqPresetRecord {
            id: format!("omni-{}-{}", peripheral.db_peripheral_device(), p.slot),
            name: p.name.clone(),
            is_custom: p.is_custom,
            is_favorite: false,
            peripheral_device: peripheral.db_peripheral_device(),
            data_json: String::new(),
            ten_band: Some(p.clone()),
        })
        .collect()
}

/// Exact fuzzy literal-character search from `EQPresetsServiceImpl.search`:
/// strips special characters from query, lowercases, wraps each character with
/// `[^a-zA-Z0-9]*` between characters, and matches case-insensitively against preset name.
pub fn fuzzy_search_presets(presets: &[EqPresetRecord], query: &str) -> Vec<EqPresetRecord> {
    let cleaned: String = query
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if cleaned.is_empty() {
        return presets.to_vec();
    }
    let mut pattern = String::new();
    for (idx, ch) in cleaned.chars().enumerate() {
        if idx > 0 {
            pattern.push_str(r"[^a-zA-Z0-9\p{L}\p{N}]*");
        }
        pattern.push_str(&regex::escape(&ch.to_string()));
    }
    let Ok(re) = RegexBuilder::new(&pattern).case_insensitive(true).build() else {
        return presets.to_vec();
    };
    presets
        .iter()
        .filter(|p| re.is_match(&p.name))
        .cloned()
        .collect()
}

/// Blacklist of non-custom Sonar names ignored on `importEQ` (`EQPresetsServiceImpl.java:97`).
pub const IMPORT_EQ_BLACKLIST: &[&str] = &[
    "Overwatch 2",
    "Helldivers 2",
    "CS2 by FaZe Twistzz",
    "Call of Duty: Warzone",
    "Apex Legends",
    "Valorant",
    "Fortnite",
    "Escape from Tarkov",
    "Rainbow Six Siege",
    "Counter-Strike 2",
    "Destiny 2",
    "PUBG",
    "Battlefield 2042",
    "Halo Infinite",
    "League of Legends",
    "Dota 2",
    "Rocket League",
    "Grand Theft Auto V",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_424_seeded_presets() {
        let all = seeded_eq_presets();
        assert_eq!(all.len(), 424);
        assert_eq!(all.iter().filter(|p| p.peripheral_device == 0).count(), 408);
        assert_eq!(all.iter().filter(|p| p.peripheral_device == 1).count(), 9);
        assert_eq!(all.iter().filter(|p| p.peripheral_device == 2).count(), 7);
    }

    #[test]
    fn fuzzy_search_handles_punctuation() {
        let list = vec![
            EqPresetRecord {
                id: "1".into(),
                name: "Counter-Strike 2".into(),
                is_custom: false,
                is_favorite: false,
                peripheral_device: 0,
                data_json: String::new(),
                ten_band: None,
            },
            EqPresetRecord {
                id: "2".into(),
                name: "Flat".into(),
                is_custom: false,
                is_favorite: false,
                peripheral_device: 0,
                data_json: String::new(),
                ten_band: None,
            },
        ];
        let res = fuzzy_search_presets(&list, "counterstrike");
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].name, "Counter-Strike 2");
    }
}
