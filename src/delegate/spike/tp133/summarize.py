"""One line per run of a results.json."""
import json
import sys

r = json.load(open(sys.argv[1], encoding="utf-8"))
for run in r["runs"]:
    h, c, d = run.get("hook"), run.get("core"), run.get("delegate")
    s = f"{run['label']:<44} fps {run['fps']:6.2f}"
    if "frames_played" in run:
        s += f" played {run['frames_played']:4d} redraws {run['probe_redraws']:5.0f} draw {run['draw_ms']:6.1f} ms (max {run['draw_max_ms']:6.1f})"
    else:
        s += f" steps {run['steps']:3d} to {run.get('timeouts', 0)}"
    if "synchronous_draw" in run:
        s += f" sync={run['synchronous_draw']} ms/redraw {run['ms_per_redraw']:.1f}"
    if h:
        s += " | hook " + " ".join(f"{k.replace('_ms', '')} {v:.1f}" for k, v in h.items() if isinstance(v, (int, float)) and k not in ("triangles", "meshes", "failures", "depth_written_frames"))
    if c:
        s += " | core " + " ".join(f"{k.replace('_ms', '')} {v:.1f}" for k, v in c.items())
    if d:
        s += f" | delegate {d} ({run.get('delegate_fps', 0):.2f}/s)"
    print(s)
print("notes:", r.get("notes"), "failed:", r.get("failed"))
