"""Paths in the project a node writes into a parm, spelled so a saved scene
follows the project when it moves.

A node that writes ``E:/goblinandcactus_render/.../beauty.$F4.exr`` into a
File COP saves that path with the scene, and a project moved to another
drive (or opened where the share is mounted elsewhere) goes on reading the
old place. th::cache did that (wifi_retina, 2026-12-03, fixed in
``cache.py``); th::import_render, th::import_rig, th::layout_rigs and
th::render_debug did the same with the files they import.

:func:`portable` spells such a path as its folder's storage URI, resolved by
:func:`folder` each time Houdini evaluates the parm, then the file name as
it was (its ``$F4`` or backtick frame expression kept)::

    `pythonexprs("__import__('tumblepipe.pipe.houdini.project_paths',
        fromlist=['folder']).folder('render:/shots/SQ010/SH0010/...')")`/beauty.$F4.exr

The folder is taken under the storage root it is in (the longest root
first: ``export:/`` before ``project:/``). ``temp:/`` is machine-local
scratch, never named. A path under no root, or whose folder is no valid URI
(a space in a name), is written as it was.

Scenes saved before (v1.146.0) hold the absolute path; :func:`heal` turns
one into the same file where the project is now, which the nodes' OnLoaded
calls once the scene has loaded. Only parms the pipeline itself writes are
healed: a path typed by hand is never passed to it.

No ``hou`` here: the expression runs in Houdini, the tests run it headless.
"""

from __future__ import annotations

from pathlib import Path

from tumblepipe.api import api, path_str
from tumblepipe.storage import PURPOSES
from tumblepipe.util.uri import Uri

#: The storage purposes a portable path may name. ``temp`` is per machine
#: (``local_temp``): a parm holding one is scratch for the run that wrote it.
NAMED_PURPOSES = ('project', 'config') + tuple(p for p in PURPOSES if p != 'temp')

#: How a portable value starts; a value that starts so is never healed.
EXPRESSION_PREFIX = '`pythonexprs('

_EXPRESSION = (
    "`pythonexprs(\"__import__('" + __name__ + "', "
    "fromlist=['folder']).folder('{uri}')\")`"
)


def folder(raw_uri: str) -> str:
    """The folder ``raw_uri`` names in the project as it is now: what a
    portable parm evaluates, each time Houdini reads it."""
    return path_str(api.storage.resolve(Uri.parse(raw_uri)))


def roots() -> list[tuple[str, str]]:
    """``(purpose, root)`` of every named storage purpose, the longest root
    first, roots without a trailing slash."""
    found = []
    for purpose in NAMED_PURPOSES:
        try:
            root = path_str(api.storage.resolve(Uri.parse(f'{purpose}:/')))
        except ValueError:
            continue
        found.append((purpose, root.rstrip('/')))
    return sorted(found, key=lambda item: len(item[1]), reverse=True)


def split_file(text: str) -> tuple[str, str]:
    """``(folder, file name)`` of a path whose file name may hold a backtick
    expression with slashes in it (``padzero(4, $F-ch("../../x"))`` in
    backticks): split at the last slash outside backticks."""
    inside, cut = False, -1
    for index, char in enumerate(text):
        if char == '`':
            inside = not inside
        elif char == '/' and not inside:
            cut = index
    if cut < 0: return '', text
    return text[:cut], text[cut + 1:]


def _relative(folder_text: str, root: str) -> str | None:
    if folder_text == root: return ''
    if folder_text.startswith(root + '/'): return folder_text[len(root) + 1:]
    return None


def portable(path) -> str:
    """How a parm spells ``path`` (a file, its name possibly with a frame
    token): its folder as a storage URI resolved when Houdini evaluates the
    parm, then its file name. A path under no named storage root, or whose
    folder is no valid URI, comes back as it was (forward slashes)."""
    text = path_str(path)
    folder_text, file_name = split_file(text)
    if not folder_text or not file_name: return text
    for purpose, root in roots():
        relative = _relative(folder_text, root)
        if relative is None: continue
        uri = f'{purpose}:/{relative}'
        try:
            Uri.parse(uri)
        except ValueError:
            return text
        return f'{_EXPRESSION.format(uri=uri)}/{file_name}'
    return text


def is_portable(raw: str) -> bool:
    """Whether a parm value is in :func:`portable`'s expression form."""
    return raw.startswith(EXPRESSION_PREFIX)


def _is_absolute(text: str) -> bool:
    return text.startswith('/') or (len(text) > 2 and text[1] == ':' and text[2] == '/')


def heal(raw: str) -> str | None:
    """The value a parm the pipeline wrote as an absolute path should hold
    now; None when it should stay as it is.

    A path inside one of this project's storage roots becomes portable. A
    path from where the project used to be (another drive, another mount)
    is read under each root whose folder name it passes through
    (``.../goblinandcactus_render/shots/...`` under the render root,
    ``.../export/assets/...`` under the export root); the reading that keeps
    the most of the old path and whose folder is on disk wins. Empty
    values, values already portable, relative or variable paths
    (``$HIP/...``), and paths with no reading on disk (passing through no
    root's folder name, or not moved over) are left alone."""
    if not raw or is_portable(raw) or raw.startswith(('`', '$')): return None
    text = raw.replace('\\', '/')
    if not _is_absolute(text): return None
    folder_text, file_name = split_file(text)
    if not file_name: return None
    named = roots()
    if any(_relative(folder_text, root) is not None for _, root in named):
        value = portable(text)
        return None if value == raw else value
    parts = [part for part in folder_text.split('/') if part]
    readings = []
    for _, root in named:
        base = root.rsplit('/', 1)[-1].casefold()
        if not base: continue
        for index, part in enumerate(parts):
            if part.casefold() != base: continue
            tail = parts[index + 1:]
            readings.append((len(tail), '/'.join([root, *tail])))
    # The most of the old path kept first: a root's folder name met again
    # inside the old relative path (a 'shots' under the cache) reads less.
    readings.sort(key=lambda reading: -reading[0])
    chosen = next((r for _, r in readings if Path(r).is_dir()), None)
    if chosen is None: return None
    value = portable(f'{chosen}/{file_name}')
    return None if value == raw else value


def heal_parm(parm) -> bool:
    """Heal the value ``parm`` holds (:func:`heal`); True when it changed.
    A missing parm (None) is left alone."""
    if parm is None: return False
    raw = parm.unexpandedString()
    healed = heal(raw)
    if healed is None: return False
    parm.set(healed)
    return True
