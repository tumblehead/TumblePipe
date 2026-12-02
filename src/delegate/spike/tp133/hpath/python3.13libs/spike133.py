"""TP #133 measurement driver, run inside the Houdini GUI (started by 456.py).

Builds the scenes, drives the viewport from hou Python, counts real redraws
through the thTumbleViewHook DSO's exported counters, saves screenshots and
writes a JSON of the numbers, then quits.

The timed runs (`Runner.played`) are Houdini's own playback with realtime off:
"tumble" looks through a camera whose orbit is keyed on $F over geometry held
at frame 1, "playback" holds the camera and lets the heavy scene animate. The
hook's background/foreground probes bracket each viewport draw (draw_ms).
`Runner.timed` (one step per tick, waiting for a counted redraw) is the first
method; Houdini's event loop callback fires about every 50 ms, which capped
it near 19 fps, and a zero-interval QTimer starved the redraws altogether.

Environment:
  TH_SPIKE_OUT     output directory (json, png, driver log)
  TH_SPIKE_PLAN    comma list of steps (default: all)
  TH_SPIKE_SECONDS seconds per timed run (default 5)
  TH_HOOK_DLL      the hook DLL path (ctypes)
  TH_HOOK_STDERR   where the core's TH_PLAYBLAST_TIMING lines land
"""

import ctypes
import json
import math
import os
import sys
import re
import time
import traceback

import hou

OUT = os.environ.get("TH_SPIKE_OUT", ".")
SECONDS = float(os.environ.get("TH_SPIKE_SECONDS", "5"))
PLAN = [s for s in os.environ.get("TH_SPIKE_PLAN", "all").split(",") if s]
STDERR = os.environ.get("TH_HOOK_STDERR", "")
LOG = os.path.join(OUT, "driver.log")

STAT_NAMES = [
    "probeFrames", "beautyFrames", "extractMs", "renderMs", "packMs", "blitMs", "depthMs", "totalMs",
    "extractMax", "renderMax", "packMax", "blitMax", "totalMax", "rebuilt", "triangles", "meshes",
    "width", "height", "failures", "depthWritten", "lastProbeT", "lastBeautyT",
    "frameMs", "frameMax", "frameCount", "moved", "zeroFrames",
    "draftFrames", "refineFrames", "refineMs", "redisplays", "refineCancels", "idsFrames",
]


def log(msg):
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {msg}\n")


class Hook:
    def __init__(self, path):
        self.dll = ctypes.CDLL(path)
        self.dll.th_hook_setting.argtypes = [ctypes.c_char_p, ctypes.c_int]
        self.dll.th_hook_setting.restype = ctypes.c_int
        self.dll.th_hook_stats.argtypes = [ctypes.POINTER(ctypes.c_double), ctypes.c_int]
        self.dll.th_hook_stats.restype = ctypes.c_int
        self.dll.th_hook_now.restype = ctypes.c_double

    def set(self, name, value):
        return self.dll.th_hook_setting(name.encode(), int(value))

    def reset(self):
        self.dll.th_hook_reset()

    def stats(self):
        buf = (ctypes.c_double * 64)()
        n = self.dll.th_hook_stats(buf, 64)
        return {STAT_NAMES[i]: buf[i] for i in range(min(n, len(STAT_NAMES)))}

    def probes(self):
        return self.stats()["probeFrames"]


class StderrTail:
    """The core's / delegate's timing lines written since mark()."""

    def __init__(self, path):
        self.path = path
        self.offset = 0

    def size(self):
        try:
            return os.path.getsize(self.path)
        except OSError:
            return 0

    def mark(self):
        self.offset = self.size()

    def read(self):
        if not self.path:
            return ""
        try:
            with open(self.path, "rb") as f:
                f.seek(self.offset)
                return f.read().decode("utf-8", "replace")
        except OSError:
            return ""


def core_breakdown(text):
    """Means of the core's GPU stage lines (integer ms each)."""
    gpu = re.findall(r"GPU upload (\d+) ms \((\d+) meshes.*?raster (\d+) ms.*?post pass (\d+) ms, read back (\d+) ms", text)
    normals = re.findall(r"cusp and smooth normals (\d+) ms", text)
    out = {"gpu_frames": len(gpu)}
    if gpu:
        cols = list(zip(*[[float(x) for x in g] for g in gpu]))
        out.update({
            "upload_ms": sum(cols[0]) / len(gpu),
            "uploaded_meshes_per_frame": sum(cols[1]) / len(gpu),
            "raster_ms": sum(cols[2]) / len(gpu),
            "post_ms": sum(cols[3]) / len(gpu),
            "read_back_ms": sum(cols[4]) / len(gpu),
        })
    if normals:
        out["normals_ms"] = sum(float(n) for n in normals) / len(normals)
    return out


def delegate_publishes(text):
    return {
        "published_frames": len(re.findall(r"published frame", text)),
        "published_drafts": len(re.findall(r"published draft", text)),
    }


# ---------------------------------------------------------------------------
# Scenes
# ---------------------------------------------------------------------------

