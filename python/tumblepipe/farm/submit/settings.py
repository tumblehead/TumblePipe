"""Per-entity settings resolution for the Submit Jobs dialog.

Pure functions — no Qt, no ``hou``, and no config reads. Everything here
takes an already-resolved properties dict (the caller fetches those inside
one ``config.coherent()`` scope) and returns plain data, so the whole
resolution policy is testable headlessly. See
``tests/test_submit_settings.py``.

Why this module exists
----------------------

``SubmitJobsDialog`` used to seed every field from the *first* checked
entity and then send one shared ``settings`` dict for the whole batch. That
made a multi-shot submit render every shot over the primary shot's frame
range — silently, because ``batch_submit`` filled a missing frame key with
a hardcoded 1001-1100. The playblast's frames (Remy, 2026-11-26) resolve
the same way: each shot's own range and rolls unless the artist sets them.

So a submission field has three possible sources, in priority order:

1. an **exception** — an explicit per-entity override,
2. a **pinned** form field — an explicit choice meant for the whole batch,
3. the **entity's own properties** — the per-entity default.

A field the artist never touches stays on (3), which is the safe default
and the opposite of what the dialog used to do. :func:`resolve_settings`
is that priority order; :func:`field_agreement` is what lets the form show
``⟨per entity⟩`` when the checked entities disagree.

Batch fields vs entity fields
-----------------------------

A :class:`Field` with ``prop=None`` has no per-entity source — Range mode,
Standalone, Copy to edit and the channel list are choices *about the
submission*, not properties *of the entity*. They always come from the
form and can never read ``⟨per entity⟩``.

``channels`` is a batch *choice* resolved per entity. The channel menu lists
the union over the batch and the checks apply to the whole batch, but each
entity submits only
the checked channels it defines (:func:`entity_channels`, in menu order, so
``default`` stays first). Sending every checked channel to every entity is
what doubled farm time on 2026-10-09: an "All" pick across 19 shots sent
``feathers`` to 18 shots that never defined it, and each built a
``feathers`` stage out of default layers and rendered the default scene
again under that name.

A skip is never silent. :func:`entity_warnings` names every checked channel
an entity will skip, and an entity whose intersection is *empty* — render
on, but none of the checked channels defined — gets a blocking
:func:`entity_errors` entry rather than a submit that renders nothing (or,
worse, a fallback to ``default`` nobody asked for). A per-entity exception
is taken as given; ``submit_entity_batch`` refuses any channel the entity
does not define, so that path still fails loudly on the farm side.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Callable, Collection, Sequence

from tumblepipe.config.department_off import read_disabled_departments
# Pure as this module (no pipeline imports): the Preview Frames List and
# Frame List readings.
from tumblepipe.farm.specs import frame_ranges
from tumblepipe.farm.specs import preview_frames
from tumblepipe.farm.specs import repair
from tumblepipe.farm.specs import submission
from tumblepipe.pipe.usd.render_overrides import KARMA_SETTINGS
from tumblepipe.pipe.usd.render_settings import valid_camera_override
from tumblepipe.util.text import ordinal

# Sentinel: this field has no fallback constant. When it resolves to
# neither an exception, a pinned form value, nor an entity property, the
# key is left OUT of the settings dict entirely, and
# ``batch_submit.submit_entity_batch`` raises. This is what stops a shot
# with no configured frame range from quietly rendering 1001-1100.
REQUIRED = object()

# Sentinel: the checked entities do not agree on this field's value, so the
# form shows a placeholder rather than any one entity's number.
MIXED = object()

# Every entity has this channel implicitly. Mirrors
# ``tumblepipe.config.channels.DEFAULT_CHANNEL``; not imported, because
# that module pulls in ``tumblepipe.api`` at import time and this one stays
# free of pipeline imports so the tests can load it directly.
DEFAULT_CHANNEL = 'default'

#: The key of a channel list: the entity property, the batch form field and
#: the resolved submission setting all use it. A local copy of
#: ``tumblepipe.config.channels.CHANNEL_PROPERTY`` for the same reason as
#: :data:`DEFAULT_CHANNEL`; ``tests/test_channels.py`` pins the two equal.
CHANNEL_LIST_KEY = 'channels'

#: The Render section's Camera override field (a farm override, see FIELDS).
CAMERA_KEY = 'render_camera'


@dataclass(frozen=True)
class Field:
    """One submission setting.

    Args:
        key: The key ``batch_submit.submit_entity_batch`` reads. Frozen
            wire tokens — renaming one changes the farm contract.
        section: ``'publish'`` | ``'render'`` | ``'playblast'`` |
            ``'comp'``. The field is resolved only when its section is
            enabled.
        label: Human label, named in a bad value's error.
        prop: Dotted path into the entity's resolved properties, or
            ``None`` for a batch field (see the module docstring).
        default: Fallback when the entity carries no value. :data:`REQUIRED`
            means "omit the key instead of guessing".
        kind: The type every source must hold — ``'int'``,
            ``'bool'``, ``'str'`` or ``'list'``.
        override: A farm-time override of a value the scene's own nodes
            author (samples, motion blur, DOF on th::render_settings). It
            has no entity source and no default: left unpinned it is not
            sent at all, so the render uses what the scene says. Sending a
            seeded default here is what rendered motion blur for a scene
            whose render settings turned it off. The comp's frames work
            the same way: left unset they follow the range batch_submit
            reads (the render's, else the shot's).
        derive: Reads the entity's value out of another property when
            ``prop`` carries none, before ``default`` (the playblast size
            from the shot's render resolution). None when nothing derives.
        attribute: The Karma RenderSettings attribute a render override
            sets on the farm (:data:`RENDER_OVERRIDES`), the one the
            project's root layer authors for it
            (``pipe.usd.render_overrides.KARMA_SETTINGS``). Only an
            override has one; the comp's frames are overrides without.
    """

    key: str
    section: str
    label: str
    prop: str | None = None
    default: Any = None
    kind: str = 'str'
    override: bool = False
    derive: Callable[[dict], Any] | None = None
    attribute: str | None = None

    def __post_init__(self):
        if self.attribute is not None and not self.override:
            raise ValueError(
                f"{self.key}: only an override sets a render attribute on the farm"
            )


def _resolution_axis(axis: int) -> Callable[[dict], Any]:
    """One side of the entity's ``render.resolution``, or None when it has
    no usable one. Both sides or neither: half a resolution beside a
    default is a size nobody configured."""
    def derive(properties: dict) -> Any:
        value = nested(properties, 'render.resolution')
        if not isinstance(value, (list, tuple)) or len(value) != 2:
            return None
        for side in value:
            if isinstance(side, bool) or not isinstance(side, int) or side <= 0:
                return None
        return value[axis]
    return derive


# The field table. Property paths and defaults match what the dialog and
# ``batch_submit`` used before per-entity resolution, so an entity that
# defines everything resolves to exactly the old values — the behaviour
# change is confined to entities that *differ* from the primary.
FIELDS: tuple[Field, ...] = (
    # ── Publish ───────────────────────────────────────────
    Field('pub_pool', 'publish', 'Pool',
          prop='farm.default_pool', default='general', kind='str'),
    Field('pub_priority', 'publish', 'Priority',
          prop='farm.priority', default=50, kind='int'),

    # ── Render ────────────────────────────────────────────
    Field('render_department', 'render', 'Department',
          prop='submission.render.department', kind='str'),
    # Batch fields: choices about the submission, not the entity.
    Field(CHANNEL_LIST_KEY, 'render', 'Channels',
          prop=None, default=(DEFAULT_CHANNEL,), kind='list'),
    Field('render_mode', 'render', 'Range', prop=None, default='full',
          kind='str'),
    Field('standalone', 'render', 'Standalone', prop=None, default=False,
          kind='bool'),
    Field('copy_to_edit', 'render', 'Copy to edit', prop=None, default=False,
          kind='bool'),
    # The Preview Frames List beside the Preview box (farm.specs.preview_frames):
    # empty previews first/middle/last. A batch field: key poses differ per
    # shot, but the grid has no per-row settings to hold one per shot.
    Field('preview_frame_list', 'render', 'Preview frames list', prop=None,
          default='', kind='str'),
    # The Frame List (farm.specs.frame_ranges, #84): empty renders First..
    # Last; else only the ranges typed, inside each row's rolled range. A
    # batch field, as the Preview Frames List.
    Field('frame_list', 'render', 'Frame list', prop=None, default='',
          kind='str'),
    # The Step (Remy, 2026-11-17): render every Nth frame of the range (or
    # of each Frame list range), counted from its first. A batch field, a
    # farm override the dialog shows: the scene authors no step for a
    # shot's render. It only sets the frames (TP #134): a stepped render is
    # published, complete on its step (animation on twos).
    Field('render_step', 'render', 'Step', prop=None, default=1, kind='int'),
    # Check render (TP #134), beside the Step: a look, never published (no
    # daily, no Copy to edit, :func:`check_disabled`), on any Step. A batch
    # field, off by default; a form saved before it reads off.
    Field('render_check', 'render', 'Check render', prop=None, default=False,
          kind='bool'),
    # Into version (#92, gabriel/Magnus 2026-11-21): '' renders new
    # versions; ``latest`` or a version name renders the Frame list into
    # that existing version (farm.specs.repair). A batch field: the same
    # target goes to every ticked shot.
    Field('into_version', 'render', 'Into version', prop=None,
          default=repair.TARGET_NEW, kind='str'),
    # Entity fields. The four frame keys are REQUIRED: this is the fix.
    Field('first_frame', 'render', 'First', prop='frame_start',
          default=REQUIRED, kind='int'),
    Field('last_frame', 'render', 'Last', prop='frame_end',
          default=REQUIRED, kind='int'),
    Field('pre_roll', 'render', 'Pre-roll', prop='roll_start', default=0,
          kind='int'),
    Field('post_roll', 'render', 'Post-roll', prop='roll_end', default=0,
          kind='int'),
    Field('render_pool', 'render', 'Pool', prop='farm.default_pool',
          default='general', kind='str'),
    Field('render_priority', 'render', 'Priority', prop='farm.priority',
          default=50, kind='int'),
    Field('tile_count', 'render', 'Tiles', prop='farm.tile_count', default=4,
          kind='int'),
    Field('batch_size', 'render', 'Batch', prop='farm.batch_size', default=10,
          kind='int'),
    # Overrides of the scene's render settings: sent only when pinned.
    Field('samples', 'render', 'Samples', kind='int', override=True,
          attribute=KARMA_SETTINGS['pathtracedsamples'].attribute),
    # Denoise is a farm post-process, not a scene setting, so it stays an
    # entity field.
    Field('denoise', 'render', 'Denoise', prop='render.enabledenoising',
          default=True, kind='bool'),
    Field('mblur', 'render', 'Motion blur', kind='bool', override=True,
          attribute=KARMA_SETTINGS['enablemblur'].attribute),
    Field('dof', 'render', 'DOF', kind='bool', override=True,
          attribute=KARMA_SETTINGS['enabledof'].attribute),
    # The camera (Remy, 2026-11-20): an override like the three above, sent
    # only when the artist sets it; unset, the scene's RenderSettings camera
    # renders. No attribute: the camera is a relationship, which batch_submit
    # sends under ``render_settings.CAMERA_OVERRIDE`` (shots only).
    Field(CAMERA_KEY, 'render', 'Camera', kind='str', override=True),

    # ── Playblast (shots only) ────────────────────────────
    # The playblast cut mirrors the render cut, so it reads the same
    # property.
    Field('pb_department', 'playblast', 'Department',
          prop='submission.render.department', kind='str'),
    # The frames (Remy, 2026-11-26): the shot's range and rolls, as the
    # Render's, so left alone a playblast plays the shot's whole range as
    # it always did; set, a shorter test range, or the render's range
    # matched exactly (Match Render, :func:`playblast_frames_from_render`).
    # No Frame list: a movie is one range. The Step plays every Nth frame,
    # each held until the next, as a stepped render's mp4.
    Field('pb_first_frame', 'playblast', 'First', prop='frame_start',
          default=REQUIRED, kind='int'),
    Field('pb_last_frame', 'playblast', 'Last', prop='frame_end',
          default=REQUIRED, kind='int'),
    Field('pb_step', 'playblast', 'Step', prop=None, default=1, kind='int'),
    Field('pb_pre_roll', 'playblast', 'Pre-roll', prop='roll_start',
          default=0, kind='int'),
    Field('pb_post_roll', 'playblast', 'Post-roll', prop='roll_end',
          default=0, kind='int'),
    Field('pb_pool', 'playblast', 'Pool', prop='farm.default_pool',
          default='general', kind='str'),
    Field('pb_priority', 'playblast', 'Priority', prop='farm.priority',
          default=50, kind='int'),
    # Assembled into the 'pb_res' pair by _finish(); these two keys never
    # reach batch_submit. A shot with no playblast size of its own plays at
    # its render resolution: a fixed 1280x720 squashed every playblast of a
    # project that is not 16:9, since husk's --res overrides the camera.
    Field('pb_res_x', 'playblast', 'Width', prop='playblast.res_x',
          default=1280, kind='int', derive=_resolution_axis(0)),
    Field('pb_res_y', 'playblast', 'Height', prop='playblast.res_y',
          default=720, kind='int', derive=_resolution_axis(1)),
    # The look, assembled into 'pb_look' by _finish(). The defaults match
    # specs.playblast.DEFAULT_LOOK (tests/test_submit_settings.py pins it).
    Field('pb_renderer', 'playblast', 'Renderer', prop='playblast.renderer',
          default='viewport', kind='str'),
    Field('pb_shading', 'playblast', 'Shading', prop='playblast.shading',
          default='lit', kind='str'),
    # The viewport renderer's lighting, culling and transparency
    # (specs.playblast.PLAYBLAST_LIGHTINGS / PLAYBLAST_CULLS /
    # PLAYBLAST_TRANSPARENCIES); 'light' below is Karma's.
    Field('pb_lighting', 'playblast', 'Lighting', prop='playblast.lighting',
          default='scene', kind='str'),
    Field('pb_cull', 'playblast', 'Culling', prop='playblast.cull',
          default='off', kind='str'),
    Field('pb_transparency', 'playblast', 'Transparency',
          prop='playblast.transparency', default='on', kind='str'),
    Field('pb_light', 'playblast', 'Light', prop='playblast.light',
          default='dome', kind='str'),
    Field('pb_samples', 'playblast', 'Samples', prop='playblast.samples',
          default=32, kind='int'),
    Field('pb_materials', 'playblast', 'Materials',
          prop='playblast.materials', default=False, kind='bool'),
    # The viewport renderer's ambient occlusion: creases and contact
    # darkened, on by default as before it could be turned off.
    Field('pb_ao', 'playblast', 'Ambient occlusion', prop='playblast.ao',
          default=True, kind='bool'),
    # Where it comes from is not a choice (TP #127): radiance cascades on
    # the GPU, screen space on the CPU (the farm's by default). An entity's
    # old playblast.ao_method, and a saved form's pb_ao_method, are not read
    # (specs.playblast.RETIRED_LOOK_KEYS).
    # How many times the cascades' light bounces (TP #128,
    # specs.playblast.BOUNCES_RANGE), as Karma's diffuse limit: 1 by default,
    # the one bounce it always drew. GPU only. An entity without
    # playblast.bounces plays 1.
    Field('pb_bounces', 'playblast', 'Light bounces',
          prop='playblast.bounces', default=1, kind='int'),
    # The viewport renderer's shadows from the scene's lights, on by
    # default as before they could be turned off.
    Field('pb_shadows', 'playblast', 'Shadows', prop='playblast.shadows',
          default=True, kind='bool'),
    # The viewport renderer's blurs, from the shot camera's shutter and lens.
    Field('pb_motion_blur', 'playblast', 'Motion blur',
          prop='playblast.motion_blur', default=False, kind='bool'),
    Field('pb_dof', 'playblast', 'Depth of field', prop='playblast.dof',
          default=True, kind='bool'),
    # How depth of field is drawn (specs.playblast.PLAYBLAST_DOF_METHODS,
    # TP #135): the bokeh kernel, one pass, or accumulation over the lens.
    # An entity without playblast.dof_method plays the kernel.
    Field('pb_dof_method', 'playblast', 'DOF method',
          prop='playblast.dof_method', default='kernel', kind='str'),
    Field('pb_blur_samples', 'playblast', 'Blur samples',
          prop='playblast.blur_samples', default=16, kind='int'),

    # ── Comp (shots only) ─────────────────────────────────
    # A re-comp of the shot's newest composite workfile, over whatever
    # renders are on disk (or the render ticked beside it). The fields
    # mirror an export_comp's own Jobs and Farm parms. Preview frames, step,
    # batch size and Copy to edit have no entity property: choices about
    # the submission. The frames follow the render's range (rolls
    # included), else the shot's, read by batch_submit; the two frame
    # fields are overrides, sent only when the artist sets one.
    Field('comp_pool', 'comp', 'Pool', prop='farm.default_pool',
          default='general', kind='str'),
    Field('comp_priority', 'comp', 'Priority', prop='farm.priority',
          default=50, kind='int'),
    Field('comp_batch_size', 'comp', 'Batch', prop=None, default=5,
          kind='int'),
    Field('comp_copy_to_edit', 'comp', 'Copy to edit', prop=None,
          default=False, kind='bool'),
    Field('comp_preview', 'comp', 'Preview frames', prop=None,
          default=False, kind='bool'),
    Field('comp_preview_frame_list', 'comp', 'Preview frames list', prop=None,
          default='', kind='str'),
    # The comp's Step only sets its frames (TP #134, comps as renders): a
    # stepped comp publishes, complete on its step.
    Field('comp_step', 'comp', 'Step', prop=None, default=1, kind='int'),
    # Check comp, beside the comp's Step: a look, never published (no
    # daily, no Copy to edit), on any Step. A batch field, off by default
    # and not remembered; a form saved before it reads off.
    Field('comp_check', 'comp', 'Check comp', prop=None, default=False,
          kind='bool'),
    Field('comp_first_frame', 'comp', 'First', kind='int', override=True),
    Field('comp_last_frame', 'comp', 'Last', kind='int', override=True),
)

#: The look fields and the ``pb_look`` keys they become.
PLAYBLAST_LOOK_KEYS = {
    'pb_renderer': 'renderer', 'pb_shading': 'shading',
    'pb_lighting': 'lighting', 'pb_cull': 'cull',
    'pb_transparency': 'transparency', 'pb_light': 'light',
    'pb_samples': 'samples', 'pb_materials': 'materials',
    'pb_ao': 'ao', 'pb_bounces': 'bounces', 'pb_shadows': 'shadows',
    'pb_motion_blur': 'motion_blur', 'pb_dof': 'dof',
    'pb_dof_method': 'dof_method', 'pb_blur_samples': 'blur_samples',
}

FIELDS_BY_KEY: dict[str, Field] = {f.key: f for f in FIELDS}

#: The render overrides and the Karma RenderSettings attribute each sets on
#: the farm (``batch_submit`` authors them in the collapsed render layer's
#: own opinions, over the scene's); the scene probe (``camera``) reads
#: the same attributes for what an unset one renders with.
RENDER_OVERRIDES: dict[str, str] = {
    f.key: f.attribute for f in FIELDS if f.attribute is not None
}

SECTIONS = ('publish', 'render', 'playblast', 'comp')


def fields_for(sections: Sequence[str]) -> list[Field]:
    """Every field belonging to one of ``sections``, in table order."""
    wanted = set(sections)
    return [f for f in FIELDS if f.section in wanted]


# ── value plumbing ────────────────────────────────────────


def nested(properties: dict, dotted: str, default: Any = None) -> Any:
    """Read ``a.b.c`` out of a resolved properties dict.

    Total: a missing key, or a non-dict where a dict was expected, yields
    ``default`` rather than raising.
    """
    cur: Any = properties
    for part in dotted.split('.'):
        if not isinstance(cur, dict) or part not in cur:
            return default
        cur = cur[part]
    return cur


class SettingTypeError(TypeError):
    """A submission value is not of its field's kind.

    Every source is typed: entity properties come from the project's own
    schema, the form from typed widgets, fallbacks and defaults from code.
    A value of the wrong type is therefore a bug (or a hand-edited database
    file) to show, never something to read a meaning into — a lenient read
    turned ``true`` into frame 1 and ``"false"`` into True.
    """


_KIND_NAMES = {
    'int': 'an int', 'bool': 'a bool', 'str': 'a str', 'list': 'a list of str',
}


def _is_kind(value: Any, kind: str) -> bool:
    if kind == 'int':
        # bool is an int subclass, and True is not frame 1.
        return isinstance(value, int) and not isinstance(value, bool)
    if kind == 'bool':
        return isinstance(value, bool)
    if kind == 'list':
        return (
            isinstance(value, (list, tuple))
            and all(isinstance(item, str) for item in value)
        )
    return isinstance(value, str)


def coerce(value: Any, field: Field) -> Any:
    """``value`` as ``field``'s kind (a list for ``'list'``).

    ``None`` (nothing there), :data:`REQUIRED` and :data:`MIXED` pass
    through. Anything else not of the kind raises :class:`SettingTypeError`
    naming the field.
    """
    if value is None or value is REQUIRED or value is MIXED:
        return value
    if not _is_kind(value, field.kind):
        raise SettingTypeError(
            f"{field.key} ({field.label}) must be {_KIND_NAMES[field.kind]}, "
            f"not {type(value).__name__} {value!r}"
        )
    return list(value) if field.kind == 'list' else value


def entity_value(
    field: Field,
    properties: dict,
    fallbacks: dict | None = None,
) -> Any:
    """This entity's own value for ``field``, ignoring form and exceptions.

    Falls back to ``fallbacks[field.key]`` (context-derived defaults the
    caller looks up — e.g. the last renderable department, which this pure
    module can't know), then to ``field.default``. A fallback may be a
    callable taking the entity's properties, for a default that differs per
    entity (the Up to skips a department turned off on that shot, #64).
    Returns :data:`REQUIRED` when the field has no fallback constant and the
    entity carries no value.
    """
    raw = nested(properties, field.prop) if field.prop else None
    if raw is not None:
        return coerce(raw, field)
    if field.derive is not None:
        derived = field.derive(properties)
        if derived is not None:
            return coerce(derived, field)
    fallback = fallbacks.get(field.key) if fallbacks else None
    if callable(fallback):
        fallback = fallback(properties)
    if fallback is not None:
        return coerce(fallback, field)
    return coerce(field.default, field)


def row_value(field: Field, pinned: Any, properties: dict, fallbacks: dict | None = None) -> Any:
    """One row's value for ``field``: the form's ``pinned`` value, else
    (``pinned`` is :data:`MIXED`, the form pins none) the entity's own
    (:func:`entity_value`); None when the entity has none and the field
    no fallback."""
    if pinned is not MIXED:
        return pinned
    value = entity_value(field, properties, fallbacks)
    return None if value is REQUIRED else value


def resolve_settings(
    properties: dict,
    *,
    sections: Sequence[str],
    form: dict,
    pinned: Sequence[str] = (),
    exception: dict | None = None,
    fallbacks: dict | None = None,
) -> dict:
    """The ``settings`` dict ``submit_entity_batch`` gets for one entity.

    Args:
        properties: That entity's resolved config properties.
        sections: Which of ``publish`` / ``render`` / ``playblast`` /
            ``comp`` are on.
        form: Every current form value, keyed by field key.
        pinned: Field keys the artist explicitly set — these apply to the
            whole batch. A field absent from ``pinned`` resolves per entity.
        exception: Per-entity overrides for this entity, highest priority.
        fallbacks: Context-derived defaults (last renderable department,
            …) used when the entity carries no value of its own.

    Returns:
        A settings dict carrying the four section booleans plus one key per
        resolved field. A :data:`REQUIRED` field with no value anywhere is
        **omitted**, so the farm side fails loudly instead of guessing.
    """
    on = set(sections)
    out: dict[str, Any] = {name: (name in on) for name in SECTIONS}
    pins = set(pinned)

    for field in fields_for(sections):
        if exception and field.key in exception:
            value = coerce(exception[field.key], field)
        elif field.override and (
            field.key not in pins or form.get(field.key, MIXED) is MIXED
        ):
            continue  # not overridden — the scene's own value renders
        elif field.prop is None or field.key in pins:
            # Batch field, or one the artist pinned: the form speaks for
            # every entity. A form value that is itself MIXED means the
            # widget is showing the placeholder and was never pinned, so
            # fall through to the entity.
            value = form.get(field.key, field.default)
            if value is MIXED:
                value = entity_value(field, properties, fallbacks)
            else:
                value = coerce(value, field)
            if field.key == CHANNEL_LIST_KEY:
                # A batch choice, but each entity renders only the checked
                # channels it defines. May be empty: entity_errors blocks it.
                value = entity_channels(value, properties)
        else:
            value = entity_value(field, properties, fallbacks)

        if value is REQUIRED:
            continue  # omit — batch_submit raises rather than guessing
        if field.override and value is None:
            continue  # an unreadable override is no override
        out[field.key] = value

    return _finish(out, sections)


def _finish(settings: dict, sections: Sequence[str]) -> dict:
    """Assemble composite keys and drop the internal ones.

    ``pb_res`` is a ``[width, height]`` pair on the wire but two separate
    entity properties, so it is resolved as two fields and joined here;
    ``pb_look`` is the look fields gathered into one dict the same way.
    """
    width = settings.pop('pb_res_x', None)
    height = settings.pop('pb_res_y', None)
    look = {
        name: settings.pop(key)
        for key, name in PLAYBLAST_LOOK_KEYS.items() if key in settings
    }
    if 'playblast' in set(sections):
        if width is not None and height is not None:
            settings['pb_res'] = [width, height]
        if len(look) == len(PLAYBLAST_LOOK_KEYS):
            settings['pb_look'] = look
    return settings


# ── form seeding ──────────────────────────────────────────


def field_agreement(
    field: Field,
    properties_list: Sequence[dict],
    fallbacks: dict | None = None,
) -> Any:
    """The value every entity agrees on, or :data:`MIXED`.

    This is what decides whether a form widget shows a real value or the
    dimmed ``⟨per entity⟩`` placeholder. An empty batch agrees vacuously and
    yields the field's default, so a dialog with nothing checked still shows
    a sane form.
    """
    if field.override:
        # Nothing to show but "the scene decides": the dialog cannot know
        # the node's value, so it must not display (or send) a guess.
        return MIXED
    if field.prop is None:
        # Batch fields have no per-entity source, so they always agree.
        return coerce(field.default, field)
    values = [
        entity_value(field, properties or {}, fallbacks)
        for properties in properties_list
    ]
    if not values:
        return entity_value(field, {}, fallbacks)
    first = values[0]
    for value in values[1:]:
        if value != first:
            return MIXED
    return first


def seed_form(
    properties_list: Sequence[dict],
    *,
    sections: Sequence[str] = SECTIONS,
    fallbacks: dict | None = None,
) -> dict:
    """Agreement value (or :data:`MIXED`) for every field in ``sections``.

    The dialog renders MIXED as ``⟨per entity⟩``; everything else shows the
    shared value. With a single entity checked nothing can disagree, so the
    form looks exactly as it did before per-entity resolution — which
    matters, because that is the Render quick action's path.
    """
    return {
        field.key: field_agreement(field, properties_list, fallbacks)
        for field in fields_for(sections)
    }


def channel_list(data: dict) -> list:
    """The channel list *data* stores, empty when it stores none."""
    return list(data.get(CHANNEL_LIST_KEY) or [])


def channel_names(properties: dict) -> list[str]:
    """Channels this entity defines, ``default`` first."""
    raw = channel_list(properties)
    if isinstance(raw, str):
        raw = [raw]
    names = [DEFAULT_CHANNEL]
    for value in raw:
        name = str(value).strip()
        if name and name not in names:
            names.append(name)
    return names


def channel_union(properties_list: Sequence[dict]) -> list[str]:
    """Every channel defined across the batch, ``default`` first.

    What the menu *offers*: a channel only the second checked shot defines
    still has to be selectable, which is what typing into the old csv field
    allowed.
    """
    names = [DEFAULT_CHANNEL]
    for properties in properties_list:
        for name in channel_names(properties or {}):
            if name not in names:
                names.append(name)
    return names


def entity_channels(checked: Sequence[str], properties: dict) -> list[str]:
    """The checked channels this entity defines, in checked (menu) order.

    What one entity actually submits. Can be empty — when ``default`` is
    unchecked and the entity defines none of the rest — and the caller must
    treat that as a block (:func:`entity_errors`), never as "render default".
    """
    defined = set(channel_names(properties))
    return [name for name in checked if name in defined]


def skipped_channels(checked: Sequence[str], properties: dict) -> list[str]:
    """The checked channels this entity does not define, so will not render."""
    defined = set(channel_names(properties))
    return [name for name in checked if name not in defined]


#: The key of a shot's render-layer patterns. A local copy of
#: ``tumblepipe.config.channels.CHANNEL_PRIMS_PROPERTY``, for the same reason
#: as ``DEFAULT_CHANNEL``.
CHANNEL_PRIMS_KEY = 'channel_prims'


def default_is_layer(properties: dict) -> bool:
    """Whether ``default`` is one of the entity's render layers: some channel
    it defines names prims (``channel_prims``), which makes ``default`` the
    remainder layer, the bottom of the slapcomp. Mirrors
    ``config.channels.channel_layers`` (blank and non-string patterns are
    none)."""
    prims = (properties or {}).get(CHANNEL_PRIMS_KEY)
    if not isinstance(prims, dict):
        return False
    defined = set(channel_names(properties or {}))
    return any(
        name in defined and isinstance(pattern, str) and pattern.strip()
        for name, pattern in prims.items()
    )


def channel_seed(properties: dict) -> list[str]:
    """The channels one entity's render opens checked with.

    Its channel list, but ``default`` only when it is all there is or a
    render layer (:func:`default_is_layer`). Every entity has ``default``,
    so it stays in the menu; a shot split into channels by export branches
    (``heart``, ``background``, ``bubbles``) would otherwise also render its
    whole unsplit scene, which nobody asked for (Remy, 2026-11-09).
    """
    names = channel_names(properties or {})
    if len(names) == 1 or default_is_layer(properties):
        return names
    return names[1:]


def channel_intersection(properties_list: Sequence[dict]) -> list[str]:
    """Channels *every* entity in the batch opens checked with
    (:func:`channel_seed`), in menu order.

    What the menu opens *checked*. For a single entity this is exactly its
    seed. For a batch it is the largest set that renders on all of them,
    which matters because paleindia shots carry 6-13 channels and barely
    overlap: seeding the union there would check twenty-odd channels and
    warn on every single entity.

    When the seeds share nothing it is ``default`` if any entity's seed
    holds it (a batch mixing unsplit shots with split ones keeps rendering
    the unsplit ones), else empty: the menu then says to check one, rather
    than quietly rendering every shot unsplit.
    """
    if not properties_list:
        return [DEFAULT_CHANNEL]
    seeds = [set(channel_seed(properties or {})) for properties in properties_list]
    shared = set.intersection(*seeds)
    if not shared and any(DEFAULT_CHANNEL in seed for seed in seeds):
        shared = {DEFAULT_CHANNEL}
    # Ordered by the union so the menu and the seed agree on order.
    return [n for n in channel_union(properties_list) if n in shared]


#: A preselected channel meaning every channel (``pipe.comp.ALL_CHANNELS``,
#: an import_render reading all of them). A local copy, as DEFAULT_CHANNEL.
ALL_CHANNELS = '*'


def opened_channels(
    names: Sequence[str], wanted: Sequence[str] | None, seed: Sequence[str],
) -> list[str]:
    """The channels the menu opens checked with when the opener named some.

    ``names`` is the menu (:func:`channel_union`), ``seed`` what it checks
    otherwise (:func:`channel_intersection`). ``wanted`` comes from the
    opener (th::import_render's Render button: its Channel). ``*`` checks
    every channel; otherwise the wanted ones the menu lists, in menu order.
    None, or nothing of it in the menu (a channel the shot no longer
    defines), falls back to ``seed``: a stale pick never opens the menu on
    nothing.
    """
    if not wanted:
        return list(seed)
    if ALL_CHANNELS in wanted:
        return list(names)
    picked = [name for name in names if name in set(wanted)]
    return picked or list(seed)


# ── what ⟨from scene⟩ means ───────────────────────────────

#: What a scene value no layer authors shows as: the renderer's own default.
RENDERER_DEFAULT_TEXT = 'Karma default'

# Shown by an unpinned widget whose checked entities disagree. The angle
# brackets keep it from reading as a department or pool literally named
# "per entity".
PER_ENTITY_TEXT = "⟨per entity⟩"

# Shown by an unpinned override field (samples, motion blur, DOF): nothing is
# sent, so the render uses whatever the scene's render settings author.
FROM_SCENE_TEXT = "⟨from scene⟩"


# An override number field (Samples, Comp frames) parks on one step below
# its lowest value for "unset", shown empty with a grey placeholder saying
# what unset means (``from scene: 32``). It used to show that as Qt's
# special value text, real text that had to be selected away before a
# number could be typed (Remy, 2026-12-02); empty is unset, so typing
# replaces nothing and clearing the field sets it back.

def override_text(value: int, unset: int) -> str:
    """What an override number field shows for ``value``: nothing at
    ``unset`` (its placeholder shows instead), else the number."""
    return '' if value == unset else str(int(value))


def override_value(text: str, unset: int, high: int) -> int | None:
    """The value an override number field's ``text`` stands for: ``unset``
    when empty (or blank), the number when it lies in ``unset + 1 ..
    high``, None when the text is no such number."""
    stripped = text.strip()
    if not stripped:
        return unset
    try:
        value = int(stripped)
    except ValueError:
        return None
    return value if unset < value <= high else None


def scene_value_text(value: Any, kind: str) -> str:
    """One scene value as the dialog shows it: ``on``/``off`` for a bool
    field, the number for an int one, :data:`RENDERER_DEFAULT_TEXT` for
    None (nothing authors it)."""
    if value is None:
        return RENDERER_DEFAULT_TEXT
    if kind == 'bool':
        return 'on' if value else 'off'
    if isinstance(value, float) and value.is_integer():
        value = int(value)
    return str(value)


def scene_placeholder(values: Sequence[Any], kind: str) -> str | None:
    """What an unpinned override field shows for the scene's values.

    ``values`` holds one scene value per entity being submitted (None:
    nothing authors it). ``from scene: 128`` when they agree;
    ``varies: 64–256`` when numbers differ (``, Karma default`` added when
    some entity authors none); otherwise ``varies:`` and the distinct
    values in first-seen order. None when there is nothing to show yet
    (no entity read), so the caller keeps its plain ``⟨from scene⟩``.
    """
    if not values:
        return None
    texts: list[str] = []
    for value in values:
        text = scene_value_text(value, kind)
        if text not in texts:
            texts.append(text)
    if len(texts) == 1:
        return f'from scene: {texts[0]}'
    numbers = [
        v for v in values
        if v is not None and isinstance(v, (int, float)) and not isinstance(v, bool)
    ]
    if kind == 'int' and numbers and len(numbers) == len([v for v in values if v is not None]):
        low = scene_value_text(min(numbers), kind)
        high = scene_value_text(max(numbers), kind)
        text = f'varies: {low}–{high}' if low != high else f'varies: {low}'
        if any(v is None for v in values):
            text += f', {RENDERER_DEFAULT_TEXT}'
        return text
    return 'varies: ' + ', '.join(texts)


def entity_warnings(
    properties: dict,
    resolved: dict,
    *,
    departments: Sequence[str] | None = None,
    requested: Sequence[str] | None = None,
    staged: Collection[str] | None = None,
    turntable: bool = False,
    rendered: tuple[int, int] | None = None,
) -> list[str]:
    """Per-entity problems worth flagging *before* the submit loop fires.

    Most of these would otherwise surface only as a ``BatchSubmitError`` in
    the summary box — after the loop has already submitted every entity
    ahead of it in the batch. None of them blocks; see :func:`entity_errors`
    for the ones that do.

    Args:
        properties: The entity's resolved properties.
        resolved: What :func:`resolve_settings` produced for it.
        departments: Departments assigned to this entity
            (``config.department.get_entity_departments``), or ``None`` to
            skip that check.
        requested: The channels checked for the batch, or ``None`` to skip
            the skipped-channel warning.
        staged: The entity's channels that have a staged build
            (``status.RowStatus.staged``), or ``None`` (not read yet) to
            skip :func:`unstaged_warnings`.
        turntable: The render is an asset's turntable (#53), on the
            studio's frames rather than a frame range of its own.
        rendered: What its renders on disk cover (``status.RowStatus.rendered``),
            None when none (or not read yet).
    """
    warnings: list[str] = []

    if resolved.get('render'):
        if not turntable and (
            'first_frame' not in resolved or 'last_frame' not in resolved
        ):
            warnings.append("no frame range configured")
        submitted = channel_list(resolved)
        warnings.extend(unstaged_warnings(resolved, staged))
        skipped = skipped_channels(requested or (), properties)
        # With nothing left to submit, entity_errors says so instead.
        if skipped and submitted:
            plural = 's' if len(skipped) > 1 else ''
            warnings.append(
                f"channel{plural} {submission.channel_list_text(skipped)} will be "
                f"skipped (not defined on this entity)"
            )
        # Only reachable through a per-entity exception: resolution itself
        # never submits a channel the entity lacks.
        missing = skipped_channels(submitted, properties)
        if missing:
            plural = 's' if len(missing) > 1 else ''
            warnings.append(
                f"channel{plural} {submission.channel_list_text(missing)} not defined "
                f"here; the farm will refuse {'them' if plural else 'it'}"
            )
        warnings.extend(
            _department_warning(resolved.get('render_department'), departments)
        )

    if resolved.get('publish'):
        for name in resolved['pub_departments']:
            warnings.extend(_department_warning(name, departments))

    if resolved.get('playblast'):
        warnings.extend(
            _department_warning(resolved.get('pb_department'), departments)
        )
        warnings.extend(playblast_warnings(properties, resolved))

    if resolved.get('comp') and not resolved.get('render'):
        frames = comp_frames(properties, resolved, rendered)
        if frames is not None:
            (first, last), (follow_first, follow_last) = frames
            if first <= last and (first < follow_first or last > follow_last):
                # Not blocked: a frame no render made comps empty.
                what = "the renders' frames" if rendered is not None else "the shot's"
                warnings.append(
                    f"the comp frames {first}-{last} reach outside {what} "
                    f"{follow_first}-{follow_last}: a frame no render "
                    f"made is missing from the comp"
                )
    warnings.extend(comp_step_warnings(resolved))

    if submission.into_version(resolved) == repair.TARGET_NEW:
        warnings.extend(frame_list_warnings(resolved))
    else:
        warnings.extend(repair_warnings(resolved))
    if not turntable:
        warnings.extend(step_warnings(resolved))
    warnings.extend(preview_frame_warnings(properties, resolved, rendered))
    return warnings


def frame_list_note(text: str | None, step: int = 1, check: bool = False) -> str:
    """The line under Farm Submit's Frame List field: what the typed list
    renders on the render's ``step``, and whether it is published: not
    with several ranges or with Check render ticked (``check``, TP #134);
    a stepped render publishes. The rows' Warnings column checks it
    against each shot's range (:func:`frame_list`)."""
    try:
        ranges = frame_ranges.normalise(frame_ranges.parse(text))
    except frame_ranges.FrameListError as e:
        return str(e)
    step = step if isinstance(step, int) and step > 1 else 1
    every = 'every frame' if step == 1 else f'every {ordinal(step)} frame'
    # Said only on a step: ", every 2nd frame" after the count
    stepped = '' if step == 1 else f', {every}'
    if check and not frame_ranges.is_multi(ranges):
        if not ranges:
            return f"Empty: {every}, First → Last: {frame_ranges.CHECK_NOT_PUBLISHED}."
        return (
            f"{frame_ranges.summary(ranges, step)}{stepped} of "
            f"{frame_ranges.format_ranges(ranges)}: {frame_ranges.CHECK_NOT_PUBLISHED}"
        )
    if not ranges:
        return f"Empty: {every}, First → Last. Several ranges: {frame_ranges.NOT_PUBLISHED}."
    if not frame_ranges.is_multi(ranges):
        return (
            f"{frame_ranges.summary(ranges, step)}{stepped}: renders and publishes as "
            f"First → Last {frame_ranges.format_ranges(ranges)}"
        )
    return (
        f"{frame_ranges.summary(ranges, step)}{stepped and stepped + ' of each range'}: "
        f"{frame_ranges.NOT_PUBLISHED} "
        "(no daily, no Copy to edit, no Comp); the frames stay on disk to view"
    )


#: Match Render's pairs (Remy, 2026-11-26): each Playblast frame field and
#: the Render field it takes its value from.
PLAYBLAST_FROM_RENDER = (
    ('pb_first_frame', 'first_frame'),
    ('pb_last_frame', 'last_frame'),
    ('pb_step', 'render_step'),
    ('pb_pre_roll', 'pre_roll'),
    ('pb_post_roll', 'post_roll'),
)


def playblast_frames_from_render(render: dict, frame_list_text: str | None = None) -> dict:
    """What Farm Submit's Match Render sets the Playblast's frames to, so
    the playblast plays the frames the render renders.

    ``render`` holds the Render's form values by key (:data:`PLAYBLAST_FROM_RENDER`'s
    second column), :data:`MIXED` for one left per entity; the playblast
    field then goes back to per entity too, which reads the same shot
    property, so it is the same frame on every shot. ``frame_list_text`` is
    the Render's Frame list: with ranges typed, the render renders inside
    them whatever its First, Last and rolls, so the playblast plays from the
    first range's first frame to the last one's last (a movie is one range:
    the frames between several ranges play too), rolls 0. A list that cannot
    be read is ignored (the render refuses it on its own).

    Returns ``{playblast key: value or MIXED}``, every playblast frame key.
    """
    out = {pb: render.get(key, MIXED) for pb, key in PLAYBLAST_FROM_RENDER}
    try:
        ranges = frame_ranges.normalise(frame_ranges.parse(frame_list_text))
    except frame_ranges.FrameListError:
        ranges = ()
    if ranges:
        first, last = frame_ranges.span(ranges)
        out.update(pb_first_frame=first, pb_last_frame=last, pb_pre_roll=0, pb_post_roll=0)
    return out


def playblast_warnings(properties: dict, resolved: dict) -> list[str]:
    """The Warnings-column lines of a row's playblast frames: none set and
    none configured; frames outside the shot's (rolls included), which
    play whatever the scene holds there; and a Step above 1, every Nth
    frame held until the next."""
    if not resolved.get('playblast'):
        return []
    frames = submission.playblast_frames(resolved)
    if frames is None:
        return ["no frame range configured to playblast"]
    first, last, step = frames
    if first > last:
        return []   # refused (submission.playblast_problems)
    warnings = []
    shot = shot_range(properties)
    if shot is not None and (first < shot[0] or last > shot[1]):
        warnings.append(
            f"the playblast frames {first}-{last} reach outside the shot's "
            f"{shot[0]}-{shot[1]}"
        )
    if step > 1:
        count = frame_ranges.frame_count(((first, last),), step)
        warnings.append(
            f"playblast every {ordinal(step)} frame ({count} frame"
            f"{'s' if count != 1 else ''}), each held until the next"
        )
    return warnings


def repair_warnings(resolved: dict) -> list[str]:
    """The Warnings-column line of a repair: which frames go into which
    version, and what runs again after them."""
    target = submission.into_version(resolved)
    ranges, error = submission.frame_list(resolved)
    if not repair.is_repair(target) or error is not None or not ranges:
        return []
    again = 'its mp4s and slapcomp'
    if resolved.get('comp'):
        again += ' and the comp'
    return [
        f"{frame_ranges.summary(ranges)} ({frame_ranges.format_ranges(ranges)}) "
        f"into {_into_where(target)} of each channel, over the frames there; "
        f"{again} run again over the "
        "whole version"
    ]


def _into_where(target: str) -> str:
    """``the newest version`` for ``latest``, else the version's name."""
    return 'the newest version' if target == repair.TARGET_LATEST else target


def into_note(target: str | None, frame_list_text: str | None) -> str:
    """The line under Farm Submit's Into version: what it does with the
    Frame list typed."""
    if not repair.is_repair(target or ''):
        return 'Renders into a new version of each channel.'
    try:
        ranges = frame_ranges.normalise(frame_ranges.parse(frame_list_text))
    except frame_ranges.FrameListError:
        ranges = ()
    if not ranges:
        return repair.NEEDS_FRAME_LIST + '.'
    return (
        f"Renders {frame_ranges.summary(ranges)} into {_into_where(target)} of each channel, "
        "over the frames there (denoised too with Denoise); the version's "
        "mp4s, slapcomp and Comp then run again over the whole version."
    )


def version_choices(versions_per_row: Sequence[Sequence[str]]) -> list[str]:
    """The version names Farm Submit's Into version offers: every name any
    ticked row's channels have, newest first. A name only some rows have
    is offered too; the submit refuses it for the rows without it."""
    names = {
        name for names in versions_per_row for name in names
        if repair.is_version_name(name)
    }
    return sorted(names, key=lambda name: int(name[1:]), reverse=True)


#: The Render settings a multi-range render ignores (``batch_submit`` drops
#: them), which Farm Submit turns off while such a list is typed.
MULTI_RANGE_IGNORED = ('copy_to_edit',)


def frame_list_disabled(text: str | None, target: str | None = None) -> dict[str, str]:
    """``{setting key: why}`` for the Render settings a Frame List of
    ``text`` makes the submit ignore: none for no list, one range or text
    that cannot be read (the row's errors say that), else the ones a
    multi-range render ignores (:data:`MULTI_RANGE_IGNORED`), so the dialog
    shows them off with the reason instead of dropping them silently.
    Into version (``target``, #92) keeps them on: its version stays as
    published as it was, so the version decides at the submit."""
    if repair.is_repair(target or ''):
        return {}
    try:
        ranges = frame_ranges.normalise(frame_ranges.parse(text))
    except frame_ranges.FrameListError:
        return {}
    if not frame_ranges.is_multi(ranges):
        return {}
    why = f"Off while the frame list has several ranges: {frame_ranges.NOT_PUBLISHED}."
    return {key: why for key in MULTI_RANGE_IGNORED}


#: The Render settings a check render ignores, as a multi-range one does.
CHECK_IGNORED = ('copy_to_edit',)


def check_disabled(check: bool) -> dict[str, str]:
    """``{setting key: why}`` for the Render settings a shot render with
    **Check render** ticked makes the submit ignore (:data:`CHECK_IGNORED`),
    shown off with the reason rather than dropped silently; none unticked.
    The Step disables nothing (TP #134): a stepped render publishes."""
    if check is not True:
        return {}
    why = f"Off while Check render is ticked: {frame_ranges.CHECK_NOT_PUBLISHED}."
    return {key: why for key in CHECK_IGNORED}


#: The Comp settings a check comp ignores, as a check render does its own.
COMP_CHECK_IGNORED = ('comp_copy_to_edit',)


def comp_check_disabled(check: bool) -> dict[str, str]:
    """``{setting key: why}`` for the Comp settings **Check comp** ticked
    makes the submit ignore (:data:`COMP_CHECK_IGNORED`), shown off with
    the reason as :func:`check_disabled` does for the Render; none
    unticked. The comp's Step disables nothing: a stepped comp publishes."""
    if check is not True:
        return {}
    why = f"Off while Check comp is ticked: {frame_ranges.CHECK_COMP_NOT_PUBLISHED}."
    return {key: why for key in COMP_CHECK_IGNORED}


def rendered_frames(resolved: dict) -> int | None:
    """How many frames a row's render makes on its step: its Frame list's
    ranges, else its rolled range; None without a range or with a list
    that cannot be read."""
    ranges, error = submission.frame_list(resolved)
    if error is not None:
        return None
    if not ranges:
        span = submission.rolled_range(resolved)
        if span is None or span[0] > span[1]:
            return None
        ranges = (span,)
    return frame_ranges.frame_count(ranges, submission.render_step(resolved))


def step_warnings(resolved: dict) -> list[str]:
    """The Warnings-column line of a stepped or check shot render: on a
    Step above 1, how many frames it makes (published, complete on its
    step, TP #134); with Check render ticked, that it is not published (so
    no daily, and Copy to edit skipped)."""
    step = submission.render_step(resolved)
    check = submission.render_check(resolved)
    if not resolved.get('render') or (step <= 1 and not check):
        return []
    parts = []
    if step > 1:
        count = rendered_frames(resolved)
        text = f"every {ordinal(step)} frame"
        if count is not None:
            text += f" ({count} frame{'s' if count != 1 else ''})"
        parts.append(text)
    if check:
        text = f"{frame_ranges.CHECK_NOT_PUBLISHED}, no daily"
        if resolved.get('copy_to_edit'):
            text += ', Copy to edit skipped'
        parts.append(text)
    return [': '.join(parts)]


def comp_step_warnings(resolved: dict) -> list[str]:
    """The Warnings-column line of a check comp: not published, so no daily
    (and Copy to edit skipped), as a check render
    (``pipe.comp.is_check_comp``). A Comp with **Check comp** ticked
    (``submission.comp_check``) is one, and so is a Comp beside a check
    render, which reads it (``submission.comp_reads_check_render``), on any
    Step; a Comp on a Step above 1 alone publishes (TP #134, comps as
    renders) and says nothing here. A comp that
    reads a check render on disk is one too, which only the farm knows
    when it resolves the imports. A Comp on frames the render beside it
    does not make names how many it holds (``submission.stepped_comp_frames``,
    ``pipe.comp.held_text``): ``comp every frame of 1001-1122 from a render
    every 2nd frame: 61 frames held (black on an import set to Missing
    Frames: Empty), a check comp, ...``; beside a published stepped render
    (TP #134) the line names the frames held and nothing more, for that
    comp publishes."""
    from tumblepipe.pipe import comp
    if not resolved.get('comp'):
        return []
    beside = submission.stepped_comp_frames(resolved)
    # Farm Submit never opens a re-comp's workfile, so cannot know each
    # import's Missing Frames: Empty leaves the frames black, and the line
    # says so (the worker's log names which).
    held = '' if beside is None else comp.held_text(
        beside[0], [beside[1]], comp.HELD_UNLESS_EMPTY)
    reads_check = submission.comp_reads_check_render(resolved)
    note = comp.check_comp_note(
        submission.comp_check(resolved), reads_check,
        bool(resolved.get('comp_copy_to_edit')),
        held if reads_check else '',
    )
    if held and not reads_check:
        # Beside a published stepped render: the frames held, and only a
        # comp ticked Check comp is a check comp.
        return [f"comp {held}" + (f"; {note}" if note else '')]
    return [f"comp {note}"] if note else []


def frame_list_warnings(resolved: dict) -> list[str]:
    """The Warnings-column line of a multi-range render: what it renders
    and that it is not published (and so skips Copy to edit)."""
    ranges, _error = submission.frame_list(resolved)
    if not frame_ranges.is_multi(ranges):
        return []
    text = (
        f"{frame_ranges.summary(ranges)} "
        f"({frame_ranges.format_ranges(ranges)}): "
        f"{frame_ranges.NOT_PUBLISHED}, no daily"
    )
    if resolved.get('copy_to_edit'):
        text += ', Copy to edit skipped'
    return [text]


def unstaged_channels(
    resolved: dict,
    staged: Collection[str] | None,
) -> list[str]:
    """The channels a row renders that have no staged build to render.

    Empty when nothing renders, when the row also publishes (the submit
    builds the stage after the publish, so the render reads that build),
    or when the staged builds are not read yet (``staged`` is None).
    """
    if not resolved.get('render') or resolved.get('publish') or staged is None:
        return []
    have = set(staged)
    return [name for name in channel_list(resolved) if name not in have]


def unstaged_warnings(resolved: dict, staged: Collection[str] | None) -> list[str]:
    """The Warnings-column line for :func:`unstaged_channels`.

    ``batch_submit`` refuses the same render (#53: an asset whose channel
    was never staged failed only after Submit, #49 ``muddy``), so the row
    says so first.
    """
    missing = unstaged_channels(resolved, staged)
    if not missing:
        return []
    plural = 's' if len(missing) > 1 else ''
    return [
        f"channel{plural} {submission.channel_list_text(missing)} "
        f"{'have' if plural else 'has'} no staged build to render: publish "
        f"first, or tick a publish on this row; the farm will refuse "
        f"{'them' if plural else 'it'}"
    ]


def preview_frame_warnings(
    properties: dict,
    resolved: dict,
    rendered: tuple[int, int] | None = None,
) -> list[str]:
    """What a row's Preview Frames Lists drop (``farm.specs.preview_frames.parse``),
    read as ``batch_submit`` reads them: the render's against its frames,
    rolls included; the comp's against :func:`comp_frames` on its step
    (``rendered``: what the renders on disk cover). A list only counts where
    its preview runs (Preview ticked)."""
    warnings: list[str] = []
    text = resolved.get('preview_frame_list')
    if (
        resolved.get('render') and isinstance(text, str) and text.strip()
        and resolved.get('render_mode') in submission.PREVIEW_RENDER_MODES
    ):
        span = submission.rolled_range(resolved)
        if span is not None and span[0] <= span[1]:
            # A Frame List narrows the frames to its span, and the frames
            # between its ranges are never rendered (#84).
            ranges, _error = submission.frame_list(resolved)
            if ranges:
                span = frame_ranges.span(ranges)
            preview = preview_frames.parse(text, *span, submission.render_step(resolved))
            if frame_ranges.is_multi(ranges):
                preview = preview_frames.inside_ranges(preview, ranges)
            warnings.extend(f"render {warning}" for warning in preview.warnings)
    text = resolved.get('comp_preview_frame_list')
    if (
        resolved.get('comp') and resolved.get('comp_preview')
        and isinstance(text, str) and text.strip()
    ):
        frames = comp_frames(properties, resolved, rendered)
        if frames is not None and frames[0][0] <= frames[0][1]:
            step = _int(resolved.get('comp_step')) or 1
            warnings.extend(
                f"comp {warning}"
                for warning in preview_frames.parse(text, *frames[0], step).warnings
            )
    return warnings


def _int(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def shot_range(properties: dict) -> tuple[int, int] | None:
    """The shot's range with its rolls (``frame_start``..``frame_end``,
    ``roll_start``/``roll_end``), None when it has none."""
    first, last = _int(properties.get('frame_start')), _int(properties.get('frame_end'))
    if first is None or last is None:
        return None
    return (
        first - (_int(properties.get('roll_start')) or 0),
        last + (_int(properties.get('roll_end')) or 0),
    )


def comp_frames(
    properties: dict,
    resolved: dict,
    rendered: tuple[int, int] | None = None,
) -> tuple[tuple[int, int], tuple[int, int]] | None:
    """``((first, last), follows)`` of a row's comp, as the farm reads them
    (``farm.specs.submission.comp_follows``): ``follows`` the frames the
    render beside it makes, else ``rendered`` (what the renders on disk
    cover, ``status.RowStatus.rendered``), else the shot's range; each end
    replaced by a frame the artist set. None when there is no range to
    follow (the entity has none; the render warns for itself)."""
    follows = submission.comp_follows(resolved, rendered, shot_range(properties))
    if follows is None:
        return None
    own = (resolved.get('comp_first_frame'), resolved.get('comp_last_frame'))
    return submission.comp_frames(*own, follows), follows


def entity_errors(
    properties: dict,
    resolved: dict,
    *,
    requested: Sequence[str] | None = None,
    rendered: tuple[int, int] | None = None,
) -> list[str]:
    """Per-entity problems that must stop the submit: the farm's own
    refusals (``farm.specs.submission.problems``), read before Submit.

    Unlike :func:`entity_warnings`, the confirm step will not send a batch
    while any entity has one of these.

    Args:
        properties: The entity's resolved properties.
        resolved: What :func:`resolve_settings` produced for it.
        requested: The channels checked for the batch.
        rendered: What its renders on disk cover (``status.RowStatus.rendered``),
            None when none (or not read yet).
    """
    problems = submission.problems(
        resolved,
        off=read_disabled_departments(properties),
        rendered=rendered,
        shot=shot_range(properties),
        requested=requested,
    )
    camera = resolved.get(CAMERA_KEY)
    if resolved.get('render') and camera is not None and valid_camera_override(camera) is None:
        problems = [
            *problems,
            f"Camera '{camera}' is not a prim path like /cameras/render_camera",
        ]
    return problems


def _department_warning(
    name: Any,
    departments: Sequence[str] | None,
) -> list[str]:
    """Flag a department this entity has not been assigned.

    Only a warning, never a block: the department pool is still what the
    staged build and ``render_stage`` read, so an unassigned department is
    unusual rather than impossible.
    """
    if departments is None or not name:
        return []
    if name in set(departments):
        return []
    return [f"department '{name}' is not assigned to this entity"]


# ── Submission targets ────────────────────────────────────

GROUP_PURPOSE = 'groups'


def is_group_target(uri: Any) -> bool:
    """Whether ``uri`` names a Multi (``groups:/<context>/<name>``).

    Duck-typed on ``purpose`` so the tests can pass plain stand-ins.
    """
    return getattr(uri, 'purpose', None) == GROUP_PURPOSE


def expand_targets(uris: Sequence, members_of) -> list:
    """Replace every Multi in ``uris`` with its member entities.

    A Multi is not a farm target: it has no staged stage, no frame range
    and no channels of its own — its member shots do. Opening the dialog
    from a Multi workfile used to submit the ``groups:`` URI itself, which
    showed one unticked-looking "Multishots" leaf instead of the shots and
    then failed on the farm side with "No staged file found". Expanding
    here is the dialog's version of what export/publish already do for a
    Multi: the work fans out to the members.

    ``members_of(uri)`` returns the Multi's member URIs (``[]`` when it has
    none or can't be read). Order is preserved — a Multi's members in its
    own order, at the Multi's position — and a URI reached twice (named
    directly and via a Multi, or via two Multis) appears once, first
    occurrence wins.
    """
    seen: set[str] = set()
    expanded: list = []
    for uri in uris:
        candidates = members_of(uri) if is_group_target(uri) else [uri]
        for candidate in candidates:
            if is_group_target(candidate):
                continue  # a Multi does not nest; never submit one
            key = str(candidate)
            if key in seen:
                continue
            seen.add(key)
            expanded.append(candidate)
    return expanded
