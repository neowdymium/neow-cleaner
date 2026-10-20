/** Block: Tailwind CSS configuration — Material You 2 design tokens.
 *
 * Deep AMOLED Dark is the default theme. Pure White and System Auto are
 * toggled via data-theme attributes on <html>, handled in src/style.css and
 * src/app.ts. JetBrains fonts are declared in the theme font family.
 */

const shared = {
  // Surfaces
  surface: "#0d0d0d",
  surfaceElev: "#141414",
  surfaceElev2: "#1c1c1c",
  outline: "#333332",
  outlineHover: "#4a4a4a",
  // Tonal primary (Material You cherry-ish on AMOLED black)
  primary: "#cf6679",
  primaryContainer: "#3d2428",
  primaryFixed: "#ff9eaa",
  onPrimary: "#000000",
  // Secondary / tertiary
  secondary: "#8aa4c2",
  secondaryContainer: "#2c343e",
  tertiary: "#8cb1f0",
  tertiaryContainer: "#2b334d",
  // Text
  onSurface: "#eaeaea",
  onSurfaceVariant: "#b0b0b0",
  inverseSurface: "#eaeaea",
  inverseOnSurface: "#0a0a0a",
  // Semantic
  danger: "#ff5f5f",
  success: "#6ee7b7",
  warning: "#facc15",
  shadow: "#000000",
};

const light = {
  surface: "#f5f5f7",
  surfaceElev: "#ffffff",
  surfaceElev2: "#f0f0f3",
  outline: "#d1d1d6",
  outlineHover: "#bdbdc4",
  primary: "#a64d5c",
  primaryContainer: "#f9dede",
  primaryFixed: "#7f3a46",
  onPrimary: "#ffffff",
  secondary: "#5b677c",
  secondaryContainer: "#e8ecf2",
  tertiary: "#5d7fd1",
  tertiaryContainer: "#e3eafc",
  onSurface: "#1c1c1e",
  onSurfaceVariant: "#4f4f55",
  inverseSurface: "#1c1c1e",
  inverseOnSurface: "#ffffff",
  shadow: "rgba(0,0,0,0.10)",
};

module.exports = {
  darkMode: "class",
  content: [
    "./index.html",
    "./src/**/*.ts",
  ],
  theme: {
    extend: {
      colors: {
        black: "#000000",
        surface: shared.surface,
        "surface-elev": shared.surfaceElev,
        "surface-elev2": shared.surfaceElev2,
        outline: shared.outline,
        "outline-hover": shared.outlineHover,
        primary: shared.primary,
        "primary-container": shared.primaryContainer,
        "primary-fixed": shared.primaryFixed,
        "on-primary": shared.onPrimary,
        secondary: shared.secondary,
        "secondary-container": shared.secondaryContainer,
        tertiary: shared.tertiary,
        "tertiary-container": shared.tertiaryContainer,
        "on-surface": shared.onSurface,
        "on-surface-variant": shared.onSurfaceVariant,
        "inverse-surface": shared.inverseSurface,
        "inverse-on-surface": shared.inverseOnSurface,
        danger: shared.danger,
        success: shared.success,
        warning: shared.warning,
        shadow: shared.shadow,
      },
      fontFamily: {
        body: ["var(--font-body)"],
        mono: ["var(--font-mono)"],
        display: ["var(--font-body)"],
      },
      borderRadius: {
        xs: "6px",
        sm: "10px",
        md: "16px",
        lg: "20px",
        xl: "28px",
        full: "9999px",
      },
      spacing: {
        1: "4px",
        2: "8px",
        3: "12px",
        4: "16px",
        5: "20px",
        6: "24px",
        8: "32px",
        10: "40px",
        12: "48px",
        16: "64px",
      },
      fontSize: {
        xs: ["11px", { lineHeight: "16px" }],
        sm: ["13px", { lineHeight: "20px" }],
        base: ["15px", { lineHeight: "24px" }],
        lg: ["17px", { lineHeight: "26px" }],
        xl: ["20px", { lineHeight: "32px" }],
        "2xl": ["24px", { lineHeight: "36px" }],
        "3xl": ["32px", { lineHeight: "40px" }],
        "4xl": ["40px", { lineHeight: "48px" }],
      },
      boxShadow: {
        sm: "0 1px 2px 0 var(--shadow-color)",
        md: "0 4px 6px -1px var(--shadow-color), 0 2px 4px -1px var(--shadow-color)",
        lg: "0 10px 15px -3px var(--shadow-color), 0 4px 6px -2px var(--shadow-color)",
        xl: "0 20px 25px -5px var(--shadow-color), 0 8px 10px -6px var(--shadow-color)",
      },
      transitionTimingFunction: {
        "m3": "cubic-bezier(0.2, 0, 0, 1)",
      },
    },
  },
  plugins: [],
};
