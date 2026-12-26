#![allow(dead_code)]

pub mod autostart;
pub mod dsp;
pub mod firmware;
pub mod game_profiles;
pub mod models;
pub mod protocol;
pub mod storage;
pub mod transport;
pub mod updater;

use crate::autostart::{
    detect_system_language, is_autostart_enabled, list_running_process_names,
    resolve_effective_language, send_windows_toast, set_autostart_enabled, SingleInstanceGuard,
};
use crate::updater::{
    check_for_updates as run_update_check, cleanup_old_executable, download_and_install_update,
    now_epoch_secs, should_auto_check, UpdateCheckResultDto,
};
use crate::firmware::{evaluate_firmware_status, FirmwareStatusDto};
use crate::game_profiles::GameProfilesConfig;
use crate::models::device::{match_device_by_name, resolve_device_image_stem, DeviceFamily};
use crate::models::eq::{
    fuzzy_search_presets, nova_elite_builtin_presets, nova_pro_omni_builtin_presets, EqFilter,
    EqPeripheral, EqPresetDataDto, EqPresetDataInner, EqPresetMetadata, EqPresetRecord,
    ParametricEq,
};
use crate::models::state::{
    BluetoothCallBehavior, ChargingStatus, ConnectionState, GameBudsButtonAction,
    GameBudsButtonMappings, HeadsetState, NoiseControlMode, RadioMode, WearSenseMode,
};
use crate::protocol::{connect_device_session, DeviceAction, DeviceSession};
use crate::storage::AppDatabase;
use crate::transport::{
    discover_all_devices, enumerate_classic_paired_devices, is_bluetooth_available,
    parse_bt_address, DiscoveredDevice,
};
use chrono::Local;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tracing::{debug, error, info, warn};

