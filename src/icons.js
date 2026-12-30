// UI icons for Eleon Hunter. All drawings are original inline SVGs (stroke: currentColor).
const s = (body) =>
  `<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;

export const icons = {
  sidebar: s('<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M9 4v16"/>'),
  chevronsLeft: s('<path d="m11.5 17-5-5 5-5"/><path d="m18 17-5-5 5-5"/>'),
  arrowLeft: s('<path d="M19 12H5"/><path d="m11 6-6 6 6 6"/>'),
  refresh: s(
    '<path d="M20 11a8 8 0 0 0-14.3-4.9L4 8"/><path d="M4 4v4h4"/><path d="M4 13a8 8 0 0 0 14.3 4.9L20 16"/><path d="M20 20v-4h-4"/>'
  ),
  book: s(
    '<path d="M4 6a2.5 2.5 0 0 1 2.5-2.5H20v14.5H6.5A2.5 2.5 0 0 0 4 20.5z"/><path d="M4 6v14.5"/><path d="M8 7.5h8"/><path d="M8 11h5"/>'
  ),
  gear: s(
    '<circle cx="12" cy="12" r="3.1"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.1-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1.1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h.01a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v.01a1.7 1.7 0 0 0 1.55 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1z"/>'
  ),
  crosshair: s(
    '<circle cx="12" cy="12" r="7"/><path d="M12 2.5V6M12 18v3.5M2.5 12H6M18 12h3.5"/><circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none"/>'
  ),
  search: s('<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.3-4.3"/>'),
  x: s('<path d="M6 6l12 12M18 6 6 18"/>'),
  play: s(
    '<path d="M8 5.4v13.2a1 1 0 0 0 1.52.85l10.6-6.6a1 1 0 0 0 0-1.7L9.52 4.55A1 1 0 0 0 8 5.4z" fill="currentColor" stroke="none"/>'
  ),
  stop: s('<rect x="6" y="6" width="12" height="12" rx="2.4" fill="currentColor" stroke="none"/>'),
  record: s('<circle cx="12" cy="12" r="6" fill="currentColor" stroke="none"/>'),
  expand: s(
    '<path d="M8.5 3.5H5.5a2 2 0 0 0-2 2v3M15.5 3.5h3a2 2 0 0 1 2 2v3M8.5 20.5h-3a2 2 0 0 1-2-2v-3M15.5 20.5h3a2 2 0 0 0 2-2v-3"/>'
  ),
  compress: s(
    '<path d="M8.5 3.5v3a2 2 0 0 1-2 2h-3M15.5 3.5v3a2 2 0 0 0 2 2h3M8.5 20.5v-3a2 2 0 0 0-2-2h-3M15.5 20.5v-3a2 2 0 0 1 2-2h3"/>'
  ),
  folder: s('<path d="M3 7.5a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
  download: s('<path d="M12 4v10.5"/><path d="m7.5 10.5 4.5 4.5 4.5-4.5"/><path d="M5 19.5h14"/>'),
  check: s('<path d="m5 12.6 4.4 4.4L19 7.6"/>'),
  lock: s('<rect x="5" y="10.5" width="14" height="10" rx="2.5"/><path d="M8 10.5V7.5a4 4 0 0 1 8 0v3"/>'),
  external: s(
    '<path d="M14 4h6v6"/><path d="M20 4 10.5 13.5"/><path d="M18 13.5V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4.5"/>'
  ),
  pin: s(
    '<path d="M12 21s-6.5-5.9-6.5-10.7a6.5 6.5 0 0 1 13 0C18.5 15.1 12 21 12 21z"/><circle cx="12" cy="10" r="2.3"/>'
  ),
  list: s('<path d="M4 6.5h16M4 12h16M4 17.5h10"/>'),
  spark: s('<path d="m12 3 2 5.2 5.2 2-5.2 2L12 17.4l-2-5.2-5.2-2 5.2-2z" fill="currentColor" stroke="none"/>'),
  logo: `<svg viewBox="0 0 32 32" width="32" height="32" fill="none" aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id="ehLogoGrad" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stop-color="#9b8cff"/>
        <stop offset="1" stop-color="#38bdf8"/>
      </linearGradient>
    </defs>
    <rect x="2" y="2" width="28" height="28" rx="9" fill="url(#ehLogoGrad)" fill-opacity=".16" stroke="url(#ehLogoGrad)" stroke-width="1.6"/>
    <circle cx="16" cy="16" r="7" stroke="url(#ehLogoGrad)" stroke-width="2"/>
    <path d="M16 5.5v3.8M16 22.7v3.8M5.5 16h3.8M22.7 16h3.8" stroke="url(#ehLogoGrad)" stroke-width="2" stroke-linecap="round"/>
    <circle cx="16" cy="16" r="2.1" fill="#38bdf8"/>
  </svg>`,
};
