// Derived from Archify atlas3d.css (MIT, Copyright (c) 2026 theshyfan; portions (c) 2026 tt-a1i, (c) 2025 Cocoon AI), https://github.com/tt-a1i/archify @ 694919b
// The look of the view, as a string injected once: no bundler, no CSS import. System fonts only, so the page stays offline.

export const STYLE_ID = 'egraph-style';

export const STYLE = `
.egraph { --eg-bg: #0c0a0e; --eg-panel: #121119; --eg-line: #2b2530; --eg-ink: #f4ecef; --eg-muted: #a99ca4; --eg-faint: #75696f;
  --eg-plain: #f7e6ea; --eg-info: #ff8fb1; --eg-warning: #ff3b6b; --eg-core: #c9b8ff; --eg-focus: #ffb3c8;
  --eg-mono: ui-monospace, Menlo, Consolas, monospace; --eg-glass: rgba(20, 19, 28, .74); --eg-glass-line: rgba(255, 255, 255, .09);
  position: relative; display: flex; width: 100%; height: 100%; min-height: 0; overflow: hidden; color: var(--eg-ink); background: var(--eg-bg);
  font: 14px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; color-scheme: dark; }
.egraph :focus-visible { outline: 2px solid var(--eg-focus); outline-offset: 2px; }
.egraph button { font: inherit; }
.egraph-main { position: relative; flex: 1; min-width: 0; overflow: hidden; background: radial-gradient(60% 70% at 45% 55%, #1d1824 0%, #0f0d14 58%, #09080c 100%); }
.egraph-stage { position: absolute; inset: 0; }
.egraph-stage canvas { position: absolute; inset: 0; width: 100%; height: 100%; cursor: grab; touch-action: none; }
.egraph-labels { position: absolute; inset: 0; pointer-events: none; }
.egraph-lbl { position: absolute; left: 0; top: 0; pointer-events: auto; background: rgba(12, 10, 14, .55); border: 0; color: #e9dde2; font: 500 11px var(--eg-mono); padding: 1px 6px; border-radius: 4px; cursor: pointer; white-space: nowrap; }
.egraph-lbl.core { color: var(--eg-core); font-weight: 600; font-size: 12px; }
.egraph-lbl.hit { box-shadow: 0 0 0 1px var(--eg-focus); color: var(--eg-ink); }
.egraph-lbl.dim { opacity: .35; }
.egraph-lbl.folded { border: 1px dashed currentColor; }
.egraph-fold { margin: 6px 0 10px; background: transparent; color: var(--eg-ink); border: 1px solid var(--eg-focus); border-radius: 6px; padding: 3px 10px; font: inherit; cursor: pointer; }
.egraph-job { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 2px 10px; align-items: center; margin: 8px 0; font-size: 12px; }
.egraph-job > b { font-weight: 500; overflow-wrap: anywhere; }
.egraph-job > em { grid-column: 1; color: #a1a1aa; font: 11px var(--eg-mono); font-style: normal; }
.egraph-job .egraph-fold { grid-column: 2; grid-row: 1; margin: 0; }
.egraph-job .egraph-fold[data-egraph-action="cancel"] { grid-row: 2; }
.egraph-job .egraph-fold[disabled] { opacity: .45; cursor: default; }
.egraph-job .egraph-note, .egraph-job progress, .egraph-job .egraph-err { grid-column: 1 / -1; margin: 0; }
.egraph-job progress { width: 100%; height: 6px; accent-color: var(--eg-focus); }
.egraph-job[data-state="failed"] .egraph-err { color: var(--eg-warning); }
.egraph-lbl.on { background: var(--eg-ink); color: var(--eg-bg); }
.egraph-lbl[hidden], .egraph-layer[hidden], .egraph-tip[hidden], .egraph-focus[hidden] { display: none; }
.egraph-layer { position: absolute; left: 0; top: 0; color: rgba(255, 255, 255, .62); font: 11px var(--eg-mono); white-space: nowrap; }
.egraph-tip { position: absolute; left: 0; top: 0; max-width: 300px; pointer-events: none; background: rgba(20, 17, 23, .94); border: 1px solid var(--eg-line); border-radius: 6px; padding: 6px 9px; font: 11px/1.45 var(--eg-mono); color: var(--eg-muted); }
.egraph-tip b { display: block; color: var(--eg-ink); font-weight: 500; overflow-wrap: anywhere; }
.egraph-float { position: absolute; z-index: 3; }
.egraph-tl { top: 14px; left: 14px; }
.egraph-seg { display: inline-flex; gap: 2px; padding: 3px; border: 1px solid var(--eg-glass-line); border-radius: 12px; background: var(--eg-glass); backdrop-filter: blur(14px); }
.egraph-seg button { height: 30px; padding: 0 12px; border: 0; border-radius: 9px; background: none; color: #a1a1aa; font-size: 12.5px; font-weight: 500; cursor: pointer; }
.egraph-seg button:hover:not(:disabled) { color: var(--eg-ink); background: rgba(255, 255, 255, .07); }
.egraph-seg button:disabled { opacity: .45; cursor: default; }
.egraph-legend { left: 14px; bottom: 14px; display: flex; flex-wrap: wrap; align-items: center; gap: 6px 16px; max-width: calc(100% - 28px); padding: 7px 12px; border: 1px solid var(--eg-glass-line); border-radius: 10px; background: var(--eg-glass); backdrop-filter: blur(14px); font-size: 11.5px; color: #a1a1aa; }
.egraph-legend span { white-space: nowrap; }
.egraph-legend i { display: inline-block; width: 8px; height: 8px; border-radius: 50%; margin-right: 6px; }
.egraph-legend .thread { width: 16px; height: 0; border-radius: 0; border-top: 1px solid var(--eg-core); vertical-align: 3px; }
.egraph-hint { position: absolute; z-index: 2; right: 18px; top: 18px; max-width: 50%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-align: right; margin: 0; color: #71717a; font-size: 11.5px; pointer-events: none; }
.egraph-side { flex: none; width: 340px; box-sizing: border-box; display: flex; flex-direction: column; border-left: 1px solid #24222e; background: var(--eg-panel); }
.egraph-find { flex: none; padding: 14px 18px 12px; border-bottom: 1px solid #24222e; }
.egraph-q { box-sizing: border-box; width: 100%; height: 32px; padding: 0 10px; border: 1px solid #2a2834; border-radius: 9px; background: #1a1823; color: var(--eg-ink); font: 13px var(--eg-mono); }
.egraph-q::placeholder { color: var(--eg-faint); }
.egraph-chips { display: flex; flex-wrap: wrap; gap: 5px; margin-top: 9px; }
.egraph-chips:empty { display: none; }
.egraph-chips small { flex-basis: 100%; color: #71717a; font-size: 10.5px; letter-spacing: .04em; }
.egraph-chip { display: inline-flex; align-items: center; gap: 6px; padding: 2px 9px; border: 1px solid #2a2834; border-radius: 999px; background: #1a1823; color: #a1a1aa; font-size: 11.5px; cursor: pointer; }
.egraph-chip i { width: 7px; height: 7px; border-radius: 50%; }
.egraph-chip[aria-pressed="true"] { border-color: var(--eg-focus); color: var(--eg-ink); background: #262130; }
.egraph-hits { max-height: 190px; overflow-y: auto; overflow-x: hidden; margin-top: 8px; scrollbar-width: thin; }
.egraph-hits:empty { display: none; }
.egraph-hits .egraph-note { margin: 4px 0; }
.egraph-body { flex: 1; min-height: 0; overflow: auto; padding: 18px; scrollbar-width: thin; }
.egraph-kick { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin: 0; color: #a1a1aa; font-size: 11.5px; }
.egraph-kick i, .egraph-rel i { width: 8px; height: 8px; border-radius: 50%; }
.egraph-title { margin: 6px 0 0; font: 650 20px/1.25 system-ui, -apple-system, sans-serif; letter-spacing: -.01em; overflow-wrap: anywhere; }
.egraph-sub { margin: 3px 0 0; color: #a1a1aa; font: 12px var(--eg-mono); overflow-wrap: anywhere; }
.egraph-tiles { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin-top: 14px; }
.egraph-tiles div { padding: 9px 11px; border: 1px solid #2a2834; border-radius: 11px; background: #1a1823; }
.egraph-tiles b { display: block; font-size: 18px; font-weight: 650; font-variant-numeric: tabular-nums; }
.egraph-tiles span { color: #a1a1aa; font-size: 11px; }
.egraph-pick { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 0 0 6px; color: #a1a1aa; font-size: 11.5px; font-weight: 600; letter-spacing: .04em; }
.egraph-pick select { min-width: 0; height: 28px; padding: 0 8px; border: 1px solid var(--eg-glass-line); border-radius: 8px; background: var(--eg-glass); color: var(--eg-ink); font-size: 12px; }
.egraph-h { display: flex; justify-content: space-between; gap: 8px; margin: 20px 0 6px; color: #a1a1aa; font-size: 11.5px; font-weight: 600; letter-spacing: .04em; }
.egraph-h small { color: #71717a; font-weight: 400; letter-spacing: 0; }
.egraph-rel { display: grid; grid-template-columns: 8px minmax(0, 1fr) auto; column-gap: 10px; align-items: center; width: calc(100% + 16px); margin: 0 -8px; padding: 7px 8px; border: 0; border-radius: 9px; background: none; color: var(--eg-ink); text-align: left; font-size: 13px; cursor: pointer; }
.egraph-rel:hover { background: rgba(255, 255, 255, .06); }
.egraph-rel span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.egraph-rel em { color: #a1a1aa; font: 11px var(--eg-mono); font-style: normal; white-space: nowrap; }
.egraph-uri { display: block; margin: 0; padding: 8px 10px; border: 1px solid #2a2834; border-radius: 10px; background: #1a1823; color: #d4d4d8; font: 11.5px var(--eg-mono); overflow-wrap: anywhere; }
a.egraph-uri { color: var(--eg-core); }
.egraph-code { max-height: 360px; margin: 0; padding: 8px 10px; overflow: auto; border: 1px solid #2a2834; border-radius: 10px; background: #1a1823; color: #d4d4d8; font: 11.5px/1.5 var(--eg-mono); white-space: pre; tab-size: 4; }
.egraph-ann { width: 100%; table-layout: fixed; border-collapse: collapse; font: 11.5px var(--eg-mono); }
.egraph-ann th, .egraph-ann td { padding: 3px 6px 3px 0; text-align: left; font-weight: 400; vertical-align: top; overflow-wrap: anywhere; }
.egraph-ann th { color: #a1a1aa; }
.egraph-ann tr > :first-child { width: 36%; }
.egraph-ann td { color: var(--eg-ink); font-variant-numeric: tabular-nums; }
.egraph-ns, .egraph-err { display: grid; gap: 1px; margin: 6px 0; font-size: 12px; }
.egraph-ns span, .egraph-err span, .egraph-err em { color: #a1a1aa; font: 11px var(--eg-mono); font-style: normal; overflow-wrap: anywhere; }
.egraph-err[data-kind="panic"], .egraph-err[data-kind="error"] { color: var(--eg-warning); }
.egraph-ann-row { display: flex; gap: 5px; margin-top: 9px; }
.egraph-ann-row select, .egraph-ann-row input { min-width: 0; height: 28px; border: 1px solid #2a2834; border-radius: 8px; background: #1a1823; color: var(--eg-ink); font: 11.5px var(--eg-mono); }
.egraph-ann-row select { flex: 1 1 55%; }
.egraph-ann-row input { flex: 1 1 45%; padding: 0 8px; }
.egraph-note { margin: 14px 0 0; color: #a1a1aa; font-size: 11.5px; line-height: 1.6; }
.egraph-note.bad { color: var(--eg-warning); }
.egraph-fallback { padding: 40px; color: var(--eg-muted); }
@media (max-width: 900px) { .egraph-side { width: 260px; } .egraph-hint, .egraph-legend span:nth-child(n+4) { display: none; } }
@media (prefers-reduced-motion: reduce) { .egraph * { transition: none !important; animation: none !important; } }
`;
