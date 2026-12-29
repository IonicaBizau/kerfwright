"""Writes the bundled packs' plugin.json files. Run after changing presets: python tools/make_library.py"""
import json, pathlib
ROOT = pathlib.Path(__file__).parent.parent / "plugins"
def P(s):
    out = []
    for q in s.split(";"):
        n, d, a, b = q.split(); w = n.endswith("#"); n = n.rstrip("#")
        out.append(dict(name=n, label=n.capitalize(), default=float(d), min=float(a), max=float(b), whole=w))
    return out
def item(kind, cat, script, params, presets=None, name="", aspect=1.0):
    p = {}
    for line in (presets or "").strip().splitlines():
        k, v = line.split(":"); assert k.strip() not in p, k; p[k.strip()] = [float(x) for x in v.split()]
    return dict(kind=kind, category=cat, name=name or cat, script=script, params=P(params), presets=p, aspect=aspect)
def pack(d, name, items):
    n = sum(len(i["presets"]) or 1 for i in items)
    (ROOT / d / "plugin.json").write_text(json.dumps(dict(name=name, author="Kerfwright", license="CC0-1.0", items=items), indent=1), encoding="utf-8"); print(f"{name}: {n}")
def grid(label, *axes):
    """Every combination of named values: axes are (word, values) lists."""
    rows = [(label, "")]
    for ax in axes: rows = [((f"{w} {n}" if w else n), v + " " + x) for n, v in rows for w, x in ax]
    return "\n".join(f"{n.capitalize()}:{v}" for n, v in rows)