pub struct AppBackend {
    pub db: Arc<AppDatabase>,
    pub session: Mutex<Option<Arc<dyn DeviceSession>>>,
    pub connect_lock: tokio::sync::Mutex<()>,
    pub single_instance: Mutex<Option<SingleInstanceGuard>>,
    pub pending_update: Mutex<Option<UpdateCheckResultDto>>,
    pub discovered: Mutex<Vec<DiscoveredDevice>>,
    pub connected_row_id: Mutex<Option<String>>,
    pub last_connected_target: Mutex<Option<(u64, String)>>,
    pub user_disconnected: AtomicBool,
    pub active_game_rule_id: Mutex<Option<String>>,
    pub low_batt_alerted_15: AtomicBool,
    pub low_batt_alerted_10: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDeviceDto {
    pub name: String,
    pub address: String,
    pub family: String,
    pub family_label: String,
    pub connected: bool,
    pub paired: bool,
    pub via_ble: bool,
    pub image_stem: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EqPresetDto {
    pub id: String,
    pub name: String,
    pub is_custom: bool,
    pub is_favorite: bool,
    pub is_sonar: bool,
    pub peripheral_device: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EqFiltersPayloadDto {
    pub name: String,
    pub is_custom: bool,
    pub filters: Vec<EqFilter>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedHistoryDto {
    pub id: String,
    pub name: String,
    pub address: String,
    pub last_seen: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub app_version: String,
    pub language: String,
    pub system_language: String,
    pub minimize_to_tray: bool,
    pub analytics_enabled: bool,
    pub bluetooth_available: bool,
    pub autostart_enabled: bool,
    pub low_battery_alerts: bool,
    pub auto_reconnect: bool,
    pub auto_check_updates: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadsetPayloadDto {
    pub state: HeadsetState,
    pub image_stem: String,
    pub effective_color: String,
    pub button_labels: ButtonLabelsDto,
    pub firmware_status: FirmwareStatusDto,
    pub active_game_profile: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonLabelsDto {
    pub left_single: String,
    pub left_double: String,
    pub left_triple: String,
    pub left_hold: String,
    pub right_single: String,
    pub right_double: String,
    pub right_triple: String,
    pub right_hold: String,
}

fn make_headset_payload(backend: &AppBackend, state: &HeadsetState) -> HeadsetPayloadDto {
    let color_override = backend
        .connected_row_id
        .lock()
        .as_ref()
        .and_then(|id| {
            backend
                .db
                .get_device_metadata(id, "color_override")
                .ok()
                .flatten()
        });
    let eff_color = color_override.unwrap_or_else(|| state.spin_color.clone());
    let image_stem = resolve_device_image_stem(
        state.family,
        &state.display_name,
        Some(&eff_color),
        Some(&state.platform),
    );
    let m = &state.button_mappings;
    let firmware_status =
        evaluate_firmware_status(state.family, &state.display_name, &state.firmware_versions);

    let active_game_profile = backend.active_game_rule_id.lock().as_ref().and_then(|rid| {
        let cfg = GameProfilesConfig::load(&backend.db);
        cfg.rules
            .into_iter()
            .find(|r| r.id == *rid)
            .map(|r| format!("{} → {}", r.process_name, r.preset_name))
    });

    HeadsetPayloadDto {
        state: state.clone(),
        image_stem,
        effective_color: eff_color,
        button_labels: ButtonLabelsDto {
            left_single: GameBudsButtonAction::from_u8(m.left_single).label().into(),
            left_double: GameBudsButtonAction::from_u8(m.left_double).label().into(),
            left_triple: GameBudsButtonAction::from_u8(m.left_triple).label().into(),
            left_hold: GameBudsButtonAction::from_u8(m.left_hold).label().into(),
            right_single: GameBudsButtonAction::from_u8(m.right_single).label().into(),
            right_double: GameBudsButtonAction::from_u8(m.right_double).label().into(),
            right_triple: GameBudsButtonAction::from_u8(m.right_triple).label().into(),
            right_hold: GameBudsButtonAction::from_u8(m.right_hold).label().into(),
        },
        firmware_status,
        active_game_profile,
    }
}

/// Auto-import headset's active EQ presets into Room `nova.db` (matching original `importEQ`).
fn auto_import_headset_eqs(db: &AppDatabase, state: &HeadsetState) {
    let slots = [
        (&state.eq_24ghz, EqPeripheral::Speaker24Ghz),
        (&state.eq_bt, EqPeripheral::SpeakerBt),
        (&state.eq_mic, EqPeripheral::Mic),
    ];
    for (slot, periph) in slots {
        if slot.is_valid && !slot.name.trim().is_empty() {
            if let Some(ref eq) = slot.filters {
                let dto = EqPresetDataDto {
                    data: EqPresetDataInner {
                        parametric_eq: eq.clone(),
                    },
                    metadata: EqPresetMetadata {
                        virtual_audio_device: Some(match periph {
                            EqPeripheral::Mic => "mic".into(),
                            _ => "game".into(),
                        }),
                        short_name: slot.name.chars().take(6).collect(),
                        schema_version: 1,
                        data_schema_version: 4,
                    },
                };
                if let Ok(json) = serde_json::to_string(&dto) {
                    let _ = db.import_eq_preset(&slot.name, slot.is_custom, periph, &json);
                }
            }
        }
    }
}

fn active_language(backend: &AppBackend) -> &'static str {
    let saved = backend.db.get_setting("language").ok().flatten();
    resolve_effective_language(saved.as_deref())
}

fn localized_tray(lang: &str, key: &str) -> &'static str {
    match (lang, key) {
        ("ru", "disconnected") => "Отключено",
        ("ru", "fav_eq") => "Избранные EQ",
        ("ru", "lim_on") => "✓ Ограничитель громкости (EU): ВКЛ",
        ("ru", "lim_off") => "   Ограничитель громкости (EU): ВЫКЛ",
        ("ru", "sidetone") => "Самопрослушивание (Sidetone)",
        ("ru", "off") => "Выкл",
        ("ru", "low") => "Низкий",
        ("ru", "medium") => "Средний",
        ("ru", "high") => "Высокий",
        ("ru", "open") => "Открыть Open Arctis Companion",
        ("ru", "refresh") => "Обновить состояние",
        ("ru", "quit") => "Выход",
        ("uk", "disconnected") => "Відключено",
        ("uk", "fav_eq") => "Обрані EQ",
        ("uk", "lim_on") => "✓ Обмежувач гучності (EU): УВІМК",
        ("uk", "lim_off") => "   Обмежувач гучності (EU): ВИМК",
        ("uk", "sidetone") => "Самопрослуховування (Sidetone)",
        ("uk", "off") => "Вимк",
        ("uk", "low") => "Низький",
        ("uk", "medium") => "Середній",
        ("uk", "high") => "Високий",
        ("uk", "open") => "Відкрити Open Arctis Companion",
        ("uk", "refresh") => "Оновити стан",
        ("uk", "quit") => "Вихід",
        ("de", "disconnected") => "Getrennt",
        ("de", "fav_eq") => "Favoriten-EQ",
        ("de", "lim_on") => "✓ Lautstärkebegrenzung (EU): EIN",
        ("de", "lim_off") => "   Lautstärkebegrenzung (EU): AUS",
        ("de", "sidetone") => "Mithörton (Sidetone)",
        ("de", "off") => "Aus",
        ("de", "low") => "Niedrig",
        ("de", "medium") => "Mittel",
        ("de", "high") => "Hoch",
        ("de", "open") => "Open Arctis Companion öffnen",
        ("de", "refresh") => "Headset aktualisieren",
        ("de", "quit") => "Beenden",
        ("fr", "disconnected") => "Déconnecté",
        ("fr", "fav_eq") => "Préréglages EQ favoris",
        ("fr", "lim_on") => "✓ Limiteur de volume (UE) : ACTIVÉ",
        ("fr", "lim_off") => "   Limiteur de volume (UE) : DÉSACTIVÉ",
        ("fr", "sidetone") => "Retour micro (Sidetone)",
        ("fr", "off") => "Désactivé",
        ("fr", "low") => "Faible",
        ("fr", "medium") => "Moyen",
        ("fr", "high") => "Élevé",
        ("fr", "open") => "Ouvrir Open Arctis Companion",
        ("fr", "refresh") => "Actualiser le casque",
        ("fr", "quit") => "Quitter",
        ("es", "disconnected") => "Desconectado",
        ("es", "fav_eq") => "Preajustes EQ favoritos",
        ("es", "lim_on") => "✓ Limitador de volumen (UE): SÍ",
        ("es", "lim_off") => "   Limitador de volumen (UE): NO",
        ("es", "sidetone") => "Retorno (Sidetone)",
        ("es", "off") => "Apagado",
        ("es", "low") => "Bajo",
        ("es", "medium") => "Medio",
        ("es", "high") => "Alto",
        ("es", "open") => "Abrir Open Arctis Companion",
        ("es", "refresh") => "Actualizar auricular",
        ("es", "quit") => "Salir",
        ("pl", "disconnected") => "Rozłączono",
        ("pl", "fav_eq") => "Ulubione EQ",
        ("pl", "lim_on") => "✓ Ogranicznik głośności (UE): WŁ",
        ("pl", "lim_off") => "   Ogranicznik głośności (UE): WYŁ",
        ("pl", "sidetone") => "Podsłuch (Sidetone)",
        ("pl", "off") => "Wył.",
        ("pl", "low") => "Niski",
        ("pl", "medium") => "Średni",
        ("pl", "high") => "Wysoki",
        ("pl", "open") => "Otwórz Open Arctis Companion",
        ("pl", "refresh") => "Odśwież słuchawki",
        ("pl", "quit") => "Zakończ",
        ("zh", "disconnected") => "未连接",
        ("zh", "fav_eq") => "收藏的 EQ 预设",
        ("zh", "lim_on") => "✓ 音量限制器 (EU): 开启",
        ("zh", "lim_off") => "   音量限制器 (EU): 关闭",
        ("zh", "sidetone") => "侧音 (Sidetone)",
        ("zh", "off") => "关闭",
        ("zh", "low") => "低",
        ("zh", "medium") => "中",
        ("zh", "high") => "高",
        ("zh", "open") => "打开 Open Arctis Companion",
        ("zh", "refresh") => "刷新耳机状态",
        ("zh", "quit") => "退出",
        ("ja", "disconnected") => "未接続",
        ("ja", "fav_eq") => "お気に入りEQ",
        ("ja", "lim_on") => "✓ 音量リミッター (EU): オン",
        ("ja", "lim_off") => "   音量リミッター (EU): オフ",
        ("ja", "sidetone") => "サイドトーン",
        ("ja", "off") => "オフ",
        ("ja", "low") => "低",
        ("ja", "medium") => "中",
        ("ja", "high") => "高",
        ("ja", "open") => "Open Arctis Companion を開く",
        ("ja", "refresh") => "ヘッドセットを更新",
        ("ja", "quit") => "終了",
        ("ko", "disconnected") => "연결 끊김",
        ("ko", "fav_eq") => "즐겨찾는 EQ",
        ("ko", "lim_on") => "✓ 볼륨 제한기 (EU): 켜짐",
        ("ko", "lim_off") => "   볼륨 제한기 (EU): 꺼짐",
        ("ko", "sidetone") => "사이드톤",
        ("ko", "off") => "끄기",
        ("ko", "low") => "낮음",
        ("ko", "medium") => "중간",
        ("ko", "high") => "높음",
        ("ko", "open") => "Open Arctis Companion 열기",
        ("ko", "refresh") => "헤드셋 새로고침",
        ("ko", "quit") => "종료",
        (_, "disconnected") => "Disconnected",
        (_, "fav_eq") => "Favorite EQ Presets",
        (_, "lim_on") => "✓ EU Volume Limiter: ON",
        (_, "lim_off") => "   EU Volume Limiter: OFF",
        (_, "sidetone") => "Sidetone",
        (_, "off") => "Off",
        (_, "low") => "Low",
        (_, "medium") => "Medium",
        (_, "high") => "High",
        (_, "open") => "Open Arctis Companion",
        (_, "refresh") => "Refresh Headset",
        (_, "quit") => "Quit",
        _ => "",
    }
}

/// Check battery level and emit Windows Toast once per discharge crossing <=15% and <=10%.
fn check_low_battery_alert(backend: &AppBackend, state: &HeadsetState) {
    let alerts_enabled = backend
        .db
        .get_setting("low_battery_alerts")
        .ok()
        .flatten()
        .map(|v| v == "true")
        .unwrap_or(true);
    if !alerts_enabled || state.connection_state != ConnectionState::Connected {
        return;
    }
    let Some(batt) = state.battery_level else {
        return;
    };
    if state.charging_status == ChargingStatus::Charging || batt > 20 {
        backend.low_batt_alerted_15.store(false, Ordering::Relaxed);
        backend.low_batt_alerted_10.store(false, Ordering::Relaxed);
        return;
    }
    let lang = active_language(backend);
    if batt <= 10 && !backend.low_batt_alerted_10.swap(true, Ordering::Relaxed) {
        let (title, body) = match lang {
            "ru" => (
                format!("{} — критически низкий заряд ({}%)", state.display_name, batt),
                "Поставьте гарнитуру на зарядку, чтобы она не выключилась.".to_string(),
            ),
            "uk" => (
                format!("{} — критично низький заряд ({}%)", state.display_name, batt),
                "Поставте гарнітуру на зарядку, щоб вона не вимкнулася.".to_string(),
            ),
            "de" => (
                format!("{} — Kritischer Akkustand ({}%)", state.display_name, batt),
                "Lade dein Headset bald auf, damit es sich nicht abschaltet.".to_string(),
            ),
            _ => (
                format!("{} — Critical Battery ({}%)", state.display_name, batt),
                "Plug in your headset soon to avoid shutting down.".to_string(),
            ),
        };
        send_windows_toast(&title, &body);
    } else if batt <= 15 && !backend.low_batt_alerted_15.swap(true, Ordering::Relaxed) {
        let (title, body) = match lang {
            "ru" => (
                format!("{} — низкий заряд батареи ({}%)", state.display_name, batt),
                "Осталось немного заряда.".to_string(),
            ),
            "uk" => (
                format!("{} — низький заряд батареї ({}%)", state.display_name, batt),
                "Залишилося небагато заряду.".to_string(),
            ),
            "de" => (
                format!("{} — Schwacher Akku ({}%)", state.display_name, batt),
                "Der Akkustand wird niedrig.".to_string(),
            ),
            _ => (
                format!("{} — Low Battery ({}%)", state.display_name, batt),
                "Battery level is getting low.".to_string(),
            ),
        };
        send_windows_toast(&title, &body);
    }
}

/// Rebuild the dynamic Windows system tray menu with live status, Favorites EQ submenu,
/// EU Volume Limiter toggle, and Sidetone quick submenu!
fn rebuild_tray_menu(app: &AppHandle, backend: &AppBackend, state: Option<&HeadsetState>) {
    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };
    let lang = active_language(backend);

    let time_str = Local::now().format("%H:%M").to_string();
    let summary = match state {
        Some(st) if st.connection_state == ConnectionState::Connected => {
            if st.family == DeviceFamily::GameBuds {
                let l = st.left_bud_battery.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());
                let r = st.right_bud_battery.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());
                let c = st.case_battery.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());
                format!("{} — L:{l} R:{r} Case:{c} ({time_str})", st.display_name)
            } else {
                let batt = st.battery_level.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());
                let eq = match st.audio_mode {
                    RadioMode::Bluetooth => &st.eq_bt.name,
                    RadioMode::TwoFourGhz => &st.eq_24ghz.name,
                };
                format!("{} — {batt} | EQ: {eq} ({time_str})", st.display_name)
            }
        }
        Some(st) => format!(
            "{} — {}",
            st.display_name,
            localized_tray(lang, "disconnected")
        ),
        None => format!(
            "Open Arctis Companion — {}",
            localized_tray(lang, "disconnected")
        ),
    };
    let _ = tray.set_tooltip(Some(&summary));

    let Ok(menu) = Menu::new(app) else { return };
    if let Ok(item) = MenuItem::with_id(app, "status", &summary, false, None::<&str>) {
        let _ = menu.append(&item);
    }
    if let Ok(sep) = PredefinedMenuItem::separator(app) {
        let _ = menu.append(&sep);
    }

    if let Some(st) = state {
        if st.connection_state == ConnectionState::Connected {
            // Favorite EQ Presets submenu
            let fav_title = localized_tray(lang, "fav_eq");
            if let Ok(fav_sub) = Submenu::new(app, fav_title, true) {
                let all_spk = presets_for_active_device(backend, EqPeripheral::SpeakerBt);
                let mut favs: Vec<EqPresetRecord> =
                    all_spk.iter().filter(|p| p.is_favorite).cloned().collect();
                // Always include Flat at top if no favorites yet
                if favs.is_empty() {
                    if let Some(flat) = all_spk.iter().find(|p| p.name == "Flat") {
                        favs.push(flat.clone());
                    }
                    for extra in all_spk.iter().filter(|p| p.name != "Flat").take(5) {
                        favs.push(extra.clone());
                    }
                }
                let active_eq_name = match st.audio_mode {
                    RadioMode::Bluetooth => &st.eq_bt.name,
                    RadioMode::TwoFourGhz => &st.eq_24ghz.name,
                };
                for p in favs.iter().take(15) {
                    let prefix = if p.name.eq_ignore_ascii_case(active_eq_name) {
                        "✓ "
                    } else {
                        "   "
                    };
                    let id = format!("tray_eq:{}", p.id);
                    if let Ok(mi) = MenuItem::with_id(app, &id, format!("{prefix}{}", p.name), true, None::<&str>) {
                        let _ = fav_sub.append(&mi);
                    }
                }
                let _ = menu.append(&fav_sub);
            }

            // EU Volume Limiter quick toggle
            let lim_label = if st.volume_limiter {
                localized_tray(lang, "lim_on")
            } else {
                localized_tray(lang, "lim_off")
            };
            if let Ok(mi) = MenuItem::with_id(app, "tray_toggle_limiter", lim_label, true, None::<&str>) {
                let _ = menu.append(&mi);
            }

            // Sidetone quick submenu
            let st_title = localized_tray(lang, "sidetone");
            if let Ok(st_sub) = Submenu::new(app, st_title, true) {
                let levels: &[(i32, &str)] = &[
                    (0, "off"),
                    (1, "low"),
                    (2, "medium"),
                    (3, "high"),
                ];
                for &(lvl, key) in levels {
                    let mark = if st.sidetone_level == lvl { "✓ " } else { "   " };
                    let lbl = format!("{mark}{}", localized_tray(lang, key));
                    if let Ok(mi) = MenuItem::with_id(app, format!("tray_sidetone:{lvl}"), lbl, true, None::<&str>) {
                        let _ = st_sub.append(&mi);
                    }
                }
                let _ = menu.append(&st_sub);
            }

            if let Ok(sep) = PredefinedMenuItem::separator(app) {
                let _ = menu.append(&sep);
            }
        }
    }

    let open_lbl = localized_tray(lang, "open");
    let refresh_lbl = localized_tray(lang, "refresh");
    let quit_lbl = localized_tray(lang, "quit");

    if let Ok(mi) = MenuItem::with_id(app, "show", open_lbl, true, None::<&str>) {
        let _ = menu.append(&mi);
    }
    if let Ok(mi) = MenuItem::with_id(app, "refresh", refresh_lbl, true, None::<&str>) {
        let _ = menu.append(&mi);
    }
    if let Ok(sep) = PredefinedMenuItem::separator(app) {
        let _ = menu.append(&sep);
    }
    if let Ok(mi) = MenuItem::with_id(app, "quit", quit_lbl, true, None::<&str>) {
        let _ = menu.append(&mi);
    }

    let _ = tray.set_menu(Some(menu));
}

