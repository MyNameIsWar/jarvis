// Turn the Windows accent color into the reactor's CSS variables.

function hexToRgb(hex: string): [number, number, number] {
    const n = parseInt(hex.replace("#", ""), 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
    r /= 255; g /= 255; b /= 255
    const max = Math.max(r, g, b), min = Math.min(r, g, b)
    const l = (max + min) / 2
    if (max === min) return [0, 0, l]
    const d = max - min
    const s = l > 0.5 ? d / (2 - max - min) : d / (max + min)
    let h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4
    return [h / 6, s, l]
}

function hslToRgb(h: number, s: number, l: number): [number, number, number] {
    if (s === 0) return [l * 255, l * 255, l * 255].map(Math.round) as [number, number, number]
    const hue = (p: number, q: number, t: number) => {
        if (t < 0) t += 1
        if (t > 1) t -= 1
        if (t < 1 / 6) return p + (q - p) * 6 * t
        if (t < 1 / 2) return q
        if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6
        return p
    }
    const q = l < 0.5 ? l * (1 + s) : l + s - l * s
    const p = 2 * l - q
    return [hue(p, q, h + 1 / 3), hue(p, q, h), hue(p, q, h - 1 / 3)].map(v => Math.round(v * 255)) as [number, number, number]
}

const toHex = (rgb: number[]) => "#" + rgb.map(v => v.toString(16).padStart(2, "0")).join("")

/** CSS custom properties for the arc reactor; dark accents are brightened so the glow stays visible. */
export function accentVars(hex: string): string {
    const [h, s, l] = rgbToHsl(...hexToRgb(hex))
    const bright = hslToRgb(h, s < 0.1 ? s : Math.max(s, 0.35), Math.min(Math.max(l, 0.6), 0.75))
    const border = hslToRgb(h, Math.min(s, 0.6), 0.24)
    const bg = hslToRgb(h, Math.min(s, 0.75), 0.16)
    return [
        `--arc-color: ${bright.join(", ")}`,
        `--arc-glow: ${toHex(bright)}`,
        `--arc-glow-rgb: ${bright.join(", ")}`,
        `--arc-core-border: ${toHex(border)}`,
        `--arc-core-bg: ${toHex(bg)}`,
    ].join("; ")
}
