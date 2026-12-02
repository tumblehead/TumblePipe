# /// script
# requires-python = ">=3.10"
# dependencies = ["numpy", "OpenEXR", "Pillow"]
# ///
"""TumbleView's soft-shadow bench against Karma (TumblePipe's playblast
delegate, src/delegate): a few small scenes lit by one rect or disk light,
direct light only, whose shadows Karma renders as the reference.

    uv run src/delegate/bench/contact_bench.py scenes  [--out DIR]
    uv run src/delegate/bench/contact_bench.py karma   [--out DIR] [--spp N]
    uv run src/delegate/bench/contact_bench.py profiles [--out DIR]
    uv run src/delegate/bench/contact_bench.py tumbleview --plugin DIR [--out DIR] [--tag T]

`scenes` writes each scene as USD (`<name>.usda`, and `<name>_open.usda`
with the light's shadows off). `karma` renders both with husk's Karma at
diffuse limit 0 (`float karma:object:diffuselimit`: `karma:global:` is
ignored) and `profiles` reads Karma's visibility (shadowed over unshadowed,
so neither the light's strength nor the surfaces' colour matter) along
lines across each box's foot, its penumbrae and a wall's shadow into
`contact_bench.json` beside this script: the scenes and the profiles
`props_bench.rs` compares TumbleView with, without Houdini. `tumbleview`
renders the scenes with a built delegate (`--plugin`, the `hdThPlayblast`
folder) for pictures.

The scenes are defined here once (SCENES); the JSON carries them to the
Rust side. A line's samples the camera cannot see (behind a box), or where
the light gives too little to measure, are null.
"""
import argparse
import json
import math
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
HUSK = Path(os.environ.get("HFS", r"C:\Program Files\Side Effects Software\Houdini 22.0.508")) / "bin" / "husk.exe"
SIZE = 512

