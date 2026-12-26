//! Target firmware version checks ported directly from SteelSeries Arctis Companion 6.14.0.

use crate::models::device::DeviceFamily;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareStatusDto {
    pub is_up_to_date: bool,
    pub target_versions: BTreeMap<String, String>,
    pub outdated_keys: Vec<String>,
}

fn parse_version_tuple(s: &str) -> Vec<u32> {
    s.trim()
        .trim_start_matches('v')
        .split('.')
        .map(|part| {
            let digits: String = part.chars().filter(|c| c.is_ascii_digit()).collect();
            digits.parse::<u32>().unwrap_or(0)
        })
        .collect()
}

fn is_version_older(current: &str, target: &str) -> bool {
    let cur = parse_version_tuple(current);
    let tgt = parse_version_tuple(target);
    if cur.iter().all(|&x| x == 0) {
        return false; // zeroed / unavailable dongle version while on BT
    }
    let len = cur.len().max(tgt.len());
    for i in 0..len {
        let a = *cur.get(i).unwrap_or(&0);
        let b = *tgt.get(i).unwrap_or(&0);
        if a < b {
            return true;
        }
        if a > b {
            return false;
        }
    }
    false
}

pub fn evaluate_firmware_status(
    family: DeviceFamily,
    display_name: &str,
    current_versions: &BTreeMap<String, String>,
) -> FirmwareStatusDto {
    let mut target: BTreeMap<String, String> = BTreeMap::new();
    match family {
        DeviceFamily::Nova7 => {
            target.insert("HEADSET_24GHZ".into(), "2.31".into());
            target.insert("HEADSET_BT".into(), "2.29".into());
            target.insert("DONGLE".into(), "2.31".into());
            if display_name.contains("7X") {
                target.insert("XBOX".into(), "1.09".into());
            }
        }
        DeviceFamily::Nova5 => {
            target.insert("HEADSET".into(), "1.07".into());
            target.insert(
                "DONGLE".into(),
                if display_name.contains("5X") {
                    "1.09".into()
                } else {
                    "1.10".into()
                },
            );
        }
        DeviceFamily::Nova3 => {
            target.insert("HEADSET".into(), "1.0.0".into());
            target.insert("DONGLE".into(), "1.2.0".into());
        }
        DeviceFamily::GameBuds => {
            target.insert("LEFT_BUD".into(), "1.08.0".into());
            target.insert("RIGHT_BUD".into(), "1.08.0".into());
            target.insert("DONGLE".into(), "1.10.0".into());
            target.insert("CASE".into(), "1.00.0".into());
        }
        DeviceFamily::NovaElite => {
            target.insert("HEADSET_24GHZ".into(), "2.4.86".into());
            target.insert("HEADSET_BT".into(), "2.4.86".into());
            target.insert("DONGLE".into(), "2.4.86".into());
            target.insert("TRANSMITTER_MCU_1".into(), "1.25.0".into());
            target.insert("TRANSMITTER_MCU_2".into(), "1.25.0".into());
        }
        DeviceFamily::NovaProOmni => {}
    }

    let mut outdated_keys = Vec::new();
    for (k, cur_ver) in current_versions {
        if let Some(tgt_ver) = target.get(k) {
            if is_version_older(cur_ver, tgt_ver) {
                outdated_keys.push(k.clone());
            }
        }
    }

    FirmwareStatusDto {
        is_up_to_date: outdated_keys.is_empty(),
        target_versions: target,
        outdated_keys,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nova7_gen2_231_229_is_up_to_date() {
        let mut cur = BTreeMap::new();
        cur.insert("HEADSET_24GHZ".into(), "2.31".into());
        cur.insert("HEADSET_BT".into(), "2.29".into());
        let st = evaluate_firmware_status(DeviceFamily::Nova7, "Arctis Nova 7 Gen 2", &cur);
        assert!(st.is_up_to_date);

        cur.insert("HEADSET_BT".into(), "2.20".into());
        let st2 = evaluate_firmware_status(DeviceFamily::Nova7, "Arctis Nova 7 Gen 2", &cur);
        assert!(!st2.is_up_to_date);
        assert_eq!(st2.outdated_keys, vec!["HEADSET_BT".to_string()]);
    }
}
