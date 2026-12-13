#!/usr/bin/env python3
"""Genera el arbol hicolor del icono del tray.

El maestro (`icons/docker-tray.png`) dibuja el glifo dentro de un canvas de 48x48
pero solo ocupa 39x26: padding vertical de mas y bordes asimetricos. En la barra
el icono se dibuja a 16-24 px (con escala 2x, 32-48), asi que ese padding se
traduce en un glifo ~30% mas chico que el de los indicadores vecinos.

Aca el glifo se redibuja como geometria con las medidas del maestro y se
rasteriza por tamano. El ancho se lleva al borde del canvas: el shell escala el
pixbuf a la caja que pide, asi que sangrar el ancho es lo que da el maximo
tamano visible sin deformar.

Uso:
    python3 tools/gen-icons.py

Requisito: Pillow (`python3-pil` o `pip install pillow`).
"""

from pathlib import Path

from PIL import Image, ImageDraw

# Escalera de tamanos hicolor. 16 es lo que pide un panel a escala 1x; 32 y 48
# cubren escala 2x y 64 escala 3x sin que el tema tenga que inventar un escalado.
SIZES = (16, 22, 24, 32, 48, 64)

# Geometria del glifo en unidades del maestro, ya recortada a su caja real
# (37x25). Medida sobre el canal alpha de `icons/docker-tray.png`: cajas de 6x6
# separadas 2, cuerpo de 32x9 con radio 1.5 y aleta de cola triangular.
GLYPH_WIDTH = 37
GLYPH_HEIGHT = 25
CORNER_RADIUS = 1.5

# Esquinas superiores izquierdas de cada caja: fila de arriba 2, fila de abajo 3.
BOX = 6
ROW_TOP = 0
ROW_BOTTOM = 8
BOXES = (
    (9, ROW_TOP),
    (17, ROW_TOP),
    (9, ROW_BOTTOM),
    (17, ROW_BOTTOM),
    (25, ROW_BOTTOM),
)
BODY = (5, 16, 32, 9)  # x, y, ancho, alto
# Aleta de cola: cuña que sube hacia la izquierda. Se hunde en el cuerpo (x>5,
# y>16) a proposito, para que la esquina redondeada del cuerpo no deje una
# costura diagonal entre las dos formas.
TAIL = ((0, 12), (7, 19), (0, 19))

# Supersample con el que se rasteriza antes de bajar a cada tamano.
SUPERSAMPLE = 16

# Compensacion optica. El canvas de la barra es cuadrado (16x16) pero el glifo
# es 37x25 (1.5:1), asi que al topar el ancho quedan ~11 px de alto contra los
# ~16 de los indicadores vecinos: se ve chico aunque no sobre padding. En los
# tamanos donde el ojo no distingue la deformacion se estira un poco el alto;
# de 24 px para arriba el glifo mantiene su proporcion real.
OPTICAL_STRETCH = {16: 1.25, 22: 1.12}

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "icons" / "hicolor"
MASTER = ROOT / "icons" / "docker-tray.png"  # render de referencia a 48 px


def draw_glyph(scale: float) -> Image.Image:
    """Rasteriza el glifo en blanco sobre transparente, con `scale` px por unidad."""
    width = round(GLYPH_WIDTH * scale)
    height = round(GLYPH_HEIGHT * scale)
    image = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    white = (255, 255, 255, 255)

    x, y, w, h = BODY
    draw.rounded_rectangle(
        (x * scale, y * scale, (x + w) * scale - 1, (y + h) * scale - 1),
        radius=CORNER_RADIUS * scale,
        fill=white,
    )
    draw.polygon([(px * scale, py * scale) for px, py in TAIL], fill=white)

    for bx, by in BOXES:
        draw.rectangle(
            (bx * scale, by * scale, (bx + BOX) * scale - 1, (by + BOX) * scale - 1),
            fill=white,
        )

    return image


def render(size: int) -> Image.Image:
    """Glifo a `size` px de ancho, centrado en un canvas cuadrado de `size` px."""
    content_width = size
    stretch = OPTICAL_STRETCH.get(size, 1.0)
    content_height = max(1, round(size * GLYPH_HEIGHT / GLYPH_WIDTH * stretch))

    high = draw_glyph(SUPERSAMPLE * content_width / GLYPH_WIDTH)
    glyph = high.resize((content_width, content_height), Image.LANCZOS)

    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    canvas.paste(glyph, (0, (size - content_height) // 2))
    return canvas


def main() -> None:
    for size in SIZES:
        icon = render(size)
        target = OUTPUT / f"{size}x{size}" / "apps" / "docker-tray.png"
        target.parent.mkdir(parents=True, exist_ok=True)
        icon.save(target, "PNG", optimize=True)
        print(f"  {size:>2}x{size:<2} {target.relative_to(ROOT)}")

    render(48).save(MASTER, "PNG", optimize=True)
    print(f"   master {MASTER.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
