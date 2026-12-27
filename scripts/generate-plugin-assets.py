"""Generate crisp Swiss-monochrome SVG + PNG icons and 640x320 preview cards
for all 15 official MT5TickDesk plugins and template-plugin.
"""

from pathlib import Path
import json
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
APP_VERSION = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8")).get("version", "3.0.0")
INK = (23, 23, 23, 255)
INK_SOFT = (75, 85, 99, 255)
MUTED = (107, 114, 128, 255)
BG = (248, 249, 250, 255)
CARD = (255, 255, 255, 255)
SUBTLE = (243, 244, 246, 255)
BORDER = (229, 231, 235, 255)

PLUGINS = [
    ("chart-snap", "Chart Snap", "MEDIA", "#0F766E", "PNG snapshots at active zoom", "snap"),
    ("drawings-templates", "Drawings & Templates", "CHART", "#1D4ED8", "Save & restore chart objects", "draw"),
    ("export-center", "Export Center", "REPORTS", "#047857", "HTML / CSV / MD / JSON reports", "export"),
    ("hotkey-profiles", "Hotkey Profiles", "INPUT", "#374151", "Custom MT5 & Dock keybinds", "keys"),
    ("jump-slots", "Smart Jump Slots", "REPLAY", "#2563EB", "0..N configurable session jumps", "jump"),
    ("multi-file-catalog", "Multi-File Catalog", "DATA", "#4338CA", "Stitch split .ctf tick archives", "catalog"),
    ("news-calendar", "Economic News", "NEWS", "#BE123C", "92k+ offline events & edge stripe", "news"),
    ("quick-journal", "Blind Quick-Journal", "JOURNAL", "#16A34A", "3-level keyboard FSM & undo", "journal"),
    ("session-persistence", "Session Persistence", "STORAGE", "#0369A1", "Atomic saves & 10 checkpoints", "save"),
    ("sessions-overlay", "Sessions Overlay", "CHART", "#B45309", "Asia / London / NY chart lines", "sessions"),
    ("target-markers", "Target Markers", "CHART", "#D97706", "Auto-hiding vertical cue lines", "marker"),
    ("theme-calm-dark", "Calm Dark Theme", "THEME", "#111827", "CSS-only low-glare dark mode", "theme"),
    ("timezone-presets", "Timezone Presets", "TIME", "#475569", "NY Close, UTC, London & custom", "tz"),
    ("paper-trader", "Paper Trader", "TRADING", "#0F766E", "Demo-only simulated trading (OrderSend=0)", "journal"),
    ("journal-addon-trader", "Journal Trader Bridge", "ADDON", "#2563EB", "3-way Manual / Trade / Master export", "export"),
    ("template-plugin", "Starter Template", "SDK", "#6B7280", "MIT boilerplate for developers", "sdk"),
]


def hex_rgba(h: str, a: int = 255):
    h = h.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)


