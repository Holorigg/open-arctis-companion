import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";

// Disable native WebView2/Edge browser right-click context menu everywhere
document.addEventListener(
  "contextmenu",
  (e) => {
    e.preventDefault();
  },
  { capture: true }
);

// Prevent browser-like image/element dragging
document.addEventListener(
  "dragstart",
  (e) => {
    if (e.target instanceof HTMLImageElement) {
      e.preventDefault();
    }
  },
  { capture: true }
);

// Suppress browser-only keyboard shortcuts (Refresh, Print, Save, Find, Back/Forward, Zoom, DevTools)
window.addEventListener(
  "keydown",
  (e) => {
    const key = e.key.toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;

    if (
      e.key === "F3" ||
      e.key === "F5" ||
      e.key === "F7" ||
      e.key === "F12" ||
      (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) ||
      (ctrl &&
        (key === "r" ||
          key === "p" ||
          key === "s" ||
          key === "u" ||
          key === "f" ||
          key === "g" ||
          key === "j" ||
          key === "+" ||
          key === "=" ||
          key === "-" ||
          key === "0")) ||
      (ctrl && e.shiftKey && (key === "i" || key === "j" || key === "c" || key === "r"))
    ) {
      e.preventDefault();
    }
  },
  { capture: true }
);

// Prevent Ctrl + Mouse Wheel browser zoom
window.addEventListener(
  "wheel",
  (e) => {
    if (e.ctrlKey) {
      e.preventDefault();
    }
  },
  { passive: false }
);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