# A box rests on the floor: its footprint's centre (x, z), half sizes and turn
# about y (radians), as props_shadow.rs's Resting. A quad is four corners.
CORNELL_WALLS = [
    [[-1, 0, -1], [-1, 0, 1], [1, 0, 1], [1, 0, -1]],
    [[-1, 2, -1], [1, 2, -1], [1, 2, 1], [-1, 2, 1]],
    [[-1, 0, -1], [1, 0, -1], [1, 2, -1], [-1, 2, -1]],
    [[-1, 0, -1], [-1, 2, -1], [-1, 2, 1], [-1, 0, 1]],
    [[1, 0, -1], [1, 0, 1], [1, 2, 1], [1, 2, -1]],
]
FLOOR = [[[-4, 0, -4], [-4, 0, 4], [4, 0, 4], [4, 0, -4]]]
SCENES = [
    {
        "name": "cornell",
        "camera": {"eye": [0, 1, 4.4], "target": [0, 1, 0], "tan": 12 / 35},
        "quads": CORNELL_WALLS,
        "boxes": [
            {"at": [0.33, 0.3], "half": [0.3, 0.3, 0.3], "yaw": math.radians(-18)},
            {"at": [-0.35, -0.3], "half": [0.3, 0.6, 0.3], "yaw": math.radians(17)},
        ],
        "light": {"shape": "rect", "at": [0, 1.995, 0], "facing": [0, -1, 0], "size": [0.5, 0.4]},
        "floor": [-0.99, 0.99, -0.99, 0.99],
        "walls": [{"z": -1, "x": [-0.98, 0.98], "y": [0.1, 0.4, 0.7, 1.0, 1.3]}],
    },
    {
        "name": "box_rect",
        "camera": {"eye": [0.6, 2.4, 4.0], "target": [0, 0.3, 0], "tan": 0.38},
        "quads": FLOOR,
        "boxes": [{"at": [0, 0], "half": [0.3, 0.3, 0.3], "yaw": 0.4}],
        "light": {"shape": "rect", "at": [-0.4, 1.6, -0.3], "facing": [0.15, -1, 0.1], "size": [1.0, 0.8]},
        "walls": [],
    },
    {
        "name": "tall_wall",
        "camera": {"eye": [0.3, 1.6, 4.2], "target": [0, 0.7, -0.6], "tan": 0.36},
        "quads": FLOOR + [[[-3, 0, -1], [3, 0, -1], [3, 3, -1], [-3, 3, -1]]],
        "boxes": [{"at": [-0.1, -0.62], "half": [0.08, 0.75, 0.3], "yaw": 0.25}],
        "light": {"shape": "rect", "at": [0.5, 2.0, 0.6], "facing": [-0.25, -0.8, -0.6], "size": [0.8, 0.5]},
        "floor": [-4, 4, -0.99, 4],
        "walls": [{"z": -1, "x": [-1.4, 1.2], "y": [0.15, 0.45, 0.75, 1.05, 1.35]}],
    },
    {
        # props_shadow.rs's a_tall_boxs_wall_shadow_has_no_steps: a tall box
        # by a room's back wall under a ceiling rect light, the wall shadow
        # in full view.
        "name": "tall_room",
        "camera": {"eye": [0, 2, 6.5], "target": [0, 0.5, 0], "tan": 0.42},
        "quads": [[[-2, 0, -2], [-2, 0, 2], [2, 0, 2], [2, 0, -2]], [[-2, 0, -2], [2, 0, -2], [2, 2.4, -2], [-2, 2.4, -2]]],
        "boxes": [{"at": [0, -1.55], "half": [0.15, 0.7, 0.15], "yaw": 0.35}],
        "light": {"shape": "rect", "at": [0.3, 2.39, -0.6], "facing": [0, -1, 0], "size": [0.7, 0.5]},
        "floor": [-1.99, 1.99, -1.99, 1.99],
        "walls": [{"z": -2, "x": [-0.9, 0.5], "y": [0.1, 0.25, 0.4, 0.55, 0.7, 0.85, 1.0, 1.15]}],
    },
    {
        # props_shadow.rs's a_boxs_foot_is_dark_where_the_light_is_hidden:
        # a box under a rect light just off its side, whose foot showed a lit
        # lip by the corners.
        "name": "foot",
        "camera": {"eye": [0, 2, 6.5], "target": [0, 0.5, 0], "tan": 0.42},
        "quads": [[[-2, 0, -2], [-2, 0, 2], [2, 0, 2], [2, 0, -2]]],
        "boxes": [{"at": [0.35, 0.3], "half": [0.3, 0.3, 0.3], "yaw": 0.3}],
        "light": {"shape": "rect", "at": [0, 2, 0], "facing": [0, -1, 0], "size": [0.5, 0.4]},
        "walls": [],
    },
    {
        "name": "disk",
        "camera": {"eye": [-0.5, 2.2, 3.8], "target": [0, 0.2, 0], "tan": 0.38},
        "quads": FLOOR,
        "boxes": [
            {"at": [0.1, 0.0], "half": [0.25, 0.15, 0.2], "yaw": -0.5},
            {"at": [-0.6, -0.5], "half": [0.12, 0.45, 0.12], "yaw": 0.3},
        ],
        "light": {"shape": "disk", "at": [0.2, 1.4, 0.2], "facing": [0, -1, 0], "radius": 0.3},
        "walls": [],
    },
]


# --- vectors ---------------------------------------------------------------
def sub(a, b): return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
def add(a, b): return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
def scale(a, s): return [a[0] * s, a[1] * s, a[2] * s]
def dot(a, b): return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
def cross(a, b): return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
def norm(a):
    length = math.sqrt(dot(a, a))
    return scale(a, 1 / length) if length > 0 else [0, 0, 1]


def light_frame(facing):
    """The light's right, up and back rows: its -Z along `facing`, right
    from world Y (X when it faces up or down), as props_bench.rs builds it."""
    b = norm(scale(facing, -1))
    up = [0, 1, 0] if abs(b[1]) < 0.9 else [1, 0, 0]
    r = norm(cross(up, b))
    return r, cross(b, r), b


def look_at(eye, target):
    """props_shadow.rs's look_at: right, up, back rows of view to world."""
    b = norm(sub(eye, target))
    up = [0, 1, 0] if abs(b[1]) < 0.99 else [0, 0, -1]
    r = norm(cross(up, b))
    return r, cross(b, r), b


def box_axes(box):
    s, c = math.sin(box["yaw"]), math.cos(box["yaw"])
    return [c, 0, -s], [s, 0, c]


