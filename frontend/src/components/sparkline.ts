//! Block: Sparkline component (SVG)
//!
//! Compact history plot used by the System Optimizer performance dashboard.
//! Pure SVG — no canvas dependencies — and it degrades to a flat line when
//! there is not enough history yet.

export function sparkline({
  values = [],
  width = 260,
  height = 56,
  color = "var(--color-primary)",
  max = 100,
}: {
  values?: number[];
  width?: number;
  height?: number;
  color?: string;
  max?: number;
} = {}): string {
  if (values.length < 2) {
    return `<svg class="spark" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" aria-hidden="true">
      <line x1="0" y1="${height - 1}" x2="${width}" y2="${height - 1}" stroke="var(--color-outline)" stroke-width="1" />
    </svg>`;
  }

  const ceiling = max > 0 ? max : 100;
  const step = width / (values.length - 1);
  const points = values.map((value, index) => {
    const clamped = Math.max(0, Math.min(ceiling, value));
    const x = index * step;
    const y = height - (clamped / ceiling) * (height - 4) - 2;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });

  const line = points.join(" ");
  const area = `0,${height} ${line} ${width},${height}`;
  const gradientId = `spark-${Math.abs(hashCode(line))}`;

  return `<svg class="spark" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" aria-hidden="true">
    <defs>
      <linearGradient id="${gradientId}" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="${color}" stop-opacity="0.35" />
        <stop offset="100%" stop-color="${color}" stop-opacity="0" />
      </linearGradient>
    </defs>
    <polygon points="${area}" fill="url(#${gradientId})" />
    <polyline points="${line}" fill="none" stroke="${color}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" />
  </svg>`;
}

function hashCode(value: string): number {
  let hash = 0;
  for (let i = 0; i < value.length; i++) {
    hash = (hash << 5) - hash + value.charCodeAt(i);
    hash |= 0;
  }
  return hash;
}
