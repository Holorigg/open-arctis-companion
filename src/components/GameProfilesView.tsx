import React, { useEffect, useState } from "react";
import { api } from "../api";
import { t, type Lang } from "../i18n";
import type { EqPresetDto, GameProfilesConfig } from "../types";
import { RefreshIcon, ToggleSwitch, TrashIcon } from "./Controls";

export function GameProfilesView({
  lang,
  activeGameProfile,
  onToast,
}: {
  lang: Lang;
  activeGameProfile: string | null;
  onToast: (msg: string, isErr?: boolean) => void;
}) {
  const [config, setConfig] = useState<GameProfilesConfig>({
    enabled: false,
    targetRadio: "SpeakerBt",
    defaultPresetId: "",
    defaultPresetName: "Flat",
    rules: [],
  });
  const [presets, setPresets] = useState<EqPresetDto[]>([]);
  const [processes, setProcesses] = useState<string[]>([]);
  const [newExe, setNewExe] = useState("");
  const [newPresetId, setNewPresetId] = useState("");
  const [presetSearch, setPresetSearch] = useState("");

  useEffect(() => {
    (async () => {
      const [cfg, allPresets, procs] = await Promise.all([
        api.getGameProfiles(),
        api.listEqPresets("SpeakerBt", ""),
        api.listRunningProcesses(),
      ]);
      setConfig(cfg);
      setPresets(allPresets);
      setProcesses(procs);
      if (allPresets.length > 0 && !newPresetId) {
        setNewPresetId(allPresets[0].id);
      }
    })();
  }, []);

  const persist = async (next: GameProfilesConfig) => {
    setConfig(next);
    try {
      await api.saveGameProfiles(next);
    } catch (e) {
      onToast(String(e), true);
    }
  };

  const refreshProcesses = async () => {
    const procs = await api.listRunningProcesses();
    setProcesses(procs);
  };

  const filteredPresets = presets.filter((p) =>
    p.name.toLowerCase().includes(presetSearch.trim().toLowerCase())
  );

  const addRule = async () => {
    const exe = newExe.trim();
    if (!exe) {
      onToast(t(lang, "gpToastEnterExe"), true);
      return;
    }
    const normExe = exe.toLowerCase().endsWith(".exe") ? exe : `${exe}.exe`;
    const chosen = presets.find((p) => p.id === newPresetId) ?? filteredPresets[0];
    if (!chosen) return;
    const rule = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      processName: normExe,
      presetId: chosen.id,
      presetName: chosen.name,
      enabled: true,
    };
    await persist({ ...config, rules: [...config.rules, rule] });
    setNewExe("");
    onToast(`${t(lang, "gpToastRuleAdded")}: ${normExe} → ${chosen.name}`);
  };

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">{t(lang, "gpTitle")}</h1>
          <p className="card-desc">{t(lang, "gpDesc")}</p>
        </div>
        {activeGameProfile && (
          <span className="pill pill-green">
            <span className="dot" /> {activeGameProfile}
          </span>
        )}
      </div>

      {/* Master Config Card */}
      <section className="card">
        <div className="card-row-between">
          <div style={{ minWidth: 0, flex: 1 }}>
            <div className="card-title">{t(lang, "gpEnableTitle")}</div>
            <p className="card-desc">{t(lang, "gpEnableDesc")}</p>
          </div>
          <ToggleSwitch
            checked={config.enabled}
            onChange={(enabled) => persist({ ...config, enabled })}
          />
        </div>

        <div className="divider" />

        <div className="eq-controls-grid">
          <div className="eq-field">
            <label className="eq-label">{t(lang, "gpTargetChannel")}</label>
            <div className="segmented">
              {[
                { id: "SpeakerBt" as const, lbl: "Bluetooth" },
                { id: "Speaker24Ghz" as const, lbl: "2.4 GHz" },
                { id: "Both" as const, lbl: t(lang, "gpBoth") },
              ].map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  className={`seg-btn ${config.targetRadio === opt.id ? "active" : ""}`}
                  onClick={() => persist({ ...config, targetRadio: opt.id })}
                >
                  {opt.lbl}
                </button>
              ))}
            </div>
          </div>

          <div className="eq-field">
            <label className="eq-label">{t(lang, "gpDefaultPreset")}</label>
            <select
              className="select-input"
              value={config.defaultPresetName}
              onChange={(e) => {
                const p = presets.find((x) => x.name === e.target.value);
                persist({
                  ...config,
                  defaultPresetId: p?.id ?? "",
                  defaultPresetName: e.target.value,
                });
              }}
            >
              {presets.map((p) => (
                <option key={p.id} value={p.name}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>
        </div>
      </section>

      {/* Add Rule Card */}
      <section className="card">
        <div className="card-header">
          <span className="card-title">{t(lang, "gpAddRuleTitle")}</span>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={refreshProcesses}
          >
            <RefreshIcon size={13} />
            {t(lang, "gpRefreshProcesses")}
          </button>
        </div>

        <div className="eq-controls-grid">
          <div className="eq-field">
            <label className="eq-label">{t(lang, "gpExeLabel")}</label>
            <input
              type="text"
              className="text-input"
              placeholder="cs2.exe, EscapeFromTarkov.exe..."
              value={newExe}
              onChange={(e) => setNewExe(e.target.value)}
            />
            <select
              className="select-input"
              value=""
              onChange={(e) => {
                if (e.target.value) setNewExe(e.target.value);
              }}
            >
              <option value="">{t(lang, "gpPickRunning")}</option>
              {processes.map((proc) => (
                <option key={proc} value={proc}>
                  {proc}
                </option>
              ))}
            </select>
          </div>

          <div className="eq-field">
            <label className="eq-label">{t(lang, "gpEqPresetLabel")}</label>
            <input
              type="text"
              className="text-input"
              placeholder={t(lang, "gpFilterPresets")}
              value={presetSearch}
              onChange={(e) => setPresetSearch(e.target.value)}
            />
            <select
              className="select-input"
              value={newPresetId}
              onChange={(e) => setNewPresetId(e.target.value)}
            >
              {filteredPresets.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name} {p.isCustom ? `(${t(lang, "customPreset")})` : ""}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div>
          <button type="button" className="btn btn-primary btn-sm" onClick={addRule}>
            + {t(lang, "gpAddRuleBtn")}
          </button>
        </div>
      </section>

      {/* Active Rules List */}
      <section className="card">
        <div className="card-title">
          {t(lang, "gpConfiguredRules")} ({config.rules.length})
        </div>
        {config.rules.length === 0 ? (
          <p className="card-desc">{t(lang, "gpEmptyRules")}</p>
        ) : (
          <div className="kv-table">
            {config.rules.map((r) => (
              <div className="kv-row" key={r.id}>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 13.5, fontWeight: 600 }}>{r.processName}</div>
                  <div style={{ fontSize: 12, color: "var(--accent-bright)" }}>
                    → {r.presetName}
                  </div>
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                  <ToggleSwitch
                    checked={r.enabled}
                    onChange={(enabled) =>
                      persist({
                        ...config,
                        rules: config.rules.map((x) =>
                          x.id === r.id ? { ...x, enabled } : x
                        ),
                      })
                    }
                  />
                  <button
                    type="button"
                    className="icon-btn del"
                    title={t(lang, "delete")}
                    onClick={() =>
                      persist({
                        ...config,
                        rules: config.rules.filter((x) => x.id !== r.id),
                      })
                    }
                  >
                    <TrashIcon size={15} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </>
  );
}