fn parse_peripheral(s: &str) -> EqPeripheral {
    match s {
        "Speaker24Ghz" | "24ghz" => EqPeripheral::Speaker24Ghz,
        "SpeakerBt" | "bt" => EqPeripheral::SpeakerBt,
        "Mic" | "mic" => EqPeripheral::Mic,
        "SpeakerChat" | "chat" => EqPeripheral::SpeakerChat,
        _ => EqPeripheral::SpeakerBt,
    }
}

fn presets_for_active_device(backend: &AppBackend, peripheral: EqPeripheral) -> Vec<EqPresetRecord> {
    let fam = backend
        .session
        .lock()
        .as_ref()
        .map(|s| s.current_state().family);
    match (fam, peripheral) {
        (Some(DeviceFamily::NovaElite), EqPeripheral::SpeakerBt | EqPeripheral::Mic) => {
            nova_elite_builtin_presets(peripheral)
        }
        (Some(DeviceFamily::NovaProOmni), EqPeripheral::SpeakerBt | EqPeripheral::Mic) => {
            nova_pro_omni_builtin_presets(peripheral)
        }
        _ => backend
            .db
            .list_presets_for_peripheral(peripheral)
            .unwrap_or_default(),
    }
}

async fn establish_connection_internal(
    app: &AppHandle,
    backend: &Arc<AppBackend>,
    bt_addr: u64,
    address_str: &str,
    name: &str,
) -> Result<HeadsetPayloadDto, String> {
    let _connect_guard = backend.connect_lock.lock().await;
    let variant = {
        let list = backend.discovered.lock();
        list.iter()
            .find(|d| d.address == bt_addr)
            .map(|d| d.variant)
    }
    .or_else(|| match_device_by_name(name))
    .ok_or_else(|| format!("Unsupported headset model: {name}"))?;

    let old = backend.session.lock().take();
    if let Some(old_sess) = old {
        old_sess.disconnect().await;
    }

    let prefer_ble = variant.parsed_family().uses_ble_transport();
    let sess = connect_device_session(variant, name.to_string(), bt_addr, prefer_ble)
        .await
        .map_err(|e| {
            error!("Connect failed for {name}: {e}");
            e.to_string()
        })?;

    *backend.session.lock() = Some(sess.clone());
    *backend.last_connected_target.lock() = Some((bt_addr, name.to_string()));
    backend.user_disconnected.store(false, Ordering::Relaxed);

    let dev_id = variant
        .id
        .clone()
        .unwrap_or_else(|| variant.bluetooth_name.clone());
    if let Ok(row_id) = backend.db.record_connected_device(&dev_id, address_str) {
        *backend.connected_row_id.lock() = Some(row_id);
    }

    let initial_state = sess.current_state();
    auto_import_headset_eqs(&backend.db, &initial_state);
    check_low_battery_alert(backend, &initial_state);

    let payload = make_headset_payload(backend, &initial_state);
    rebuild_tray_menu(app, backend, Some(&initial_state));
    let _ = app.emit("headset-state", &payload);

    // Spawn reactive watcher forwarding live notifications -> WebView2 UI & Tray
    let mut rx = sess.state_receiver();
    let app_clone = app.clone();
    let backend_arc = backend.clone();
    tokio::spawn(async move {
        while rx.changed().await.is_ok() {
            let st = rx.borrow().clone();
            auto_import_headset_eqs(&backend_arc.db, &st);
            check_low_battery_alert(&backend_arc, &st);
            let dto = make_headset_payload(&backend_arc, &st);
            rebuild_tray_menu(&app_clone, &backend_arc, Some(&st));
            let _ = app_clone.emit("headset-state", &dto);
        }
    });

    info!("Connected and initialized {name} ({address_str})");
    Ok(payload)
}