def box_corners(box):
    ax, az = box_axes(box)
    hx, hy, hz = box["half"]
    cx, cz = box["at"]
    out = []
    for i in range(8):
        x = hx if i & 1 else -hx
        y = 2 * hy if i & 2 else 0.0
        z = hz if i & 4 else -hz
        out.append([cx + ax[0] * x + az[0] * z, y, cz + ax[2] * x + az[2] * z])
    return out


def blocks(box, p, q):
    """Whether segment p..q (ends left out) passes through the box."""
    ax, az = box_axes(box)
    c = [box["at"][0], box["half"][1], box["at"][1]]
    def local(v):
        d = sub(v, c)
        return [d[0] * ax[0] + d[2] * ax[2], d[1], d[0] * az[0] + d[2] * az[2]]
    a, b = local(p), local(q)
    t0, t1 = 1e-6, 1 - 1e-6
    for k in range(3):
        h, d = box["half"][k], b[k] - a[k]
        if abs(d) < 1e-12:
            if abs(a[k]) >= h:
                return False
            continue
        u, v = (-h - a[k]) / d, (h - a[k]) / d
        t0, t1 = max(t0, min(u, v)), min(t1, max(u, v))
        if t0 >= t1:
            return False
    return True


def covers(box, p, pad):
    """Whether floor point p is under the box, or within `pad` of it."""
    ax, az = box_axes(box)
    d = [p[0] - box["at"][0], p[2] - box["at"][1]]
    return abs(d[0] * ax[0] + d[1] * ax[2]) < box["half"][0] + pad and abs(d[0] * az[0] + d[1] * az[2]) < box["half"][2] + pad


def lines_of(scene):
    """The profile lines: from each box's sides, at their middle and near a
    corner, a short one across the foot (4 mm steps) and a long one across
    the penumbra (1 cm steps); each wall's rows (1 cm steps)."""
    out = []
    for k, box in enumerate(scene["boxes"]):
        ax, az = box_axes(box)
        for out_axis, along, reach, span, side_name in ((ax, az, box["half"][0], box["half"][2], "x"), (az, ax, box["half"][2], box["half"][0], "z")):
            for sign in (-1, 1):
                for t, where in ((0.0, "mid"), (0.8, "corner"), (0.95, "edge"), (1.0, "tip")):
                    base = [box["at"][0] + along[0] * t * span, 0.0, box["at"][1] + along[2] * t * span]
                    d = [out_axis[0] * sign, 0.0, out_axis[2] * sign]
                    start = add(base, scale(d, reach + 0.004))
                    name = f"box{k}{'+' if sign > 0 else '-'}{side_name}_{where}"
                    out.append({"name": name + "_foot", "kind": "foot", "from": start, "to": add(start, scale(d, 0.12)), "samples": 31, "normal": [0, 1, 0]})
                    out.append({"name": name + "_long", "kind": "long", "from": start, "to": add(start, scale(d, 0.8)), "samples": 81, "normal": [0, 1, 0]})
    for w in scene["walls"]:
        z = w["z"] + 0.001
        for y in w["y"]:
            n = int(round((w["x"][1] - w["x"][0]) / 0.01)) + 1
            out.append({"name": f"wall_y{y}", "kind": "wall", "from": [w["x"][0], y, z], "to": [w["x"][1], y, z], "samples": n, "normal": [0, 0, 1]})
    return out


def points_of(line):
    n = line["samples"]
    return [add(line["from"], scale(sub(line["to"], line["from"]), i / (n - 1))) for i in range(n)]


