"""Generate the chub-lite application icon as a multi-size ICO."""

from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
OUT = Path(__file__).resolve().parents[1] / "crates" / "chubctl" / "assets" / "chub-lite.ico"

image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
draw = ImageDraw.Draw(image)

# Rounded slate background.
margin = 48
draw.rounded_rectangle(
    (margin, margin, SIZE - margin, SIZE - margin),
    radius=220,
    fill=(16, 24, 38, 255),
    outline=(42, 58, 82, 255),
    width=14,
)

# Speaker body and cone.
draw.rounded_rectangle(
    (300, 300, 452, 724),
    radius=44,
    fill=(247, 250, 252, 255),
)
draw.polygon(
    [(452, 372), (610, 258), (610, 766), (452, 652)],
    fill=(247, 250, 252, 255),
)

# Sound waves.
for radius, width in ((112, 30), (182, 28), (252, 26)):
    draw.arc(
        (650 - radius, 512 - radius, 650 + radius, 512 + radius),
        start=-52,
        end=52,
        fill=(53, 208, 224, 255),
        width=width,
    )

# Small warm accent.
draw.ellipse((744, 744, 824, 824), fill=(255, 90, 60, 255))

image = image.resize((256, 256), Image.LANCZOS)
image.save(
    OUT,
    format="ICO",
    sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
)
print(OUT)