// ==================== TAURI COMMANDS ====================

#[tauri::command]
fn get_app_settings(backend: State<'_, Arc<AppBackend>>) -> AppSettingsDto {
    AppSettingsDto {
        app_version: env!("CARGO_PKG_VERSION").into(),
        language: backend
            .db
            .get_setting("language")
            .ok()
            .flatten()
            .unwrap_or_else(|| "auto".into()),
        system_language: detect_system_language().into(),
        minimize_to_tray: backend
            .db
            .get_setting("minimize_to_tray")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true),
        analytics_enabled: backend
            .db
            .get_setting("is_user_data_enabled")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true),
        bluetooth_available: is_bluetooth_available(),
        autostart_enabled: is_autostart_enabled(),
        low_battery_alerts: backend
            .db
            .get_setting("low_battery_alerts")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true),
        auto_reconnect: backend
            .db
            .get_setting("auto_reconnect")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true),
        auto_check_updates: backend
            .db
            .get_setting("auto_check_updates")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true),
    }
}

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
) -> Result<UpdateCheckResultDto, String> {
    let res = tokio::task::spawn_blocking(run_update_check)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let _ = backend
        .db
        .set_setting("last_update_check_epoch", &now_epoch_secs().to_string());
    if res.update_available {
        *backend.pending_update.lock() = Some(res.clone());
        let _ = app.emit("update-available", &res);
    } else {
        *backend.pending_update.lock() = None;
    }
    Ok(res)
}

#[tauri::command]
fn get_pending_update(backend: State<'_, Arc<AppBackend>>) -> Option<UpdateCheckResultDto> {
    backend.pending_update.lock().clone()
}