# --- USD -------------------------------------------------------------------
def usda(scene, shadows=True, spp=1024):
    def mesh(name, pts, counts, idx):
        p = ", ".join(f"({x:.6f}, {y:.6f}, {z:.6f})" for x, y, z in pts)
        return f'''    def Mesh "{name}" (prepend apiSchemas = ["MaterialBindingAPI"])
    {{
        int[] faceVertexCounts = [{", ".join(map(str, counts))}]
        int[] faceVertexIndices = [{", ".join(map(str, idx))}]
        point3f[] points = [{p}]
        uniform bool doubleSided = 1
        uniform token subdivisionScheme = "none"
        rel material:binding = </World/mtl/white>
    }}
'''
    parts = ['''#usda 1.0
(
    defaultPrim = "World"
    metersPerUnit = 1
    upAxis = "Y"
    renderSettingsPrimPath = "/Render/settings"
)
def Xform "World"
{
    def Scope "mtl"
    {
        def Material "white"
        {
            token outputs:surface.connect = </World/mtl/white/s.outputs:surface>
            def Shader "s"
            {
                uniform token info:id = "UsdPreviewSurface"
                color3f inputs:diffuseColor = (0.73, 0.73, 0.73)
                int inputs:useSpecularWorkflow = 1
                color3f inputs:specularColor = (0, 0, 0)
                float inputs:roughness = 1
                token outputs:surface
            }
        }
    }
''']
    for i, q in enumerate(scene["quads"]):
        parts.append(mesh(f"quad{i}", q, [4], [0, 1, 2, 3]))
    faces = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    for i, b in enumerate(scene["boxes"]):
        parts.append(mesh(f"box{i}", box_corners(b), [4] * 6, [v for f in faces for v in f]))
    light = scene["light"]
    r, u, b = light_frame(light["facing"])
    m = ", ".join(f"({a[0]:.9f}, {a[1]:.9f}, {a[2]:.9f}, {w})" for a, w in ((r, 0), (u, 0), (b, 0), (light["at"], 1)))
    if light["shape"] == "rect":
        kind, size = "RectLight", f'float inputs:width = {light["size"][0]}\n        float inputs:height = {light["size"][1]}'
    else:
        kind, size = "DiskLight", f'float inputs:radius = {light["radius"]}'
    parts.append(f'''    def {kind} "light"
    {{
        {size}
        float inputs:intensity = 10
        bool inputs:shadow:enable = {1 if shadows else 0}
        matrix4d xformOp:transform = ({m})
        uniform token[] xformOpOrder = ["xformOp:transform"]
    }}
''')
    cam = scene["camera"]
    cr, cu, cb = look_at(cam["eye"], cam["target"])
    m = ", ".join(f"({a[0]:.9f}, {a[1]:.9f}, {a[2]:.9f}, {w})" for a, w in ((cr, 0), (cu, 0), (cb, 0), (cam["eye"], 1)))
    parts.append(f'''    def Camera "cam"
    {{
        token projection = "perspective"
        float focalLength = {12 / cam["tan"]:.9f}
        float horizontalAperture = 24
        float verticalAperture = 24
        float2 clippingRange = (0.1, 400)
        matrix4d xformOp:transform = ({m})
        uniform token[] xformOpOrder = ["xformOp:transform"]
    }}
}}
def Scope "Render"
{{
    def RenderSettings "settings"
    {{
        rel camera = </World/cam>
        int karma:global:pathtracedsamples = {spp}
        float karma:object:diffuselimit = 0
        uniform int2 resolution = ({SIZE}, {SIZE})
    }}
}}
''')
    return "".join(parts)


def husk(args, env=None, log=None):
    e = {**os.environ, "HOUDINI_PACKAGE_SKIP": "1", **(env or {})}
    with open(log, "w") if log else open(os.devnull, "w") as f:
        r = subprocess.run([str(HUSK), *args], env=e, stdout=f, stderr=subprocess.STDOUT)
    if r.returncode:
        sys.exit(f"husk failed ({r.returncode}): {' '.join(args)}")


# --- images ----------------------------------------------------------------
def read_exr(path):
    import numpy as np
    import OpenEXR
    with OpenEXR.File(str(path)) as f:
        ch = f.channels()
        key = "RGBA" if "RGBA" in ch else "RGB"
        a = np.asarray(ch[key].pixels, dtype=np.float32)[..., :3]
    return a @ np.array([0.2126, 0.7152, 0.0722], np.float32)


def project(scene, p):
    """Pixel (x, y) of world point p, as props_bench.rs's camera sees it."""
    cam = scene["camera"]
    r, u, b = look_at(cam["eye"], cam["target"])
    d = sub(p, cam["eye"])
    x, y, z = dot(d, r), dot(d, u), dot(d, b)
    if z >= -1e-6:
        return None
    t = cam["tan"]
    nx, ny = x / (-z * t), y / (-z * t)
    return (nx * 0.5 + 0.5) * SIZE, (0.5 - ny * 0.5) * SIZE


