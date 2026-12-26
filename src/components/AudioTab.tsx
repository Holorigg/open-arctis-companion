import React from "react";
import { t, type Lang } from "../i18n";
import type { FamilyCapabilities, HeadsetState } from "../types";
import { ChevronRightIcon, SteppedSlider, ToggleSwitch } from "./Controls";

export function AudioTab({
  lang,
  state,
  caps,
  onCommand,
  onOpenEq,
}: {
  lang: Lang;
  state: HeadsetState;
  caps: FamilyCapabilities;
  onCommand: (cmd: Record<string, unknown>) => void;
  onOpenEq: (peripheral: "Speaker24Ghz" | "SpeakerBt") => void;
}) {
  const isBt = state.audio_mode === "Bluetooth";
  const activeEq = isBt ? state.eq_bt : state.eq_24ghz;
  const ncIdx =
    state.noise_control_mode === "Transparency"
      ? 1
      : state.noise_control_mode === "Anc"
      ? 2
      : 0;

  const gameVal = state.chatmix_game ?? 100;
  const chatVal = state.chatmix_chat ?? 100;
  const cmTotal = Math.max(1, gameVal + chatVal);
  const gamePct = (gameVal / cmTotal) * 100;

  return (
    <>
      <div className="page-header">
        <h1 className="page-title">{t(lang, "audio")}</h1>
        {state.is_saving && <span className="pill pill-green">{t(lang, "saving")}</span>}
      </div>

      {/* Equalizer Card */}
      <section className="card">
        <div className="card-header">
          <div className="card-title-group">
            <span className="card-title">{t(lang, "equalizer")}</span>
          </div>
        </div>

        <div className="segmented">
          <button
            type="button"
            className={`seg-btn ${!isBt ? "active" : ""}`}
            onClick={() => onCommand({ type: "setAudioMode", mode: 0 })}
          >
            2.4 GHz
          </button>
          <button
            type="button"
            className={`seg-btn ${isBt ? "active" : ""}`}
            onClick={() => onCommand({ type: "setAudioMode", mode: 1 })}
          >
            Bluetooth
          </button>
        </div>

        <button
          type="button"
          className="eq-trigger"
          onClick={() => onOpenEq(isBt ? "SpeakerBt" : "Speaker24Ghz")}
        >
          <div>
            <div className="eq-trigger-name">{activeEq.name || "Flat"}</div>
            <div className="eq-trigger-sub">
              {activeEq.is_custom
                ? t(lang, "customPreset")
                : activeEq.name === "Flat"
                ? t(lang, "builtinPreset")
                : t(lang, "sonarPreset")}
            </div>
          </div>
          <ChevronRightIcon size={18} />
        </button>

        {caps.hasEqSync && (
          <div className="card-row-between">
            <span style={{ fontSize: 13.5, color: "var(--text-secondary)" }}>
              {t(lang, "eqSync")}
            </span>
            <ToggleSwitch
              checked={state.eq_sync}
              onChange={(enabled) => onCommand({ type: "setEqSync", enabled })}
            />
          </div>
        )}
      </section>

      {/* EU Volume Limiter Card (prominent, crystal clear) */}
      <section className="card">
        <div className="card-row-between">
          <div style={{ display: "flex", flexDirection: "column", gap: 6, flex: 1 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <span className="card-title">{t(lang, "euVolumeLimiter")}</span>
              <span className={`pill ${state.volume_limiter ? "pill-orange" : "pill-green"}`}>
                {state.volume_limiter
                  ? t(lang, "euLimitedBadge")
                  : t(lang, "fullVolumeBadge")}
              </span>
            </div>
            <p className="card-desc">{t(lang, "euVolumeLimiterDesc")}</p>
          </div>
          <ToggleSwitch
            checked={state.volume_limiter}
            onChange={(enabled) => onCommand({ type: "setVolumeLimiter", enabled })}
          />
        </div>
      </section>

      {/* Noise Control (GameBuds / Nova Elite / Nova Pro Omni) */}
      {caps.hasNoiseControl && (
        <section className="card">
          <div className="card-title">{t(lang, "noiseControl")}</div>
          <div className="segmented">
            <button
              type="button"
              className={`seg-btn ${ncIdx === 0 ? "active" : ""}`}
              onClick={() => onCommand({ type: "setNoiseControlMode", mode: 0 })}
            >
              {t(lang, "off")}
            </button>
            <button
              type="button"
              className={`seg-btn ${ncIdx === 1 ? "active" : ""}`}
              onClick={() => onCommand({ type: "setNoiseControlMode", mode: 1 })}
            >
              {t(lang, "transparency")}
            </button>
            <button
              type="button"
              className={`seg-btn ${ncIdx === 2 ? "active" : ""}`}
              onClick={() => onCommand({ type: "setNoiseControlMode", mode: 2 })}
            >
              {t(lang, "anc")}
            </button>
          </div>

          {ncIdx === 2 && (
            <SteppedSlider
              label={t(lang, "ancLevel")}
              min={1}
              max={3}
              value={state.anc_level}
              valueLabel={
                state.anc_level === 1
                  ? t(lang, "low")
                  : state.anc_level === 2
                  ? t(lang, "medium")
                  : t(lang, "high")
              }
              onCommit={(level) => onCommand({ type: "setAncLevel", level })}
            />
          )}

          {ncIdx === 1 && (
            <SteppedSlider
              label={t(lang, "transparencyLevel")}
              min={1}
              max={caps.transparencyMax}
              value={state.transparency_level}
              onCommit={(level) => onCommand({ type: "setTransparencyLevel", level })}
            />
          )}
        </section>
      )}

      {/* ChatMix live dial readout (Nova 7) */}
      {caps.hasChatmix && (
        <section className="card">
          <div className="card-header">
            <span className="card-title">{t(lang, "chatMix")}</span>
            <span style={{ fontSize: 12.5, color: "var(--text-secondary)", fontWeight: 600 }}>
              {t(lang, "game")} {gameVal}% / {t(lang, "chat")} {chatVal}%
            </span>
          </div>
          <div className="chatmix-bar-wrap">
            <span style={{ fontSize: 12, color: "var(--blue)", fontWeight: 600 }}>
              {t(lang, "game")}
            </span>
            <div className="chatmix-track">
              <div className="chatmix-game" style={{ width: `${gamePct}%` }} />
              <div className="chatmix-chat" style={{ width: `${100 - gamePct}%` }} />
            </div>
            <span style={{ fontSize: 12, color: "#9ba8ff", fontWeight: 600 }}>
              {t(lang, "chat")}
            </span>
          </div>
        </section>
      )}

      {/* Master BT & 2.4 GHz Volume (GameBuds) */}
      {caps.hasMasterVolumes && (
        <section className="card">
          <div className="card-title">{t(lang, "volume")}</div>
          <SteppedSlider
            label={t(lang, "btVolume")}
            min={0}
            max={15}
            value={state.bt_volume}
            onCommit={(value) => onCommand({ type: "setBtVolume", value })}
          />
          <SteppedSlider
            label={t(lang, "vol24g")}
            min={0}
            max={15}
            value={state.vol_24ghz}
            onCommit={(value) => onCommand({ type: "set24GhzVolume", value })}
          />
        </section>
      )}

      {/* Extended Range Mode (Nova 5 & Nova 3) */}
      {caps.hasExtendedRange && (
        <section className="card">
          <div className="card-row-between">
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <span className="card-title">{t(lang, "extendedRange")}</span>
              <p className="card-desc">{t(lang, "extendedRangeDesc")}</p>
            </div>
            <ToggleSwitch
              checked={state.extended_range_mode}
              onChange={(enabled) => onCommand({ type: "setExtendedRangeMode", enabled })}
            />
          </div>
        </section>
      )}

      {/* Onboard Effects (GameBuds) */}
      {caps.hasOnboardEffects && (
        <section className="card">
          <div className="card-row-between">
            <span className="card-title">{t(lang, "onboardEffects")}</span>
            <ToggleSwitch
              checked={state.onboard_effects}
              onChange={(enabled) => onCommand({ type: "setOnboardEffects", enabled })}
            />
          </div>
        </section>
      )}
    </>
  );
}