#[tauri::command]
async fn install_pending_update(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
) -> Result<(), String> {
    let info = backend
        .pending_update
        .lock()
        .clone()
        .ok_or_else(|| "No pending update available".to_string())?;

    // Disconnect headset cleanly before replacing/restarting so RFCOMM closes immediately
    let old_sess = backend.session.lock().take();
    if let Some(sess) = old_sess {
        sess.disconnect().await;
    }

    let app_prog = app.clone();
    let bk_lock = backend.inner().clone();
    tokio::task::spawn_blocking(move || {
        download_and_install_update(
            &info,
            |prog| {
                let _ = app_prog.emit("update-progress", &prog);
            },
            move || {
                // Release SingleInstanceGuard before spawning the new executable
                bk_lock.single_instance.lock().take();
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    app.exit(0);
    Ok(())
}

#[tauri::command]
fn set_app_setting(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
    key: String,
    value: String,
) -> Result<(), String> {
    if key == "autostart_enabled" {
        set_autostart_enabled(value == "true").map_err(|e| e.to_string())?;
    }
    backend.db.set_setting(&key, &value).map_err(|e| e.to_string())?;
    if key == "language" {
        let st = backend.session.lock().as_ref().map(|s| s.current_state());
        rebuild_tray_menu(&app, &backend, st.as_ref());
    }
    Ok(())
}

#[tauri::command]
async fn scan_devices(
    backend: State<'_, Arc<AppBackend>>,
    include_ble: bool,
) -> Result<Vec<DiscoveredDeviceDto>, String> {
    let devs = if include_ble {
        discover_all_devices(2200).await
    } else {
        tokio::task::spawn_blocking(enumerate_classic_paired_devices)
            .await
            .map_err(|e| e.to_string())?
    };

    let dtos: Vec<DiscoveredDeviceDto> = devs
        .iter()
        .map(|d| {
            let fam = d.variant.parsed_family();
            DiscoveredDeviceDto {
                name: d.name.clone(),
                address: d.address_formatted.clone(),
                family: d.variant.family.clone(),
                family_label: fam.family_label().to_string(),
                connected: d.is_connected,
                paired: d.is_paired,
                via_ble: d.via_ble,
                image_stem: resolve_device_image_stem(fam, &d.name, None, None),
            }
        })
        .collect();
    *backend.discovered.lock() = devs;
    Ok(dtos)
}

#[tauri::command]
async fn connect_device(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
    address: String,
    name: String,
) -> Result<HeadsetPayloadDto, String> {
    let bt_addr =
        parse_bt_address(&address).ok_or_else(|| format!("Invalid Bluetooth address: {address}"))?;
    establish_connection_internal(&app, backend.inner(), bt_addr, &address, &name).await
}

#[tauri::command]
async fn disconnect_device(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
) -> Result<(), String> {
    backend.user_disconnected.store(true, Ordering::Relaxed);
    let old = backend.session.lock().take();
    if let Some(s) = old {
        s.disconnect().await;
    }
    rebuild_tray_menu(&app, &backend, None);
    Ok(())
}

#[tauri::command]
fn get_current_headset(backend: State<'_, Arc<AppBackend>>) -> Option<HeadsetPayloadDto> {
    let sess = backend.session.lock().clone()?;
    let st = sess.current_state();
    Some(make_headset_payload(&backend, &st))
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DeviceCommandInput {
    SetAudioMode { mode: u8 },
    SetEqPreset { peripheral: String, preset_id: String },
    SetEqSync { enabled: bool },
    SetMicVolume { value: i32 },
    SetSidetone { value: i32 },
    SetOnEarSidetone { value: i32 },
    SetMicMute { muted: bool },
    SetMuteLedBrightness { value: i32 },
    SetMicNoiseReduction {
        boom_enabled: bool,
        boom_level: i32,
        on_ear_enabled: bool,
        on_ear_level: i32,
    },
    SetVolumeLimiter { enabled: bool },
    SetExtendedRangeMode { enabled: bool },
    SetBtVolume { value: i32 },
    Set24GhzVolume { value: i32 },
    SetNoiseControlMode { mode: u8 },
    SetAncLevel { level: i32 },
    SetTransparencyLevel { level: i32 },
    SetInactivityTimer { minutes: i32 },
    SetBtPowerOnDefault { enabled: bool },
    SetBtCallBehavior { behavior: u8 },
    SetWearSense { mode: u8 },
    CycleButtonMapping { slot: i32 },
    SetOnboardEffects { enabled: bool },
    SetBleAdvertising { enabled: bool },
    FactoryReset,
    RefreshState,
}

#[tauri::command]
async fn send_device_command(
    backend: State<'_, Arc<AppBackend>>,
    cmd: DeviceCommandInput,
) -> Result<(), String> {
    let sess = backend
        .session
        .lock()
        .clone()
        .ok_or_else(|| "No headset connected".to_string())?;

    let action = match cmd {
        DeviceCommandInput::SetAudioMode { mode } => DeviceAction::SetAudioMode(if mode == 0 {
            RadioMode::TwoFourGhz
        } else {
            RadioMode::Bluetooth
        }),
        DeviceCommandInput::SetEqPreset {
            peripheral,
            preset_id,
        } => {
            let p = parse_peripheral(&peripheral);
            let list = presets_for_active_device(&backend, p);
            let preset = list
                .into_iter()
                .find(|x| x.id == preset_id)
                .ok_or_else(|| format!("Preset not found: {preset_id}"))?;
            DeviceAction::SetEqPreset {
                peripheral: p,
                preset,
            }
        }
        DeviceCommandInput::SetEqSync { enabled } => DeviceAction::SetEqSync(enabled),
        DeviceCommandInput::SetMicVolume { value } => DeviceAction::SetMicVolume(value),
        DeviceCommandInput::SetSidetone { value } => DeviceAction::SetSidetone(value),
        DeviceCommandInput::SetOnEarSidetone { value } => DeviceAction::SetOnEarSidetone(value),
        DeviceCommandInput::SetMicMute { muted } => DeviceAction::SetMicMute(muted),
        DeviceCommandInput::SetMuteLedBrightness { value } => {
            DeviceAction::SetMuteLedBrightness(value)
        }
        DeviceCommandInput::SetMicNoiseReduction {
            boom_enabled,
            boom_level,
            on_ear_enabled,
            on_ear_level,
        } => DeviceAction::SetMicNoiseReduction {
            boom_enabled,
            boom_level,
            on_ear_enabled,
            on_ear_level,
        },
        DeviceCommandInput::SetVolumeLimiter { enabled } => DeviceAction::SetVolumeLimiter(enabled),
        DeviceCommandInput::SetExtendedRangeMode { enabled } => {
            DeviceAction::SetExtendedRangeMode(enabled)
        }
        DeviceCommandInput::SetBtVolume { value } => DeviceAction::SetBtVolume(value),
        DeviceCommandInput::Set24GhzVolume { value } => DeviceAction::Set24GhzVolume(value),
        DeviceCommandInput::SetNoiseControlMode { mode } => {
            DeviceAction::SetNoiseControlMode(NoiseControlMode::from_byte(mode))
        }
        DeviceCommandInput::SetAncLevel { level } => DeviceAction::SetAncLevel(level),
        DeviceCommandInput::SetTransparencyLevel { level } => {
            DeviceAction::SetTransparencyLevel(level)
        }
        DeviceCommandInput::SetInactivityTimer { minutes } => {
            DeviceAction::SetInactivityTimer(minutes)
        }
        DeviceCommandInput::SetBtPowerOnDefault { enabled } => {
            DeviceAction::SetBtPowerOnDefault(enabled)
        }
        DeviceCommandInput::SetBtCallBehavior { behavior } => {
            DeviceAction::SetBtCallBehavior(BluetoothCallBehavior::from_byte(behavior))
        }
        DeviceCommandInput::SetWearSense { mode } => DeviceAction::SetWearSense(if mode == 1 {
            WearSenseMode::AutoPause
        } else {
            WearSenseMode::ContinuePlaying
        }),
        DeviceCommandInput::CycleButtonMapping { slot } => {
            let mut m: GameBudsButtonMappings = sess.current_state().button_mappings;
            let next_act = |cur: u8| -> u8 {
                let all = GameBudsButtonAction::ALL;
                let idx = all
                    .iter()
                    .position(|a| *a as u8 == cur)
                    .map(|i| (i + 1) % all.len())
                    .unwrap_or(0);
                all[idx] as u8
            };
            match slot {
                0 => m.left_single = next_act(m.left_single),
                1 => m.left_double = next_act(m.left_double),
                2 => m.left_triple = next_act(m.left_triple),
                3 => m.left_hold = next_act(m.left_hold),
                4 => m.right_single = next_act(m.right_single),
                5 => m.right_double = next_act(m.right_double),
                6 => m.right_triple = next_act(m.right_triple),
                7 => m.right_hold = next_act(m.right_hold),
                _ => {}
            }
            DeviceAction::SetButtonMappings(m)
        }
        DeviceCommandInput::SetOnboardEffects { enabled } => {
            DeviceAction::SetOnboardEffects(enabled)
        }
        DeviceCommandInput::SetBleAdvertising { enabled } => {
            DeviceAction::SetBleAdvertising(enabled)
        }
        DeviceCommandInput::FactoryReset => DeviceAction::FactoryReset,
        DeviceCommandInput::RefreshState => DeviceAction::RefreshState,
    };

    sess.execute(action).await.map_err(|e| {
        warn!("Device command error: {e}");
        e.to_string()
    })
}

#[tauri::command]
fn list_eq_presets(
    backend: State<'_, Arc<AppBackend>>,
    peripheral: String,
    query: String,
) -> Vec<EqPresetDto> {
    let p = parse_peripheral(&peripheral);
    let all = presets_for_active_device(&backend, p);
    let matched = fuzzy_search_presets(&all, &query);
    matched
        .into_iter()
        .map(|r| EqPresetDto {
            is_sonar: r.is_sonar_preset(),
            id: r.id,
            name: r.name,
            is_custom: r.is_custom,
            is_favorite: r.is_favorite,
            peripheral_device: r.peripheral_device,
        })
        .collect()
}

#[tauri::command]
fn toggle_favorite_preset(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
    id: String,
    favorite: bool,
) -> Result<(), String> {
    backend
        .db
        .set_favorite(&id, favorite)
        .map_err(|e| e.to_string())?;
    let st = backend.session.lock().as_ref().map(|s| s.current_state());
    rebuild_tray_menu(&app, &backend, st.as_ref());
    Ok(())
}

#[tauri::command]
fn delete_custom_preset(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
    id: String,
) -> Result<bool, String> {
    let ok = backend
        .db
        .delete_custom_preset(&id)
        .map_err(|e| e.to_string())?;
    if ok {
        let st = backend.session.lock().as_ref().map(|s| s.current_state());
        rebuild_tray_menu(&app, &backend, st.as_ref());
    }
    Ok(ok)
}

// ==================== 10-BAND PARAMETRIC EQ EDITOR IPC ====================

#[tauri::command]
fn get_preset_filters(
    backend: State<'_, Arc<AppBackend>>,
    peripheral: String,
    preset_id: String,
) -> Result<EqFiltersPayloadDto, String> {
    let p = parse_peripheral(&peripheral);
    let list = presets_for_active_device(&backend, p);
    let rec = list
        .into_iter()
        .find(|x| x.id == preset_id)
        .ok_or_else(|| format!("Preset not found: {preset_id}"))?;
    let eq = rec
        .parse_parametric()
        .map(|d| d.data.parametric_eq)
        .unwrap_or_else(ParametricEq::flat_default);
    Ok(EqFiltersPayloadDto {
        name: rec.name,
        is_custom: rec.is_custom,
        filters: eq.filters().into_iter().cloned().collect(),
    })
}

#[tauri::command]
fn get_current_eq_filters(
    backend: State<'_, Arc<AppBackend>>,
    peripheral: String,
) -> EqFiltersPayloadDto {
    let p = parse_peripheral(&peripheral);
    if let Some(sess) = backend.session.lock().clone() {
        let st = sess.current_state();
        let slot = match p {
            EqPeripheral::Speaker24Ghz => &st.eq_24ghz,
            EqPeripheral::SpeakerBt => &st.eq_bt,
            EqPeripheral::Mic => &st.eq_mic,
            EqPeripheral::SpeakerChat => &st.eq_24ghz,
        };
        if let Some(ref eq) = slot.filters {
            return EqFiltersPayloadDto {
                name: slot.name.clone(),
                is_custom: slot.is_custom,
                filters: eq.filters().into_iter().cloned().collect(),
            };
        }
    }
    let eq = ParametricEq::flat_default();
    EqFiltersPayloadDto {
        name: "Flat".into(),
        is_custom: false,
        filters: eq.filters().into_iter().cloned().collect(),
    }
}

fn filters_to_dto_json(name: &str, peripheral: EqPeripheral, filters: &[EqFilter]) -> Result<String, String> {
    if filters.len() != 10 {
        return Err(format!("Expected exactly 10 filters, got {}", filters.len()));
    }
    let arr: [EqFilter; 10] = filters.to_vec().try_into().map_err(|_| "invalid filter array")?;
    let dto = EqPresetDataDto {
        data: EqPresetDataInner {
            parametric_eq: ParametricEq::from_array(arr),
        },
        metadata: EqPresetMetadata {
            virtual_audio_device: Some(match peripheral {
                EqPeripheral::Mic => "mic".into(),
                _ => "game".into(),
            }),
            short_name: name.chars().take(6).collect(),
            schema_version: 1,
            data_schema_version: 4,
        },
    };
    serde_json::to_string(&dto).map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_custom_filters(
    backend: State<'_, Arc<AppBackend>>,
    peripheral: String,
    name: String,
    filters: Vec<EqFilter>,
) -> Result<(), String> {
    let sess = backend
        .session
        .lock()
        .clone()
        .ok_or_else(|| "No headset connected".to_string())?;
    let p = parse_peripheral(&peripheral);
    let clean_name = if name.trim().is_empty() {
        "Custom EQ".to_string()
    } else {
        name.trim().to_string()
    };
    let json = filters_to_dto_json(&clean_name, p, &filters)?;
    let rec = EqPresetRecord {
        id: "live-custom".into(),
        name: clean_name,
        is_custom: true,
        is_favorite: false,
        peripheral_device: p.db_peripheral_device(),
        data_json: json,
        ten_band: None,
    };
    sess.execute(DeviceAction::SetEqPreset {
        peripheral: p,
        preset: rec,
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_custom_preset(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
    peripheral: String,
    name: String,
    filters: Vec<EqFilter>,
) -> Result<EqPresetDto, String> {
    let p = parse_peripheral(&peripheral);
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Preset name cannot be empty".into());
    }
    let json = filters_to_dto_json(clean_name, p, &filters)?;
    backend
        .db
        .import_eq_preset(clean_name, true, p, &json)
        .map_err(|e| e.to_string())?;
    let saved = backend
        .db
        .get_preset_by_name(clean_name, true, p)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Failed to read back saved preset".to_string())?;
    let st = backend.session.lock().as_ref().map(|s| s.current_state());
    rebuild_tray_menu(&app, &backend, st.as_ref());
    Ok(EqPresetDto {
        is_sonar: saved.is_sonar_preset(),
        id: saved.id,
        name: saved.name,
        is_custom: saved.is_custom,
        is_favorite: saved.is_favorite,
        peripheral_device: saved.peripheral_device,
    })
}

#[tauri::command]
fn export_preset_json(
    backend: State<'_, Arc<AppBackend>>,
    peripheral: String,
    name: String,
    filters: Vec<EqFilter>,
) -> Result<String, String> {
    let _ = backend;
    let p = parse_peripheral(&peripheral);
    let raw = filters_to_dto_json(&name, p, &filters)?;
    let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
}

#[tauri::command]
fn parse_imported_preset_json(json_str: String) -> Result<EqFiltersPayloadDto, String> {
    let dto: EqPresetDataDto =
        serde_json::from_str(&json_str).map_err(|e| format!("Invalid Sonar/EQ JSON: {e}"))?;
    let filters: Vec<EqFilter> = dto
        .data
        .parametric_eq
        .filters()
        .into_iter()
        .cloned()
        .collect();
    let name = if !dto.metadata.short_name.is_empty() {
        dto.metadata.short_name
    } else {
        "Imported EQ".into()
    };
    Ok(EqFiltersPayloadDto {
        name,
        is_custom: true,
        filters,
    })
}

// ==================== GAME AUTO-PROFILES IPC ====================

#[tauri::command]
fn get_game_profiles(backend: State<'_, Arc<AppBackend>>) -> GameProfilesConfig {
    GameProfilesConfig::load(&backend.db)
}

#[tauri::command]
fn save_game_profiles(
    backend: State<'_, Arc<AppBackend>>,
    config: GameProfilesConfig,
) -> Result<(), String> {
    config.save(&backend.db).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_running_processes() -> Vec<String> {
    list_running_process_names()
}

// ==================== APPEARANCE / HISTORY / LINKS ====================

#[tauri::command]
fn set_appearance_color(
    app: AppHandle,
    backend: State<'_, Arc<AppBackend>>,
    color: String,
) -> Result<(), String> {
    if let Some(row_id) = backend.connected_row_id.lock().clone() {
        backend
            .db
            .set_device_metadata(&row_id, "color_override", &color, "STRING")
            .map_err(|e| e.to_string())?;
    }
    if let Some(sess) = backend.session.lock().clone() {
        let dto = make_headset_payload(&backend, &sess.current_state());
        let _ = app.emit("headset-state", &dto);
    }
    Ok(())
}

#[tauri::command]
fn list_connected_history(backend: State<'_, Arc<AppBackend>>) -> Vec<ConnectedHistoryDto> {
    backend
        .db
        .list_connected_devices()
        .unwrap_or_default()
        .into_iter()
        .map(|r| ConnectedHistoryDto {
            id: r.id,
            name: r.bt_name,
            address: r.unique_id,
            last_seen: r.last_connected_at,
        })
        .collect()
}

#[tauri::command]
fn forget_connected_history(backend: State<'_, Arc<AppBackend>>, id: String) -> Result<(), String> {
    backend
        .db
        .remove_connected_device(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    open::that(&url).map_err(|e| e.to_string())
}

// ==================== BACKGROUND SERVICES ====================

fn spawn_background_watchers(app: AppHandle, backend: Arc<AppBackend>) {
    // 1. Auto-Reconnect Watcher (every 5s)
    let app_rec = app.clone();
    let bk_rec = backend.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            if bk_rec.user_disconnected.load(Ordering::Relaxed) {
                continue;
            }
            let auto_rec = bk_rec
                .db
                .get_setting("auto_reconnect")
                .ok()
                .flatten()
                .map(|v| v == "true")
                .unwrap_or(true);
            if !auto_rec {
                continue;
            }
            let currently_connected = bk_rec
                .session
                .lock()
                .as_ref()
                .map(|s| s.current_state().connection_state == ConnectionState::Connected)
                .unwrap_or(false);
            if currently_connected {
                continue;
            }
            let target = bk_rec.last_connected_target.lock().clone();
            let Some((target_addr, target_name)) = target else {
                continue;
            };
            let paired = tokio::task::spawn_blocking(enumerate_classic_paired_devices)
                .await
                .unwrap_or_default();
            if let Some(found) = paired
                .into_iter()
                .find(|d| d.address == target_addr && d.is_connected)
            {
                info!("Auto-reconnecting to {} ({})...", target_name, found.address_formatted);
                let _ = establish_connection_internal(
                    &app_rec,
                    &bk_rec,
                    found.address,
                    &found.address_formatted,
                    &found.name,
                )
                .await;
            }
        }
    });

    // 2. Game Auto-Profiles Watcher (every 2.5s)
    let app_gp = app.clone();
    let bk_gp = backend.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(2500));
        loop {
            interval.tick().await;
            let cfg = GameProfilesConfig::load(&bk_gp.db);
            if !cfg.enabled {
                if bk_gp.active_game_rule_id.lock().take().is_some() {
                    if let Some(sess) = bk_gp.session.lock().clone() {
                        let dto = make_headset_payload(&bk_gp, &sess.current_state());
                        let _ = app_gp.emit("headset-state", &dto);
                    }
                }
                continue;
            }
            let sess = bk_gp.session.lock().clone();
            let Some(sess) = sess else { continue };
            if sess.current_state().connection_state != ConnectionState::Connected {
                continue;
            }

            let running = tokio::task::spawn_blocking(list_running_process_names)
                .await
                .unwrap_or_default();
            let matched = cfg.match_running_rule(&running).cloned();
            let prev_id = bk_gp.active_game_rule_id.lock().clone();

            match (matched, prev_id) {
                (Some(rule), prev) if prev.as_deref() != Some(rule.id.as_str()) => {
                    info!(
                        "Game Auto-Profile matched: {} -> {}",
                        rule.process_name, rule.preset_name
                    );
                    *bk_gp.active_game_rule_id.lock() = Some(rule.id.clone());
                    apply_profile_preset_to_targets(&bk_gp, &sess, &cfg.target_radio, &rule.preset_id, &rule.preset_name).await;
                    let dto = make_headset_payload(&bk_gp, &sess.current_state());
                    let _ = app_gp.emit("headset-state", &dto);
                }
                (None, Some(_)) => {
                    info!(
                        "Game exited — restoring default EQ profile: {}",
                        cfg.default_preset_name
                    );
                    *bk_gp.active_game_rule_id.lock() = None;
                    apply_profile_preset_to_targets(
                        &bk_gp,
                        &sess,
                        &cfg.target_radio,
                        &cfg.default_preset_id,
                        &cfg.default_preset_name,
                    )
                    .await;
                    let dto = make_headset_payload(&bk_gp, &sess.current_state());
                    let _ = app_gp.emit("headset-state", &dto);
                }
                _ => {}
            }
        }
    });

    // 3. Automatic Daily Update Check (once per 24h, non-blocking)
    let app_upd = app.clone();
    let bk_upd = backend.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(8)).await;
        let enabled = bk_upd
            .db
            .get_setting("auto_check_updates")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true);
        if !enabled {
            return;
        }
        let last = bk_upd
            .db
            .get_setting("last_update_check_epoch")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        if !should_auto_check(last, now_epoch_secs()) {
            return;
        }
        if let Ok(Ok(res)) = tokio::task::spawn_blocking(run_update_check).await {
            let _ = bk_upd
                .db
                .set_setting("last_update_check_epoch", &now_epoch_secs().to_string());
            if res.update_available {
                info!(
                    "Update available: v{} -> v{}",
                    res.current_version, res.latest_version
                );
                *bk_upd.pending_update.lock() = Some(res.clone());
                let _ = app_upd.emit("update-available", &res);
            }
        }
    });
}