def profiles(out):
    import numpy as np
    data = {"size": SIZE, "scenes": []}
    for scene in SCENES:
        shut = read_exr(out / f"karma_{scene['name']}.exr")
        open_ = read_exr(out / f"karma_{scene['name']}_open.exr")
        # Karma is noisy: a 3 x 3 box blur of each before the ratio.
        def blur(x):
            p = np.pad(x, 1, mode="edge")
            return sum(p[1 + dy:1 + dy + x.shape[0], 1 + dx:1 + dx + x.shape[1]] for dy in (-1, 0, 1) for dx in (-1, 0, 1)) / 9
        shut_b, open_b = blur(shut), blur(open_)
        floor = 0.02 * float(np.percentile(open_b, 99))
        def at(img, px):
            x, y = px[0] - 0.5, px[1] - 0.5
            x0, y0 = int(math.floor(x)), int(math.floor(y))
            fx, fy = x - x0, y - y0
            def g(i, j):
                return float(img[min(max(j, 0), SIZE - 1), min(max(i, 0), SIZE - 1)])
            return (g(x0, y0) * (1 - fx) + g(x0 + 1, y0) * fx) * (1 - fy) + (g(x0, y0 + 1) * (1 - fx) + g(x0 + 1, y0 + 1) * fx) * fy
        lines = []
        for line in lines_of(scene):
            values = []
            for p in points_of(line):
                px = project(scene, p)
                seen = px is not None and 1 <= px[0] < SIZE - 1 and 1 <= px[1] < SIZE - 1
                seen = seen and not any(blocks(b, p, scene["camera"]["eye"]) for b in scene["boxes"])
                if line["normal"][1] > 0.5:
                    # A floor point past the walls, or under (or touching) a
                    # box, is no floor the camera sees.
                    f = scene.get("floor", [-1e9, 1e9, -1e9, 1e9])
                    seen = seen and f[0] <= p[0] <= f[1] and f[2] <= p[2] <= f[3]
                    seen = seen and not any(covers(b, p, 0.003) for b in scene["boxes"])
                o = at(open_b, px) if seen else 0.0
                values.append(round(min(max(at(shut_b, px) / o, 0.0), 1.2), 4) if seen and o > floor else None)
            if sum(v is not None for v in values) >= 5:
                lines.append({**line, "karma": values})
        data["scenes"].append({**scene, "lines": lines})
        print(f"{scene['name']}: {len(lines)} lines, {sum(sum(v is not None for v in l['karma']) for l in lines)} samples")
    path = HERE / "contact_bench.json"
    path.write_text(json.dumps(data, separators=(",", ":")) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {path} ({path.stat().st_size // 1024} KB)")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("step", choices=["scenes", "karma", "profiles", "tumbleview"])
    ap.add_argument("--out", type=Path, default=HERE / "out", help="where scenes and renders go (default bench/out, not committed)")
    ap.add_argument("--spp", type=int, default=1024)
    ap.add_argument("--plugin", type=Path, help="tumbleview: the built hdThPlayblast folder")
    ap.add_argument("--tag", default="tv")
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    if a.step in ("scenes", "karma"):
        for scene in SCENES:
            for shadows, suffix in ((True, ""), (False, "_open")):
                (a.out / f"{scene['name']}{suffix}.usda").write_text(usda(scene, shadows, a.spp), encoding="utf-8", newline="\n")
    if a.step == "karma":
        for scene in SCENES:
            for suffix in ("", "_open"):
                n = scene["name"] + suffix
                print(f"karma {n}", flush=True)
                husk(["-R", "BRAY_HdKarma", "-s", "/Render/settings", "--output", str(a.out / f"karma_{n}.exr"), str(a.out / f"{n}.usda")], log=a.out / f"karma_{n}.log")
    if a.step == "profiles":
        profiles(a.out)
    if a.step == "tumbleview":
        if not a.plugin:
            sys.exit("--plugin <built hdThPlayblast folder> needed")
        env = {"PXR_PLUGINPATH_NAME": str(a.plugin.resolve() / "resources"), "TH_PLAYBLAST_GPU": "1", "TH_PLAYBLAST_AO": "0"}
        for scene in SCENES:
            n = scene["name"]
            print(f"tumbleview {n}", flush=True)
            husk(["-R", "HdThPlayblastRendererPlugin", "-s", "/Render/settings", "--output", str(a.out / f"{a.tag}_{n}.exr"), str(a.out / f"{n}.usda")], env=env, log=a.out / f"{a.tag}_{n}.log")


if __name__ == "__main__":
    main()
