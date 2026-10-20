//! Block: Donut chart component (SVG)
//!
//! Renders a Material You donut used for per-drive used/free visualization
//! on the Dashboard. Pure SVG — no canvas dependencies.

export function donutChart({
  percent = 0,
  size = 110,
  stroke = 10,
  color = "var(--color-primary)",
  track = "var(--color-outline)",
  valueText = "0%",
  labelText = "",
}: {
  percent?: number;
  size?: number;
  stroke?: number;
  color?: string;
  track?: string;
  valueText?: string;
  labelText?: string;
} = {}): string {
  const radius = (size - stroke) / 2;
  const cx = size / 2;
  const cy = size / 2;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference - (percent / 100) * circumference;

  return `
    <div class="donut-wrap" style="width:${size}px;height:${size}px;" aria-label="${labelText}: ${valueText}">
      <svg class="donut" viewBox="0 0 ${size} ${size}">
        <circle cx="${cx}" cy="${cy}" r="${radius}" stroke="${track}" stroke-width="${stroke}" fill="none" stroke-linecap="round" />
        <circle cx="${cx}" cy="${cy}" r="${radius}" stroke="${color}" stroke-width="${stroke}" fill="none" stroke-linecap="round" style="stroke-dasharray:${circumference};stroke-dashoffset:${offset};" />
      </svg>
      <div class="donut-label">
        <div class="donut-value">${valueText}</div>
        ${labelText ? `<div class="donut-unit">${labelText}</div>` : ""}
      </div>
    </div>
  `;
}