def build_cornell():
    geo = hou.node("/obj").createNode("geo", "cornell")
    parts = []

    def wall(name, orient, size, t, cd):
        g = geo.createNode("grid", name)
        g.parm("orient").set(orient)
        g.parmTuple("size").set(size)
        g.parm("rows").set(2)
        g.parm("cols").set(2)
        g.parmTuple("t").set(t)
        c = geo.createNode("color", name + "_cd")
        c.setInput(0, g)
        c.parmTuple("color").set(cd)
        parts.append(c)

    white, red, green = (0.75, 0.75, 0.75), (0.65, 0.06, 0.05), (0.12, 0.45, 0.15)
    wall("floor", 2, (5, 5), (0, 0, 0), white)        # ZX
    wall("ceiling", 2, (5, 5), (0, 5, 0), white)
    wall("back", 0, (5, 5), (0, 2.5, -2.5), white)    # XY
    wall("left", 1, (5, 5), (-2.5, 2.5, 0), red)      # YZ
    wall("right", 1, (5, 5), (2.5, 2.5, 0), green)

    def block(name, size, t, ry):
        b = geo.createNode("box", name)
        b.parmTuple("size").set(size)
        b.parmTuple("t").set(t)
        b.parmTuple("r").set((0, ry, 0))
        c = geo.createNode("color", name + "_cd")
        c.setInput(0, b)
        c.parmTuple("color").set(white)
        parts.append(c)

    block("tall", (1.4, 3.0, 1.4), (-0.9, 1.5, -0.8), 20)
    block("short", (1.4, 1.4, 1.4), (0.9, 0.7, 0.7), -18)
    sph = geo.createNode("sphere", "ball")
    sph.parm("type").set("polymesh")
    sph.parmTuple("rad").set((0.5, 0.5, 0.5))
    sph.parmTuple("t").set((0.9, 1.9, 0.7))
    sph.parm("freq").set(8)
    parts.append(sph)

    merge = geo.createNode("merge", "merge")
    for i, p in enumerate(parts):
        merge.setInput(i, p)
    out = geo.createNode("null", "OUT")
    out.setInput(0, merge)
    out.setDisplayFlag(True)
    out.setRenderFlag(True)
    geo.layoutChildren()
    return geo


def build_heavy():
    geo = hou.node("/obj").createNode("geo", "heavy")
    grid = geo.createNode("grid", "grid")
    grid.parmTuple("size").set((20, 20))
    grid.parm("rows").set(70)
    grid.parm("cols").set(70)
    wr = geo.createNode("attribwrangle", "anim")
    wr.setInput(0, grid)
    wr.parm("snippet").set(
        "@P.y = 0.8 * sin(@P.x * 0.6 + @Time * 2.0) * cos(@P.z * 0.6 + @Time * 1.3);\n"
        "@pscale = 0.11 + 0.03 * sin(@Time * 3.0 + @ptnum * 0.1);\n"
        "@Cd = set(0.5 + 0.4 * sin(@ptnum * 0.37), 0.5 + 0.4 * sin(@ptnum * 0.11 + 2.0), 0.5 + 0.4 * sin(@ptnum * 0.23 + 4.0));\n"
    )
    tor = geo.createNode("torus", "torus")
    tor.parm("type").set("poly")
    tor.parm("rows").set(12)
    tor.parm("cols").set(16)
    tor.parmTuple("rad").set((1.0, 0.45))
    cp = geo.createNode("copytopoints::2.0", "copy")
    cp.setInput(0, tor)
    cp.setInput(1, wr)
    # freeze(True) holds frame 1 for the tumble runs: only the camera moves.
    ts = geo.createNode("timeshift", "freeze")
    ts.setInput(0, cp)
    out = geo.createNode("null", "OUT")
    out.setInput(0, ts)
    out.setDisplayFlag(True)
    out.setRenderFlag(True)
    geo.layoutChildren()
    return geo


def build_stage():
    stage = hou.node("/stage")
    imps = {}
    for name in ("cornell", "heavy"):
        imp = stage.createNode("sopimport", name)
        imp.parm("soppath").set(f"/obj/{name}/OUT")
        imps[name] = imp
    stage.layoutChildren()
    return imps


def freeze(on):
    p = hou.node("/obj/heavy/freeze").parm("frame")
    if on:
        p.deleteAllKeyframes()
        p.set(1)
    else:
        p.setExpression("$F", hou.exprLanguage.Hscript)


def orbit_expressions(t, r, center, radius, el=25.0, az0=30.0, deg_per_frame=2.0):
    """Animate a camera's t/r parm tuples on an orbit, `deg_per_frame` a frame."""
    cx, cy, cz = center
    ce, se = math.cos(math.radians(el)), math.sin(math.radians(el))
    az = f"({az0} + $F * {deg_per_frame})"
    t[0].setExpression(f"{cx} + {radius * ce} * sin{az}", hou.exprLanguage.Hscript)
    t[1].setExpression(f"{cy + radius * se}", hou.exprLanguage.Hscript)
    t[2].setExpression(f"{cz} + {radius * ce} * cos{az}", hou.exprLanguage.Hscript)
    r[0].set(-el)
    r[1].setExpression(az, hou.exprLanguage.Hscript)
    r[2].set(0)


def show_obj(name):
    for n in ("cornell", "heavy"):
        node = hou.node(f"/obj/{n}")
        if node:
            node.setDisplayFlag(n == name)


