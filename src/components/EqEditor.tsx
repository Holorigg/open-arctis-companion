import React, { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { t, type Lang } from "../i18n";
import type { EqFilterDto, FamilyCapabilities, FilterTypeName } from "../types";
import type { EqPeripheralKey } from "./EqBrowser";
import { ToggleSwitch } from "./Controls";

const FS = 48000;
const MIN_FREQ = 20;
const MAX_FREQ = 20000;
const MIN_DB = -12;
const MAX_DB = 12;
const SVG_W = 680;
const SVG_H = 240;
const PAD_L = 38;
const PAD_R = 14;
const PAD_T = 14;
const PAD_B = 26;
const PLOT_W = SVG_W - PAD_L - PAD_R;
const PLOT_H = SVG_H - PAD_T - PAD_B;

const GRID_FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const GRID_DBS = [12, 6, 0, -6, -12];

const FILTER_TYPES: { id: FilterTypeName; key: string }[] = [
  { id: "peakingEQ", key: "filterPeaking" },
  { id: "lowShelving", key: "filterLowShelf" },
  { id: "highShelving", key: "filterHighShelf" },
  { id: "lowPass", key: "filterLowPass" },
  { id: "highPass", key: "filterHighPass" },
  { id: "notchFilter", key: "filterNotch" },
];

const BAND_COLORS = [
  "#5168f4",
  "#4f8ff7",
  "#2db1fc",
  "#02ddbc",
  "#38d9a9",
  "#94d82d",
  "#faa630",
  "#ff8243",
  "#ff5359",
  "#d66bff",
];

function freqToX(f: number): number {
  const clamped = Math.max(MIN_FREQ, Math.min(MAX_FREQ, f));
  const frac = Math.log10(clamped / MIN_FREQ) / Math.log10(MAX_FREQ / MIN_FREQ);
  return PAD_L + frac * PLOT_W;
}

function xToFreq(x: number): number {
  const frac = Math.max(0, Math.min(1, (x - PAD_L) / PLOT_W));
  return Math.round(MIN_FREQ * Math.pow(MAX_FREQ / MIN_FREQ, frac));
}

function dbToY(db: number): number {
  const clamped = Math.max(MIN_DB, Math.min(MAX_DB, db));
  const frac = (MAX_DB - clamped) / (MAX_DB - MIN_DB);
  return PAD_T + frac * PLOT_H;
}

function yToDb(y: number): number {
  const frac = Math.max(0, Math.min(1, (y - PAD_T) / PLOT_H));
  const raw = MAX_DB - frac * (MAX_DB - MIN_DB);
  return Math.round(raw * 10) / 10;
}

function biquadCoeffs(flt: EqFilterDto) {
  const f = Math.max(20, Math.min(20000, flt.frequency));
  const q = Math.max(0.2, Math.min(10, flt.qFactor));
  const g = Math.max(-12, Math.min(12, flt.gain));
  const w0 = (2 * Math.PI * f) / FS;
  const cosW = Math.cos(w0);
  const sinW = Math.sin(w0);
  const alpha = sinW / (2 * q);
  const A = Math.pow(10, g / 40);

  let b0 = 1,
    b1 = 0,
    b2 = 0,
    a0 = 1,
    a1 = 0,
    a2 = 0;

  switch (flt.type) {
    case "peakingEQ":
      b0 = 1 + alpha * A;
      b1 = -2 * cosW;
      b2 = 1 - alpha * A;
      a0 = 1 + alpha / A;
      a1 = -2 * cosW;
      a2 = 1 - alpha / A;
      break;
    case "lowShelving": {
      const twoSqrtA = 2 * Math.sqrt(A) * alpha;
      b0 = A * (A + 1 - (A - 1) * cosW + twoSqrtA);
      b1 = 2 * A * (A - 1 - (A + 1) * cosW);
      b2 = A * (A + 1 - (A - 1) * cosW - twoSqrtA);
      a0 = A + 1 + (A - 1) * cosW + twoSqrtA;
      a1 = -2 * (A - 1 + (A + 1) * cosW);
      a2 = A + 1 + (A - 1) * cosW - twoSqrtA;
      break;
    }
    case "highShelving": {
      const twoSqrtA = 2 * Math.sqrt(A) * alpha;
      b0 = A * (A + 1 + (A - 1) * cosW + twoSqrtA);
      b1 = -2 * A * (A - 1 + (A + 1) * cosW);
      b2 = A * (A + 1 + (A - 1) * cosW - twoSqrtA);
      a0 = A + 1 - (A - 1) * cosW + twoSqrtA;
      a1 = 2 * (A - 1 - (A + 1) * cosW);
      a2 = A + 1 - (A - 1) * cosW - twoSqrtA;
      break;
    }
    case "lowPass":
      b0 = (1 - cosW) / 2;
      b1 = 1 - cosW;
      b2 = (1 - cosW) / 2;
      a0 = 1 + alpha;
      a1 = -2 * cosW;
      a2 = 1 - alpha;
      break;
    case "highPass":
      b0 = (1 + cosW) / 2;
      b1 = -(1 + cosW);
      b2 = (1 + cosW) / 2;
      a0 = 1 + alpha;
      a1 = -2 * cosW;
      a2 = 1 - alpha;
      break;
    case "notchFilter":
      b0 = 1;
      b1 = -2 * cosW;
      b2 = 1;
      a0 = 1 + alpha;
      a1 = -2 * cosW;
      a2 = 1 - alpha;
      break;
  }
  return {
    b0: b0 / a0,
    b1: b1 / a0,
    b2: b2 / a0,
    a1: a1 / a0,
    a2: a2 / a0,
  };
}

function evalMagnitudeDb(filters: EqFilterDto[], freq: number): number {
  const w = (2 * Math.PI * freq) / FS;
  const c1 = Math.cos(w);
  const s1 = Math.sin(w);
  const c2 = Math.cos(2 * w);
  const s2 = Math.sin(2 * w);
  let totalDb = 0;

  for (const flt of filters) {
    if (!flt.enabled) continue;
    const { b0, b1, b2, a1, a2 } = biquadCoeffs(flt);
    const nRe = b0 + b1 * c1 + b2 * c2;
    const nIm = -(b1 * s1 + b2 * s2);
    const dRe = 1 + a1 * c1 + a2 * c2;
    const dIm = -(a1 * s1 + a2 * s2);
    const mag2 = (nRe * nRe + nIm * nIm) / Math.max(1e-12, dRe * dRe + dIm * dIm);
    totalDb += 10 * Math.log10(Math.max(1e-10, mag2));
  }
  return totalDb;
}

function flatFilters(): EqFilterDto[] {
  return GRID_FREQS.map((freq) => ({
    enabled: true,
    frequency: freq,
    gain: 0,
    qFactor: 1.414,
    type: "peakingEQ",
  }));
}

function fmtFreq(f: number): string {
  return f >= 1000 ? `${(f / 1000).toFixed(f % 1000 === 0 ? 0 : 1)}k` : `${Math.round(f)}`;
}

export function EqEditor({
  lang,
  caps,
  peripheral,
  initialPresetId,
  onChangePeripheral,
  onToast,
}: {
  lang: Lang;
  caps: FamilyCapabilities;
  peripheral: EqPeripheralKey;
  initialPresetId: string | null;
  onChangePeripheral: (p: EqPeripheralKey) => void;
  onToast: (msg: string, isErr?: boolean) => void;
}) {
  const [name, setName] = useState("My Custom EQ");
  const [filters, setFilters] = useState<EqFilterDto[]>(flatFilters);
  const [selectedBand, setSelectedBand] = useState(0);
  const [applying, setApplying] = useState(false);
  const [saving, setSaving] = useState(false);
  const [showJsonModal, setShowJsonModal] = useState<"export" | "import" | null>(null);
  const [jsonText, setJsonText] = useState("");
  const [draggingIdx, setDraggingIdx] = useState<number | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);

  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const res = initialPresetId
          ? await api.getPresetFilters(peripheral, initialPresetId)
          : await api.getCurrentEqFilters(peripheral);
        if (!active) return;
        setName(res.isCustom ? res.name : `${res.name} (Custom)`);
        if (res.filters.length === 10) {
          setFilters(res.filters);
        }
      } catch (e) {
        if (active) onToast(String(e), true);
      }
    })();
    return () => {
      active = false;
    };
  }, [peripheral, initialPresetId]);

  const { linePath, areaPath } = useMemo(() => {
    const N = 220;
    const pts: [number, number][] = [];
    for (let i = 0; i <= N; i++) {
      const frac = i / N;
      const f = MIN_FREQ * Math.pow(MAX_FREQ / MIN_FREQ, frac);
      const db = evalMagnitudeDb(filters, f);
      pts.push([freqToX(f), dbToY(db)]);
    }
    const line = pts
      .map(([x, y], idx) => `${idx === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`)
      .join(" ");
    const zeroY = dbToY(0).toFixed(1);
    const area = `${line} L${pts[pts.length - 1][0].toFixed(1)},${zeroY} L${pts[0][0].toFixed(1)},${zeroY} Z`;
    return { linePath: line, areaPath: area };
  }, [filters]);

  const updateBand = (idx: number, patch: Partial<EqFilterDto>) => {
    setFilters((prev) =>
      prev.map((f, i) => (i === idx ? { ...f, ...patch } : f))
    );
  };

  const handleSvgPointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (draggingIdx === null || !svgRef.current) return;
    const rect = svgRef.current.getBoundingClientRect();
    const sx = ((e.clientX - rect.left) / rect.width) * SVG_W;
    const sy = ((e.clientY - rect.top) / rect.height) * SVG_H;
    updateBand(draggingIdx, {
      frequency: xToFreq(sx),
      gain: yToDb(sy),
      enabled: true,
    });
  };

  const handleApplyLive = async () => {
    setApplying(true);
    try {
      await api.applyCustomFilters(peripheral, name, filters);
      onToast(`${t(lang, "toastAppliedLive")}: ${name}`);
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setApplying(false);
    }
  };

  const handleSave = async () => {
    const clean = name.trim();
    if (!clean) {
      onToast(t(lang, "toastEnterPresetName"), true);
      return;
    }
    setSaving(true);
    try {
      await api.saveCustomPreset(peripheral, clean, filters);
      await api.applyCustomFilters(peripheral, clean, filters);
      onToast(`${t(lang, "toastSavedApplied")}: ${clean}`);
    } catch (e) {
      onToast(String(e), true);
    } finally {
      setSaving(false);
    }
  };

  const openExport = async () => {
    try {
      const txt = await api.exportPresetJson(peripheral, name, filters);
      setJsonText(txt);
      setShowJsonModal("export");
    } catch (e) {
      onToast(String(e), true);
    }
  };

  const confirmImport = async () => {
    try {
      const parsed = await api.parseImportedPresetJson(jsonText);
      if (parsed.filters.length === 10) {
        setFilters(parsed.filters);
        setName(parsed.name);
        setShowJsonModal(null);
        onToast(t(lang, "toastJsonLoaded"));
      }
    } catch (e) {
      onToast(String(e), true);
    }
  };

  const band = filters[selectedBand];

  return (
    <>
      <div className="page-header">
        <div>
          <h1 className="page-title">{t(lang, "eqEditorTitle")}</h1>
          <p className="card-desc">{t(lang, "eqEditorDesc")}</p>
        </div>
      </div>

      {/* Target channel */}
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

      {/* Interactive Frequency Response Graph */}
      <section className="card" style={{ padding: 14, gap: 10 }}>
        <div className="eq-svg-wrap">
          <svg
            ref={svgRef}
            viewBox={`0 0 ${SVG_W} ${SVG_H}`}
            className="eq-svg"
            onPointerMove={handleSvgPointerMove}
            onPointerUp={() => setDraggingIdx(null)}
            onPointerLeave={() => setDraggingIdx(null)}
          >
            <defs>
              <linearGradient id="eqFill" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor="#5168f4" stopOpacity="0.42" />
                <stop offset="100%" stopColor="#2db1fc" stopOpacity="0.06" />
              </linearGradient>
            </defs>

            {/* Horizontal dB grid */}
            {GRID_DBS.map((db) => {
              const y = dbToY(db);
              return (
                <g key={db}>
                  <line
                    x1={PAD_L}
                    x2={SVG_W - PAD_R}
                    y1={y}
                    y2={y}
                    stroke={db === 0 ? "rgba(208,217,246,0.28)" : "rgba(208,217,246,0.08)"}
                    strokeDasharray={db === 0 ? undefined : "3 3"}
                  />
                  <text
                    x={PAD_L - 7}
                    y={y + 3.5}
                    textAnchor="end"
                    fill="#98a1b7"
                    fontSize="10"
                    fontFamily="Inter, sans-serif"
                  >
                    {db > 0 ? `+${db}` : db}
                  </text>
                </g>
              );
            })}

            {/* Vertical Frequency grid */}
            {GRID_FREQS.map((f) => {
              const x = freqToX(f);
              return (
                <g key={f}>
                  <line
                    x1={x}
                    x2={x}
                    y1={PAD_T}
                    y2={SVG_H - PAD_B}
                    stroke="rgba(208,217,246,0.08)"
                  />
                  <text
                    x={x}
                    y={SVG_H - 8}
                    textAnchor="middle"
                    fill="#98a1b7"
                    fontSize="10"
                    fontFamily="Inter, sans-serif"
                  >
                    {fmtFreq(f)}
                  </text>
                </g>
              );
            })}

            {/* Response Curve Area & Line */}
            <path d={areaPath} fill="url(#eqFill)" />
            <path
              d={linePath}
              fill="none"
              stroke="#5168f4"
              strokeWidth="2.4"
              strokeLinejoin="round"
            />

            {/* 10 Draggable Band Nodes */}
            {filters.map((f, idx) => {
              const cx = freqToX(f.frequency);
              const cy = dbToY(f.gain);
              const active = idx === selectedBand;
              const col = BAND_COLORS[idx % BAND_COLORS.length];
              return (
                <g
                  key={idx}
                  style={{ cursor: "grab" }}
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    setSelectedBand(idx);
                    setDraggingIdx(idx);
                    (e.target as Element).setPointerCapture?.(e.pointerId);
                  }}
                  onWheel={(e) => {
                    e.preventDefault();
                    const delta = e.deltaY < 0 ? 0.15 : -0.15;
                    const nextQ = Math.round(Math.max(0.2, Math.min(10, f.qFactor + delta)) * 100) / 100;
                    updateBand(idx, { qFactor: nextQ });
                  }}
                >
                  {active && (
                    <circle cx={cx} cy={cy} r={14} fill={col} fillOpacity={0.22} />
                  )}
                  <circle
                    cx={cx}
                    cy={cy}
                    r={active ? 8.5 : 6.5}
                    fill={f.enabled ? col : "#383e4a"}
                    stroke={active ? "#ffffff" : "#171f24"}
                    strokeWidth={active ? 2.2 : 1.5}
                  />
                  <text
                    x={cx}
                    y={cy + 3.5}
                    textAnchor="middle"
                    fill="#ffffff"
                    fontSize="9"
                    fontWeight="700"
                    pointerEvents="none"
                  >
                    {idx + 1}
                  </text>
                </g>
              );
            })}
          </svg>
        </div>

        {/* 10 Band selector strip */}
        <div className="band-strip">
          {filters.map((f, idx) => {
            const active = idx === selectedBand;
            return (
              <button
                key={idx}
                type="button"
                className={`band-chip ${active ? "active" : ""} ${!f.enabled ? "muted" : ""}`}
                onClick={() => setSelectedBand(idx)}
              >
                <span className="band-chip-freq">{fmtFreq(f.frequency)}</span>
                <span
                  className="band-chip-gain"
                  style={{
                    color:
                      !f.enabled
                        ? "var(--text-disabled)"
                        : f.gain > 0
                        ? "var(--green)"
                        : f.gain < 0
                        ? "var(--orange)"
                        : "var(--text-secondary)",
                  }}
                >
                  {f.gain > 0 ? `+${f.gain.toFixed(1)}` : f.gain.toFixed(1)}
                </span>
              </button>
            );
          })}
        </div>
      </section>

      {/* Selected Band Inspector */}
      {band && (
        <section className="card">
          <div className="card-header">
            <div className="card-title-group">
              <span
                className="color-swatch"
                style={{ background: BAND_COLORS[selectedBand % BAND_COLORS.length] }}
              />
              <span className="card-title">
                {t(lang, "bandLabel")} {selectedBand + 1}
              </span>
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <span style={{ fontSize: 12.5, color: "var(--text-muted)" }}>
                {t(lang, "enabledLabel")}
              </span>
              <ToggleSwitch
                checked={band.enabled}
                onChange={(enabled) => updateBand(selectedBand, { enabled })}
              />
            </div>
          </div>

          <div className="eq-controls-grid">
            <div className="eq-field">
              <label className="eq-label">{t(lang, "filterTypeLabel")}</label>
              <select
                className="select-input"
                value={band.type}
                onChange={(e) =>
                  updateBand(selectedBand, { type: e.target.value as FilterTypeName })
                }
              >
                {FILTER_TYPES.map((ft) => (
                  <option key={ft.id} value={ft.id}>
                    {t(lang, ft.key)}
                  </option>
                ))}
              </select>
            </div>

            <div className="eq-field">
              <div className="slider-top">
                <label className="eq-label">{t(lang, "freqLabel")}</label>
                <span className="slider-val-pill">{Math.round(band.frequency)} Hz</span>
              </div>
              <input
                type="range"
                className="mini-range"
                min={Math.log10(20)}
                max={Math.log10(20000)}
                step={0.005}
                value={Math.log10(Math.max(20, Math.min(20000, band.frequency)))}
                onChange={(e) =>
                  updateBand(selectedBand, {
                    frequency: Math.round(Math.pow(10, Number(e.target.value))),
                  })
                }
              />
            </div>

            <div className="eq-field">
              <div className="slider-top">
                <label className="eq-label">{t(lang, "gainLabel")}</label>
                <span className="slider-val-pill">
                  {band.gain > 0 ? `+${band.gain.toFixed(1)}` : band.gain.toFixed(1)} dB
                </span>
              </div>
              <input
                type="range"
                className="mini-range"
                min={-12}
                max={12}
                step={0.1}
                value={band.gain}
                onChange={(e) =>
                  updateBand(selectedBand, { gain: Math.round(Number(e.target.value) * 10) / 10 })
                }
              />
            </div>

            <div className="eq-field">
              <div className="slider-top">
                <label className="eq-label">{t(lang, "qFactorLabel")}</label>
                <span className="slider-val-pill">{band.qFactor.toFixed(2)}</span>
              </div>
              <input
                type="range"
                className="mini-range"
                min={0.2}
                max={10}
                step={0.05}
                value={band.qFactor}
                onChange={(e) =>
                  updateBand(selectedBand, {
                    qFactor: Math.round(Number(e.target.value) * 100) / 100,
                  })
                }
              />
            </div>
          </div>
        </section>
      )}

      {/* Save / Live Apply / JSON Toolbar */}
      <section className="card">
        <div className="card-row-between" style={{ flexWrap: "wrap", gap: 10 }}>
          <input
            type="text"
            className="text-input"
            style={{ flex: 1, minWidth: 160 }}
            value={name}
            maxLength={60}
            placeholder={t(lang, "presetNamePlaceholder")}
            onChange={(e) => setName(e.target.value)}
          />
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={applying}
            onClick={handleApplyLive}
          >
            {applying ? t(lang, "applying") : t(lang, "applyLive")}
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            disabled={saving}
            onClick={handleSave}
          >
            {t(lang, "saveCustom")}
          </button>
        </div>

        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={() => setFilters(flatFilters())}
          >
            {t(lang, "resetFlat")}
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={openExport}
          >
            {t(lang, "exportJson")}
          </button>
          <button
            type="button"
            className="btn btn-secondary btn-sm"
            onClick={() => {
              setJsonText("");
              setShowJsonModal("import");
            }}
          >
            {t(lang, "importSonarJson")}
          </button>
        </div>
      </section>

      {showJsonModal && (
        <section className="card" style={{ borderColor: "var(--accent-bright)" }}>
          <div className="card-header">
            <span className="card-title">
              {showJsonModal === "export"
                ? t(lang, "exportModalTitle")
                : t(lang, "importModalTitle")}
            </span>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => setShowJsonModal(null)}
            >
              ✕
            </button>
          </div>
          <textarea
            className="json-area"
            rows={8}
            value={jsonText}
            readOnly={showJsonModal === "export"}
            placeholder='{"data":{"parametricEQ":{...}},"metadata":{...}}'
            onChange={(e) => setJsonText(e.target.value)}
          />
          <div style={{ display: "flex", gap: 8 }}>
            {showJsonModal === "export" ? (
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={() => {
                  navigator.clipboard?.writeText(jsonText);
                  onToast(t(lang, "toastJsonCopied"));
                }}
              >
                {t(lang, "copyJson")}
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-primary btn-sm"
                onClick={confirmImport}
              >
                {t(lang, "loadIntoEditor")}
              </button>
            )}
          </div>
        </section>
      )}
    </>
  );
}