def load_font(size: int, bold: bool = False):
    candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf" if bold else r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arialbd.ttf" if bold else r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ]
    for p in candidates:
        if Path(p).is_file():
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def svg_glyph(kind: str, accent: str) -> str:
    stroke = "#171717"
    if kind == "snap":
        return f'<rect x="14" y="21" width="36" height="26" rx="5" stroke="{stroke}" stroke-width="3" fill="none"/><path d="M23 21l3-5h12l3 5" stroke="{stroke}" stroke-width="3" stroke-linejoin="round" fill="none"/><circle cx="32" cy="34" r="7" stroke="{accent}" stroke-width="3" fill="none"/><circle cx="43" cy="27" r="2" fill="{accent}"/>'
    if kind == "draw":
        return f'<path d="M16 44L38 22l6 6-22 22H16v-6z" stroke="{stroke}" stroke-width="3" stroke-linejoin="round" fill="none"/><path d="M34 26l6 6" stroke="{accent}" stroke-width="3"/><path d="M16 18h14" stroke="{accent}" stroke-width="3" stroke-linecap="round"/>'
    if kind == "export":
        return f'<path d="M18 16h18l10 10v22a2 2 0 0 1-2 2H18a2 2 0 0 1-2-2V18a2 2 0 0 1 2-2z" stroke="{stroke}" stroke-width="3" fill="none"/><path d="M32 42V29m0 0l-5 5m5-5l5 5" stroke="{accent}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>'
    if kind == "keys":
        return f'<rect x="12" y="20" width="40" height="26" rx="5" stroke="{stroke}" stroke-width="3" fill="none"/><rect x="18" y="26" width="6" height="6" rx="1.5" fill="{accent}"/><rect x="27" y="26" width="6" height="6" rx="1.5" fill="{stroke}"/><rect x="36" y="26" width="10" height="6" rx="1.5" fill="{stroke}"/><rect x="20" y="36" width="24" height="5" rx="1.5" fill="{stroke}"/>'
    if kind == "jump":
        return f'<path d="M16 20l14 12-14 12V20z" stroke="{stroke}" stroke-width="3" stroke-linejoin="round" fill="none"/><path d="M32 20l14 12-14 12V20z" stroke="{accent}" stroke-width="3" stroke-linejoin="round" fill="{accent}" fill-opacity="0.18"/>'
    if kind == "catalog":
        return f'<rect x="14" y="16" width="36" height="10" rx="3" stroke="{stroke}" stroke-width="3" fill="none"/><rect x="14" y="29" width="36" height="10" rx="3" stroke="{accent}" stroke-width="3" fill="none"/><rect x="14" y="42" width="24" height="8" rx="3" stroke="{stroke}" stroke-width="3" fill="none"/>'
    if kind == "news":
        return f'<rect x="14" y="16" width="36" height="32" rx="5" stroke="{stroke}" stroke-width="3" fill="none"/><path d="M14 26h36" stroke="{stroke}" stroke-width="3"/><rect x="20" y="32" width="14" height="3.5" rx="1.5" fill="{stroke}"/><rect x="20" y="39" width="10" height="3.5" rx="1.5" fill="{stroke}"/><rect x="44" y="26" width="6" height="22" rx="0" fill="{accent}"/>'
    if kind == "journal":
        return f'<rect x="16" y="14" width="32" height="36" rx="4" stroke="{stroke}" stroke-width="3" fill="none"/><rect x="22" y="22" width="20" height="4" rx="2" fill="{stroke}"/><rect x="22" y="30" width="14" height="4" rx="2" fill="{stroke}"/><rect x="16" y="44" width="10.5" height="6" fill="#DC2626"/><rect x="26.5" y="44" width="11" height="6" fill="#2563EB"/><rect x="37.5" y="44" width="10.5" height="6" fill="#16A34A"/>'
    if kind == "save":
        return f'<path d="M16 16h26l8 8v22a2 2 0 0 1-2 2H16a2 2 0 0 1-2-2V18a2 2 0 0 1 2-2z" stroke="{stroke}" stroke-width="3" fill="none"/><rect x="22" y="16" width="16" height="10" rx="2" stroke="{stroke}" stroke-width="2.5" fill="none"/><rect x="21" y="34" width="22" height="14" rx="2" stroke="{accent}" stroke-width="2.8" fill="none"/>'
    if kind == "sessions":
        return f'<rect x="14" y="22" width="10" height="24" rx="2" fill="{stroke}" fill-opacity="0.16" stroke="{stroke}" stroke-width="2.5"/><rect x="27" y="16" width="10" height="30" rx="2" fill="{accent}" fill-opacity="0.22" stroke="{accent}" stroke-width="2.5"/><rect x="40" y="26" width="10" height="20" rx="2" fill="{stroke}" fill-opacity="0.16" stroke="{stroke}" stroke-width="2.5"/>'
    if kind == "marker":
        return f'<line x1="32" y1="14" x2="32" y2="50" stroke="{accent}" stroke-width="3" stroke-dasharray="5 4"/><circle cx="32" cy="18" r="5" fill="{accent}"/><path d="M16 44l10-10 8 6 14-14" stroke="{stroke}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>'
    if kind == "theme":
        return f'<path d="M38 17a16 16 0 1 0 10 28 13 13 0 0 1-10-28z" stroke="{stroke}" stroke-width="3" fill="#111827" fill-opacity="0.12"/><circle cx="42" cy="21" r="2.5" fill="{accent}"/>'
    if kind == "tz":
        return f'<circle cx="32" cy="32" r="18" stroke="{stroke}" stroke-width="3" fill="none"/><path d="M32 21v11l8 5" stroke="{accent}" stroke-width="3" stroke-linecap="round" fill="none"/><circle cx="32" cy="32" r="2.5" fill="{stroke}"/>'
    return f'<path d="M22 22l-8 10 8 10M42 22l8 10-8 10M35 18l-6 28" stroke="{stroke}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="50" cy="14" r="4" fill="{accent}"/>'