# ---------------------------------------------------------------------------
# Viewer helpers
# ---------------------------------------------------------------------------

def viewer():
    return hou.ui.paneTabOfType(hou.paneTabType.SceneViewer)


def viewport():
    return viewer().curViewport()


def screenshot(name):
    """The viewport through a one-frame flipbook (the viewport's own render,
    never the screen: other people's windows sit on this desktop)."""
    try:
        sv = viewer()
        s = sv.flipbookSettings().stash()
        f = int(round(hou.frame()))
        s.frameRange((f, f))
        pattern = os.path.join(OUT, f"{name}.$F4.png").replace("\\", "/")
        s.output(pattern)
        s.outputToMPlay(False)
        sv.flipbook(sv.curViewport(), s)
        made = os.path.join(OUT, f"{name}.{f:04d}.png")
        path = os.path.join(OUT, f"{name}.png")
        if os.path.exists(made):
            os.replace(made, path)
            log(f"screenshot {path}")
            return path
        log(f"screenshot missing: {made}")
    except Exception:
        log("screenshot failed: " + traceback.format_exc())
    return None


def set_aa(samples):
    """The scene's antialiasing samples on every viewport; what it reads back."""
    got = []
    for vp in viewer().viewports():
        st = vp.settings()
        try:
            st.setSceneAntialias(samples)
            got.append(st.sceneAntialias())
        except Exception as exc:
            log(f"set_aa: {exc}")
            got.append(None)
    log(f"scene antialias {samples}: {got}")
    return got


def rotate_camera(vp, degrees):
    cam = vp.defaultCamera()
    rot = hou.hmath.buildRotate(0, degrees, 0).extractRotationMatrix3()
    cam.setRotation(cam.rotation() * rot)
    vp.setDefaultCamera(cam)
    vp.draw()


# ---------------------------------------------------------------------------
# The coroutine: each yield gives the event loop a turn.
# ---------------------------------------------------------------------------

def wait(seconds):
    end = time.perf_counter() + seconds
    while time.perf_counter() < end:
        yield


def wait_until(cond, timeout):
    end = time.perf_counter() + timeout
    while time.perf_counter() < end:
        if cond():
            return True
        yield
    return False


