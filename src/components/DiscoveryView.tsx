import React, { useState } from "react";
import { api } from "../api";
import { t, type Lang } from "../i18n";
import type { DiscoveredDeviceDto } from "../types";
import { RefreshIcon } from "./Controls";

const SUPPORTED_FAMILIES = [
  {
    id: "Nova7",
    title: "Arctis Nova 7 (Gen 1 & Gen 2)",
    desc: "Nova 7 / 7P / 7X / Diablo IV / WoW / Gen 2 — Qualcomm GAIA RFCOMM",
    img: "nova_7_pairing",
    guideKey: "guideNova7",
  },
  {
    id: "Nova5",
    title: "Arctis Nova 5 / 5X",
    desc: "Realtek BBPro SPP — 2.4 GHz & BT EQ, Extended Range",
    img: "nova_5_pairing",
    guideKey: "guideNova5",
  },
  {
    id: "Nova3",
    title: "Arctis Nova 3 / 3P / 3X Wireless",
    desc: "Realtek BBPro SPP — Parametric EQ, LE Audio, Mic Jack",
    img: "nova_3_device_black_pc",
    guideKey: "guideNova3",
  },
  {
    id: "GameBuds",
    title: "Arctis GameBuds / GameBuds X",
    desc: "Realtek BBPro SPP — ANC, Wear Sense, Button Mapping",
    img: "gamebuds_device_black_pc",
    guideKey: "guideGameBuds",
  },
  {
    id: "NovaElite",
    title: "Arctis Nova Elite / S&G",
    desc: "Airoha BLE/SPP — ANC, Dual Sidetone, Mic Noise Reduction",
    img: "nova_elite_pairing",
    guideKey: "guideNovaElite",
  },
  {
    id: "NovaProOmni",
    title: "Arctis Nova Pro Omni",
    desc: "Airoha BLE/SPP — ANC, 10-Band EQ, Receiver/Transmitter FW",
    img: "nova_pro_omni_selection",
    guideKey: "guideNovaProOmni",
  },
];

export function DiscoveryView({
  lang,
  btAvailable,
  devices,
  scanning,
  connectingAddr,
  onScan,
  onConnect,
  onOpenSettings,
}: {
  lang: Lang;
  btAvailable: boolean;
  devices: DiscoveredDeviceDto[];
  scanning: boolean;
  connectingAddr: string | null;
  onScan: () => void;
  onConnect: (dev: DiscoveredDeviceDto) => void;
  onOpenSettings: () => void;
}) {
  const [guideId, setGuideId] = useState<string | null>(null);
  const activeGuide = SUPPORTED_FAMILIES.find((f) => f.id === guideId);

  return (
    <div className="workspace">
      <div className="discovery-wrap">
        <div className="page-header">
          <div>
            <h1 className="page-title">{t(lang, "detectedDevices")}</h1>
            <p className="card-desc">
              Open Arctis Companion • Windows Bluetooth Native
            </p>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={scanning}
              onClick={onScan}
            >
              <RefreshIcon size={14} />
              {scanning ? t(lang, "scanning") : t(lang, "scanBt")}
            </button>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={onOpenSettings}
            >
              {t(lang, "settings")}
            </button>
          </div>
        </div>

        {!btAvailable && (
          <section className="card" style={{ borderColor: "rgba(255, 83, 89, 0.4)" }}>
            <div className="card-row-between">
              <span style={{ color: "var(--red)", fontWeight: 600 }}>
                {t(lang, "btUnavailable")}
              </span>
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => api.openExternalUrl("ms-settings:bluetooth")}
              >
                {t(lang, "openWinBt")}
              </button>
            </div>
          </section>
        )}

        {devices.length === 0 ? (
          <section className="card" style={{ alignItems: "center", textAlign: "center", padding: 32 }}>
            <img
              src="/images/device_headset_placeholder.webp"
              alt=""
              style={{ width: 88, height: 88, objectFit: "contain", opacity: 0.7 }}
            />
            <p className="card-desc" style={{ maxWidth: 460 }}>
              {t(lang, "noDevicesFound")}
            </p>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => api.openExternalUrl("ms-settings:bluetooth")}
            >
              {t(lang, "openWinBt")}
            </button>
          </section>
        ) : (
          <div className="device-grid">
            {devices.map((dev) => {
              const busy = connectingAddr === dev.address;
              return (
                <div className="device-card" key={dev.address}>
                  <img
                    src={`/images/${dev.imageStem}.webp`}
                    alt={dev.name}
                    className="device-card-img"
                  />
                  <div className="device-card-info">
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span style={{ fontWeight: 700, fontSize: 15 }}>{dev.name}</span>
                      {dev.connected && (
                        <span className="pill pill-green">
                          <span className="dot" /> BT
                        </span>
                      )}
                    </div>
                    <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                      {dev.familyLabel} • {dev.address}
                    </span>
                    <div style={{ marginTop: 6 }}>
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        disabled={connectingAddr !== null}
                        onClick={() => onConnect(dev)}
                      >
                        {busy ? t(lang, "connecting") : t(lang, "connect")}
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}

        {activeGuide && (
          <section className="card" style={{ borderColor: "var(--accent-bright)" }}>
            <div className="card-header">
              <span className="card-title">
                {t(lang, "pairingGuide")}: {activeGuide.title}
              </span>
              <button
                type="button"
                className="btn btn-secondary btn-sm"
                onClick={() => setGuideId(null)}
              >
                ✕
              </button>
            </div>
            <div style={{ display: "flex", gap: 18, alignItems: "center" }}>
              <img
                src={`/images/${activeGuide.img}.webp`}
                alt={activeGuide.title}
                style={{ width: 96, height: 96, objectFit: "contain" }}
              />
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <p style={{ fontSize: 13.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                  {t(lang, activeGuide.guideKey)}
                </p>
                <div>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    onClick={() => api.openExternalUrl("ms-settings:bluetooth")}
                  >
                    {t(lang, "openWinBt")}
                  </button>
                </div>
              </div>
            </div>
          </section>
        )}

        <div className="section-label" style={{ marginTop: 6 }}>
          {t(lang, "supportedFamilies")}
        </div>

        <div className="family-grid">
          {SUPPORTED_FAMILIES.map((f) => (
            <div
              key={f.id}
              className="card"
              style={{ padding: 14, gap: 6, cursor: "pointer" }}
              onClick={() => setGuideId(f.id === guideId ? null : f.id)}
            >
              <div style={{ fontSize: 13.5, fontWeight: 600 }}>{f.title}</div>
              <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>{f.desc}</div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