def write_svg(path: Path, kind: str, accent: str):
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64" fill="none">
  <rect x="2" y="2" width="60" height="60" rx="14" fill="#FFFFFF" stroke="#E5E7EB" stroke-width="2"/>
  {svg_glyph(kind, accent)}
</svg>
'''
    path.write_text(svg, encoding="utf-8")


def draw_icon_png(path: Path, kind: str, accent: str):
    S = 256
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    ac = hex_rgba(accent)
    ac_soft = hex_rgba(accent, 42)
    d.rounded_rectangle([8, 8, S - 8, S - 8], radius=56, fill=CARD, outline=BORDER, width=8)

    if kind == "snap":
        d.rounded_rectangle([54, 84, 202, 188], radius=20, outline=INK, width=12)
        d.line([(92, 84), (106, 62), (150, 62), (164, 84)], fill=INK, width=12, joint="curve")
        d.ellipse([100, 108, 156, 164], outline=ac, width=12)
        d.ellipse([166, 98, 182, 114], fill=ac)
    elif kind == "draw":
        d.line([(64, 178), (156, 86), (182, 112), (90, 204), (64, 204), (64, 178)], fill=INK, width=12, joint="curve")
        d.line([(138, 104), (164, 130)], fill=ac, width=12)
        d.line([(64, 72), (126, 72)], fill=ac, width=12)
    elif kind == "export":
        d.rounded_rectangle([62, 58, 194, 200], radius=16, outline=INK, width=12)
        d.line([(128, 168), (128, 112)], fill=ac, width=12)
        d.line([(106, 134), (128, 112), (150, 134)], fill=ac, width=12, joint="curve")
    elif kind == "keys":
        d.rounded_rectangle([46, 80, 210, 184], radius=18, outline=INK, width=12)
        d.rounded_rectangle([70, 104, 98, 130], radius=5, fill=ac)
        d.rounded_rectangle([108, 104, 136, 130], radius=5, fill=INK)
        d.rounded_rectangle([146, 104, 188, 130], radius=5, fill=INK)
        d.rounded_rectangle([80, 142, 176, 162], radius=5, fill=INK)
    elif kind == "jump":
        d.polygon([(62, 78), (122, 128), (62, 178)], outline=INK, width=12)
        d.polygon([(128, 78), (188, 128), (128, 178)], fill=ac_soft, outline=ac, width=12)
    elif kind == "catalog":
        d.rounded_rectangle([54, 62, 202, 104], radius=12, outline=INK, width=11)
        d.rounded_rectangle([54, 116, 202, 158], radius=12, outline=ac, width=11)
        d.rounded_rectangle([54, 170, 154, 202], radius=12, outline=INK, width=11)
    elif kind == "news":
        d.rounded_rectangle([54, 62, 202, 194], radius=18, outline=INK, width=12)
        d.line([(54, 104), (202, 104)], fill=INK, width=10)
        d.rounded_rectangle([76, 126, 142, 142], radius=6, fill=INK)
        d.rounded_rectangle([76, 154, 124, 170], radius=6, fill=INK)
        d.rectangle([176, 108, 198, 190], fill=ac)
    elif kind == "journal":
        d.rounded_rectangle([62, 54, 194, 202], radius=16, outline=INK, width=12)
        d.rounded_rectangle([86, 86, 170, 104], radius=8, fill=INK)
        d.rounded_rectangle([86, 120, 146, 138], radius=8, fill=INK)
        d.rectangle([68, 172, 108, 196], fill=hex_rgba("#DC2626"))
        d.rectangle([108, 172, 148, 196], fill=hex_rgba("#2563EB"))
        d.rectangle([148, 172, 188, 196], fill=hex_rgba("#16A34A"))
    elif kind == "save":
        d.rounded_rectangle([56, 62, 200, 196], radius=16, outline=INK, width=12)
        d.rounded_rectangle([86, 62, 156, 104], radius=8, outline=INK, width=10)
        d.rounded_rectangle([84, 132, 172, 196], radius=8, outline=ac, width=11)
    elif kind == "sessions":
        d.rounded_rectangle([54, 90, 96, 186], radius=8, fill=(23, 23, 23, 35), outline=INK, width=10)
        d.rounded_rectangle([107, 64, 149, 186], radius=8, fill=ac_soft, outline=ac, width=10)
        d.rounded_rectangle([160, 108, 202, 186], radius=8, fill=(23, 23, 23, 35), outline=INK, width=10)
    elif kind == "marker":
        for y in range(56, 200, 26):
            d.line([(128, y), (128, min(y + 15, 200))], fill=ac, width=11)
        d.ellipse([110, 56, 146, 92], fill=ac)
        d.line([(62, 178), (104, 136), (138, 160), (194, 104)], fill=INK, width=11, joint="curve")
    elif kind == "theme":
        d.ellipse([66, 66, 190, 190], fill=(17, 24, 39, 32), outline=INK, width=12)
        d.ellipse([108, 56, 204, 152], fill=CARD)
        d.ellipse([162, 76, 186, 100], fill=ac)
    elif kind == "tz":
        d.ellipse([56, 56, 200, 200], outline=INK, width=12)
        d.line([(128, 128), (128, 84)], fill=ac, width=12)
        d.line([(128, 128), (162, 150)], fill=ac, width=12)
        d.ellipse([118, 118, 138, 138], fill=INK)
    else:
        d.line([(92, 86), (56, 128), (92, 170)], fill=INK, width=12, joint="curve")
        d.line([(164, 86), (200, 128), (164, 170)], fill=INK, width=12, joint="curve")
        d.line([(142, 72), (114, 184)], fill=ac, width=12)

    img.resize((128, 128), Image.Resampling.LANCZOS).save(path, "PNG")


def draw_preview_png(path: Path, icon_path: Path, title: str, cat: str, accent: str, desc: str, kind: str):
    W, H = 640, 320
    img = Image.new("RGBA", (W, H), BG)
    d = ImageDraw.Draw(img)
    ac = hex_rgba(accent)
    ac_soft = hex_rgba(accent, 30)

    # Subtle dot grid on right half
    for gx in range(380, W - 20, 22):
        for gy in range(24, H - 24, 22):
            d.ellipse([gx - 1, gy - 1, gx + 1, gy + 1], fill=(209, 213, 219, 170))

    # Main editorial card
    d.rounded_rectangle([20, 20, W - 20, H - 20], radius=20, fill=CARD, outline=BORDER, width=2)
    # Top slim accent bar
    d.rounded_rectangle([20, 20, 140, 26], radius=3, fill=ac)

    # Left icon
    icon = Image.open(icon_path).convert("RGBA").resize((64, 64), Image.Resampling.LANCZOS)
    img.alpha_composite(icon, (48, 52))

    # Category + MIT pill
    f_pill = load_font(12, bold=True)
    f_title = load_font(28, bold=True)
    f_desc = load_font(15, bold=False)
    f_foot = load_font(12, bold=False)

    # Blend soft accent tint cleanly onto white card (ImageDraw.RGBA overwrites alpha instead of blending)
    r, g, b, _ = ac
    ac_tint = (int(r * 0.14 + 255 * 0.86), int(g * 0.14 + 255 * 0.86), int(b * 0.14 + 255 * 0.86), 255)
    pill_w = max(68, int(d.textlength(cat, font=f_pill)) + 20)
    d.rounded_rectangle([126, 66, 126 + pill_w, 92], radius=6, fill=ac_tint)
    d.text((136, 71), cat, fill=ac, font=f_pill)
    d.rounded_rectangle([126 + pill_w + 8, 66, 126 + pill_w + 52, 92], radius=6, fill=SUBTLE)
    d.text((126 + pill_w + 19, 71), "MIT", fill=INK_SOFT, font=f_pill)

    # Title + description
    d.text((48, 138), title, fill=INK, font=f_title)
    d.text((48, 182), desc, fill=MUTED, font=f_desc)

    # Footer
    d.line([(48, 248), (350, 248)], fill=BORDER, width=1)
    d.text((48, 262), f"MT5TickDesk Official Plugin  ·  v{APP_VERSION}", fill=MUTED, font=f_foot)

    # Right schematic mock panel
    d.rounded_rectangle([394, 52, 592, 268], radius=14, fill=SUBTLE, outline=BORDER, width=2)
    d.rounded_rectangle([410, 70, 576, 102], radius=8, fill=CARD, outline=BORDER, width=1)
    d.ellipse([422, 81, 432, 91], fill=ac)
    d.rounded_rectangle([442, 82, 526, 90], radius=4, fill=INK)

    # Domain schematic bars inside mock
    if kind == "journal":
        d.rounded_rectangle([410, 118, 576, 150], radius=8, fill=CARD, outline=BORDER, width=1)
        d.rectangle([418, 140, 466, 146], fill=hex_rgba("#DC2626"))
        d.rectangle([469, 140, 520, 146], fill=hex_rgba("#2563EB"))
        d.rectangle([523, 140, 568, 146], fill=hex_rgba("#16A34A"))
        d.rounded_rectangle([410, 162, 576, 200], radius=8, fill=CARD, outline=BORDER, width=1)
        d.text((422, 173), "Sell   Setup A   TP", fill=INK, font=f_pill)
        d.rounded_rectangle([410, 212, 576, 250], radius=8, fill=INK)
        d.text((466, 224), "SAVE  (Enter)", fill=CARD, font=f_pill)
    elif kind == "news":
        for i, col in enumerate(["#DC2626", "#D97706", "#7C3AED"]):
            yy = 120 + i * 44
            d.rounded_rectangle([410, yy, 570, yy + 32], radius=7, fill=CARD, outline=BORDER, width=1)
            d.rectangle([568, yy + 2, 576, yy + 30], fill=hex_rgba(col))
            d.rounded_rectangle([422, yy + 11, 510, yy + 20], radius=4, fill=INK_SOFT)
    else:
        for i, w in enumerate([130, 96, 144, 72]):
            yy = 122 + i * 32
            d.rounded_rectangle([412, yy, 412 + w, yy + 16], radius=5, fill=ac if i == 1 else (209, 213, 219, 255))

    img.convert("RGB").save(path, "PNG", optimize=True)


def main():
    for pid, title, cat, accent, desc, kind in PLUGINS:
        pdir = ROOT / ("template-plugin" if pid == "template-plugin" else f"official-plugins/{pid}")
        assets = pdir / "assets"
        assets.mkdir(parents=True, exist_ok=True)
        svg_path = assets / "icon.svg"
        png_path = assets / "icon.png"
        prev_path = assets / "preview.png"

        write_svg(svg_path, kind, accent)
        draw_icon_png(png_path, kind, accent)
        draw_preview_png(prev_path, png_path, title, cat, accent, desc, kind)

        for mf_name in ("manifest.json", "mt5tickdesk-plugin.json"):
            mf = pdir / mf_name
            if mf.is_file():
                data = json.loads(mf.read_text(encoding="utf-8-sig"))
                data["icon"] = "assets/icon.svg"
                data["cover"] = "assets/preview.png"
                mf.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        print(f"OK {pid}: svg={svg_path.stat().st_size}B png={png_path.stat().st_size}B preview={prev_path.stat().st_size}B")


if __name__ == "__main__":
    main()