class Runner:
    def __init__(self):
        self.results = {"runs": [], "env": {}}
        self.hook = None
        self.tail = StderrTail(STDERR)
        self.gen = None

    def stop_ticks(self):
        timer = getattr(self, "timer", None)
        if timer is not None:
            timer.stop()
        try:
            hou.ui.removeEventLoopCallback(self.tick)
        except Exception:
            pass

    def tick(self):
        if getattr(self, "busy", False):
            return
        self.busy = True
        try:
            next(self.gen)
        except StopIteration:
            self.stop_ticks()
        except Exception:
            log("driver failed: " + traceback.format_exc())
            self.stop_ticks()
            self.finish(failed=True)
        finally:
            self.busy = False

    def finish(self, failed=False):
        self.results["failed"] = failed
        with open(os.path.join(OUT, "results.json"), "w", encoding="utf-8") as f:
            json.dump(self.results, f, indent=2)
        log("results written")
        if os.environ.get("TH_SPIKE_QUIT", "1") == "1":
            hou.exit(suppress_save_prompt=True)

    # A timed run: `step()` changes the view or the frame; the next step waits
    # for a redraw the probe counted (or `ready()`, for the delegate), so each
    # counted frame is one change drawn once.
    def timed(self, label, step, ready=None, seconds=SECONDS, timeout=2.0):
        hook = self.hook
        hook.reset()
        self.tail.mark()
        frames = 0
        timeouts = 0
        start = time.perf_counter()
        last_probe = hook.probes()
        last_text_len = 0
        while time.perf_counter() - start < seconds:
            step(frames)
            t_req = time.perf_counter()
            while True:
                yield
                if ready is not None:
                    text = self.tail.read()
                    n = len(re.findall(r"published (?:frame|draft)", text))
                    if n > last_text_len:
                        last_text_len = n
                        break
                else:
                    p = hook.probes()
                    if p > last_probe:
                        last_probe = p
                        break
                if time.perf_counter() - t_req > timeout:
                    timeouts += 1
                    break
            frames += 1
        elapsed = time.perf_counter() - start
        st = hook.stats()
        text = self.tail.read()
        run = {
            "label": label,
            "seconds": elapsed,
            "steps": frames,
            "timeouts": timeouts,
            "fps": (frames - timeouts) / elapsed if elapsed else 0,
            "probe_redraws": st["probeFrames"],
            "probe_fps": st["probeFrames"] / elapsed if elapsed else 0,
            "viewport": list(viewport().size()),
        }
        if st["beautyFrames"]:
            b = st["beautyFrames"]
            run["hook"] = {
                "frames": b,
                "extract_ms": st["extractMs"] / b,
                "render_ms": st["renderMs"] / b,
                "pack_ms": st["packMs"] / b,
                "blit_ms": st["blitMs"] / b,
                "depth_ms": st["depthMs"] / b,
                "total_ms": st["totalMs"] / b,
                "max": {k: st[k] for k in ("extractMax", "renderMax", "packMax", "blitMax", "totalMax")},
                "rebuilt_per_frame": st["rebuilt"] / b,
                "moved_per_frame": st.get("moved", 0) / b,
                "triangles": st["triangles"],
                "meshes": st["meshes"],
                "size": [st["width"], st["height"]],
                "depth_written_frames": st["depthWritten"],
                "failures": st["failures"],
            }
            run["core"] = core_breakdown(text)
        if ready is not None:
            run["delegate"] = delegate_publishes(text)
        log(json.dumps(run))
        self.results["runs"].append(run)

    def played(self, label, seconds=SECONDS, delegate=False):
        """Houdini's own playback, realtime off (every frame, as fast as it
        goes): frames played per second, uncapped by our tick cadence. The
        hook's background/foreground probes bracket each viewport draw."""
        hook = self.hook
        count = {"n": 0}

        def on_event(event_type, _frame):
            if event_type == hou.playbarEvent.FrameChanged:
                count["n"] += 1

        raise_window()
        hou.playbar.setRealTime(False)
        hou.playbar.setRealTimeSkipping(False)
        hou.playbar.setPlayMode(hou.playMode.Loop)
        hou.playbar.addEventCallback(on_event)
        hook.reset()
        self.tail.mark()
        start = time.perf_counter()
        hou.playbar.play()
        yield from wait(seconds)
        hou.playbar.stop()
        elapsed = time.perf_counter() - start
        hou.playbar.removeEventCallback(on_event)
        st = hook.stats()
        text = self.tail.read()
        fc = max(st["frameCount"], 1)
        run = {
            "label": label,
            "seconds": elapsed,
            "frames_played": count["n"],
            "fps": count["n"] / elapsed if elapsed else 0,
            "probe_redraws": st["probeFrames"],
            "probe_fps": st["probeFrames"] / elapsed if elapsed else 0,
            "draw_ms": st["frameMs"] / fc,
            "draw_max_ms": st["frameMax"],
            "draws_bracketed": st["frameCount"],
            "viewport": list(viewport().size()),
            "frame_end": hou.frame(),
            "counters": {k: st.get(k, 0) for k in ("zeroFrames", "draftFrames", "refineFrames", "refineMs",
                                                   "redisplays", "refineCancels", "idsFrames")},
        }
        if st["beautyFrames"]:
            b = st["beautyFrames"]
            run["hook"] = {
                "frames": b,
                "extract_ms": st["extractMs"] / b,
                "render_ms": st["renderMs"] / b,
                "pack_ms": st["packMs"] / b,
                "blit_ms": st["blitMs"] / b,
                "depth_ms": st["depthMs"] / b,
                "total_ms": st["totalMs"] / b,
                "max": {k: st[k] for k in ("extractMax", "renderMax", "packMax", "blitMax", "totalMax")},
                "rebuilt_per_frame": st["rebuilt"] / b,
                "moved_per_frame": st.get("moved", 0) / b,
                "triangles": st["triangles"],
                "meshes": st["meshes"],
                "size": [st["width"], st["height"]],
                "depth_written_frames": st["depthWritten"],
                "failures": st["failures"],
            }
            run["core"] = core_breakdown(text)
        if delegate:
            d = delegate_publishes(text)
            run["delegate"] = d
            run["delegate_fps"] = d["published_frames"] / elapsed if elapsed else 0
        log(json.dumps(run))
        self.results["runs"].append(run)

    def sync_loop(self, label, step, n=60):
        """`step` then a synchronous viewport.draw(), n times, no event loop:
        what one redraw costs when nothing else waits. Only meaningful when
        draw() renders before it returns (checked: the probe counts it)."""
        hook = self.hook
        hook.reset()
        self.tail.mark()
        p0 = hook.probes()
        viewport().draw()
        synchronous = hook.probes() > p0
        start = time.perf_counter()
        for i in range(n):
            step(i)
            viewport().draw()
        elapsed = time.perf_counter() - start
        st = hook.stats()
        run = {
            "label": label + " [sync draw loop]",
            "synchronous_draw": synchronous,
            "seconds": elapsed,
            "steps": n,
            "probe_redraws": st["probeFrames"],
            "fps": st["probeFrames"] / elapsed if elapsed else 0,
            "ms_per_redraw": elapsed * 1000 / max(st["probeFrames"], 1),
        }
        if st["beautyFrames"]:
            b = st["beautyFrames"]
            run["hook"] = {k: st[k] / b for k in ("extractMs", "renderMs", "packMs", "blitMs", "depthMs", "totalMs")}
            run["hook"]["frames"] = b
            run["core"] = core_breakdown(self.tail.read())
        log(json.dumps(run))
        self.results["runs"].append(run)

    def main(self):
        log(f"driver start, plan {PLAN}, {SECONDS}s per run")
        self.hook = Hook(os.environ["TH_HOOK_DLL"])
        self.results["env"] = {k: v for k, v in os.environ.items() if k.startswith(("TH_", "HOUDINI_DSO", "PXR_"))}
        self.results["houdini"] = hou.applicationVersionString()
        # The UI first.
        ok = yield from wait_until(lambda: viewer() is not None and hou.qt.mainWindow() is not None, 60)
        yield from wait(2.0)
        if ok:
            _to_qt_ticks(self)
            yield
        if not ok:
            log("no scene viewer")
            self.finish(failed=True)
            return
        main = hou.qt.mainWindow()
        main.showMaximized()
        raise_window()
        yield from wait(1.0)
        sv = viewer()
        sv.setViewportLayout(hou.geometryViewportLayout.Single)
        sv.pane().setIsMaximized(True)
        yield from wait(1.0)

        build_cornell()
        build_heavy()
        imps = build_stage()
        hou.playbar.setFrameRange(1, 240)
        hou.playbar.setPlaybackRange(1, 240)
        hou.setFrame(1)
        sv.setPwd(hou.node("/obj"))
        vp = viewport()
        vp.changeType(hou.geometryViewportType.Perspective)
        try:
            self.results["renderer"] = str(vp.settings().viewportRenderer()) if hasattr(vp.settings(), "viewportRenderer") else "?"
        except Exception:
            self.results["renderer"] = "?"
        yield from wait(1.0)

        if "diag" in PLAN:
            self.results["aa"] = set_aa(int(os.environ.get("TH_SPIKE_AA", "1")))
            for _ in range(4):
                viewport().draw()
                yield from wait(0.5)
            log(f"antialias after redraws: {[v.settings().sceneAntialias() for v in sv.viewports()]}")
            try:
                log("viewdisplay: " + repr(hou.hscript("viewdisplay -A 1 *")))
            except Exception as exc:
                log(f"viewdisplay failed {exc}")
            for name in ("cornell", "heavy"):
                show_obj(name)
                viewport().frameAll()
                for mode, tag in ((1, "hook"), (0, "native")):
                    self.hook.set("mode", mode)
                    for _ in range(3):
                        viewport().draw()
                        yield from wait(0.5)
                    log(f"diag {name} {tag}: {json.dumps(self.hook.stats())}")
                    screenshot(f"diag_{name}_{tag}")
            self.finish()
            return

        def settle(n=3):
            for _ in range(n):
                viewport().draw()
                yield from wait(0.4)

        def hook_config(mode, depth=0, samples=1, ao=0):
            # mode 0 native, 1 the hook reading back, 2 the hook zero-copy
            self.hook.set("zero", 1 if mode == 2 and not os.environ.get("TH_SPIKE_NOZERO") else 0)
            self.hook.set("mode", min(mode, 1))
            self.hook.set("depth", depth)
            self.hook.set("samples", samples)
            self.hook.set("ao", ao)

        def hold(*parm_tuples):
            for pt in parm_tuples:
                for p, v in zip(pt, pt.eval()):
                    p.deleteAllKeyframes()
                    p.set(v)

        def scene_frame(name):
            bbox = hou.node(f"/obj/{name}/OUT").geometry().boundingBox()
            return tuple(bbox.center()), bbox.sizevec().length() * 1.1

        # (label suffix, mode, depth, samples, ao)
        configs = [
            ("native", 0, 0, 1, 0),
            ("hook readback", 1, 0, 1, 0),       # colour only, read back and uploaded
            ("hook zero-copy", 2, 1, 1, 0),      # rendered into Houdini's memory, colour + depth
        ]
        vsize = viewport().size()

        def objs(name, do_play):
            show_obj(name)
            freeze(True)
            hou.setFrame(1)
            center, radius = scene_frame(name)
            cam = hou.node("/obj").createNode("cam", f"orbit_{name}")
            cam.parm("resx").set(int(vsize[2]))
            cam.parm("resy").set(int(vsize[3]))
            orbit_expressions(cam.parmTuple("t"), cam.parmTuple("r"), center, radius)
            viewport().setCamera(cam)
            yield from settle()
            for mode, tag in ((0, "native"), (1, "readback"), (2, "zerocopy")):
                hook_config(mode, depth=1 if mode == 2 else 0)
                yield from settle()
                screenshot(f"{name}_{tag}")
            extra = [("hook zero-copy full-look 8spp+ao", 2, 1, 8, 2)] if name == "heavy" else []
            for tag, mode, depth, samples, ao in configs + extra:
                hook_config(mode, depth, samples, ao)
                yield from settle(2)
                yield from self.played(f"{name} tumble {tag}", seconds=1.0)  # warm-up
                self.results["runs"].pop()
                yield from self.played(f"{name} tumble {tag}")
            if do_play:
                hou.setFrame(1)
                hold(cam.parmTuple("t"), cam.parmTuple("r"))
                freeze(False)
                for tag, mode, depth, samples, ao in configs:
                    hook_config(mode, depth, samples, ao)
                    yield from settle(2)
                    yield from self.played(f"{name} playback {tag}")
                f = int(hou.frame())
                for mode, tag in ((0, "native"), (2, "zerocopy")):
                    hook_config(mode, depth=1 if mode == 2 else 0)
                    yield from settle()
                    screenshot(f"{name}_{tag}_playback_f{f}")
                freeze(True)
            hook_config(2, depth=1)

        def still(name, label, seconds=1.5):
            """The view held still: the stored draft, then the worker's full
            look; the counters over `seconds`, and a screenshot."""
            self.hook.reset()
            started = time.perf_counter()
            viewport().draw()
            latency = None
            while time.perf_counter() - started < seconds:
                yield from wait(0.02)
                if latency is None and self.hook.stats().get("refineFrames", 0) > 0:
                    latency = time.perf_counter() - started
            st = self.hook.stats()
            rec = {k: st.get(k, 0) for k in ("beautyFrames", "draftFrames", "refineFrames", "refineMs",
                                             "redisplays", "refineCancels", "zeroFrames", "idsFrames",
                                             "renderMs", "probeFrames")}
            if rec["refineFrames"]:
                rec["refine_ms_each"] = rec["refineMs"] / rec["refineFrames"]
            rec["refine_shown_after_s"] = latency
            self.results.setdefault("still", {})[label] = rec
            log(f"still {label}: {json.dumps(rec)}")
            screenshot(f"{name}_{label}")

        if "refine" in PLAN or "select" in PLAN:
            for name in ("cornell", "heavy"):
                if "refine" not in PLAN:
                    break
                show_obj(name)
                freeze(True)
                hou.setFrame(1)
                center, radius = scene_frame(name)
                cam = hou.node("/obj").createNode("cam", f"orbit_{name}")
                cam.parm("resx").set(int(vsize[2]))
                cam.parm("resy").set(int(vsize[3]))
                orbit_expressions(cam.parmTuple("t"), cam.parmTuple("r"), center, radius)
                viewport().setCamera(cam)
                yield from settle()
                # The full look (8 samples, AO): every frame of it, against
                # a draft while moving and the full look on the worker.
                for tag, refine in (("full-look 8spp+ao refine off", 0), ("full-look 8spp+ao draft+refine", 1)):
                    hook_config(2, 1, 8, 2)
                    self.hook.set("refine", refine)
                    yield from settle(2)
                    yield from self.played(f"{name} tumble zero-copy {tag}", seconds=1.0)
                    self.results["runs"].pop()
                    yield from self.played(f"{name} tumble zero-copy {tag}")
                hou.setFrame(1)
                hook_config(2, 1, 1, 0)
                yield from settle()
                screenshot(f"{name}_draft_1spp")
                hook_config(2, 1, 8, 2)
                self.hook.set("refine", 1)
                yield from still(name, "still_refined_8spp_ao")
                self.hook.set("refine", 0)
                yield from still(name, "still_blocking_8spp_ao", seconds=1.0)
                self.hook.set("refine", 1)
                cam.destroy()
            if "select" in PLAN:
                name = "cornell"
                show_obj(name)
                obj = hou.node(f"/obj/{name}")
                hou.setFrame(1)
                viewport().homeAll() if hasattr(viewport(), "homeAll") else viewport().frameAll()
                obj.setSelected(True, clear_all_selected=True)
                for mode, tag in ((0, "native"), (2, "zerocopy")):
                    hook_config(mode, depth=1 if mode == 2 else 0)
                    yield from settle()
                    yield from still(name, f"selected_obj_{tag}", seconds=0.8)
                # The SOP viewer: one SOP templated, another selected.
                sv.setPwd(obj)
                yield from wait(1.0)
                tall = obj.node("tall_cd")
                tall.setTemplateFlag(True)
                obj.setSelected(False)
                for mode, tag in ((0, "native"), (2, "zerocopy")):
                    hook_config(mode, depth=1 if mode == 2 else 0)
                    yield from settle()
                    yield from still(name, f"sop_template_{tag}", seconds=0.8)
                tall.setTemplateFlag(False)
                sv.setPwd(hou.node("/obj"))
                obj.setSelected(True, clear_all_selected=True)
                # The cost of the ids: a selected object tumbled.
                center, radius = scene_frame(name)
                cam = hou.node("/obj").createNode("cam", f"orbit_sel_{name}")
                cam.parm("resx").set(int(vsize[2]))
                cam.parm("resy").set(int(vsize[3]))
                orbit_expressions(cam.parmTuple("t"), cam.parmTuple("r"), center, radius)
                viewport().setCamera(cam)
                obj.setSelected(True, clear_all_selected=True)
                hook_config(2, 1, 1, 0)
                yield from settle(2)
                yield from self.played(f"{name} tumble zero-copy selected (ids)", seconds=1.0)
                self.results["runs"].pop()
                yield from self.played(f"{name} tumble zero-copy selected (ids)")
                hou.clearAllSelected()
                yield from settle(2)
                yield from self.played(f"{name} tumble zero-copy unselected")
                cam.destroy()

        if "lopcam" in PLAN:
            # The hook against Houdini VK in the LOP viewer, through a still
            # USD camera and through the free (default) camera.
            show_obj(None)
            freeze(True)
            hou.setFrame(1)
            sv.setPwd(hou.node("/stage"))
            yield from wait(1.0)
            renderers = list(sv.hydraRenderers()) if hasattr(sv, "hydraRenderers") else []
            vk = next((r for r in renderers if "VK" in r), None) or next((r for r in renderers if "GL" in r), None)
            if vk:
                sv.setHydraRenderer(vk)
            self.hook.set("scope", 3)
            imps["cornell"].setDisplayFlag(True)
            center, radius = scene_frame("cornell")
            cam = hou.node("/stage").createNode("camera", "lcam")
            cam.setInput(0, imps["cornell"])
            cam.setDisplayFlag(True)
            cam.parmTuple("t").set((center[0] + 1.0, center[1] + 0.5, center[2] + radius))
            cam.parmTuple("r").set((-5.0, 8.0, 0.0))
            cam_path = cam.parm("primpath").eval()
            yield from wait(1.0)

            def describe(tag):
                v = viewport()
                try:
                    log(f"{tag}: viewTransform {list(v.viewTransform().asTuple())}")
                except Exception as exc:
                    log(f"{tag}: viewTransform failed {exc}")
                try:
                    st = cam.stage()
                    prim = st.GetPrimAtPath(cam_path)
                    from pxr import UsdGeom
                    m = UsdGeom.Xformable(prim).ComputeLocalToWorldTransform(hou.frame())
                    log(f"{tag}: camera prim {cam_path} world {[list(r) for r in m]}")
                except Exception as exc:
                    log(f"{tag}: camera prim failed {exc}")

            for view_tag in ("usdcam", "orbit_f1", "orbit_f30", "free"):
                if view_tag.startswith("orbit"):
                    if view_tag == "orbit_f1":
                        orbit_expressions(cam.parmTuple("t"), cam.parmTuple("r"), center, radius)
                    hou.setFrame(int(view_tag.split("_f")[1]))
                    yield from wait(0.5)
                    try:
                        viewport().setCamera(cam_path)
                    except Exception as exc:
                        log(f"setCamera({cam_path}) failed: {exc}")
                elif view_tag == "usdcam":
                    try:
                        viewport().setCamera(cam_path)
                    except Exception as exc:
                        log(f"setCamera({cam_path}) failed: {exc}")
                else:
                    try:
                        viewport().useDefaultCamera()
                    except Exception as exc:
                        log(f"useDefaultCamera failed: {exc}")
                    viewport().frameAll()
                    rotate_camera(viewport(), 25)
                for mode, tag in ((0, "native_VK"), (2, "hook")):
                    hook_config(mode, 1 if mode else 0, 1, 0)
                    yield from settle(3)
                    describe(f"lopcam {view_tag} {tag}")
                    screenshot(f"lopcam_{view_tag}_{tag}")
            hook_config(0)
            cam.destroy()
            sv.setPwd(hou.node("/obj"))

        if "lophook" in PLAN:
            # The hook in the LOP viewer: its meshes from the display LOP's
            # stage, against Houdini VK's own draw of the same stage.
            show_obj(None)
            freeze(True)
            hou.setFrame(1)
            sv.setPwd(hou.node("/stage"))
            yield from wait(1.0)
            try:
                renderers = list(sv.hydraRenderers())
            except Exception:
                renderers = []
            vk = next((r for r in renderers if "VK" in r), None) or next((r for r in renderers if "GL" in r), None)
            if vk:
                sv.setHydraRenderer(vk)
            self.hook.set("scope", 3)
            for name in ("cornell", "heavy"):
                imps[name].setDisplayFlag(True)
                center, radius = scene_frame(name)
                cam = hou.node("/stage").createNode("camera", f"lorbit_{name}")
                cam.setInput(0, imps[name])
                cam.setDisplayFlag(True)
                cam_path = cam.parm("primpath").eval() if cam.parm("primpath") else "/cameras/camera1"
                orbit_expressions(cam.parmTuple("t"), cam.parmTuple("r"), center, radius)
                yield from wait(2.0)
                try:
                    viewport().setCamera(cam_path)
                except Exception as exc:
                    log(f"setCamera({cam_path}) failed: {exc}")
                for mode, tag, samples, ao in ((0, "native VK", 1, 0), (2, "hook zero-copy", 1, 0),
                                               (2, "hook zero-copy 4spp+ao draft+refine", 4, 2)):
                    hook_config(mode, 1 if mode else 0, samples, ao)
                    yield from settle(2)
                    shot = tag.replace(" ", "_").replace("+", "")
                    # The orbit moves the camera every frame: each mode's
                    # picture at frame 1, or they show different views (the
                    # "all green" hook frame of run_lop1 was the camera at a
                    # later frame, outside the green wall, not a hook bug).
                    hou.setFrame(1)
                    yield from still(name, f"lop_{shot}", seconds=0.8)
                    yield from self.played(f"{name} tumble lop {tag}", seconds=1.0)
                    self.results["runs"].pop()
                    yield from self.played(f"{name} tumble lop {tag}")
                if name == "heavy":
                    hou.setFrame(1)
                    hold(cam.parmTuple("t"), cam.parmTuple("r"))
                    freeze(False)
                    for mode, tag in ((0, "native VK"), (2, "hook zero-copy")):
                        hook_config(mode, 1 if mode else 0, 1, 0)
                        yield from settle(2)
                        yield from self.played(f"{name} playback lop {tag}")
                    yield from still(name, "lop_hook_playback_end", seconds=0.5)
                    freeze(True)
                cam.destroy()
            hook_config(0)
            sv.setPwd(hou.node("/obj"))

        if "lopprobe" in PLAN:
            # What a scene hook sees in the LOP viewer (hook.log "LOP view:").
            show_obj(None)
            sv.setPwd(hou.node("/stage"))
            imps["cornell"].setDisplayFlag(True)
            yield from wait(2.0)
            yield from settle()
            screenshot("lopprobe_cornell")
            sv.setPwd(hou.node("/obj"))
            show_obj("cornell")
            yield from settle()

        if "all" in PLAN or "obj" in PLAN or "cornell" in PLAN:
            yield from objs("cornell", False)
        if "all" in PLAN or "obj" in PLAN or "heavy" in PLAN:
            yield from objs("heavy", True)
        hook_config(1)

        if "all" in PLAN or "lop" in PLAN:
            show_obj(None)
            freeze(True)
            hou.setFrame(1)
            sv.setPwd(hou.node("/stage"))
            yield from wait(1.0)
            try:
                renderers = list(sv.hydraRenderers())
            except Exception:
                renderers = []
            self.results["hydra_renderers"] = renderers
            vk = next((r for r in renderers if "VK" in r), None) or next((r for r in renderers if "GL" in r), None)
            for name in ("cornell", "heavy"):
                imps[name].setDisplayFlag(True)
                center, radius = scene_frame(name)
                cam = hou.node("/stage").createNode("camera", f"orbit_{name}")
                cam.setInput(0, imps[name])
                cam.setDisplayFlag(True)
                cam_path = cam.parm("primpath").eval() if cam.parm("primpath") else "/cameras/camera1"
                for renderer in ("TumbleView", vk):
                    if not renderer:
                        continue
                    delegate = renderer == "TumbleView"
                    tag = "TumbleView" if delegate else "HoudiniVK"
                    freeze(True)
                    hou.setFrame(1)
                    orbit_expressions(cam.parmTuple("t"), cam.parmTuple("r"), center, radius)
                    sv.setHydraRenderer(renderer)
                    yield from wait(3.0)
                    try:
                        viewport().setCamera(cam_path)
                    except Exception as exc:
                        log(f"setCamera({cam_path}) failed: {exc}")
                    yield from settle()
                    yield from wait(1.0)
                    screenshot(f"{name}_lop_{tag}")
                    yield from self.played(f"{name} tumble lop {renderer}", seconds=1.5, delegate=delegate)
                    self.results["runs"].pop()
                    yield from self.played(f"{name} tumble lop {renderer}", delegate=delegate)
                    if name == "heavy":
                        hou.setFrame(1)
                        hold(cam.parmTuple("t"), cam.parmTuple("r"))
                        freeze(False)
                        yield from settle()
                        yield from self.played(f"{name} playback lop {renderer}", delegate=delegate)
                        yield from settle()
                        yield from wait(1.0)
                        screenshot(f"{name}_lop_{tag}_playback_f{int(hou.frame())}")
                cam.destroy()
                imps[name].setDisplayFlag(True)
        self.finish()


