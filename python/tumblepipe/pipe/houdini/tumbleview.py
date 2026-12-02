"""Render a playblast cache with TumbleView (hdThPlayblast) through husk.

Every in-session playblast renders this way: the LOP and SOP ``th::playblast``
nodes, and the live playblast. Each writes its stage to a ``cache.usd`` first;
this writes a wrapper over it that renders only a colour buffer through one
camera (``render_settings.generate_playblast_wrapper``; the shot's own Karma
render settings make husk refuse our delegate) and runs husk on it.

The renderer and its generic husk helpers are the TumbleView package's
(``tumbleview``, a dependency since TumbleView was split out of TumblePipe);
this module adds TumblePipe's side: the wrapper, the node parms, the
progress bar. ``Look``, ``TumbleViewError``, ``frame_args`` and
``frame_path`` are TumbleView's, re-exported for this module's callers.
"""

import re
import subprocess
from pathlib import Path

import hou
import tumbleview
from tumbleview import Look, TumbleViewError, frame_args, frame_path  # noqa: F401

from tumblepipe.pipe.usd.render_settings import (
    PLAYBLAST_SETTINGS_PRIM_PATH,
    generate_playblast_wrapper,
)


def write_wrapper(cache_path: Path, camera_path: str, fps: float,
                  overrides=(), name: str = 'playblast.usda',
                  time_offset: int = 0) -> Path:
    """The wrapper layer beside ``cache_path``: the cache under
    ``overrides`` (layers over it, e.g. a render layer's hidden prims),
    rendering a colour buffer through ``camera_path``. A cache written on a
    shared-timeline Multi's frames is moved back by ``time_offset``, so the
    wrapper's frames are the shot's own."""
    wrapper_path = cache_path.parent / name
    wrapper_path.write_bytes(
        generate_playblast_wrapper(
            f'./{cache_path.name}', camera_path, fps, tuple(overrides),
            time_offset,
        ).encode('utf-8')
    )
    return wrapper_path


def husk_path() -> Path:
    """husk in this session's Houdini."""
    return tumbleview.husk_path(hou.text.expandString('$HFS'))


def husk_command(wrapper_path: Path, image_path: Path, res: tuple[int, int],
                 frames: list[int]) -> list[str]:
    """husk rendering ``frames`` of ``wrapper_path`` at ``res`` to
    ``image_path`` (a ``$F4`` pattern), through the wrapper's playblast
    render settings. Evenly spaced frames go as one range; any other list
    (the live playblast's current-frame-first order) as ``--frame-list``."""
    return tumbleview.husk_command(
        wrapper_path, image_path, res, frames,
        settings=PLAYBLAST_SETTINGS_PRIM_PATH, husk=husk_path(),
    )


def husk_env(fps: float, look: Look) -> dict:
    """This process's environment with the delegate (the installed
    TumbleView's) registered and ``look`` set."""
    return tumbleview.husk_env(look, fps, hou.applicationVersion()[0])


#: A th::playblast node's TumbleView parms and the ``Look`` keywords they
#: become: Lighting, Backface Culling, Transparency and DOF Method (menus,
#: read as strings; only the LOP has DOF Method), Ambient Occlusion and
#: Shadows (toggles, read as bools) and Light Bounces (an int, TP #128).
#: Not the hidden Occlusion Method
#: (``ao_method``), kept for older scenes and not read (TP #127).
NODE_LOOK_PARMS = (
    ('viewport_lighting', 'lighting'), ('cull', 'cull'),
    ('transparency', 'transparency'), ('dof_method', 'dof_method'),
)
NODE_LOOK_TOGGLES = (
    ('ambient_occlusion', 'ao'), ('shadows', 'shadows'),
)
NODE_LOOK_INTS = (
    ('bounces', 'bounces'),
)


def node_look_settings(node) -> dict:
    """The ``Look`` keywords of a th::playblast node's (LOP or SOP)
    TumbleView Lighting, Backface Culling, Transparency, DOF Method,
    Ambient Occlusion, Light Bounces and Shadows parms (``NODE_LOOK_PARMS``,
    ``NODE_LOOK_TOGGLES``, ``NODE_LOOK_INTS``). A parm
    the node's HDA lacks (a scene from before it) keeps the ``Look``'s
    default."""
    out = {}
    for parm_name, key in NODE_LOOK_PARMS:
        parm = node.parm(parm_name)
        if parm is not None:
            out[key] = parm.evalAsString()
    for parm_name, key in NODE_LOOK_TOGGLES:
        parm = node.parm(parm_name)
        if parm is not None:
            out[key] = bool(parm.eval())
    for parm_name, key in NODE_LOOK_INTS:
        parm = node.parm(parm_name)
        if parm is not None:
            out[key] = int(parm.eval())
    return out


def render(cache_path: Path, image_path: Path, camera_path: str,
           frames: list[int], fps: float, res: tuple[int, int],
           look: Look | None = None, overrides=(),
           wrapper_name: str = 'playblast.usda', time_offset: int = 0) -> None:
    """Render ``frames`` (the shot's own) of the cache through
    ``camera_path`` to ``image_path``, in this session, with a progress bar
    the artist can cancel (which stops husk and raises
    hou.OperationInterrupted). A cache on a shared-timeline Multi's frames
    is read ``time_offset`` later (write_wrapper). Raises TumbleViewError
    when husk fails or a frame is missing."""
    look = look or Look()
    wrapper_path = write_wrapper(
        cache_path, camera_path, fps, overrides, wrapper_name, time_offset
    )
    command = husk_command(wrapper_path, image_path, res, frames)
    returncode, log = run_husk(command, husk_env(fps, look), len(frames))
    missing = [f for f in frames if not frame_path(image_path, f).exists()]
    if returncode == 0 and not missing:
        return
    raise TumbleViewError(failure_message(returncode, log, len(frames), len(missing)))


def failure_message(returncode: int, log: str, frames: int, missing: int) -> str:
    """Why husk failed (``tumbleview.failure_message``), naming this
    TumblePipe install when it found no renderer."""
    return tumbleview.failure_message(
        returncode, log, frames, missing, 'This TumblePipe install'
    )


#: husk's progress lines at --verbose 'a': "ALF_PROGRESS 42%".
_PROGRESS = re.compile(r'ALF_PROGRESS\s+(\d+)%')


def run_husk(command: list[str], env: dict, frames: int) -> tuple[int, str]:
    """Run husk with a progress bar the artist can cancel (which stops
    husk and raises hou.OperationInterrupted). Its exit code and log."""
    lines = []
    flags = getattr(subprocess, 'CREATE_NO_WINDOW', 0)
    process = subprocess.Popen(
        command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, errors='replace', creationflags=flags,
    )
    try:
        with hou.InterruptableOperation(
            'Playblast', long_operation_name=f'Rendering {frames} frames',
            open_interrupt_dialog=True,
        ) as operation:
            for line in process.stdout:
                lines.append(line.rstrip())
                match = _PROGRESS.search(line)
                if match:
                    operation.updateLongProgress(int(match.group(1)) / 100.0)
            process.wait()
    except BaseException:
        process.kill()
        process.wait()
        raise
    return process.returncode, '\n'.join(lines)
