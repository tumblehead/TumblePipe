"""Rig attributes th::animate writes as animated primvars.

A rig channel can put a number on a shape: a texture index, an image
sequence's frame, a variant. A rig attribute named `th_primvar_<name>`
(`PREFIX`), a number or a vector of 2 to 4 (ints or floats) on the shape's
primitives, points or detail, reaches the stage as the constant primvar
`primvars:<name>` on the prim the shape lands on, sampled every frame, so a
material reads it (a USD Primvar Reader of `<name>`) and picks a texture or
a sequence frame with the animation.

Read as visibility is (`animate_visibility.read_visibility`): the shape the
prim's first point is in decides, its primitives before its points, its
points before its detail. One prim, one value: shapes of one prim that
disagree give the first shape's.

The imports never read these attributes themselves (`INTERNAL_PATTERNS`,
left out of their Attributes pattern): `primvars:th_primvar_<name>` held at
the first frame would only sit beside the one that follows.

A frame whose topology changed (`animate_points.TopologyChanged`) writes
none: points are found by number, and its numbers are not the first
frame's. A saved range reads the frame before it there (an int is held, a
float is blended).

A texture switch's rig attributes (`th_tex_<name>`, `th_tex_<name>_template`,
`_labels`, `_path`: `tumblepipe.pipe.texture_switch`) come the same way,
under their own names (`TEX_PREFIX`): `primvars:th_tex_<name>` and so on,
strings and string arrays too. Not with Attributes `*` either. `apply`
fills a switch's `_path` from its template where the rig gave none
(`texture_switch.fill_paths`, from the asset the prim belongs to)."""

import numpy as np

from tumblepipe.pipe.houdini.lops.animate_geometry import enum_name
from tumblepipe.pipe.houdini.lops.animate_visibility import _visibility_sources

#: The prefix that makes a rig attribute an animated primvar.
PREFIX = 'th_primvar_'
#: The prefix of a texture switch's attributes, kept in the primvar's name.
TEX_PREFIX = 'th_tex_'
#: What th::animate's imports never read (`animate_points.attribute_pattern`).
INTERNAL_PATTERNS = (f'^{PREFIX}*', f'^{TEX_PREFIX}*')

_KINDS = ('Int', 'Float')
#: What a texture switch attribute may also be: a string, or an array of them.
_STRING_KINDS = ('String', 'StringArray')


def primvar_name(attrib_name: str) -> str | None:
    """The primvar a rig attribute `attrib_name` becomes (`th_primvar_x`:
    'x'; `th_tex_x`: 'th_tex_x'); None for one with neither prefix or with
    nothing after it."""
    if attrib_name.startswith(TEX_PREFIX):
        return attrib_name if len(attrib_name) > len(TEX_PREFIX) else None
    if not attrib_name.startswith(PREFIX):
        return None
    rest = attrib_name[len(PREFIX):]
    return rest or None


def _kind(attrib, strings=False):
    """('Int' or 'Float', size) for a numeric attribute of 1 to 4 values;
    with `strings`, ('String', 1) for a string and ('StringArray', 1) for
    an array of them; None for any other (a dictionary, a number array)."""
    kind = enum_name(attrib.dataType())
    size = attrib.size()
    array = getattr(attrib, 'isArrayType', lambda: False)()
    if strings and kind == 'String' and size == 1:
        return ('StringArray' if array else 'String'), 1
    if kind not in _KINDS or not 1 <= size <= 4:
        return None
    if array:
        return None
    return kind, size


def _names(geo) -> dict:
    """{attribute name: ('prim' | 'point' | 'detail', kind, size)} for
    `geo`'s rig primvar attributes, each read from its first class (the
    order `_reader` reads them)."""
    found = {}
    for where, attribs in (('prim', geo.primAttribs()), ('point', geo.pointAttribs()),
                           ('detail', geo.globalAttribs())):
        for attrib in attribs:
            name = attrib.name()
            if name in found or primvar_name(name) is None:
                continue
            kind = _kind(attrib, strings=name.startswith(TEX_PREFIX))
            if kind is not None:
                found[name] = (where, *kind)
    return found


def _reader(geo, name, where):
    """A function from a point's number in `geo` to rig attribute `name`
    of the shape it is in: of the first primitive using the point, of the
    point itself, or the detail's. None for a point with no primitive when
    the attribute is on the primitives."""
    if where == 'prim':
        def of_prim(number):
            prims = geo.point(number).prims()
            return prims[0].attribValue(name) if prims else None
        return of_prim
    if where == 'point':
        return lambda number: geo.point(number).attribValue(name)
    value = geo.attribValue(name)
    return lambda number: value


