#!/usr/bin/env python3
"""Vectorise le nom « mirador » en SF Pro Rounded Semibold, à lancer sur ton Mac.

    pip3 install fonttools
    python3 vectorise-nom.py

Écrit dans le dossier courant :
  mirador-wordmark.svg, mirador-wordmark-reverse.svg  (le nom seul)
  mirador-lockup.svg, mirador-lockup-reverse.svg      (symbole à lentille orange + nom)

Réglages de la charte : graisse 600, approche -0,02 em, nom à 16 unités du symbole,
hauteur d'x centrée sur la bague. --font pour donner un autre fichier de police.
"""
import argparse, glob, os, sys
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.transformPen import TransformPen

CANDIDATES = [
    "/System/Library/Fonts/SFNSRounded.ttf",
    *glob.glob(os.path.expanduser("~/Library/Fonts/SF-Pro-Rounded-Semibold.otf")),
    *glob.glob("/Library/Fonts/SF-Pro-Rounded-Semibold.otf"),
    *glob.glob("/System/Library/Fonts/*Rounded*"),
]

ap = argparse.ArgumentParser()
ap.add_argument("--font", help="fichier de police (par défaut : SF Pro Rounded du système)")
ap.add_argument("--out", default=".", help="dossier de sortie")
args = ap.parse_args()

path = args.font or next((p for p in CANDIDATES if os.path.exists(p)), None)
if not path:
    sys.exit("SF Pro Rounded introuvable. Télécharge SF Pro sur developer.apple.com/fonts, ou passe --font.")
print("Police :", path)

font = TTFont(path)
if "fvar" in font:  # police variable : on fige la graisse 600 (et la taille optique si elle existe)
    from fontTools.varLib.instancer import instantiateVariableFont
    axes = {a.axisTag: a for a in font["fvar"].axes}
    loc = {}
    if "wght" in axes:
        a = axes["wght"]; loc["wght"] = max(a.minValue, min(a.maxValue, 600))
    if "opsz" in axes:
        a = axes["opsz"]; loc["opsz"] = max(a.minValue, min(a.maxValue, 28))
    print("Instance :", loc)
    font = instantiateVariableFont(font, loc)

gs = font.getGlyphSet(); cmap = font.getBestCmap(); upm = font["head"].unitsPerEm
ntos = lambda v: (f"{v:.2f}".rstrip("0").rstrip(".")) or "0"

def outline(text, size, ox, oy, tracking=-0.02):
    s = size / upm; x = ox; parts = []; bp = BoundsPen(gs)
    for ch in text:
        g = cmap[ord(ch)]; pen = SVGPathPen(gs, ntos=ntos)
        t = (s, 0, 0, -s, x, oy)
        gs[g].draw(TransformPen(pen, t)); gs[g].draw(TransformPen(bp, t))
        parts.append(pen.getCommands()); x += gs[g].width * s + tracking * size
    return "".join(parts), bp.bounds

MARK = ('<circle cx="32" cy="32" r="25" fill="none" stroke="{c}" stroke-width="5"/>'
        '<circle cx="32" cy="32" r="12" fill="#f05a28"/>'
        '<circle cx="27.4" cy="27.4" r="3.5" fill="#ffffff"/>')
NOTE = "<!-- Mirador : nom en SF Pro Rounded Semibold, vectorisé, approche -0,02 em. -->"
os.makedirs(args.out, exist_ok=True)
w = lambda name, svg: open(os.path.join(args.out, name), "w").write(svg) and print("→", name)

# Le nom seul, cadre serré
_, (x0, y0, x1, y1) = outline("mirador", 100, 0, 0)
d, _ = outline("mirador", 100, -x0, -y0)
W, H = x1 - x0, y1 - y0
for name, c in [("mirador-wordmark.svg", "#1d1d1f"), ("mirador-wordmark-reverse.svg", "#f5f5f7")]:
    w(name, f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {ntos(W)} {ntos(H)}" width="{ntos(W*2)}" height="{ntos(H*2)}">{NOTE}<path fill="{c}" d="{d}"/></svg>')

# Symbole + nom : symbole 64, nom en 60, écart 16, hauteur d'x centrée sur la bague
size = 60
bx = BoundsPen(gs); gs[cmap[ord("x")]].draw(bx); xh = bx.bounds[3] * size / upm
_, (a0, _, _, _) = outline("mirador", size, 0, 0)
d2, (_, _, c1, _) = outline("mirador", size, 64 + 16 - a0, 32 + xh / 2)
LW = c1 + 4.5
for name, c in [("mirador-lockup.svg", "#1d1d1f"), ("mirador-lockup-reverse.svg", "#f5f5f7")]:
    w(name, f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {ntos(LW)} 64" width="{ntos(LW*2)}" height="128">{NOTE}{MARK.format(c=c)}<path fill="{c}" d="{d2}"/></svg>')
print("Terminé.")
