import React from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { t, type Lang } from "../i18n";

export function TitleBar({
  lang,
  deviceName,
}: {
  lang: Lang;
  deviceName?: string;
}) {
  const win = getCurrentWindow();

  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="titlebar-brand">
        <img src="/icons/logo.png" alt="" className="titlebar-logo" />
        <span className="titlebar-title">Open Arctis Companion</span>
        {deviceName && <span className="titlebar-badge">{deviceName}</span>}
      </div>

      <div className="titlebar-controls">
        <button
          type="button"
          className="titlebar-btn"
          title={t(lang, "winMinimize")}
          onClick={() => win.minimize()}
        >
          <svg width="11" height="11" viewBox="0 0 12 12">
            <rect x="1" y="5.5" width="10" height="1.2" fill="currentColor" />
          </svg>
        </button>
        <button
          type="button"
          className="titlebar-btn"
          title={t(lang, "winMaximize")}
          onClick={() => win.toggleMaximize()}
        >
          <svg width="11" height="11" viewBox="0 0 12 12" fill="none">
            <rect x="1.5" y="1.5" width="9" height="9" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
        <button
          type="button"
          className="titlebar-btn close"
          title={t(lang, "winClose")}
          onClick={() => win.close()}
        >
          <svg width="11" height="11" viewBox="0 0 12 12">
            <path
              d="M1.5 1.5L10.5 10.5M10.5 1.5L1.5 10.5"
              stroke="currentColor"
              strokeWidth="1.3"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>
    </header>
  );
}