def read_rig_primvars(geo, mapping, unpacked_node=None) -> dict:
    """What `geo` (the dive's frame, laid out as `read_points` reads it)
    puts on each mapped prim through its `th_primvar_` and `th_tex_`
    attributes: {primvar name: (kind, size, [value or None per mapped
    prim])}, kind 'Int' or 'Float' (a name one shape has as ints and
    another as floats is 'Float'), a value a number or a tuple of `size`;
    for a `th_tex_` string kind 'String' or 'StringArray', a value a string
    or a tuple of them. None where the prim's shape has no such attribute
    (or one of another size, or a string where the first shape's is a
    number, or the other way round). Empty when no
    shape has any. Only for a frame with the first frame's topology: the
    points are found by number."""
    sources = _visibility_sources(geo, unpacked_node)
    found = [_names(source) for source in sources]
    names = sorted({name for names in found for name in names})
    if not names:
        return {}
    starts = np.cumsum([0] + [source.intrinsicValue('pointcount') for source in sources])
    index, bounds = mapping['index'], mapping['bounds']
    firsts = []  # per mapped prim, (source, its point number there) or None
    for i in range(len(mapping['paths'])):
        first = None
        if bounds[i + 1] > bounds[i]:
            number = int(index[int(bounds[i])])
            if 0 <= number < starts[-1]:
                source = int(np.searchsorted(starts, number, side='right')) - 1
                first = (source, number - int(starts[source]))
        firsts.append(first)
    read = {}
    for name in names:
        kinds = [names_[name] for names_ in found if name in names_]
        size = kinds[0][2]
        if kinds[0][1] in _STRING_KINDS:
            kind = kinds[0][1]

            def fits(entry, kind=kind):
                return entry[1] == kind
        else:
            kind = 'Float' if any(k == 'Float' for _, k, s in kinds
                                  if s == size and k in _KINDS) else 'Int'

            def fits(entry, size=size):
                return entry[1] in _KINDS and entry[2] == size
        readers = [
            _reader(source, name, names_[name][0])
            if name in names_ and fits(names_[name]) else None
            for source, names_ in zip(sources, found)
        ]
        values = []
        for first in firsts:
            value = None
            if first is not None and readers[first[0]] is not None:
                value = readers[first[0]](first[1])
            values.append(value)
        read[primvar_name(name)] = (kind, size, values)
    return read


def _type_name(kind, size):
    from pxr import Sdf
    names = {
        ('Int', 1): Sdf.ValueTypeNames.Int, ('Int', 2): Sdf.ValueTypeNames.Int2,
        ('Int', 3): Sdf.ValueTypeNames.Int3, ('Int', 4): Sdf.ValueTypeNames.Int4,
        ('Float', 1): Sdf.ValueTypeNames.Float, ('Float', 2): Sdf.ValueTypeNames.Float2,
        ('Float', 3): Sdf.ValueTypeNames.Float3, ('Float', 4): Sdf.ValueTypeNames.Float4,
        ('String', 1): Sdf.ValueTypeNames.String,
        ('StringArray', 1): Sdf.ValueTypeNames.StringArray,
    }
    return names[(kind, size)]


def _value(kind, size, value):
    """`value` as the USD value of a `kind` primvar of `size`."""
    from pxr import Gf, Vt
    if kind == 'String':
        return str(value)
    if kind == 'StringArray':
        values = value if isinstance(value, (tuple, list)) else (value,)
        return Vt.StringArray([str(v) for v in values])
    cast = float if kind == 'Float' else int
    if size == 1:
        return cast(value[0] if isinstance(value, (tuple, list)) else value)
    vector = getattr(Gf, f'Vec{size}{"f" if kind == "Float" else "i"}')
    return vector(*(cast(v) for v in value))


def author_rig_primvars(layer, paths, read, frame) -> None:
    """Each prim at `paths` (the mapped prims, in order) given a sample of
    every primvar `read` (`read_rig_primvars`) has a value for it at
    `frame`: `primvars:<name>`, constant, in `layer`. A prim with no value
    gets none. The attribute's type is the frame's; an attribute `layer`
    already has with another type is left as it is (the static import's
    own, or a primvar the node was told to read)."""
    from pxr import Sdf
    with Sdf.ChangeBlock():
        for name, (kind, size, values) in read.items():
            type_name = _type_name(kind, size)
            for path, value in zip(paths, values):
                if value is None:
                    continue
                attr_path = path.AppendProperty(f'primvars:{name}')
                attr = layer.GetAttributeAtPath(attr_path)
                if attr is None:
                    spec = layer.GetPrimAtPath(path) or Sdf.CreatePrimInLayer(layer, path)
                    attr = Sdf.AttributeSpec(spec, f'primvars:{name}', type_name,
                                             Sdf.VariabilityVarying)
                    attr.SetInfo('interpolation', 'constant')
                elif attr.typeName != type_name:
                    continue
                layer.SetTimeSample(attr_path, frame, _value(kind, size, value))


def asset_folders(stage, paths):
    """A function from a mapped prim's place in `paths` to the lookdev
    textures folder (`texture_switch.textures_dir`, a posix path) of the
    asset prim at or above it on `stage` (the stage coming into
    th::animate: a prim the dive made is not on it, its parents are); None
    for a prim under no asset. Each prim walked is looked at once."""
    from pxr import Sdf

    from tumblepipe.pipe import texture_switch
    from tumblepipe.pipe.houdini import prim_metadata
    from tumblepipe.util.uri import Uri

    known = {}

    def of_path(path):
        if path in known:
            return known[path]
        if stage is None or path.isEmpty or path == Sdf.Path.absoluteRootPath:
            return None
        prim = stage.GetPrimAtPath(path)
        metadata = prim_metadata.get_metadata(prim) if prim else None
        uri = Uri.parse(metadata['uri']) if metadata is not None else None
        if uri is not None and len(uri.segments) > 0 and uri.segments[0] == 'assets':
            try:
                folder = texture_switch.textures_dir(uri).as_posix()
            except Exception:
                folder = None
        else:  # a prim the dive made, or a part of the asset: its parent's
            folder = of_path(path.GetParentPath())
        known[path] = folder
        return folder

    return lambda i: of_path(paths[i])


def frame_rig_primvars(geo, mapping, unpacked_node, stage) -> dict:
    """`read_rig_primvars`, with each texture switch's `_path` filled from
    its template where the rig gave none (`texture_switch.fill_paths`, the
    folder from the asset prim at or above each mapped prim on `stage`)."""
    from tumblepipe.pipe import texture_switch

    read = read_rig_primvars(geo, mapping, unpacked_node)
    if not any(name.startswith(TEX_PREFIX) for name in read):
        return read
    return texture_switch.fill_paths(read, asset_folders(stage, list(mapping['paths'])))