async fn apply_profile_preset_to_targets(
    backend: &AppBackend,
    sess: &Arc<dyn DeviceSession>,
    target_radio: &str,
    preset_id: &str,
    preset_name: &str,
) {
    let targets: Vec<EqPeripheral> = match target_radio {
        "Speaker24Ghz" => vec![EqPeripheral::Speaker24Ghz],
        "Both" => vec![EqPeripheral::SpeakerBt, EqPeripheral::Speaker24Ghz],
        _ => vec![EqPeripheral::SpeakerBt],
    };
    for periph in targets {
        let all = presets_for_active_device(backend, periph);
        let found = all
            .iter()
            .find(|p| !preset_id.is_empty() && p.id == preset_id)
            .or_else(|| all.iter().find(|p| p.name.eq_ignore_ascii_case(preset_name)))
            .cloned();
        if let Some(preset) = found {
            if let Err(e) = sess
                .execute(DeviceAction::SetEqPreset {
                    peripheral: periph,
                    preset,
                })
                .await
            {
                debug!("Auto-profile EQ apply error: {e}");
            }
        }
    }
}

pub fn run() {
    // Enforce single instance so two processes never fight over the headset's RFCOMM channel.
    // If another instance is already running (even hidden in tray), focus it and exit cleanly.
    let Some(single_instance) = SingleInstanceGuard::acquire_or_focus_existing() else {
        return;
    };

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "open_arctis_companion_lib=info".into()),
        )
        .init();

    cleanup_old_executable();

    let start_minimized = std::env::args().any(|a| a == "--minimized");

    let db = Arc::new(AppDatabase::open_default().expect("failed to initialize nova.db"));
    info!("SQLite nova.db ready at {}", db.path().display());

    let backend = Arc::new(AppBackend {
        db,
        session: Mutex::new(None),
        connect_lock: tokio::sync::Mutex::new(()),
        single_instance: Mutex::new(Some(single_instance)),
        pending_update: Mutex::new(None),
        discovered: Mutex::new(Vec::new()),
        connected_row_id: Mutex::new(None),
        last_connected_target: Mutex::new(None),
        user_disconnected: AtomicBool::new(false),
        active_game_rule_id: Mutex::new(None),
        low_batt_alerted_15: AtomicBool::new(false),
        low_batt_alerted_10: AtomicBool::new(false),
    });

    let backend_setup = backend.clone();
    let backend_menu = backend.clone();
    let backend_close = backend.clone();

    tauri::Builder::default()
        .manage(backend)
        .setup(move |app| {
            if start_minimized {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }

            let tray_icon = app.default_window_icon().cloned();
            let bk_ev = backend_menu.clone();
            let mut builder = TrayIconBuilder::with_id("main-tray")
                .tooltip("Open Arctis Companion")
                .on_menu_event(move |app, event| {
                    let id = event.id.as_ref().to_string();
                    if id == "show" {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    } else if id == "quit" {
                        app.exit(0);
                    } else if id == "refresh" {
                        if let Some(sess) = bk_ev.session.lock().clone() {
                            tauri::async_runtime::spawn(async move {
                                let _ = sess.execute(DeviceAction::RefreshState).await;
                            });
                        }
                    } else if id == "tray_toggle_limiter" {
                        if let Some(sess) = bk_ev.session.lock().clone() {
                            let next = !sess.current_state().volume_limiter;
                            tauri::async_runtime::spawn(async move {
                                let _ = sess.execute(DeviceAction::SetVolumeLimiter(next)).await;
                            });
                        }
                    } else if let Some(lvl_str) = id.strip_prefix("tray_sidetone:") {
                        if let Ok(lvl) = lvl_str.parse::<i32>() {
                            if let Some(sess) = bk_ev.session.lock().clone() {
                                tauri::async_runtime::spawn(async move {
                                    let _ = sess.execute(DeviceAction::SetSidetone(lvl)).await;
                                });
                            }
                        }
                    } else if let Some(preset_id) = id.strip_prefix("tray_eq:") {
                        let pid = preset_id.to_string();
                        let bk = bk_ev.clone();
                        let sess_opt = bk.session.lock().clone();
                        if let Some(sess) = sess_opt {
                            let mode = sess.current_state().audio_mode;
                            let periph = match mode {
                                RadioMode::TwoFourGhz => EqPeripheral::Speaker24Ghz,
                                RadioMode::Bluetooth => EqPeripheral::SpeakerBt,
                            };
                            let all = presets_for_active_device(&bk, periph);
                            if let Some(preset) = all.into_iter().find(|p| p.id == pid) {
                                tauri::async_runtime::spawn(async move {
                                    let _ = sess
                                        .execute(DeviceAction::SetEqPreset {
                                            peripheral: periph,
                                            preset,
                                        })
                                        .await;
                                });
                            }
                        }
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                });
            if let Some(ic) = tray_icon {
                builder = builder.icon(ic);
            }
            builder.build(app)?;
            rebuild_tray_menu(app.handle(), &backend_setup, None);

            spawn_background_watchers(app.handle().clone(), backend_setup.clone());
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let min_tray = backend_close
                    .db
                    .get_setting("minimize_to_tray")
                    .ok()
                    .flatten()
                    .map(|v| v == "true")
                    .unwrap_or(true);
                if min_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_settings,
            set_app_setting,
            check_for_updates,
            get_pending_update,
            install_pending_update,
            scan_devices,
            connect_device,
            disconnect_device,
            get_current_headset,
            send_device_command,
            list_eq_presets,
            toggle_favorite_preset,
            delete_custom_preset,
            get_preset_filters,
            get_current_eq_filters,
            apply_custom_filters,
            save_custom_preset,
            export_preset_json,
            parse_imported_preset_json,
            get_game_profiles,
            save_game_profiles,
            list_running_processes,
            set_appearance_color,
            list_connected_history,
            forget_connected_history,
            open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
