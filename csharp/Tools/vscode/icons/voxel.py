# The ASL file icons as game items: a voxel block whose faces are 7x7 tiles, the letters A (top), S (left) and L (right)
# set in them as pixel-font tiles. Everything comes from formulas:
#
#   projection  P(x, y, z) = (8 + 7(x - y), 1 + 3.5(x + y) + 7(1 - z))      2:1 pixel-art isometric, x y z in [0, 1];
#               a face is 7 units across, so each of its 7 tiles is one pixel wide at 16 px
#   light       l = normalize(0.25, 0.55, 1); a face's light k = n . l (top n = z, left n = y, right n = x)
#   lightness   L = 0.18 + 0.55 k + 0.06 (1 - v) + 0.035 h(i, j, f)          v the tile's depth down the face
#   texture     h = 2 fract(sin(12.9898 i + 78.233 j + 37.719 f) 43758.5453) - 1   (the shader hash)
#   colour      hsl(hue, saturation, L) -> rgb
import colorsys
import math

S = 7.0                  # a face's size in units (7 tiles of one)
N = 7                    # tiles a side
LIGHT = (0.25, 0.55, 1.0)
GAP = -0.02             # tiles overlap a little: no seams between them, no hairlines where they meet
TOP = 'vx'

FONT = {
    'A': ['.###.', '#...#', '#####', '#...#', '#...#'],
    'S': ['.####', '#....', '.###.', '....#', '####.'],
    'L': ['#....', '#....', '#....', '#....', '#####'],
}


def P(x, y, z):
    return (8 + S * (x - y), 1 + S / 2 * (x + y) + S * (1 - z))


def unit(v):
    n = math.sqrt(sum(c * c for c in v))
    return tuple(c / n for c in v)


L_DIR = unit(LIGHT)


def fract(x):
    return x - math.floor(x)


def h(i, j, f):
    return 2 * fract(math.sin(12.9898 * i + 78.233 * j + 37.719 * f) * 43758.5453) - 1


def rgb(hue, sat, light):
    light = max(0.0, min(1.0, light))
    r, g, b = colorsys.hls_to_rgb(hue / 360, light, sat)
    return '#%02x%02x%02x' % (round(r * 255), round(g * 255), round(b * 255))


# Each face: where a point (u, v) of it is (u right, v down as a letter reads), its normal, its letter
FACES = [
    ('top', lambda u, v: P(u, v, 1) if TOP == 'xy' else P(1 - v, u, 1) if TOP == 'yx' else P(v, 1 - u, 1), (0, 0, 1), 'A'),
    ('left', lambda u, v: P(u, 1, 1 - v), (0, 1, 0), 'S'),
    ('right', lambda u, v: P(1, 1 - u, 1 - v), (1, 0, 0), 'L'),
]


def glyph_on(letter, i, j):
    # The 5x5 letter in the middle of the 7x7 face
    gi, gj = i - 1, j - 1
    return 0 <= gi < 5 and 0 <= gj < 5 and FONT[letter][gj][gi] == '#'


def pts(points):
    return ' '.join(f'{x:.3f},{y:.3f}' for x, y in points)


def make(name, title, hue, sat, ink, ink_lift, outline, file):
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">', f'  <!-- {title} -->']
    for f, (face, at, normal, letter) in enumerate(FACES):
        k = sum(a * b for a, b in zip(normal, L_DIR))
        base = 0.18 + 0.55 * k
        # The face whole first, in its own light, under its tiles
        corners = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)]
        out.append(f'  <polygon points="{pts(corners)}" fill="{rgb(hue, sat, base + 0.03)}"/>')
        gap = GAP
        for j in range(N):
            for i in range(N):
                u0, v0 = (i + gap) / N, (j + gap) / N
                u1, v1 = (i + 1 - gap) / N, (j + 1 - gap) / N
                v_mid = (j + 0.5) / N
                light = base + 0.06 * (1 - v_mid) + 0.035 * h(i, j, f)
                if glyph_on(letter, i, j):
                    fill = rgb(ink[0], ink[1], ink[2] + ink_lift * (k - 0.5))
                else:
                    fill = rgb(hue, sat, light)
                out.append(f'  <polygon points="{pts([at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)])}" fill="{fill}"/>')

    # Lit edges where the top meets the sides, the front edge fainter
    out.append(f'  <polyline points="{pts([P(0, 1, 1), P(1, 1, 1), P(1, 0, 1)])}" fill="none" stroke="{rgb(hue, sat, 0.9)}" stroke-width="0.4" stroke-linejoin="round" opacity="0.9"/>')
    out.append(f'  <line x1="8" y1="8" x2="8" y2="15" stroke="{rgb(hue, sat, 0.8)}" stroke-width="0.3" opacity="0.5"/>')
    # The sprite's outline
    hexagon = [P(0, 0, 1), P(1, 0, 1), P(1, 0, 0), P(1, 1, 0), P(0, 1, 0), P(0, 1, 1)]
    out.append(f'  <polygon points="{pts(hexagon)}" fill="none" stroke="{outline}" stroke-width="0.6" stroke-linejoin="round"/>')
    out.append('</svg>')
    open(file, 'w', encoding='utf-8', newline='\n').write('\n'.join(out) + '\n')


make('asl', 'ASL: a voxel block, its faces 7x7 tiles, A S L set in them as pixel letters (made by voxel.py)',
     hue=350, sat=0.82, ink=(350, 1.0, 0.97), ink_lift=0.06, outline='#3d0510', file='asl.svg')
make('aslx', 'An ASL image (.aslx, compiled): the same block forged in gold, its letters burnt in (made by voxel.py)',
     hue=40, sat=0.95, ink=(28, 0.9, 0.16), ink_lift=0.04, outline='#3d2300', file='aslx.svg')
