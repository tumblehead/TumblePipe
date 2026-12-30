"""Texture switches: a rig picks a texture, the shot's USD carries the pick.

TumbleRig's Texture Switch rig node writes, on a character shape's detail:

- `th_tex_<name>`: the switch, an int keyed per frame (0 is the first
  texture);
- `th_tex_<name>_template`: where the textures are, with tokens for the
  pick (`expand`);
- `th_tex_<name>_labels`: the textures' names, in switch order (a string
  array, or one string split at its commas, else its spaces);
- `th_tex_<name>_path`: the picked texture's file, per frame (TumbleRig's
  Texture Paths SOP), when the rig works it out itself.

th::animate writes each of them on the shape's prims as the constant
primvar `primvars:th_tex_...` of the same name, sampled every frame
(`animate_rig_primvars`). A switch with a template and no path (or an
empty one) gets its `_path` filled here (`fill_paths`), from the asset the
prim belongs to: TumbleRig's own `TumbleRig.texture_switch.resolve` when
TumbleRig is loaded (called by keyword: template, index, labels, folder;
its answer is used when it is a non-empty string), else `expand`.

Lookdev keeps an asset's switch textures in the asset's lookdev folder,
`<project>/assets/<category>/<asset>/lookdev/textures` (`textures_dir`). A
template or a rig path that is relative is under that folder.

`material_layer` writes an example lookdev material that reads
`primvars:th_tex_<name>`: one MaterialX image per texture and a switch
picking between them by the primvar.

Nothing here imports `hou` or `pxr`; the layer is written as text.
"""

from __future__ import annotations

import posixpath
import re
from typing import Callable, Iterable, Optional, Sequence

#: The prefix of a texture switch's rig attributes and primvars.
PREFIX = 'th_tex_'
TEMPLATE = '_template'
LABELS = '_labels'
PATH = '_path'
FIRST = '_first'
SUFFIXES = (TEMPLATE, LABELS, PATH, FIRST)

#: The asset's department folder and the folder in it holding switch textures.
LOOKDEV = 'lookdev'
TEXTURES = 'textures'

#: The most textures one MaterialX switch picks between.
MAX_TEXTURES = 10


def switch_name(primvar: str, kind: str, size: int = 1) -> Optional[str]:
    """`<name>` when `primvar` (a primvar's or rig attribute's name, of
    `kind` and `size`) is a switch, `th_tex_<name>` as one int or float
    (skipping `_first` companion attributes); else None.
    A switch may be named like another's template, labels or path
    (`eyes_path`): its kind tells them apart."""
    if not primvar.startswith(PREFIX) or kind not in ('Int', 'Float') or size != 1:
        return None
    name = primvar[len(PREFIX):]
    if not name or name.endswith(FIRST):
        return None
    return name


def parse_labels(value) -> list[str]:
    """The labels a `_labels` value holds: a string array's strings, or a
    string split at its commas (when it has any) else at its spaces."""
    if value is None:
        return []
    if isinstance(value, (tuple, list)):
        return [str(label).strip() for label in value]
    text = str(value)
    parts = text.split(',') if ',' in text else text.split()
    return [part.strip() for part in parts if part.strip()]


_BRACED = re.compile(r'\{(index|label)(?::([^{}]*))?\}')
_FRAME = re.compile(r'\$F(\d?)(?![A-Za-z_])')


def label_of(index: int, labels: Sequence[str], first: int = 0) -> str:
    """The label of texture `index` (where `first` is the number of the first
    label, 0 by default); its number when it has none."""
    index = int(round(index))
    slot = index - int(round(first))
    if 0 <= slot < len(labels) and labels[slot]:
        return labels[slot]
    return str(index)


def expand(template: str, index: int, labels: Sequence[str] = (),
           first: int = 0) -> str:
    """`template` with the pick filled in: `{index}` (or `{index:04}`, any
    Python format spec), `{label}` (the label of `index`, offset by `first`,
    or its number when it has none) and Houdini's `$F` / `$F4` for an image
    sequence, whose frame is the index. Anything else is left as it is (`<UDIM>`)."""
    index = int(round(index))
    first = int(round(first))

    def braced(match):
        token, spec = match.group(1), match.group(2) or ''
        value = index if token == 'index' else label_of(index, labels, first)
        try:
            return format(value, spec)
        except (ValueError, TypeError):
            return str(value)

    def frame(match):
        pad = match.group(1)
        return str(index).zfill(int(pad)) if pad else str(index)

    return _FRAME.sub(frame, _BRACED.sub(braced, template))


