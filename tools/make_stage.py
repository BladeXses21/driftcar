#!/usr/bin/env python3
"""Картинки для маршрута «Дрифтер»: круг с надписью и человек, который ходит у машины.
make_stage.py картинка_человека шрифт.ttf   Нужны pillow, numpy, opencv-python."""
import pathlib, sys
import cv2, numpy as np
from PIL import Image, ImageDraw, ImageFont
out = pathlib.Path(__file__).resolve().parent.parent / 'assets' / 'stage'

# --- человек: вырезать, потом кадры ходьбы
a = np.array(Image.open(sys.argv[1]).convert('RGB')).astype(np.float32)
r, g, b = [cv2.GaussianBlur(a[..., k], (0, 0), 1.5) for k in range(3)]
ground = (((g - r > np.maximum(1.5, g * .05)) | (g - b > np.maximum(4, g * .10)) & (r < g + 14)) & (a.max(2) > 14)).astype(np.uint8)
ground = cv2.morphologyEx(ground, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
_, l = cv2.connectedComponents(ground, connectivity=4)
man = cv2.morphologyEx((l != l[5, 5]).astype(np.uint8), cv2.MORPH_OPEN, np.ones((7, 7), np.uint8))
_, l, st, _ = cv2.connectedComponentsWithStats(man, connectivity=4)
man = (l == 1 + st[1:, 4].argmax()).astype(np.uint8)
# просвет между ногами
ys, xs = np.where(man); x0, x1, y0, y1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
print('человек', x0, y0, x1, y1)
PAD = 46
im = np.zeros((y1 - y0 + 24, x1 - x0 + 2 * PAD, 4), np.float32)
im[12:-12, PAD:-PAD, :3] = a[y0:y1, x0:x1]; im[12:-12, PAD:-PAD, 3] = man[y0:y1, x0:x1] * 255
im[..., :3] *= im[..., 3:] / 255
H, W = im.shape[:2]
hip = int(12 + (y1 - y0) * .60); mid = 506 - x0 + PAD
yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
def warp(src, mx, my): return cv2.remap(src, mx.astype(np.float32), my.astype(np.float32), cv2.INTER_LINEAR, borderValue=0)
def over(d, s): return s + d * (1 - s[..., 3:] / 255)
def frame(phase=None, nod=0.0):
    legs = []
    for side in (0, 1):
        leg = im.copy(); leg[:hip - 6] = 0
        if side == 0: leg[:, mid:] = 0
        else: leg[:, :mid] = 0
        if phase is not None:
            p = phase + side * np.pi
            swing, lift = 24 * np.cos(p), .15 * max(0.0, np.sin(p))
            u = np.clip((yy - hip) / (H - 12 - hip), 0, 1.2)
            leg = warp(leg, xx - swing * u, hip + (yy - hip) / (1 - lift))
        legs.append(leg)
    top = im.copy(); top[hip + 4:] = 0
    up = 0 if phase is None else 5 * abs(np.sin(phase))
    neck = 12 + (y1 - y0) * .25
    k = np.clip((neck + 20 - yy) / 40, 0, 1)  # кивает только голова
    top = warp(top, xx, yy + up - nod * k)
    f = legs[0] if phase is None or np.sin(phase) < 0 else legs[1]
    e = legs[1] if f is legs[0] else legs[0]
    return over(over(f, e), top)
N = 8
fr = [frame(), frame(nod=9)] + [frame(2 * np.pi * i / N) for i in range(N)]
h = 180; w = round(W * h / H)
sheet = np.zeros((h, w * len(fr), 4), np.float32)
for i, f in enumerate(fr): sheet[:, i * w:(i + 1) * w] = cv2.resize(f, (w, h), interpolation=cv2.INTER_AREA)
al = sheet[..., 3:]
rgb = np.where(al > 0, sheet[..., :3] * 255 / np.maximum(al, 1), 0)
Image.fromarray(np.dstack([np.round(rgb / 4) * 4, al]).clip(0, 255).astype(np.uint8), 'RGBA').save(out / 'man.png', optimize=True)
print('кадр', w, h, 'кадров', len(fr))

# --- круг: светлый бетон, стёртая резина, надпись по трафарету
S = 640; rng = np.random.default_rng(11)
y, x = (np.mgrid[0:S, 0:S] + .5) / (S / 2) - 1
R = np.hypot(x, y); A = np.arctan2(y, x)
def noise(c): n = cv2.resize(rng.random((c, c)).astype(np.float32), (S, S), interpolation=cv2.INTER_CUBIC); return n
rough = .5 * noise(20) + .3 * noise(70) + .2 * noise(S // 2)
soft = lambda d: np.clip(d * S / 2 + .5, 0, 1)
col = np.zeros((S, S, 3)); alp = np.zeros((S, S))
def lay(c, m):
    global col, alp
    m = np.clip(m, 0, 1); n = m + alp * (1 - m)
    col = np.where(n[..., None] > 0, (np.array(c) * m[..., None] + col * (alp * (1 - m))[..., None]) / np.maximum(n, 1e-6)[..., None], 0); alp = n
IN = .66
lay((74, 78, 80), .45 * soft(.985 + .03 * (rough - .5) - R))                       # площадка вокруг
lay((158, 156, 148), .92 * soft(IN + .02 * (noise(40) - .5) - R))                  # светлая середина
lay((108, 106, 100), .55 * np.clip((rough - .52) * 5, 0, 1) * soft(IN - R))        # потёртости
lay((196, 193, 183), .45 * np.clip((.42 - rough) * 6, 0, 1) * soft(IN - .02 - R))
for _ in range(190):                                                                # следы шин дугами, у каждой свой центр
    q = rng.uniform(IN - .06, .97); cx, cy = rng.normal(0, .035, 2); wd = rng.uniform(.002, .007)
    rr, aa = np.hypot(x - cx, y - cy), np.arctan2(y - cy, x - cx)
    c0, half = rng.uniform(-np.pi, np.pi), rng.uniform(.3, 1.5)
    d = np.abs((aa - c0 + np.pi) % (2 * np.pi) - np.pi)
    lay((20, 21, 24), rng.uniform(.12, .45) * soft(wd - np.abs(rr - q)) * np.clip((half - d) / .3, 0, 1) * soft(.985 - R))
lay((232, 230, 222), .75 * soft(.008 - np.abs(R - IN)) * np.clip((rough - .22) * 8, 0, 1))
# надпись: наклон, потёртости, под ней два росчерка шин
F = 4; t = Image.new('L', (S * F, S * F)); d = ImageDraw.Draw(t); f = ImageFont.truetype(sys.argv[2], 1)
size = 10
while ImageFont.truetype(sys.argv[2], size).getlength('DRIFTCAR') < S * F * IN * .5 * 1.62: size += 4
f = ImageFont.truetype(sys.argv[2], size); cy = .285
d.text((S * F / 2, S * F * (.5 + cy / 2)), 'DRIFTCAR', font=f, fill=255, anchor='mm')
m = np.array(t).astype(np.float32); Y, X = np.mgrid[0:S * F, 0:S * F].astype(np.float32)
m = cv2.remap(m, X + .20 * (Y - S * F * (.5 + cy / 2)), Y, cv2.INTER_LINEAR)
m = cv2.resize(m, (S, S), interpolation=cv2.INTER_AREA) / 255
wear = np.clip((noise(90) * .6 + noise(200) * .4 - .16) * 8, .35, 1)
lay((206, 34, 30), .93 * m * wear)
for k, (o, wd) in enumerate([(.115, .012), (.150, .006)]):
    u = (x + .40) / .80; yy2 = cy + o + .035 * np.sin(u * np.pi)
    lay((206, 34, 30), .9 * soft(wd * np.clip(1.15 - u, 0, 1) - np.abs(y - yy2)) * (u > 0) * (u < 1) * wear)
px = np.dstack([np.round(col / 6) * 6, np.round(alp * 255 / 5) * 5]).clip(0, 255).astype(np.uint8)
px[alp < .02] = 0
Image.fromarray(px, 'RGBA').save(out / 'circle.png', optimize=True)