N = lambda *v: [(f"{x}-fold", str(x)) for x in v]
pack("ornaments", "Ornaments", [
 item("vector", "Rosettes", "petals.rhai", "n# 8 3 48;hub 0.2 0 0.8;width 0.8 0.1 2;point 0.5 0 2.5;inner 0 0 0.9;ring 0 0 0.3", grid("rosette", N(5,6,8,12,16), [("slim","0.15 0.6 0.4 0 0"),("full","0.22 1.0 0.3 0.6 0"),("ringed","0.25 0.9 1.2 0 0.06"),("pointed","0.1 1.2 2.2 0.5 0.04")])),
 item("vector", "Stars and bursts", "burst.rhai", "n# 8 3 60;depth 0.4 0 0.95;sharp 1 0.2 4;twist 0 -3 3;hole 0 0 0.6", grid("burst", N(5,6,8,12,24), [("soft","0.35 1 0 0"),("swirling","0.45 1 1.2 0.12"),("crisp","0.6 2.6 0 0"),("scalloped","0.14 0.6 0 0.55")])),
 item("vector", "Line rosettes", "spiro.rhai", "copies# 6 1 24;gap 0.08 0.01 0.4;lobes# 8 2 40;depth 0.3 0 0.8;phase 0.5 0 3.2", grid("line rosette", [("open","5 0.12"),("dense","12 0.06")], [("6-lobe","6"),("9-lobe","9"),("16-lobe","16")], [("aligned","0.25 0"),("drifting","0.25 0.5"),("woven","0.2 3.1416")])),
 item("vector", "Snowflakes", "flake.rhai", "arms# 6 3 12;twigs# 3 0 8;length 0.35 0.05 0.7;taper 0.6 0 1;angle 60 15 90;width 0.06 0.02 0.15", grid("snowflake", [("light","6 2 0.3"),("full","6 4 0.4"),("feathered","6 6 0.34"),("eight-arm","8 3 0.28")], [("classic","0.7 60 0.05"),("swept","0.5 40 0.045"),("square-cut","0.2 90 0.06")])),
 item("vector", "Scrollwork", "scroll.rhai", "turns 1.6 0.6 3;width 0.09 0.03 0.2;leaf 0.6 0 1.5;fold# 2 1 4", grid("scroll", [("fine","1.8 0.05"),("bold","1.4 0.11"),("tight","2.3 0.06")], [("plain","0"),("leafy","0.8")], [("single","1"),("paired","2"),("fourfold","4")])),
 item("vector", "Gears", "gear.rhai", "n# 16 6 80;tooth 0.15 0.04 0.4;bore 0.2 0.05 0.6;holes# 0 0 12", "\n".join(f"Gear {n} teeth{' spoked' if h else ''}: {n} {2.2/n+.03:.3f} 0.18 {h}" for n in (8,12,16,24,36) for h in (0,5))),
])
pack("frames", "Frames and signs", [
 item("vector", "Plaques", "plaque.rhai", "ratio 0.6 0.15 3;corner 0.1 0.01 0.2;style# 0 0 3;line 0.03 0 0.1;double# 0 0 1", grid("plaque", [("wide","0.4"),("classic","0.65"),("square","1")], [("rounded","0.12 0"),("scooped","0.12 1"),("clipped","0.1 2"),("stepped","0.07 3")], [("plain","0 0"),("lined","0.03 0"),("double-lined","0.035 1")])),
 item("vector", "Shields", "shield.rhai", "height 0.7 0.3 1.2;belly 0.8 0.1 1.2;shoulder 0.35 0.1 0.6;dip 0.06 -0.1 0.2;peak 0.04 -0.1 0.2;line 0.04 0 0.1", grid("shield", [("tall","0.85 0.6"),("broad","0.55 1"),("pointed","0.75 0.25")], [("flat-top","0.35 0 0"),("crested","0.32 0.08 0.1"),("curved","0.35 -0.08 0")], [("plain","0"),("lined","0.045")])),
 item("vector", "Ribbons", "ribbon.rhai", "height 0.3 0.1 0.6;bend 0.2 -0.6 0.6;tail 0.35 0.1 0.8;notch 0.12 0 0.3", grid("ribbon", [("slim","0.2"),("broad","0.36")], [("straight","0"),("arched","0.3"),("smiling","-0.3")], [("short","0.25 0.1"),("long","0.5 0.18")])),
 item("vector", "Wreaths", "wreath.rhai", "n# 12 4 40;leaf 0.3 0.1 0.6;fat 0.3 0.08 0.6;angle 30 5 80;open 30 0 120", grid("wreath", [("laurel","12 0.3 0.28"),("olive","10 0.32 0.16"),("dense","20 0.26 0.3")], [("closed","30 8"),("open","30 50"),("spread","55 30")])),
])
pack("nature", "Nature", [
 item("vector", "Leaves", "leaf.rhai", "width 0.25 0.05 0.6;shape 0.8 0.4 2;curve 0.08 -0.4 0.4;serrate 0 0 0.6;teeth# 8 0 30;veins# 4 0 9", grid("leaf", [("willow","0.11 0.9 0.1"),("beech","0.26 0.8 0.05"),("round","0.42 0.75 0")], [("smooth","0 0"),("toothed","0.18 14"),("lobed","0.45 4")], [("plain","0"),("veined","5")])),
 item("vector", "Trees", "tree.rhai", "style# 0 0 1;tiers# 4 2 12;width 0.45 0.2 0.9", grid("tree", [("pine","0")], [("small","3"),("medium","4"),("tall","6")], [("narrow","0.32"),("wide","0.5")]) + "\n" + grid("tree", [("leafy","1")], [("young","5"),("mature","8"),("old","11")], [("upright","0.6"),("spreading","0.95")])),
 item("vector", "Flowers", "flower.rhai", "n# 6 3 24;width 0.35 0.08 0.7;notch 0.2 0 1;eye 0.2 0.05 0.5;stem 0 0 3", grid("flower", [("five-petal","5 0.45"),("eight-petal","8 0.28"),("daisy","16 0.13")], [("smooth","0.15 0.2"),("notched","0.7 0.18")], [("head","0"),("stemmed","2.4")])),
 item("vector", "Butterflies", "butterfly.rhai", "upper 1 0.6 1.4;lower 1 0.5 1.4;spot 0.08 0.02 0.14", grid("butterfly", [("broad","1.1 1"),("swift","0.8 0.75"),("long-winged","1 1.3")], [("fine-spotted","0.04"),("bold-spotted","0.1")])),
 item("vector", "Fish", "fish.rhai", "fat 0.25 0.1 0.45;tail 0.25 0.1 0.45;fin 0.08 0 0.25;stripes# 0 0 4", grid("fish", [("slim","0.15 0.2 0.05"),("river","0.24 0.25 0.08"),("reef","0.38 0.3 0.16")], [("plain","0"),("striped","3")])),
 item("vector", "Landscapes", "scene.rhai", "style# 0 0 1;n# 3 1 8;height 0.45 0.1 0.9;steep 1.5 0.6 4;sun 0.3 -0.6 0.6", grid("scene", [("two peaks","0 2 0.45"),("mountain range","0 4 0.42"),("calm sea","1 3 0.35"),("rolling sea","1 2 0.7")], [("morning","1.6 -0.4"),("evening","1.6 0.4")])),
])
pack("patterns", "Borders and patterns", [
 item("vector", "Borders", "strip.rhai", "style# 0 0 4;n# 6 2 24;height 1 0.2 3;width 0.12 0.03 0.4", grid("border", [("key","0"),("wave","1"),("braid","2"),("chain","3"),("diamond","4")], [("short","5"),("long","10")], [("fine","1 0.08"),("bold","1 0.15")])),
 item("vector", "Lattices", "lattice.rhai", "sides# 6 0 8;n# 8 2 24;wall 0.08 0.02 0.3;turn 0.25 0 0.5", grid("lattice", [("hexagon","6"),("square","4"),("circle","0")], [("coarse","5"),("medium","9"),("fine","14")], [("thin-walled","0.06 0.25"),("thick-walled","0.13 0.25")])),
])
pack("reliefs", "Reliefs", [
 item("heightmap", "Medallions", "medallion.rhai", "n# 8 3 40;reach 0.85 0.3 0.98;cut 0.3 0 0.8;sharp 1 0.2 4;twist 0 -4 4;hub 0.2 0 0.6;rim 0.06 0 0.15", grid("medallion", N(6,8,12,20), [("soft","0.82 0.25 0.8 0 0.2 0.06"),("swirled","0.85 0.3 1 1.6 0.18 0.06"),("pointed","0.95 0.6 1.6 0 0.16 0"),("fluted","0.84 0.04 0.7 0 0.3 0.07")])),
 item("heightmap", "Textures", "texture.rhai", "style# 0 0 8;scale 8 1 40;stretch 1 0.05 4;warp 0.5 0 2", grid("texture", [("wood grain","0"),("basket weave","1"),("brick","2"),("hammered","3"),("ripple","4"),("quilted","5"),("fish scale","6"),("stone","7"),("ridged","8")], [("large","4 1 0.5"),("medium","8 1 0.5"),("small","14 1 0.6")])),
 item("heightmap", "Panels", "panel.rhai", "ratio 0.65 0.2 1;round 0.1 0.01 0.5;edge 0.2 0.02 0.6;style# 0 0 4", grid("panel", [("wide","0.6"),("square","1")], [("crisp","0.03"),("rounded","0.25")], [("pillow","0.3 0"),("raised","0.25 1"),("tray","0.16 2"),("beaded","0.2 3"),("tiered","0.18 4")])),
 item("heightmap", "Organic forms", "organic.rhai", "style# 0 0 5;n# 8 1 40;bend 0.2 0 1", grid("form", [("shell","0")], [("broad-ribbed","7 0"),("fine-ribbed","13 0")])+"\n"+grid("form", [("leaf","1")], [("straight","8 0"),("curved","9 0.3")])+"\n"+grid("form", [("bloom","2")], [("loose","5 0.2"),("full","9 0.2")])+"\n"+grid("form", [("spiral shell","3")], [("smooth","0 0"),("chambered","24 0")])+"\n"+grid("form", [("mountain","4")], [("gentle","4 0"),("rugged","8 0")])+"\n"+grid("form", [("gourd","5")], [("shallow","8 0.4"),("deep","12 0.9")])),
])
pack("gadgets", "Workshop gadgets", [
 item("gadget", "Layout", "holes.rhai", "cols# 5 1 100;rows# 4 1 100;dia 5 0.5 100;margin 20 0 500", name="Grid of holes"),
 item("gadget", "Joinery", "box.rhai", "width 120 20 2000;depth 80 20 2000;height 50 10 1000;thick 6 1 50;fingers# 3 1 40;fit 0.1 0 1;gap 12 5 100", name="Finger-joint box"),
 item("gadget", "Layout", "border.rhai", "gap 5 -100 100;count# 1 1 20", name="Offset outlines of selection"),
 item("gadget", "Layout", "ruler.rhai", "length 200 5 5000;step 1 0.5 50;tick 10 1 100", name="Ruler scale"),
 item("gadget", "Hardware", "keyhole.rhai", "spacing 120 0 2000;head 10 3 40;slot 5 1 30;length 14 3 60", name="Keyhole hanger pair"),
])
