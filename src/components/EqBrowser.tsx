import React, { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { t, type Lang } from "../i18n";
import type { EqPresetDto, FamilyCapabilities, HeadsetState } from "../types";
import { CheckIcon, SearchIcon, StarIcon, TrashIcon } from "./Controls";

export type EqPeripheralKey = "Speaker24Ghz" | "SpeakerBt" | "Mic";

export function EqBrowser({
  lang,
  state,
  caps,
  peripheral,
  onChangePeripheral,
  onApplyPreset,
  onEditPreset,
  onToast,
}: {
  lang: Lang;
  state: HeadsetState;
  caps: FamilyCapabilities;
  peripheral: EqPeripheralKey;
  onChangePeripheral: (p: EqPeripheralKey) => void;
  onApplyPreset: (peripheral: EqPeripheralKey, preset: EqPresetDto) => Promise<void>;
  onEditPreset: (peripheral: EqPeripheralKey, presetId: string) => void;
  onToast: (msg: string, isErr?: boolean) => void;
}) {
  const [allPresets, setAllPresets] = useState<EqPresetDto[]>([]);
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<"all" | "fav">("all");
  const [filter, setFilter] = useState<"all" | "custom" | "sonar">("all");
  const [applyingId, setApplyingId] = useState<string | null>(null);

  const loadPresets = async (p: EqPeripheralKey, q: string) => {
    try {
      const list = await api.listEqPresets(p, q);
      setAllPresets(list);
    } catch (e) {
      onToast(String(e), true);
    }
  };

  useEffect(() => {
    loadPresets(peripheral, query);
  }, [peripheral, query]);

  const activeName =
    peripheral === "Speaker24Ghz"
      ? state.eq_24ghz.name
      : peripheral === "SpeakerBt"
      ? state.eq_bt.name
      : state.eq_mic.name;

  const counts = useMemo(() => {
    let custom = 0;
    let sonar = 0;
    let fav = 0;
    for (const p of allPresets) {
      if (p.isCustom) custom++;
      if (p.isSonar) sonar++;
      if (p.isFavorite) fav++;
    }
    return { all: allPresets.length, custom, sonar, fav };
  }, [allPresets]);

  const visible = useMemo(() => {
    return allPresets.filter((p) => {
      if (tab === "fav" && !p.isFavorite) return false;
      if (filter === "custom" && !p.isCustom) return false;
      if (filter === "sonar" && !p.isSonar) return false;
      return true;
    });
  }, [allPresets, tab, filter]);

  const handleToggleFav = async (e: React.MouseEvent, p: EqPresetDto) => {
    e.stopPropagation();
    const next = !p.isFavorite;
    setAllPresets((prev) =>
      prev.map((x) => (x.id === p.id ? { ...x, isFavorite: next } : x))
    );
    await api.toggleFavoritePreset(p.id, next);
  };

  const handleDelete = async (e: React.MouseEvent, p: EqPresetDto) => {
    e.stopPropagation();
    const ok = await api.deleteCustomPreset(p.id);
    if (ok) {
      setAllPresets((prev) => prev.filter((x) => x.id !== p.id));
    }
  };

  const handleSelect = async (p: EqPresetDto) => {
    if (applyingId) return;
    setApplyingId(p.id);
    try {
      await onApplyPreset(peripheral, p);
      onToast(`${t(lang, "eqApplied")}: ${p.name}`);
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setApplyingId(null);
    }
  };

  return (
    <>
      <div className="page-header">
        <h1 className="page-title">{t(lang, "eqPresets")}</h1>
        {applyingId && <span className="pill pill-green">{t(lang, "saving")}</span>}
      </div>

      {/* Target channel selector (2.4 GHz / Bluetooth / Mic) */}
      <div className="segmented">
        <button
          type="button"
          className={`seg-btn ${peripheral === "Speaker24Ghz" ? "active" : ""}`}
          onClick={() => onChangePeripheral("Speaker24Ghz")}
        >
          2.4 GHz
        </button>
        <button
          type="button"
          className={`seg-btn ${peripheral === "SpeakerBt" ? "active" : ""}`}
          onClick={() => onChangePeripheral("SpeakerBt")}
        >
          Bluetooth
        </button>
        {caps.hasMicEq && (
          <button
            type="button"
            className={`seg-btn ${peripheral === "Mic" ? "active" : ""}`}
            onClick={() => onChangePeripheral("Mic")}
          >
            {t(lang, "microphone")}
          </button>
        )}
      </div>

      {/* Search Bar */}
      <div className="search-box">
        <span style={{ color: "var(--text-muted)", display: "flex" }}>
          <SearchIcon size={16} />
        </span>
        <input
          type="text"
          className="search-input"
          placeholder={t(lang, "searchPlaceholder")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        {query && (
          <button
            type="button"
            className="icon-btn"
            style={{ width: 26, height: 26 }}
            onClick={() => setQuery("")}
          >
            ✕
          </button>
        )}
      </div>

      {/* Tabs + Filter Chips */}
      <div className="card-row-between" style={{ flexWrap: "wrap", gap: 10 }}>
        <div className="chip-row">
          <button
            type="button"
            className={`chip ${tab === "all" ? "active" : ""}`}
            onClick={() => setTab("all")}
          >
            {t(lang, "allPresets")}
          </button>
          <button
            type="button"
            className={`chip ${tab === "fav" ? "active" : ""}`}
            onClick={() => setTab("fav")}
          >
            ★ {t(lang, "favoritePresets")} ({counts.fav})
          </button>
        </div>

        <div className="chip-row">
          <button
            type="button"
            className={`chip ${filter === "all" ? "active" : ""}`}
            onClick={() => setFilter("all")}
          >
            {t(lang, "filterAll")} ({counts.all})
          </button>
          <button
            type="button"
            className={`chip ${filter === "custom" ? "active" : ""}`}
            onClick={() => setFilter("custom")}
          >
            {t(lang, "filterCustom")} ({counts.custom})
          </button>
          <button
            type="button"
            className={`chip ${filter === "sonar" ? "active" : ""}`}
            onClick={() => setFilter("sonar")}
          >
            {t(lang, "filterSonar")} ({counts.sonar})
          </button>
        </div>
      </div>

      {/* Empty States */}
      {visible.length === 0 ? (
        <section className="card" style={{ alignItems: "center", textAlign: "center", padding: 28 }}>
          <p className="card-desc">
            {filter === "custom"
              ? t(lang, "emptyCustom")
              : tab === "fav"
              ? t(lang, "emptyFav")
              : t(lang, "emptySearch")}
          </p>
          {filter === "custom" && (
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() =>
                api.openExternalUrl(
                  "https://support.steelseries.com/hc/en-us/articles/26711928075149-How-do-I-create-a-custom-equalizer-preset-in-the-Arctis-Companion-App"
                )
              }
            >
              {t(lang, "howCustomEq")}
            </button>
          )}
        </section>
      ) : (
        <div className="preset-list">
          {visible.map((p) => {
            const isSelected = p.name.toLowerCase() === (activeName || "").toLowerCase();
            return (
              <div
                key={p.id}
                className={`preset-row ${isSelected ? "selected" : ""}`}
                onClick={() => handleSelect(p)}
              >
                <div className="preset-row-left">
                  <span
                    style={{
                      width: 22,
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      color: isSelected ? "var(--green)" : "var(--text-muted)",
                    }}
                  >
                    {isSelected ? (
                      <CheckIcon size={17} />
                    ) : (
                      <span
                        style={{
                          width: 7,
                          height: 7,
                          borderRadius: "50%",
                          background: p.isCustom
                            ? "var(--blue)"
                            : p.isSonar
                            ? "var(--accent-bright)"
                            : "var(--text-disabled)",
                        }}
                      />
                    )}
                  </span>
                  <div style={{ minWidth: 0 }}>
                    <div className="preset-name">{p.name}</div>
                    <div className="preset-sub">
                      {p.isCustom
                        ? t(lang, "customPreset")
                        : p.isSonar
                        ? t(lang, "sonarPreset")
                        : t(lang, "builtinPreset")}
                    </div>
                  </div>
                </div>

                <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                  <button
                    type="button"
                    className="icon-btn"
                    title={t(lang, "editInEqEditor")}
                    onClick={(e) => {
                      e.stopPropagation();
                      onEditPreset(peripheral, p.id);
                    }}
                  >
                    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
                      <polyline points="22 12 18 12 15 21 9 3 6 12 2 12" />
                    </svg>
                  </button>
                  {p.isCustom && (
                    <button
                      type="button"
                      className="icon-btn del"
                      title={t(lang, "delete")}
                      onClick={(e) => handleDelete(e, p)}
                    >
                      <TrashIcon size={15} />
                    </button>
                  )}
                  <button
                    type="button"
                    className={`icon-btn ${p.isFavorite ? "fav" : ""}`}
                    title={t(lang, "favoritePresets")}
                    onClick={(e) => handleToggleFav(e, p)}
                  >
                    <StarIcon filled={p.isFavorite} size={17} />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