RUNNER = None


def raise_window():
    """The main window on top: an occluded viewer skips its redraws, and the
    runs then count no frames at all (seen while another Houdini was in
    front). TH_SPIKE_RAISE=0 leaves the windows alone."""
    if os.environ.get("TH_SPIKE_RAISE", "1") != "1":
        return
    try:
        main = hou.qt.mainWindow()
        main.raise_()
        main.activateWindow()
    except Exception as exc:
        log(f"raise failed: {exc}")
        return
    # Windows keeps another process's window in front of a raised one; this
    # process's own window made topmost (TH_SPIKE_TOPMOST=1; off by default: a
    # hung run then covers the whole screen until it is ended) draws
    # over it, so the viewer is not occluded. Only our own window changes.
    if os.environ.get("TH_SPIKE_TOPMOST", "0") == "1" and sys.platform == "win32":
        try:
            import ctypes
            HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW = -1, 0x2, 0x1, 0x40
            hwnd = int(main.winId())
            swp = ctypes.windll.user32.SetWindowPos
            swp.argtypes = [ctypes.c_void_p, ctypes.c_void_p] + [ctypes.c_int] * 4 + [ctypes.c_uint]
            swp.restype = ctypes.c_int
            ok = swp(hwnd, HWND_TOPMOST, 0, 0, 0, 0,
                                                   SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW)
            log(f"topmost: {bool(ok)}")
        except Exception as exc:
            log(f"topmost failed: {exc}")


