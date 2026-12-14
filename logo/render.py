from PIL import Image, ImageDraw
import math, os
S = 2048  # supersample canvas, scale = S/512
k = S / 512
def P(x, y): return (x * k, y * k)
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
# background: rounded square
d.rounded_rectangle([0, 0, S - 1, S - 1], radius=110 * k, fill=(31, 58, 95, 255))
# the D: outer shape in cream, inner counter in navy (smooth edges, no stroke joins)
cream = (245, 241, 232, 255)
navy = (31, 58, 95, 255)
def dshape(left, top, bottom, radius, cx, fill):
    d.rectangle([P(left, top), P(cx, bottom)], fill=fill)
    d.pieslice([P(cx - radius, (top + bottom) / 2 - radius)[0], P(cx - radius, (top + bottom) / 2 - radius)[1],
                P(cx + radius, (top + bottom) / 2 + radius)[0], P(cx + radius, (top + bottom) / 2 + radius)[1]],
               start=-90, end=90, fill=fill)
dshape(110, 100, 412, 156, 250, cream)
dshape(150, 140, 372, 116, 250, navy)
# pencil nib inside the D: pointed tip down-left, wide shoulder up-right
nib = [P(215, 330), P(300, 180), P(340, 200)]
d.polygon(nib, fill=(242, 165, 65, 255))
# slit of the nib and the breather hole
d.line([P(215, 330), P(260, 270)], fill=(31, 58, 95, 255), width=int(10 * k))
d.ellipse([P(253, 259)[0], P(253, 259)[1], P(271, 277)[0], P(271, 277)[1]], fill=(31, 58, 95, 255))
big = img.resize((512, 512), Image.LANCZOS)
os.makedirs("logo", exist_ok=True)
big.save("logo/drawiit_logo.png")
sizes = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
for name, s in sizes.items():
    p = f"packaging/android/res/mipmap-{name}"
    os.makedirs(p, exist_ok=True)
    big.resize((s, s), Image.LANCZOS).save(f"{p}/ic_launcher.png")
big.convert("RGB").save("logo/play_store_512.png")
print("done")