def is_absolute(path: str) -> bool:
    """A path that is not under the lookdev textures folder: absolute (a
    drive, a root, a share) or starting with a variable (`$TH_PROJECT_PATH`)."""
    text = path.replace('\\', '/')
    return (text.startswith('/') or text.startswith('$')
            or re.match(r'^[A-Za-z]:/', text) is not None)


def under(folder: Optional[str], path: str) -> str:
    """`path` as a posix path, under `folder` when it is relative and there
    is a folder."""
    text = path.replace('\\', '/')
    if not folder or not text or is_absolute(text):
        return text
    return posixpath.join(str(folder).replace('\\', '/').rstrip('/'), text)


def _rig_resolver() -> Optional[Callable]:
    """TumbleRig's `texture_switch.resolve` when TumbleRig is loaded."""
    try:
        from TumbleRig import texture_switch  # type: ignore[import-not-found]
    except Exception:
        return None
    resolve = getattr(texture_switch, 'resolve', None)
    return resolve if callable(resolve) else None


def resolve_path(template: str, index: int, labels: Sequence[str],
                 folder: Optional[str], rig_resolver=_rig_resolver,
                 first: int = 0) -> str:
    """The file switch texture `index` is: TumbleRig's answer when it is
    loaded and gives one, else `template` expanded; under `folder` (the
    asset's lookdev textures) when relative. '' for no template."""
    if not template:
        return ''
    index = int(round(index))
    first = int(round(first))
    resolve = rig_resolver() if rig_resolver is not None else None
    if resolve is not None:
        got = None
        try:
            got = resolve(template=template, index=index,
                          labels=list(labels), folder=folder, first=first)
        except TypeError:
            # Older TumbleRig.texture_switch.resolve predates `first=`: call it
            # without `first` when first == 0, else fall back to expand().
            if first == 0:
                try:
                    got = resolve(template=template, index=index,
                                  labels=list(labels), folder=folder)
                except Exception:
                    got = None
        except Exception:
            got = None
        if isinstance(got, str) and got:
            return under(folder, got)
    return under(folder, expand(template, index, labels, first=first))


def fill_paths(read: dict, folder_of: Callable[[int], Optional[str]],
               rig_resolver=_rig_resolver) -> dict:
    """`read` (`animate_rig_primvars.read_rig_primvars`: {primvar name:
    (kind, size, [value or None per prim])}) with each switch's
    `th_tex_<name>_path` filled where a prim has the switch and its
    template but no path (or an empty one), and a relative path the rig
    gave put under the prim's folder. `folder_of(i)` is the lookdev
    textures folder of prim `i` (None when it belongs to no asset); it is
    asked once a prim, and only for a prim that needs it. `read` is left
    as it is; a switch with no template anywhere adds no `_path`."""
    out = dict(read)
    folders: dict[int, Optional[str]] = {}

    def folder(i):
        if i not in folders:
            folders[i] = folder_of(i)
        return folders[i]

    for primvar, (kind, size, values) in read.items():
        name = switch_name(primvar, kind, size)
        if name is None:
            continue
        template = read.get(f'{PREFIX}{name}{TEMPLATE}')
        path = read.get(f'{PREFIX}{name}{PATH}')
        if path is not None and path[0] != 'String':
            continue  # not a path: leave the rig's attribute alone
        labels = read.get(f'{PREFIX}{name}{LABELS}')
        first_attr = read.get(f'{PREFIX}{name}{FIRST}')
        has_first = (first_attr is not None
                     and first_attr[0] in ('Int', 'Float')
                     and first_attr[1] == 1)
        has_template = template is not None and template[0] == 'String'
        paths = list(path[2]) if path is not None else [None] * len(values)
        changed = False
        for i, index in enumerate(values):
            given = paths[i]
            if given:
                fixed = under(folder(i), given) if not is_absolute(given) else given
                if fixed != given:
                    paths[i], changed = fixed, True
                continue
            if index is None or not has_template or not template[2][i]:
                continue
            prim_labels = parse_labels(labels[2][i]) if labels is not None else []
            raw_first = first_attr[2][i] if has_first else None
            prim_first = int(round(raw_first)) if raw_first is not None else 0
            paths[i] = resolve_path(template[2][i], index, prim_labels, folder(i),
                                    rig_resolver, first=prim_first)
            changed = changed or bool(paths[i])
        if changed:
            out[f'{PREFIX}{name}{PATH}'] = ('String', 1, paths)
    return out


