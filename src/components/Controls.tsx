import React, { useEffect, useState } from "react";

export function ToggleSwitch({
  checked,
  onChange,
  disabled = false,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      className={`switch ${checked ? "on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span className="switch-thumb" />
    </button>
  );
}

export function SteppedSlider({
  label,
  min,
  max,
  value,
  valueLabel,
  onCommit,
}: {
  label: string;
  min: number;
  max: number;
  value: number;
  valueLabel?: string;
  onCommit: (next: number) => void;
}) {
  const [local, setLocal] = useState(value);
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    if (!dragging) {
      setLocal(value);
    }
  }, [value, dragging]);

  const span = Math.max(1, max - min);
  const clamped = Math.min(max, Math.max(min, local));
  const pct = ((clamped - min) / span) * 100;
  const tickCount = span <= 15 ? span + 1 : 0;

  const stepTo = (next: number) => {
    const v = Math.min(max, Math.max(min, next));
    setLocal(v);
    onCommit(v);
  };

  return (
    <div className="slider-group">
      <div className="slider-top">
        <span className="slider-label">{label}</span>
        <span className="slider-val-pill">{valueLabel ?? clamped}</span>
      </div>
      <div className="slider-controls">
        <button
          type="button"
          className="step-btn"
          disabled={clamped <= min}
          onClick={() => stepTo(clamped - 1)}
          aria-label="Decrease"
        >
          −
        </button>

        <div className="range-wrap">
          <div className="range-track-bg" />
          <div
            className="range-track-fill"
            style={{ width: `calc(${pct}% + ${((50 - pct) / 50) * 9}px)` }}
          />
          {tickCount > 0 && (
            <div className="range-ticks">
              {Array.from({ length: tickCount }, (_, i) => {
                const tickVal = min + i;
                return (
                  <span
                    key={tickVal}
                    className={`range-tick ${tickVal <= clamped ? "active" : ""}`}
                  />
                );
              })}
            </div>
          )}
          <input
            type="range"
            className="range-input"
            min={min}
            max={max}
            step={1}
            value={clamped}
            onPointerDown={() => setDragging(true)}
            onChange={(e) => setLocal(Number(e.target.value))}
            onPointerUp={(e) => {
              setDragging(false);
              onCommit(Number((e.target as HTMLInputElement).value));
            }}
            onKeyUp={(e) => {
              onCommit(Number((e.target as HTMLInputElement).value));
            }}
          />
        </div>

        <button
          type="button"
          className="step-btn"
          disabled={clamped >= max}
          onClick={() => stepTo(clamped + 1)}
          aria-label="Increase"
        >
          +
        </button>
      </div>
    </div>
  );
}

export function ChevronRightIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="9 18 15 12 9 6" />
    </svg>
  );
}

export function CheckIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="20 6 9 17 4 12" />
    </svg>
  );
}

export function StarIcon({ filled, size = 17 }: { filled: boolean; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill={filled ? "currentColor" : "none"}
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
    </svg>
  );
}

export function TrashIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="3 6 5 6 21 6" />
      <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
      <path d="M10 11v6" />
      <path d="M14 11v6" />
    </svg>
  );
}

export function SearchIcon({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="11" cy="11" r="8" />
      <line x1="21" y1="21" x2="16.65" y2="16.65" />
    </svg>
  );
}

export function RefreshIcon({ size = 15 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
      <polyline points="23 4 23 10 17 10" />
      <path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" />
    </svg>
  );
}

export function BoltIcon({ size = 13 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor">
      <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
    </svg>
  );
}
