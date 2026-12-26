import React, { useEffect, useState } from "react";
import { api } from "../api";
import { formatFwKey, SUPPORTED_LANGS, t, type Lang } from "../i18n";
import type {
  AppSettingsDto,
  ConnectedHistoryDto,
  FamilyCapabilities,
  HeadsetPayloadDto,
  UpdateCheckResultDto,
} from "../types";
import { CheckIcon, ToggleSwitch, TrashIcon } from "./Controls";

const COLOR_OPTIONS: { id: string; hex: string }[] = [
  { id: "BLACK", hex: "#1b1f24" },
  { id: "WHITE", hex: "#f0f2f5" },
  { id: "MAGENTA", hex: "#d63384" },
  { id: "AQUA", hex: "#00c9c8" },
  { id: "LAVENDER", hex: "#9b87f5" },
  { id: "SAGE_AND_GOLD", hex: "#9ca986" },
  { id: "MIDNIGHT", hex: "#1e2948" },
  { id: "ORANGE", hex: "#fc4c02" },
  { id: "MATCHA", hex: "#7aa874" },
  { id: "YUZU", hex: "#f3c623" },
  { id: "FORTNITE", hex: "#5168f4" },
];

export function SettingsView({
  lang,
  payload,
  caps,
  appSettings,
  pendingUpdate,
  checkingUpdates,
  updating,
  onCheckUpdates,
  onInstallUpdate,
  onCommand,
  onChangeAppSetting,
  onToast,
}: {
  lang: Lang;
  payload: HeadsetPayloadDto | null;
  caps: FamilyCapabilities | null;
  appSettings: AppSettingsDto;
  pendingUpdate: UpdateCheckResultDto | null;
  checkingUpdates: boolean;
  updating: boolean;
  onCheckUpdates: () => void;
  onInstallUpdate: () => void;
  onCommand: (cmd: Record<string, unknown>) => void;
  onChangeAppSetting: (key: string, value: string) => Promise<void>;
  onToast: (msg: string, isErr?: boolean) => void;
}) {
  const [history, setHistory] = useState<ConnectedHistoryDto[]>([]);
  const [confirmReset, setConfirmReset] = useState(false);

  const loadHistory = async () => {
    const rows = await api.listConnectedHistory();
    setHistory(rows);
  };

  useEffect(() => {
    loadHistory();
  }, [payload?.state.bluetooth_address]);

  const st = payload?.state ?? null;
  const fwEntries = st ? Object.entries(st.firmware_versions) : [];

  const btCallIdx =
    st?.bt_call_behavior === "AttenuateOtherAudio"
      ? 1
      : st?.bt_call_behavior === "MuteOtherAudio"
      ? 2
      : 0;

  return (
    <>
      <div className="page-header">
        <h1 className="page-title">{t(lang, "settings")}</h1>
      </div>

      {/* Firmware & Serial with live Up-to-Date / Outdated check */}
      {st && payload && (
        <section className="card">
          <div className="card-header">
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <span className="card-title">{t(lang, "firmwareAndInfo")}</span>
              <span
                className={`pill ${
                  payload.firmwareStatus.isUpToDate ? "pill-green" : "pill-orange"
                }`}
              >
                {payload.firmwareStatus.isUpToDate
                  ? t(lang, "fwUpToDate")
                  : t(lang, "fwUpdateAvailable")}
              </span>
            </div>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => api.openExternalUrl("https://steelseri.es/firmware")}
            >
              {t(lang, "howUpdateFw")}
            </button>
          </div>
          <div className="kv-table">
            {st.serial_number && (
              <div className="kv-row">
                <span className="kv-key">{t(lang, "serialNumber")}</span>
                <span className="kv-val">{st.serial_number}</span>
              </div>
            )}
            {fwEntries.map(([k, v]) => {
              const isOutdated = payload.firmwareStatus.outdatedKeys.includes(k);
              const tgt = payload.firmwareStatus.targetVersions[k];
              return (
                <div className="kv-row" key={k}>
                  <span className="kv-key">{formatFwKey(lang, k)}</span>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span className="kv-val">v{v}</span>
                    {isOutdated && tgt && (
                      <span className="pill pill-orange">→ v{tgt}</span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* Power Options */}
      {st && caps && (
        <section className="card">
          <div>
            <div className="card-title">{t(lang, "powerOptions")}</div>
            <p className="card-desc" style={{ marginTop: 4 }}>
              {t(lang, "inactivityTimer")} — {t(lang, "inactivityTimerDesc")}
            </p>
          </div>

          <div className="timer-grid">
            {caps.inactivityOptions.map((mins) => (
              <button
                key={mins}
                type="button"
                className={`timer-pill ${st.inactivity_timer_minutes === mins ? "active" : ""}`}
                onClick={() => onCommand({ type: "setInactivityTimer", minutes: mins })}
              >
                {mins === 0 ? t(lang, "never") : `${mins} ${t(lang, "minShort")}`}
              </button>
            ))}
          </div>

          {caps.hasBtPowerOptions && (
            <>
              <div className="divider" />
              <div className="card-row-between">
                <div>
                  <div style={{ fontSize: 13.5, fontWeight: 600 }}>{t(lang, "btDefault")}</div>
                  <p className="card-desc">{t(lang, "btDefaultDesc")}</p>
                </div>
                <ToggleSwitch
                  checked={st.bt_power_on_default}
                  onChange={(enabled) => onCommand({ type: "setBtPowerOnDefault", enabled })}
                />
              </div>
            </>
          )}

          {caps.hasBleAdv && (
            <>
              <div className="divider" />
              <div className="card-row-between">
                <span style={{ fontSize: 13.5, fontWeight: 600 }}>{t(lang, "bleAdv")}</span>
                <ToggleSwitch
                  checked={st.ble_advertising_enabled}
                  onChange={(enabled) => onCommand({ type: "setBleAdvertising", enabled })}
                />
              </div>
            </>
          )}
        </section>
      )}

      {/* Bluetooth Call Options (Nova 7 / Elite / Omni) */}
      {st && caps?.hasBtCallOptions && (
        <section className="card">
          <div>
            <div className="card-title">{t(lang, "btCallOptions")}</div>
            <p className="card-desc" style={{ marginTop: 4 }}>
              {t(lang, "btCallDesc")}
            </p>
          </div>
          <div className="radio-grid">
            {[
              { code: 0, label: t(lang, "doNothing") },
              { code: 1, label: t(lang, "lowerVolume") },
              { code: 2, label: t(lang, "muteVolume") },
            ].map((opt) => (
              <button
                key={opt.code}
                type="button"
                className={`radio-card ${btCallIdx === opt.code ? "active" : ""}`}
                onClick={() => onCommand({ type: "setBtCallBehavior", behavior: opt.code })}
              >
                <span>{opt.label}</span>
                {btCallIdx === opt.code && (
                  <span style={{ color: "var(--green)", display: "flex" }}>
                    <CheckIcon size={15} />
                  </span>
                )}
              </button>
            ))}
          </div>
        </section>
      )}

      {/* GameBuds Wear Sense */}
      {st && caps?.hasWearSense && (
        <section className="card">
          <div>
            <div className="card-title">{t(lang, "wearSense")}</div>
            <p className="card-desc" style={{ marginTop: 4 }}>
              {t(lang, "wearSenseDesc")}
            </p>
          </div>
          <div className="radio-grid">
            {[
              { code: 1, label: t(lang, "autoPause"), active: st.wear_sense === "AutoPause" },
              {
                code: 0,
                label: t(lang, "continuePlaying"),
                active: st.wear_sense === "ContinuePlaying",
              },
            ].map((opt) => (
              <button
                key={opt.code}
                type="button"
                className={`radio-card ${opt.active ? "active" : ""}`}
                onClick={() => onCommand({ type: "setWearSense", mode: opt.code })}
              >
                <span>{opt.label}</span>
                {opt.active && <CheckIcon size={15} />}
              </button>
            ))}
          </div>
        </section>
      )}

      {/* GameBuds Button Mapping */}
      {payload && caps?.hasButtonMapping && (
        <section className="card">
          <div className="card-title">{t(lang, "buttonMapping")}</div>
          <div className="kv-table">
            {[
              { slot: 0, label: `${t(lang, "leftEarbud")} • ${t(lang, "singlePress")}`, val: payload.buttonLabels.leftSingle },
              { slot: 1, label: `${t(lang, "leftEarbud")} • ${t(lang, "doublePress")}`, val: payload.buttonLabels.leftDouble },
              { slot: 2, label: `${t(lang, "leftEarbud")} • ${t(lang, "triplePress")}`, val: payload.buttonLabels.leftTriple },
              { slot: 3, label: `${t(lang, "leftEarbud")} • ${t(lang, "pressHold")}`, val: payload.buttonLabels.leftHold },
              { slot: 4, label: `${t(lang, "rightEarbud")} • ${t(lang, "singlePress")}`, val: payload.buttonLabels.rightSingle },
              { slot: 5, label: `${t(lang, "rightEarbud")} • ${t(lang, "doublePress")}`, val: payload.buttonLabels.rightDouble },
              { slot: 6, label: `${t(lang, "rightEarbud")} • ${t(lang, "triplePress")}`, val: payload.buttonLabels.rightTriple },
              { slot: 7, label: `${t(lang, "rightEarbud")} • ${t(lang, "pressHold")}`, val: payload.buttonLabels.rightHold },
            ].map((row) => (
              <div
                key={row.slot}
                className="kv-row"
                style={{ cursor: "pointer" }}
                onClick={() => onCommand({ type: "cycleButtonMapping", slot: row.slot })}
              >
                <span className="kv-key">{row.label}</span>
                <span className="pill pill-purple">{row.val}</span>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Headset Appearance */}
      {payload && (
        <section className="card">
          <div className="card-title">{t(lang, "appearance")}</div>
          <div className="color-grid">
            {COLOR_OPTIONS.map((c) => (
              <button
                key={c.id}
                type="button"
                className={`color-chip ${payload.effectiveColor === c.id ? "active" : ""}`}
                onClick={() => api.setAppearanceColor(c.id)}
              >
                <span className="color-swatch" style={{ background: c.hex }} />
                {c.id.replace(/_/g, " ")}
              </button>
            ))}
          </div>
        </section>
      )}

      {/* App Preferences */}
      <section className="card">
        <div className="card-title">{t(lang, "appSection")}</div>

        <div className="card-row-between" style={{ flexWrap: "wrap", gap: 10 }}>
          <span style={{ fontSize: 13.5, fontWeight: 500 }}>{t(lang, "language")}</span>
          <select
            className="select-input"
            style={{ width: 220, maxWidth: "100%" }}
            value={appSettings.language || "auto"}
            onChange={(e) => onChangeAppSetting("language", e.target.value)}
          >
            <option value="auto">
              {t(lang, "languageAuto")} (
              {SUPPORTED_LANGS.find((l) => l.code === appSettings.systemLanguage)?.nativeName ??
                "English"}
              )
            </option>
            {SUPPORTED_LANGS.map((opt) => (
              <option key={opt.code} value={opt.code}>
                {opt.nativeName}
              </option>
            ))}
          </select>
        </div>

        <div className="divider" />

        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 13.5, fontWeight: 500 }}>{t(lang, "minimizeToTray")}</div>
            <p className="card-desc">{t(lang, "minimizeToTrayDesc")}</p>
          </div>
          <ToggleSwitch
            checked={appSettings.minimizeToTray}
            onChange={(v) => onChangeAppSetting("minimize_to_tray", v ? "true" : "false")}
          />
        </div>

        <div className="divider" />

        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 13.5, fontWeight: 500 }}>
              {t(lang, "autostartTitle")}
            </div>
            <p className="card-desc">{t(lang, "autostartDesc")}</p>
          </div>
          <ToggleSwitch
            checked={appSettings.autostartEnabled}
            onChange={(v) => onChangeAppSetting("autostart_enabled", v ? "true" : "false")}
          />
        </div>

        <div className="divider" />

        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 13.5, fontWeight: 500 }}>
              {t(lang, "autoReconnectTitle")}
            </div>
            <p className="card-desc">{t(lang, "autoReconnectDesc")}</p>
          </div>
          <ToggleSwitch
            checked={appSettings.autoReconnect}
            onChange={(v) => onChangeAppSetting("auto_reconnect", v ? "true" : "false")}
          />
        </div>

        <div className="divider" />

        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 13.5, fontWeight: 500 }}>
              {t(lang, "lowBattAlertsTitle")}
            </div>
            <p className="card-desc">{t(lang, "lowBattAlertsDesc")}</p>
          </div>
          <ToggleSwitch
            checked={appSettings.lowBatteryAlerts}
            onChange={(v) => onChangeAppSetting("low_battery_alerts", v ? "true" : "false")}
          />
        </div>

        <div className="divider" />

        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 13.5, fontWeight: 500 }}>
              {t(lang, "autoCheckUpdatesTitle")}
            </div>
            <p className="card-desc">{t(lang, "autoCheckUpdatesDesc")}</p>
          </div>
          <ToggleSwitch
            checked={appSettings.autoCheckUpdates}
            onChange={(v) => onChangeAppSetting("auto_check_updates", v ? "true" : "false")}
          />
        </div>

        <div className="divider" />

        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div style={{ fontSize: 13.5, fontWeight: 500 }}>{t(lang, "privacy")}</div>
            <p className="card-desc">{t(lang, "privacyDesc")}</p>
          </div>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={() => api.openExternalUrl("https://steelseries.com/policies/privacy")}
          >
            {t(lang, "privacyPolicy")}
          </button>
        </div>
      </section>

      {/* Connected History */}
      <section className="card">
        <div className="card-title">{t(lang, "connectedHistory")}</div>
        {history.length === 0 ? (
          <p className="card-desc">{t(lang, "noHistory")}</p>
        ) : (
          <div className="kv-table">
            {history.map((h) => (
              <div className="kv-row" key={h.id}>
                <div>
                  <div style={{ fontSize: 13.5, fontWeight: 600 }}>{h.name}</div>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                    {h.address} • {h.lastSeen}
                  </div>
                </div>
                <button
                  type="button"
                  className="icon-btn del"
                  onClick={async () => {
                    await api.forgetConnectedHistory(h.id);
                    loadHistory();
                  }}
                >
                  <TrashIcon size={15} />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Factory Reset */}
      {st && (
        <section className="card" style={{ borderColor: "rgba(255, 83, 89, 0.25)" }}>
          <div className="card-row-between" style={{ flexWrap: "wrap" }}>
            <div style={{ flex: 1, minWidth: 220 }}>
              <div className="card-title" style={{ color: "var(--red)" }}>
                {t(lang, "factoryReset")}
              </div>
              <p className="card-desc" style={{ marginTop: 4 }}>
                {t(lang, "factoryResetDesc")}
              </p>
            </div>
            {!confirmReset ? (
              <button
                type="button"
                className="btn btn-danger btn-sm"
                onClick={() => setConfirmReset(true)}
              >
                {t(lang, "factoryReset")}
              </button>
            ) : (
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setConfirmReset(false)}
                >
                  {t(lang, "cancel")}
                </button>
                <button
                  type="button"
                  className="btn btn-danger btn-sm"
                  onClick={() => {
                    setConfirmReset(false);
                    onCommand({ type: "factoryReset" });
                    onToast(t(lang, "resetDone"));
                  }}
                >
                  {t(lang, "confirmReset")}
                </button>
              </div>
            )}
          </div>
        </section>
      )}

      {/* About & Updates */}
      <section className="card">
        <div className="card-header">
          <span className="card-title">{t(lang, "about")}</span>
          <span className="pill pill-purple">v{appSettings.appVersion} • GPL-3.0</span>
        </div>
        <p className="card-desc">{t(lang, "aboutDesc")}</p>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            disabled={checkingUpdates || updating}
            onClick={onCheckUpdates}
          >
            {checkingUpdates ? t(lang, "checkingUpdates") : t(lang, "checkUpdatesBtn")}
          </button>
          {pendingUpdate && pendingUpdate.updateAvailable && (
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={updating}
              onClick={onInstallUpdate}
            >
              {t(lang, "installUpdateBtn")} (v{pendingUpdate.latestVersion})
            </button>
          )}
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={() =>
              api.openExternalUrl("https://github.com/Holorigg/open-arctis-companion")
            }
          >
            GitHub
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={() => api.openExternalUrl("https://support.steelseries.com/hc/en-us")}
          >
            {t(lang, "faqSupport")}
          </button>
        </div>
      </section>
    </>
  );
}