###############################################################################
# Where lookdev keeps switch textures
###############################################################################
def textures_dir(asset_uri):
    """The folder an asset's switch textures live in:
    `<project>/assets/<category>/<asset>/lookdev/textures` (the asset's
    own folder, not a Multi's)."""
    from tumblepipe.pipe.paths.workspace import entity_root_path

    return entity_root_path(asset_uri) / LOOKDEV / TEXTURES


###############################################################################
# An example lookdev material reading a switch
###############################################################################
def material_layer(name: str, files: Iterable[str], material: str = '') -> str:
    """A USD layer (text) whose default prim is a MaterialX standard surface
    `Material` whose base colour is texture `primvars:th_tex_<name>` picks:
    `files[i]` for value i (at most `MAX_TEXTURES`), through MaterialX
    `geompropvalue` and `switch`. A file may hold `<UDIM>`. Assign it in a
    lookdev scene to the shapes the switch is on; the shot's prims carry
    the primvar."""
    files = [str(f).replace('\\', '/') for f in files]
    if not name or not re.match(r'^[A-Za-z_][A-Za-z0-9_]*$', name):
        raise ValueError(f'texture switch name {name!r} is not a USD name')
    if not 1 <= len(files) <= MAX_TEXTURES:
        raise ValueError(f'a switch picks between 1 and {MAX_TEXTURES} textures, '
                         f'not {len(files)}')
    material = material or f'{PREFIX}{name}'
    root = f'/{material}'
    primvar = f'{PREFIX}{name}'
    lines = [
        '#usda 1.0',
        '(',
        f'    defaultPrim = "{material}"',
        ')',
        '',
        f'def Material "{material}"',
        '{',
        f'    token outputs:mtlx:surface.connect = <{root}/surface.outputs:out>',
        '',
        '    def Shader "pick"',
        '    {',
        '        uniform token info:id = "ND_geompropvalue_integer"',
        f'        string inputs:geomprop = "{primvar}"',
        '        int inputs:default = 0',
        '        int outputs:out',
        '    }',
    ]
    for i, path in enumerate(files):
        lines += [
            '',
            f'    def Shader "texture{i}"',
            '    {',
            '        uniform token info:id = "ND_image_color3"',
            f'        asset inputs:file = @{path}@ (',
            '            colorSpace = "srgb_texture"',
            '        )',
            '        color3f outputs:out',
            '    }',
        ]
    lines += [
        '',
        '    def Shader "switch"',
        '    {',
        '        uniform token info:id = "ND_switch_color3I"',
        f'        int inputs:which.connect = <{root}/pick.outputs:out>',
    ]
    lines += [f'        color3f inputs:in{i + 1}.connect = <{root}/texture{i}.outputs:out>'
              for i in range(len(files))]
    lines += [
        '        color3f outputs:out',
        '    }',
        '',
        '    def Shader "surface"',
        '    {',
        '        uniform token info:id = "ND_standard_surface_surfaceshader"',
        f'        color3f inputs:base_color.connect = <{root}/switch.outputs:out>',
        '        token outputs:out',
        '    }',
        '}',
        '',
    ]
    return '\n'.join(lines)


def example_files(template: str, labels: Sequence[str], folder: Optional[str],
                  first: int = 0) -> list[str]:
    """The files a switch's template names for each of its labels, under
    `folder`: what `material_layer` is handed for a switch."""
    first = int(round(first))
    return [under(folder, expand(template, first + i, labels, first=first))
            for i in range(len(labels))]