def _quit_watch():
    """A file named quit in the output directory ends a run left open
    (TH_SPIKE_QUIT=0)."""
    if os.path.exists(os.path.join(OUT, "quit")):
        hou.exit(suppress_save_prompt=True)


def start():
    """Ticks from hou.ui.addEventLoopCallback (about every 50 ms when idle,
    which is why the runs time Houdini's playback rather than step per tick)."""
    global RUNNER
    if RUNNER is not None:
        return
    RUNNER = Runner()
    RUNNER.gen = RUNNER.main()
    hou.ui.addEventLoopCallback(RUNNER.tick)
    hou.ui.addEventLoopCallback(_quit_watch)
    log("event loop callback added")


def _to_qt_ticks(runner):
    """A 100 ms timer beside the event loop callback (in case playback keeps
    the callback from firing). A zero-interval timer starved Houdini's idle
    redraws (no frames at all), so the timed runs are driven by Houdini's own
    playback, never by our ticks."""
    ms = int(os.environ.get("TH_SPIKE_TICK_MS", "100"))
    if ms <= 0:
        return
    from PySide6 import QtCore

    runner.timer = QtCore.QTimer()
    runner.timer.setInterval(ms)
    runner.timer.timeout.connect(runner.tick)
    runner.timer.start()
    log(f"backup qt timer every {ms} ms")
