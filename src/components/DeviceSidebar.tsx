import React from "react";
import { t, type Lang } from "../i18n";
import type { FamilyCapabilities, HeadsetPayloadDto } from "../types";
import { BoltIcon, RefreshIcon } from "./Controls";

export type NavTab = "audio" | "mic" | "eq" | "eqEditor" | "gameProfiles" | "settings";

export function DeviceSidebar({
  lang,
  payload,
  caps,
  activeTab,
  onSelectTab,
  onRefresh,
  onSwitchDevice,
}: {
  lang: Lang;
  payload: HeadsetPayloadDto;
  caps: FamilyCapabilities;
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  onRefresh: () => void;
  onSwitchDevice: () => void;
}) {
  const st = payload.state;
  const connected = st.connection_state === "Connected";
  const batt = st.battery_level;
  const isCharging = st.charging_status === "Charging";

  const battColor =
    batt === null
      ? "var(--text-muted)"
      : batt <= 20
      ? "var(--red)"
      : batt <= 45
      ? "var(--orange)"
      : "var(--green)";

  return (
    <aside className="sidebar">
      <div className="hero-card">
        <div className="hero-img-wrap">
          <img
            src={`/images/${payload.imageStem}.webp`}
            alt={st.display_name}
            className="hero-img"
          />
        </div>

        <div className="hero-details">
          <div className="hero-top-row">
            <div className="hero-name" title={st.display_name}>
              {st.display_name}
            </div>
            {/* Compact inline actions visible only on narrow/mobile layout */}
            <div className="hero-compact-actions">
              <button
                type="button"
                className="icon-btn compact-action-btn"
                title={t(lang, "refresh")}
                onClick={onRefresh}
              >
                <RefreshIcon size={15} />
              </button>
              <button
                type="button"
                className="icon-btn compact-action-btn"
                title={t(lang, "devices")}
                onClick={onSwitchDevice}
              >
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                  <path d="M16 3h5v5" />
                  <path d="M8 21H3v-5" />
                  <path d="M21 3l-7 7" />
                  <path d="M3 21l7-7" />
                </svg>
              </button>
            </div>
          </div>

          <div className="status-pills">
            <span className={`pill ${connected ? "pill-green" : "pill-red"}`}>
              <span className="dot" />
              {connected ? t(lang, "connected") : t(lang, "disconnected")}
            </span>
            {st.status_24ghz > 0 && <span className="pill pill-blue">2.4 GHz</span>}
            {caps.showLeAudio && st.le_audio_connected && (
              <span className="pill pill-purple">LE Audio</span>
            )}
            {payload.activeGameProfile && (
              <span className="pill pill-orange" title={payload.activeGameProfile}>
                🎮 {payload.activeGameProfile.split("→")[0].trim()}
              </span>
            )}
          </div>

          {caps.isBuds ? (
            <div className="buds-battery-grid">
              <div className="bud-cell">
                <span className="bud-label">L</span>
                <span className="bud-val">
                  {st.left_bud_battery !== null ? `${st.left_bud_battery}%` : "—"}
                </span>
              </div>
              <div className="bud-cell">
                <span className="bud-label">R</span>
                <span className="bud-val">
                  {st.right_bud_battery !== null ? `${st.right_bud_battery}%` : "—"}
                </span>
              </div>
              <div className="bud-cell">
                <span className="bud-label">Case</span>
                <span className="bud-val">
                  {st.case_battery !== null ? `${st.case_battery}%` : "—"}
                </span>
              </div>
            </div>
          ) : (
            <div className="battery-block">
              <div className="battery-row">
                <span className="battery-pct" style={{ color: battColor }}>
                  {isCharging && <BoltIcon size={14} />}
                  {batt !== null ? `${batt}%` : "—"}
                </span>
                <span className="battery-state-text">
                  {isCharging ? t(lang, "charging") : t(lang, "discharging")}
                </span>
              </div>
              <div className="battery-track">
                <div
                  className="battery-fill"
                  style={{
                    width: `${batt ?? 0}%`,
                    background: battColor,
                  }}
                />
              </div>
            </div>
          )}
        </div>
      </div>

      <nav className="nav-list">
        <button
          type="button"
          title={t(lang, "audio")}
          className={`nav-item ${activeTab === "audio" ? "active" : ""}`}
          onClick={() => onSelectTab("audio")}
        >
          <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <path d="M3 18v-6a9 9 0 0 1 18 0v6" />
            <path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z" />
          </svg>
          <span className="nav-label">{t(lang, "audio")}</span>
        </button>

        <button
          type="button"
          title={t(lang, "microphone")}
          className={`nav-item ${activeTab === "mic" ? "active" : ""}`}
          onClick={() => onSelectTab("mic")}
        >
          <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z" />
            <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
            <line x1="12" y1="19" x2="12" y2="23" />
            <line x1="8" y1="23" x2="16" y2="23" />
          </svg>
          <span className="nav-label">{t(lang, "microphone")}</span>
        </button>

        <button
          type="button"
          title={t(lang, "eqPresets")}
          className={`nav-item ${activeTab === "eq" ? "active" : ""}`}
          onClick={() => onSelectTab("eq")}
        >
          <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <line x1="4" y1="21" x2="4" y2="14" />
            <line x1="4" y1="10" x2="4" y2="3" />
            <line x1="12" y1="21" x2="12" y2="12" />
            <line x1="12" y1="8" x2="12" y2="3" />
            <line x1="20" y1="21" x2="20" y2="16" />
            <line x1="20" y1="12" x2="20" y2="3" />
            <line x1="1" y1="14" x2="7" y2="14" />
            <line x1="9" y1="8" x2="15" y2="8" />
            <line x1="17" y1="16" x2="23" y2="16" />
          </svg>
          <span className="nav-label">{t(lang, "eqPresets")}</span>
        </button>

        <button
          type="button"
          title={t(lang, "eqEditor")}
          className={`nav-item ${activeTab === "eqEditor" ? "active" : ""}`}
          onClick={() => onSelectTab("eqEditor")}
        >
          <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <polyline points="22 12 18 12 15 21 9 3 6 12 2 12" />
          </svg>
          <span className="nav-label">{t(lang, "eqEditor")}</span>
        </button>

        <button
          type="button"
          title={t(lang, "gameProfiles")}
          className={`nav-item ${activeTab === "gameProfiles" ? "active" : ""}`}
          onClick={() => onSelectTab("gameProfiles")}
        >
          <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <rect x="2" y="6" width="20" height="12" rx="3" />
            <line x1="6" y1="12" x2="10" y2="12" />
            <line x1="8" y1="10" x2="8" y2="14" />
            <circle cx="15" cy="11" r="1" fill="currentColor" />
            <circle cx="17.5" cy="13" r="1" fill="currentColor" />
          </svg>
          <span className="nav-label">{t(lang, "gameProfiles")}</span>
        </button>

        <button
          type="button"
          title={t(lang, "settings")}
          className={`nav-item ${activeTab === "settings" ? "active" : ""}`}
          onClick={() => onSelectTab("settings")}
        >
          <svg className="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
          </svg>
          <span className="nav-label">{t(lang, "settings")}</span>
          {!payload.firmwareStatus.isUpToDate && (
            <span className="dot nav-badge-dot" style={{ color: "var(--orange)" }} />
          )}
        </button>
      </nav>

      <div className="sidebar-footer">
        <button type="button" className="btn btn-secondary btn-sm" style={{ flex: 1 }} onClick={onRefresh}>
          <RefreshIcon size={14} />
          {t(lang, "refresh")}
        </button>
        <button type="button" className="btn btn-secondary btn-sm" style={{ flex: 1 }} onClick={onSwitchDevice}>
          {t(lang, "devices")}
        </button>
      </div>
    </aside>
  );
}
