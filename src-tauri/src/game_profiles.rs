//! Game Auto-Profiles engine: monitors running Windows `.exe` processes and automatically
//! switches the headset's Bluetooth/2.4GHz EQ preset when a configured game launches or exits.

use crate::storage::AppDatabase;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const SETTING_KEY_GAME_PROFILES: &str = "game_auto_profiles_json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameProfileRule {
    pub id: String,
    pub process_name: String, // e.g. "cs2.exe"
    pub preset_id: String,
    pub preset_name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameProfilesConfig {
    pub enabled: bool,
    /// `"SpeakerBt"`, `"Speaker24Ghz"`, or `"Both"`
    pub target_radio: String,
    pub default_preset_id: String,
    pub default_preset_name: String,
    pub rules: Vec<GameProfileRule>,
}

impl Default for GameProfilesConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            target_radio: "SpeakerBt".into(),
            default_preset_id: String::new(),
            default_preset_name: "Flat".into(),
            rules: Vec::new(),
        }
    }
}

impl GameProfilesConfig {
    pub fn load(db: &AppDatabase) -> Self {
        db.get_setting(SETTING_KEY_GAME_PROFILES)
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, db: &AppDatabase) -> anyhow::Result<()> {
        let json = serde_json::to_string(self)?;
        db.set_setting(SETTING_KEY_GAME_PROFILES, &json)
    }

    pub fn match_running_rule<'a>(&'a self, running_exes: &[String]) -> Option<&'a GameProfileRule> {
        if !self.enabled {
            return None;
        }
        for rule in &self.rules {
            if !rule.enabled || rule.process_name.trim().is_empty() {
                continue;
            }
            let target = rule.process_name.trim();
            if running_exes.iter().any(|exe| exe.eq_ignore_ascii_case(target)) {
                return Some(rule);
            }
        }
        None
    }

    pub fn new_rule(process_name: String, preset_id: String, preset_name: String) -> GameProfileRule {
        GameProfileRule {
            id: Uuid::new_v4().to_string(),
            process_name,
            preset_id,
            preset_name,
            enabled: true,
        }
    }
}
