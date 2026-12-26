import React from "react";
import { formatDiscreteLevel, t, type Lang } from "../i18n";
import type { FamilyCapabilities, HeadsetState } from "../types";
import { ChevronRightIcon, SteppedSlider, ToggleSwitch } from "./Controls";

export function MicTab({
  lang,
  state,
  caps,
  onCommand,
  onOpenMicEq,
}: {
  lang: Lang;
  state: HeadsetState;
  caps: FamilyCapabilities;
  onCommand: (cmd: Record<string, unknown>) => void;
  onOpenMicEq: () => void;
}) {
  return (
    <>
      <div className="page-header">
        <h1 className="page-title">{t(lang, "microphone")}</h1>
        <span className={`pill ${state.mic_muted ? "pill-red" : "pill-green"}`}>
          <span className="dot" />
          {state.mic_muted ? t(lang, "micMuted") : t(lang, "micActive")}
        </span>
      </div>

      {/* Microphone EQ (Nova 7 / Nova Elite / Nova Pro Omni) */}
      {caps.hasMicEq && (
        <section className="card">
          <div className="card-title">{t(lang, "micEqualizer")}</div>
          <button type="button" className="eq-trigger" onClick={onOpenMicEq}>
            <div>
              <div className="eq-trigger-name">{state.eq_mic.name || "Flat"}</div>
              <div className="eq-trigger-sub">
                {state.eq_mic.is_custom
                  ? t(lang, "customPreset")
                  : state.eq_mic.name === "Flat"
                  ? t(lang, "builtinPreset")
                  : t(lang, "sonarPreset")}
              </div>
            </div>
            <ChevronRightIcon size={18} />
          </button>
        </section>
      )}

      {/* Microphone Levels Card */}
      <section className="card">
        <div className="card-header">
          <span className="card-title">{t(lang, "micLevels")}</span>
          {caps.hasMicMuteToggle && (
            <ToggleSwitch
              checked={state.mic_muted}
              onChange={(muted) => onCommand({ type: "setMicMute", muted })}
            />
          )}
        </div>

        <SteppedSlider
          label={t(lang, "micVolume")}
          min={caps.micMin}
          max={caps.micMax}
          value={state.mic_volume}
          valueLabel={`${state.mic_volume} / ${caps.micMax}`}
          onCommit={(value) => onCommand({ type: "setMicVolume", value })}
        />

        <div className="divider" />

        <SteppedSlider
          label={caps.hasDualSidetone ? t(lang, "boomSidetone") : t(lang, "sidetone")}
          min={0}
          max={caps.sidetoneMax}
          value={state.sidetone_level}
          valueLabel={formatDiscreteLevel(lang, state.sidetone_level, caps.sidetoneMax)}
          onCommit={(value) => onCommand({ type: "setSidetone", value })}
        />

        {caps.hasDualSidetone && (
          <>
            <div className="divider" />
            <SteppedSlider
              label={t(lang, "onEarSidetone")}
              min={0}
              max={10}
              value={state.on_ear_sidetone_level}
              valueLabel={formatDiscreteLevel(lang, state.on_ear_sidetone_level, 10)}
              onCommit={(value) => onCommand({ type: "setOnEarSidetone", value })}
            />
          </>
        )}

        {caps.hasMuteLed && (
          <>
            <div className="divider" />
            <SteppedSlider
              label={t(lang, "muteLed")}
              min={0}
              max={caps.muteLedMax}
              value={state.mute_led_brightness}
              valueLabel={formatDiscreteLevel(lang, state.mute_led_brightness, caps.muteLedMax)}
              onCommit={(value) => onCommand({ type: "setMuteLedBrightness", value })}
            />
          </>
        )}
      </section>

      {/* Microphone Noise Reduction (Nova Elite / Nova Pro Omni) */}
      {caps.hasMicNr && (
        <section className="card">
          <div className="card-title">{t(lang, "micNoiseReduction")}</div>

          <div className="card-row-between">
            <span style={{ fontSize: 13.5, color: "var(--text-secondary)" }}>
              {t(lang, "boomMicNr")}
            </span>
            <ToggleSwitch
              checked={state.mic_nr_boom_enabled}
              onChange={(boomEnabled) =>
                onCommand({
                  type: "setMicNoiseReduction",
                  boom_enabled: boomEnabled,
                  boom_level: state.mic_nr_boom_level,
                  on_ear_enabled: state.mic_nr_on_ear_enabled,
                  on_ear_level: state.mic_nr_on_ear_level,
                })
              }
            />
          </div>

          {state.mic_nr_boom_enabled && (
            <SteppedSlider
              label={t(lang, "nrLevel")}
              min={0}
              max={3}
              value={state.mic_nr_boom_level}
              valueLabel={formatDiscreteLevel(lang, state.mic_nr_boom_level, 3)}
              onCommit={(boomLevel) =>
                onCommand({
                  type: "setMicNoiseReduction",
                  boom_enabled: state.mic_nr_boom_enabled,
                  boom_level: boomLevel,
                  on_ear_enabled: state.mic_nr_on_ear_enabled,
                  on_ear_level: state.mic_nr_on_ear_level,
                })
              }
            />
          )}

          {caps.hasDualSidetone && (
            <>
              <div className="divider" />
              <div className="card-row-between">
                <span style={{ fontSize: 13.5, color: "var(--text-secondary)" }}>
                  {t(lang, "onEarMicNr")}
                </span>
                <ToggleSwitch
                  checked={state.mic_nr_on_ear_enabled}
                  onChange={(onEarEnabled) =>
                    onCommand({
                      type: "setMicNoiseReduction",
                      boom_enabled: state.mic_nr_boom_enabled,
                      boom_level: state.mic_nr_boom_level,
                      on_ear_enabled: onEarEnabled,
                      on_ear_level: state.mic_nr_on_ear_level,
                    })
                  }
                />
              </div>

              {state.mic_nr_on_ear_enabled && (
                <SteppedSlider
                  label={t(lang, "nrLevel")}
                  min={0}
                  max={3}
                  value={state.mic_nr_on_ear_level}
                  valueLabel={formatDiscreteLevel(lang, state.mic_nr_on_ear_level, 3)}
                  onCommit={(onEarLevel) =>
                    onCommand({
                      type: "setMicNoiseReduction",
                      boom_enabled: state.mic_nr_boom_enabled,
                      boom_level: state.mic_nr_boom_level,
                      on_ear_enabled: state.mic_nr_on_ear_enabled,
                      on_ear_level: onEarLevel,
                    })
                  }
                />
              )}
            </>
          )}
        </section>
      )}
    </>
  );
}
