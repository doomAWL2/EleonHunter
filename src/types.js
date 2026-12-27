// The 17 Eleon types, their colours and original inline SVG pictograms.
const svg = (body) =>
  `<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;

export const TYPE_ORDER = [
  "basic",
  "flora",
  "water",
  "electric",
  "fire",
  "earth",
  "dark",
  "frost",
  "air",
  "martial",
  "bug",
  "psychic",
  "metal",
  "soul",
  "fairy",
  "mystic",
  "toxic",
];

const DEFS = {
  basic: {
    label: "Basic",
    color: "#8b93a7",
    body: '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none"/>',
  },
  flora: {
    label: "Flora",
    color: "#5cc47b",
    body: '<path d="M5 19c0-8 5-13 14-14 1 9-4 14-12 14"/><path d="M5 19c3-5 7-8 11-10"/>',
  },
  water: {
    label: "Water",
    color: "#4ea5e8",
    body: '<path d="M12 3.5c3.2 3.9 6 7.2 6 10.6a6 6 0 0 1-12 0c0-3.4 2.8-6.7 6-10.6z"/>',
  },
  electric: {
    label: "Electric",
    color: "#e6bd35",
    body: '<path d="M13 3 5.5 13.5H11L10 21l8-11h-5.5z"/>',
  },
  fire: {
    label: "Fire",
    color: "#ef7b52",
    body: '<path d="M12 3c1 3.5 5 5.5 5 10.5a5 5 0 0 1-10 0c0-2 1-3.4 2-4.5.4 1.6 1.2 2.4 2.2 3C11.6 8.5 12.4 5.5 12 3z"/>',
  },
  earth: {
    label: "Earth",
    color: "#c4935a",
    body: '<path d="m3 19 6-11 4 7 2.5-4.5L21 19z"/>',
  },
  dark: {
    label: "Dark",
    color: "#9484d8",
    body: '<path d="M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z"/>',
  },
  frost: {
    label: "Frost",
    color: "#7fcbe8",
    body: '<path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5 4.2 16.5"/><path d="M12 6.5 9.8 4.7M12 6.5l2.2-1.8M12 17.5l-2.2 1.8M12 17.5l2.2 1.8"/>',
  },
  air: {
    label: "Air",
    color: "#5fc7b9",
    body: '<path d="M3 9.5h10a3 3 0 1 0-3-3"/><path d="M3 13.5h15a3 3 0 1 1-3 3"/><path d="M3 17.5h6"/>',
  },
  martial: {
    label: "Martial",
    color: "#dd6a74",
    body: '<path d="M6.5 11V7.5a1.5 1.5 0 0 1 3 0V11m0-4.5a1.5 1.5 0 0 1 3 0V11m0-3.5a1.5 1.5 0 0 1 3 0V11m0-2.5a1.5 1.5 0 0 1 3 0V14a6 6 0 0 1-6 6h-1.5a6 6 0 0 1-5-2.7L4 13.5a1.6 1.6 0 0 1 2.5-2z"/>',
  },
  bug: {
    label: "Bug",
    color: "#a4bd4c",
    body: '<ellipse cx="12" cy="14" rx="4.5" ry="5.5"/><path d="M12 8.5V6M9.5 6.5 8 4.5M14.5 6.5 16 4.5M7.5 11 4 9.5M16.5 11 20 9.5M7.5 15H4M16.5 15H20M8 18l-2.5 2M16 18l2.5 2"/>',
  },
  psychic: {
    label: "Psychic",
    color: "#dc72b6",
    body: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>',
  },
  metal: {
    label: "Metal",
    color: "#9aafc4",
    body: '<path d="M12 3.2 19.5 7.5v9L12 20.8 4.5 16.5v-9z"/><circle cx="12" cy="12" r="2.6"/>',
  },
  soul: {
    label: "Soul",
    color: "#a394ee",
    body: '<path d="M5.5 19.5V11a6.5 6.5 0 0 1 13 0v8.5l-2.2-1.8-2.2 1.8-2.2-1.8-2.2 1.8-2.2-1.8z"/><circle cx="9.7" cy="11" r="1" fill="currentColor" stroke="none"/><circle cx="14.3" cy="11" r="1" fill="currentColor" stroke="none"/>',
  },
  fairy: {
    label: "Fairy",
    color: "#ef8fc6",
    body: '<path d="m12 3.5 2.6 5.4 5.9.8-4.3 4.2 1 5.9-5.2-2.8-5.2 2.8 1-5.9L3.5 9.7l5.9-.8z"/>',
  },
  mystic: {
    label: "Mystic",
    color: "#ab7ff2",
    body: '<path d="M12 3 4.5 9.5 12 21l7.5-11.5z"/><path d="M4.5 9.5h15M12 3l-2.5 6.5L12 21l2.5-11.5z"/>',
  },
  toxic: {
    label: "Toxic",
    color: "#a76fdb",
    body: '<path d="M12 3.5a7.5 7.5 0 0 0-7.5 7.5c0 2.6 1.3 4.4 3 5.5v2a1.5 1.5 0 0 0 1.5 1.5h6a1.5 1.5 0 0 0 1.5-1.5v-2c1.7-1.1 3-2.9 3-5.5A7.5 7.5 0 0 0 12 3.5z"/><circle cx="9" cy="11" r="1.6" fill="currentColor" stroke="none"/><circle cx="15" cy="11" r="1.6" fill="currentColor" stroke="none"/><path d="M10.5 16.5v2.5M13.5 16.5v2.5"/>',
  },
};

export const TYPES = Object.fromEntries(
  Object.entries(DEFS).map(([id, d]) => [id, { id, label: d.label, color: d.color, icon: svg(d.body) }])
);

const FALLBACK = { id: "unknown", label: "Unknown", color: "#94a3b8", icon: svg('<circle cx="12" cy="12" r="8"/>') };

export function typeInfo(id) {
  return TYPES[id] || { ...FALLBACK, id };
}

function parseHex(hex) {
  let h = String(hex || "").replace("#", "").trim();
  if (h.length === 3) {
    h = h
      .split("")
      .map((c) => c + c)
      .join("");
  }
  if (h.length !== 6) return null;
  const n = parseInt(h, 16);
  if (!Number.isFinite(n)) return null;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function hexToRgba(hex, alpha = 1) {
  const rgb = parseHex(hex);
  if (!rgb) return `rgba(148,163,184,${alpha})`;
  return `rgba(${rgb[0]},${rgb[1]},${rgb[2]},${alpha})`;
}

// Mix a hex colour with white. amount 0 = original, 1 = white.
export function lighten(hex, amount = 0.35) {
  const rgb = parseHex(hex);
  if (!rgb) return "#dbe4f3";
  const a = Math.max(0, Math.min(1, amount));
  const mix = (v) => Math.round(v + (255 - v) * a);
  return `rgb(${mix(rgb[0])},${mix(rgb[1])},${mix(rgb[2])})`;
}
