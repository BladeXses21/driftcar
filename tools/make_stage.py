#!/usr/bin/env python3
"""Картинки для маршрута «Дрифтер»: круг с надписью и человек, который ходит у машины.
make_stage.py картинка_человека шрифт.ttf   Нужны pillow, numpy, opencv-python."""
import pathlib, sys
import cv2, numpy as np
from PIL import Image, ImageDraw, ImageFont
out = pathlib.Path(__file__).resolve().parent.parent / 'assets' / 'stage'

# --- человек: вырезать, потом вид со спины. Шагает он уже в программе, см. src/stage.rs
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
g8 = Image.open(sys.argv[1]).convert('RGB').crop((392, 440, 640, 960)).resize((31, 65), Image.BOX)  # рисунок сделан клетками 8 на 8
m8 = np.array(Image.fromarray(man * 255).crop((392, 440, 640, 960)).resize((31, 65), Image.BOX)) > 127
front = np.array(g8).astype(np.float32)
front[(front.max(2) < 40) & (np.mgrid[0:65, 0:31][0] > 40) & (front[..., 1] > front[..., 0])] = (10, 9, 10)

# вид со спины: тот же силуэт, вместо лица волосы, вместо молнии и карманов гладкая спина
back, rng0 = front[:, ::-1].copy(), np.random.default_rng(3)
mb = m8[:, ::-1].copy()
R0, G0, B0 = [back[..., k] for k in range(3)]
Y8, X8 = np.mgrid[0:65, 0:31]
red = lambda v: np.array([188, 20, 27]) * v
mid8 = 16.2
for y in range(24, 40):                                    # спина между рукавами: свет сверху, тень к бокам и к поясу
    row = [x for x in range(8, 25) if mb[y, x]]
    inner = [x for x in row if 8 <= x <= 24]
    lo, hi = min([x for x in inner if back[y, x].max() > 45] or [9]), max([x for x in inner if back[y, x].max() > 45] or [23])
    for x in inner:
        if back[y, x].max() < 45 and (x < 11 or x > 21): continue  # чёрные просветы у рукавов остаются
        u = abs(x - mid8) / 8.5
        back[y, x] = red(np.clip(.86 - .34 * u ** 1.6 - .012 * (y - 24) + rng0.uniform(-.05, .05), .3, 1))
for y in range(17, 24):                                    # плечи
    for x in range(4, 28):
        if mb[y, x] and back[y, x].max() > 30 or 9 < x < 23: back[y, x] = red(np.clip(.98 - .30 * (abs(x - mid8) / 12) ** 2 - .02 * (y - 17) + rng0.uniform(-.05, .05), .3, 1))
for x in range(7, 26):                                     # кокетка
    if back[24, x].max() > 45: back[24, x] = red(.42)
for x in range(9, 24): 
    if back[36, x].max() > 45: back[36, x] = red(.40); back[37, x] = red(.62)
for y in range(37, 40): back[y, 16] = red(.45)
hair = [(12, 9, 9), (20, 14, 12), (30, 22, 19), (42, 31, 27), (54, 41, 36)]
for y in range(1, 21):                                     # волосы до лопаток, пряди сверху вниз
    half = [0, 2.2, 3.9, 5.0, 5.8, 6.3, 6.7, 7.0, 7.2, 7.4, 7.5, 7.5, 7.4, 7.2, 6.9, 6.5, 6.0, 5.5, 5.0, 4.4, 3.4][y]
    for x in range(31):
        d = abs(x - mid8)
        end = 20 - [0, 2, 1, 3, 0, 1, 2][x % 7]  # пряди кончаются на разной высоте
        if d > half + 1 or y > end: continue
        if d > half or y == 1 or y == end: back[y, x] = (8, 7, 8)
        else:
            t = np.sin((x - mid8) * 1.55 + np.sin(y * .35) * .7) * .5 + .5
            light = np.clip(1.15 - ((x - mid8 + 2.2) / 7) ** 2 - ((y - 6) / 11) ** 2, 0, 1)
            back[y, x] = hair[int(np.clip(1 + 3.2 * light * (.45 + .55 * t) + rng0.uniform(-.45, .45), 0, 4))]
        mb[y, x] = True
skin = (back[..., 0] > 105) & (back[..., 1] > 58) & (Y8 < 50)      # кисть спрятана в кармане
back[skin] = red(.5)
shoe = (Y8 >= 51) & (back.min(2) > 60); back[shoe] = (30, 29, 32)  # носок кроссовка сзади не виден
for y in range(50, 65):
    row = [x for x in range(31) if mb[y, x]]
    for part in ([x for x in row if x < 15], [x for x in row if x >= 15]):
        if y in (59, 62) and part: pass
# подошва светлой полоской по низу каждой пятки
for lo, hi in ((0, 15), (15, 31)):
    ys8 = [y for y in range(50, 65) if mb[y, lo:hi].any()]
    y = max(ys8) - 1
    for x in range(lo + 1, hi - 1):
        if mb[y, x] and mb[y, x - 1] and mb[y, x + 1]: back[y, x] = (176, 172, 164)

def big(c, m):
    c = np.dstack([c * m[..., None], m * 255.0]).astype(np.float32)
    c = np.pad(c, ((1, 1), (7, 7), (0, 0)))  # поля: ноги и корпус качаются в стороны
    return cv2.resize(c, (c.shape[1] * 6, c.shape[0] * 6), interpolation=cv2.INTER_NEAREST)
def save(f, m, name):
    q = big(f, m); al = q[..., 3:]; rgb = np.where(al > 0, q[..., :3] * 255 / np.maximum(al, 1), 0)
    Image.fromarray(np.dstack([rgb, al]).clip(0, 255).astype(np.uint8), 'RGBA').save(out / name, optimize=True)
    print(name, q.shape)
save(front, m8, 'front.png'); save(back, mb, 'back.png')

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
