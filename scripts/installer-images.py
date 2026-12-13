"""Genera las imágenes de los instaladores (NSIS) de Dockly y NodeX.

- sidebar.bmp (164×314): panel izquierdo de las páginas de bienvenida y final.
- header.bmp (150×57): esquina de la cabecera blanca de las demás páginas.

NSIS solo acepta BMP de 24 bits. Uso: python scripts/installer-images.py
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
FONTS = Path("C:/Windows/Fonts")

APPS = [
    {
        "name": "Dockly",
        "tagline": ["Docker, sin", "complicaciones."],
        "accent": (139, 124, 246),  # #8B7CF6
        "icon": ROOT / "src-tauri/icons/icon.png",
        "out": ROOT / "src-tauri/installer",
    },
    {
        "name": "NodeX",
        "tagline": ["Tus notas, conectadas", "con Claude y Dockly."],
        "accent": (94, 234, 212),  # #5EEAD4
        "icon": ROOT / "nodex/app/src-tauri/icons/icon.png",
        "out": ROOT / "nodex/app/src-tauri/installer",
    },
]

BG = (10, 10, 11)  # #0A0A0B
FG = (237, 237, 239)  # #EDEDEF
MUTED = (161, 161, 170)


def font(name: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(str(FONTS / name), size)


def glow(size: tuple[int, int], accent: tuple[int, int, int], center: tuple[float, float], radius: float) -> Image.Image:
    """Fondo oscuro con un halo suave del color de la app."""
    w, h = size
    img = Image.new("RGB", size, BG)
    px = img.load()
    cx, cy = center
    for y in range(h):
        for x in range(w):
            d = ((x - cx) ** 2 + (y - cy) ** 2) ** 0.5 / radius
            t = max(0.0, 1.0 - d) ** 2 * 0.28
            px[x, y] = tuple(round(b + (a - b) * t) for a, b in zip(accent, BG))
    return img


def centered(draw: ImageDraw.ImageDraw, y: int, text: str, f: ImageFont.FreeTypeFont, fill, width: int) -> None:
    x0, _, x1, _ = draw.textbbox((0, 0), text, font=f)
    draw.text(((width - (x1 - x0)) / 2 - x0, y), text, font=f, fill=fill)


def sidebar(app: dict) -> Image.Image:
    w, h = 164, 314
    img = glow((w, h), app["accent"], (w / 2, 112), 120)
    icon = Image.open(app["icon"]).convert("RGBA").resize((88, 88), Image.LANCZOS)
    img.paste(icon, ((w - 88) // 2, 68), icon)
    d = ImageDraw.Draw(img)
    centered(d, 172, app["name"], font("segoeuib.ttf", 24), FG, w)
    small = font("segoeui.ttf", 11)
    for i, line in enumerate(app["tagline"]):
        centered(d, 210 + i * 15, line, small, MUTED, w)
    # Línea de acento abajo.
    d.rectangle((w // 2 - 14, 268, w // 2 + 14, 269), fill=app["accent"])
    return img


def header(app: dict) -> Image.Image:
    # La cabecera del instalador es blanca: la imagen también, para fundirse.
    w, h = 150, 57
    img = Image.new("RGB", (w, h), (255, 255, 255))
    icon = Image.open(app["icon"]).convert("RGBA").resize((34, 34), Image.LANCZOS)
    img.paste(icon, (w - 34 - 12, (h - 34) // 2), icon)
    d = ImageDraw.Draw(img)
    f = font("seguisb.ttf", 16)
    x0, y0, x1, y1 = d.textbbox((0, 0), app["name"], font=f)
    d.text((w - 34 - 12 - 8 - (x1 - x0) - x0, (h - (y1 - y0)) / 2 - y0), app["name"], font=f, fill=(24, 24, 27))
    return img


for app in APPS:
    app["out"].mkdir(parents=True, exist_ok=True)
    sidebar(app).save(app["out"] / "sidebar.bmp")
    header(app).save(app["out"] / "header.bmp")
    print("ok", app["out"])
