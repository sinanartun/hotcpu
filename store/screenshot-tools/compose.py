import os, sys
from PIL import Image, ImageDraw, ImageFont, ImageFilter

ROOT = sys.argv[1]
OUT = os.path.join(ROOT, "store")
SRC = os.path.join(ROOT, "out")
os.makedirs(OUT, exist_ok=True)
W, H = 1920, 1080
F_BOLD = "C:/Windows/Fonts/segoeuib.ttf"
F_REG = "C:/Windows/Fonts/segoeui.ttf"


def bg():
    im = Image.new("RGB", (W, H), (12, 12, 24))
    px = im.load()
    for y in range(H):
        for x in range(0, W):
            t = x / W
            u = y / H
            r = int(12 + 28 * t * (1 - u))
            g = int(12 + 6 * u)
            b = int(26 + 40 * t + 10 * u)
            px[x, y] = (r, g, b)
    glow = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(glow)
    d.ellipse((1100, -300, 2300, 700), fill=90)
    d.ellipse((-400, 600, 700, 1500), fill=60)
    glow = glow.filter(ImageFilter.GaussianBlur(220))
    tint = Image.new("RGB", (W, H), (236, 38, 120))
    im = Image.composite(tint, im, glow.point(lambda v: v // 3))
    return im.convert("RGBA")


def load(name, radius=16, scale=1.0):
    im = Image.open(os.path.join(SRC, name + ".png")).convert("RGBA")
    if scale != 1.0:
        im = im.resize((int(im.width * scale), int(im.height * scale)), Image.LANCZOS)
    if radius:
        r = int(radius * scale)
        m = Image.new("L", (im.width * 3, im.height * 3), 0)
        ImageDraw.Draw(m).rounded_rectangle((0, 0, m.width - 1, m.height - 1), r * 3, fill=255)
        m = m.resize(im.size, Image.LANCZOS)
        im.putalpha(m)
    return im


def paste(canvas, im, x, y, shadow=True):
    if shadow:
        s = Image.new("RGBA", (im.width + 80, im.height + 80), (0, 0, 0, 0))
        a = im.split()[3].point(lambda v: v * 150 // 255)
        sh = Image.new("RGBA", im.size, (0, 0, 0, 255))
        sh.putalpha(a)
        s.paste(sh, (40, 52), sh)
        s = s.filter(ImageFilter.GaussianBlur(18))
        canvas.alpha_composite(s, (x - 40, y - 40))
    canvas.alpha_composite(im, (x, y))


def caption(canvas, title, sub, y=70):
    d = ImageDraw.Draw(canvas)
    ft = ImageFont.truetype(F_BOLD, 60)
    fs = ImageFont.truetype(F_REG, 30)
    tw = d.textlength(title, font=ft)
    d.text(((W - tw) / 2, y), title, font=ft, fill=(255, 255, 255))
    sw = d.textlength(sub, font=fs)
    d.text(((W - sw) / 2, y + 82), sub, font=fs, fill=(190, 190, 215))


def save(canvas, name):
    p = os.path.join(OUT, name)
    canvas.convert("RGB").save(p, "PNG", optimize=True)
    print(p)


# 1. Hero: the five widgets in Bento style.
c = bg()
caption(c, "Your CPU and GPU, at a glance", "Live temperature, load, clock and power on desktop widgets and the tray")
s = 1.2
names = ["cpu", "gpu", "cost", "ram", "net"]
ims = [load(f"widget_bento_{n}", scale=s) for n in names]
gap = 34
total = sum(i.width for i in ims) + gap * (len(ims) - 1)
x = (W - total) // 2
for im in ims:
    paste(c, im, x, 400 + (ims[0].height - im.height) // 2)
    x += im.width + gap
save(c, "01_widgets.png")

# 2. Style gallery: CPU widget in many styles.
c = bg()
caption(c, "15 widget styles", "From gauges and cockpits to terminal and retro dot looks", y=50)
gallery = ["gauge", "cockpit", "ringmatrix", "analogvu", "histogram", "istat", "nothing", "scifi", "terminal", "editorial"]
cells = [load(f"widget_{g}_{k}", scale=0.95) for g, k in zip(gallery, ["cpu", "gpu"] * 5)]
cols = 5
colw = max(i.width for i in cells) + 36
rows = [cells[:5], cells[5:]]
y = 300
for row in rows:
    rh = max(i.height for i in row)
    x0 = (W - colw * cols + 36) // 2
    for i, im in enumerate(row):
        paste(c, im, x0 + i * colw + (colw - 36 - im.width) // 2, y + (rh - im.height) // 2)
    y += rh + 40
save(c, "02_styles.png")

# 3-5. Settings windows.
for idx, (tab, title, sub) in enumerate([
    ("general", "Themes that match your setup", "Colour themes, tray font and refresh rate, in 29 languages"),
    ("widgets", "Know what your PC costs to run", "Session cost from measured CPU and GPU power, PSU efficiency and your monitors"),
    ("colors", "Colours that warn you early", "Set your own warm, hot and critical thresholds with smooth gradients"),
], start=3):
    c = bg()
    caption(c, title, sub, y=50)
    win = load(f"settings_{tab}", radius=8, scale=1.12)
    paste(c, win, (W - win.width) // 2, 225)
    save(c, f"0{idx}_settings_{tab}.png")

# 6. Cost, RAM and network in gauge + cockpit styles.
c = bg()
caption(c, "RAM, network and power too", "Track memory, download and upload speed, and live wall power side by side")
row1 = [load(f"widget_cockpit_{n}", scale=1.15) for n in ["cost", "ram", "net"]]
row2 = [load(f"widget_histogram_{n}", scale=1.15) for n in ["cost", "ram", "net"]]
y = 335
for row in (row1, row2):
    total = sum(i.width for i in row) + 50 * 2
    x = (W - total) // 2
    for im in row:
        paste(c, im, x, y)
        x += im.width + 50
    y += max(i.height for i in row) + 40
save(c, "06_ram_network_cost.png")

# 7. Benchmark (fixed results panel, main 123d68d).
c = bg()
caption(c, "How many Apollo computers is your PC?", "A 30-second multi-core CPU benchmark with an optional online leaderboard", y=50)
win = load("benchmark_complete", radius=8, scale=0.95)
paste(c, win, (W - win.width) // 2, 228)
save(c, "07_benchmark.png")
