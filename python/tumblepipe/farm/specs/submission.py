"""The refusals Farm Submit and the farm share: when a submission must stop.

Farm Submit's confirm step (``farm.submit.settings.entity_errors``) lists
these for a row and will not send it while it has one; the farm's
``pipelines.batch_submit.submit_entity_batch`` raises the first of them for
the same submission. One module, so the dialog never lets through what the
farm then refuses, nor blocks what it would take.

``settings`` is one entity's resolved settings, the dict both sides read:
the section booleans (``publish``, ``render``, ``playblast``, ``comp``) and
each section's fields. The rules:

- a step aimed at a department turned off on the entity (#64): the Render
  or Playblast cut, or a ticked publish;
- a Frame List (#84) that cannot be read, or reaches past the render's
  range (rolls included);
- an Into version (#92, ``farm.specs.repair``) that cannot go with the
  rest: no Frame List, a preview, a Step above 1, Check render ticked, not
  a version name;
- Comp beside a multi-range render, which is not published (beside an
  Into version the version decides, at the farm, which reads it). Beside
  a stepped render or a check render the comp goes on any frames, the
  frames the render lacks held (:func:`stepped_comp_frames`); beside a
  check render it is a check comp (:func:`comp_reads_check_render`);
- Check render on an asset's turntable, which always publishes;
- Comp beside a render of check frames only (no ``full_render``);
- comp frames that end before they start, or, beside a render, reach
  outside the frames it renders (beside an Into version, outside the
  version: checked at the farm);
- a render with no channel;
- playblast frames that make no movie (:func:`playblast_problems`): ending
  before they start, starting at frame 0 or before with the pre-roll, a
  Step below 1; and a look whose DOF method is not one TumbleView has
  (``specs.playblast.PLAYBLAST_DOF_METHODS``).

What a comp follows (:func:`comp_follows`) is part of the same rule: the
frames the render beside it makes, else what the renders on disk cover
(#43: the shot's range comped black frames over a short render), else the
shot's range.

Pure: no ``hou``, no Qt, no config reads, so the dialog's settings module
and the farm load it alike; the caller reads the entity (its turned-off
departments, the renders on disk, the shot's range) and passes the answers.
"""

from __future__ import annotations

from typing import Any, Collection, Sequence

from tumblepipe.farm.specs import frame_ranges
from tumblepipe.farm.specs import playblast as playblast_spec
from tumblepipe.farm.specs import repair

Range = tuple[int, int]

#: The render chains each Range mode submits. With both, pipelines/render.py
#: makes every channel's full_render wait on its partial_render and reuse its
#: version: the first/middle/last check frames render (and go to Discord)
#: while the full range sits queued behind them.
RENDER_TASK_KEYS = {
    'full': ('full_render',),
    'first_middle_last': ('partial_render',),
    'preview_then_full': ('partial_render', 'full_render'),
}

#: The render modes that render the full range, the ones a Comp can follow.
FULL_RENDER_MODES = frozenset(
    mode for mode, keys in RENDER_TASK_KEYS.items() if 'full_render' in keys
)

#: The render modes that render a preview first (a ``partial_render``).
PREVIEW_RENDER_MODES = frozenset(
    mode for mode, keys in RENDER_TASK_KEYS.items() if 'partial_render' in keys
)

#: The settings key of the render's channels.
CHANNELS_KEY = 'channels'


def _int(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def render_step(settings: dict) -> int:
    """The render's Step, 1 when unset or not a whole number above 0 (the
    farm refuses those on its own; the dialog's field cannot hold one)."""
    step = _int(settings.get('render_step'))
    return step if step is not None and step > 0 else 1


def render_check(settings: dict) -> bool:
    """Whether Farm Submit's **Check render** is ticked (TP #134): the
    render is a look, never published, on any Step. Unset (settings saved
    or sent before it existed) is unticked: the render publishes."""
    return settings.get('render_check') is True


def turntable_problems(settings: dict, studio_step: int) -> list[str]:
    """Why an asset's render settings cannot render its turntable (#53),
    which is the studio's frames on the studio's step (``studio_step``):
    a Step other than 1, a Frame List, or Check render ticked (a turntable
    always publishes). Empty when they can."""
    problems = []
    if render_check(settings):
        problems.append(
            "an asset's turntable is always published; untick Check render"
        )
    if render_step(settings) != 1:
        problems.append(
            f"an asset's turntable renders on the studio's step ({studio_step}); "
            "set the render step to 1"
        )
    if (settings.get('frame_list') or '').strip():
        problems.append(
            "an asset's turntable renders the studio's frames; clear the frame list"
        )
    return problems


def as_turntable(settings: dict) -> dict:
    """``settings`` as an asset's render sends them: no Frame List (the
    turntable renders the studio's frames), new versions only (Into
    version renders whole versions there, #92) and no Check render (the
    tab hides it: a turntable publishes). The Step reads 1 already
    (``grid.render_step``). :func:`turntable_problems` finds nothing in the
    result."""
    return {**settings, 'frame_list': '', 'into_version': repair.TARGET_NEW,
            'render_check': False}


def rolled_range(settings: dict) -> Range | None:
    """The frames the render covers without a Frame List, rolls included;
    None without a range."""
    first, last = _int(settings.get('first_frame')), _int(settings.get('last_frame'))
    if first is None or last is None:
        return None
    return (
        first - (_int(settings.get('pre_roll')) or 0),
        last + (_int(settings.get('post_roll')) or 0),
    )


def frame_list(settings: dict) -> tuple[tuple[Range, ...], str | None]:
    """``(ranges, error)`` of the render's Frame List, read against its
    rolled range: the normalised ranges, empty when none is typed or the
    render is off; ``error`` why the submission must stop, else None."""
    text = settings.get('frame_list')
    if not settings.get('render') or not isinstance(text, str) or not text.strip():
        return (), None
    span = rolled_range(settings)
    if span is None:
        return (), None
    try:
        return frame_ranges.read(text, *span), None
    except frame_ranges.FrameListError as e:
        return (), str(e)


#: The settings keys of the playblast's frames, as Farm Submit resolves
#: them (``farm.submit.settings``): First, Last, Step, Pre / Post roll.
PLAYBLAST_FRAME_KEYS = (
    'pb_first_frame', 'pb_last_frame', 'pb_step', 'pb_pre_roll', 'pb_post_roll',
)


def playblast_step(settings: dict) -> int:
    """The playblast's Step, 1 when unset or not a whole number above 0
    (:func:`playblast_problems` refuses the latter)."""
    step = _int(settings.get('pb_step'))
    return step if step is not None and step > 0 else 1


def playblast_frames(settings: dict) -> tuple[int, int, int] | None:
    """``(first, last, step)`` the playblast plays: its First and Last with
    the rolls on (Remy, 2026-11-26), on its Step; None when the settings
    carry no First and Last (a caller that never sent them: the farm then
    plays the shot's own range, rolls included, every frame)."""
    first, last = _int(settings.get('pb_first_frame')), _int(settings.get('pb_last_frame'))
    if first is None or last is None:
        return None
    return (
        first - (_int(settings.get('pb_pre_roll')) or 0),
        last + (_int(settings.get('pb_post_roll')) or 0),
        playblast_step(settings),
    )


def playblast_problems(settings: dict) -> list[str]:
    """Why the playblast's frames make no movie: they end before they
    start, start at frame 0 or before once the pre-roll is on (as a shot's
    range may not, ``config.timeline.FrameRange``), a negative roll, or a
    Step below 1; or why its look's DOF method cannot be used
    (``specs.playblast.dof_method_problem``). None when the playblast is
    off or sends no frames."""
    if not settings.get('playblast'):
        return []
    found = []
    step = settings.get('pb_step')
    if step is not None and (_int(step) is None or step < 1):
        found.append(f"the playblast step must be a whole number from 1, not {step!r}")
    for key, what in (('pb_pre_roll', 'pre-roll'), ('pb_post_roll', 'post-roll')):
        roll = _int(settings.get(key))
        if roll is not None and roll < 0:
            found.append(f"the playblast {what} cannot be negative ({roll})")
    method = playblast_spec.dof_method_problem(settings.get('pb_look'))
    if method is not None:
        found.append(method)
    first, last = _int(settings.get('pb_first_frame')), _int(settings.get('pb_last_frame'))
    if first is None or last is None:
        return found
    if first > last:
        found.append(f"the playblast frames {first}-{last} end before they start")
        return found
    frames = playblast_frames(settings)
    if frames is not None and frames[0] <= 0:
        found.append(
            f"the playblast starts at frame {frames[0]} with its pre-roll: "
            "it must start at frame 1 or later"
        )
    return found


def into_version(settings: dict) -> str:
    """The render's Into version (#92): ``repair.TARGET_NEW`` for new
    versions, ``latest`` or a version name for a repair; new when the
    render is off."""
    target = settings.get('into_version')
    if not settings.get('render') or not isinstance(target, str):
        return repair.TARGET_NEW
    return target


def repair_problems(settings: dict) -> list[str]:
    """Why the render's Into version cannot go with its other settings,
    read without the disk (``repair.setup_problems``); none while the Frame
    List cannot be read (that is its own problem). A version that is not
    there is the farm's to refuse: it reads the disk."""
    target = into_version(settings)
    if not repair.is_repair(target):
        return []
    ranges, error = frame_list(settings)
    if error is not None:
        return []
    problems = repair.setup_problems(
        target, ranges,
        preview=settings.get('render_mode') in PREVIEW_RENDER_MODES,
        step=render_step(settings),
    )
    # The version stays as published as it was (TP #134): no silent drop.
    if render_check(settings):
        problems.append(
            'Into version keeps the version published or not, as it was: '
            'untick Check render'
        )
    return problems


def rendered_span(settings: dict) -> Range | None:
    """The frames the render makes, first to last: its Frame List's span,
    else its rolled range; None without a range."""
    ranges, _error = frame_list(settings)
    if ranges:
        return frame_ranges.span(ranges)
    return rolled_range(settings)


def comp_follows(
    settings: dict,
    rendered: Range | None,
    shot: Range | None,
) -> Range | None:
    """The range a comp follows: the frames the render beside it makes, else
    ``rendered`` (what the renders on disk cover), else ``shot`` (the shot's
    range with its rolls); None when there is none."""
    if settings.get('render'):
        return rendered_span(settings)
    return rendered if rendered is not None else shot


def comp_frames(own_first: Any, own_last: Any, follows: Range) -> Range:
    """The comp's first and last frame: ``follows``, with each end replaced
    by the frame the artist set (Farm Submit's ``comp_first_frame`` /
    ``comp_last_frame``, a re-comp block's ``first_frame``/``last_frame``)."""
    own_first, own_last = _int(own_first), _int(own_last)
    return (
        follows[0] if own_first is None else own_first,
        follows[1] if own_last is None else own_last,
    )


def comp_frame_problems(frames: Range, follows: Range, *, inside: bool) -> list[str]:
    """Why the comp's ``frames`` make no comp: they end before they start,
    or, ``inside`` a render it reads, reach outside the ``follows`` it makes
    (frames past a published render would comp over empty input; past a
    stepped render they hold its first and last frame, so :func:`problems`
    passes ``inside`` False beside one, :func:`stepped_comp_frames`)."""
    first, last = frames
    if first > last:
        return [f"the comp frames {first}-{last} end before they start"]
    if inside and (first < follows[0] or last > follows[1]):
        return [
            f"the comp frames {first}-{last} reach outside the render's "
            f"{follows[0]}-{follows[1]}: comp inside them, or untick Render to "
            f"comp the renders on disk"
        ]
    return []


def comp_step(settings: dict) -> int:
    """The Comp's Step, 1 when unset or not a whole number above 0. It only
    sets the frames the comp makes: a stepped comp publishes, complete on
    its step (TP #134, comps as renders)."""
    step = _int(settings.get('comp_step'))
    return step if step is not None and step > 0 else 1


def comp_check(settings: dict) -> bool:
    """Whether Farm Submit's **Check comp** is ticked (TP #134, comps as
    renders): the comp is a look, never published, on any Step. Unset
    (settings saved or sent before it existed) is unticked: the comp
    publishes, unless it reads a check render
    (:func:`comp_reads_check_render`)."""
    return settings.get('comp_check') is True


def comp_is_check(settings: dict) -> bool:
    """Whether the Comp of ``settings`` is a check comp as Farm Submit knows
    it (``pipe.comp.is_check_comp``): ticked **Check comp**, or beside a
    check render it reads. A re-comp that reads a check render on disk is
    one too, which only the farm knows when it resolves the imports."""
    return comp_check(settings) or comp_reads_check_render(settings)


def stepped_comp_frames(settings: dict) -> tuple[tuple[int, int, int], tuple[int, int, int]] | None:
    """``(comp, render)``, each ``(first, last, step)``, of a Comp that
    reads the stepped or check render beside it
    (:func:`comp_holds_render`); None for any other Comp.

    Such a comp goes on any frames (Soren, 2026-11-23: a Step 1 comp of a
    Step 2 render; 2026-11-24: past the render too): a frame the render
    does not make is held from the nearest one it does, its first before
    its range and its last after it, and the Warnings column says how many
    (``pipe.comp.held_text``). Beside a check render it is a check comp
    (:func:`comp_reads_check_render`, ``pipe.comp.is_check_comp``); beside
    a published stepped render it publishes (TP #134). Frames that end
    before they start are :func:`comp_frame_problems`' to refuse."""
    if not comp_holds_render(settings):
        return None
    ranges, _error = frame_list(settings)
    if frame_ranges.is_multi(ranges):
        return None     # refused on its own: Comp follows one range
    span = rendered_span(settings)
    if span is None:
        return None
    first, last = comp_frames(
        settings.get('comp_first_frame'), settings.get('comp_last_frame'), span,
    )
    if first > last:
        return None
    return (first, last, comp_step(settings)), (span[0], span[1], render_step(settings))


def _comp_beside_new_render(settings: dict) -> bool:
    """The Comp waits for the render ticked beside it: full range (the
    render a comp waits for), into new versions."""
    return (
        bool(settings.get('comp')) and bool(settings.get('render'))
        and settings.get('render_mode') in FULL_RENDER_MODES
        and not repair.is_repair(into_version(settings))
    )


def comp_holds_render(settings: dict) -> bool:
    """Whether the Comp reads a render beside it whose frames it may hold:
    one on a Step above 1, or a check render (:func:`render_check`), into
    new versions. Such a comp goes on any frames
    (:func:`stepped_comp_frames`); the farm pins its imports to that render
    (``pipelines.composite.chained_config``)."""
    return _comp_beside_new_render(settings) and (
        render_step(settings) > 1 or render_check(settings)
    )


def comp_reads_check_render(settings: dict) -> bool:
    """Whether the Comp reads a check render it is submitted beside: the
    render is ticked with **Check render** (TP #134; the Step alone no
    longer makes one), renders the full range, into new versions. Such a
    comp is a check comp whatever its own Step (``pipe.comp.is_check_comp``;
    the farm marks it so, ``pipelines.render.build``'s
    ``follows_check_render``), a one-frame Comp on Step 1 too."""
    return _comp_beside_new_render(settings) and render_check(settings)


def turned_off_problems(settings: dict, off: Collection[str]) -> list[str]:
    """A step aimed at a department turned off on the entity (#64): the
    Render or Playblast cut, or a ticked publish (``pub_departments``)."""
    off = set(off)
    if not off:
        return []
    problems = []
    for section, key, what in (
        ('render', 'render_department', 'Render'),
        ('playblast', 'pb_department', 'Playblast'),
    ):
        name = settings.get(key)
        if settings.get(section) and name in off:
            problems.append(
                f"the {what} cut, {name}, is turned off on this shot: pick "
                f"another department, or turn it back on"
            )
    if settings.get('publish'):
        for name in settings.get('pub_departments') or ():
            if name in off:
                problems.append(f"{name} is turned off on this shot: not published")
    return problems


def channel_list_text(names: Sequence[str]) -> str:
    """``names`` for a message, elided past four: a pick across a wide batch
    can name twenty, and the message lands in a table cell."""
    shown = ', '.join(names[:4])
    if len(names) > 4:
        shown += f", +{len(names) - 4} more"
    return shown


def problems(
    settings: dict,
    *,
    off: Collection[str],
    rendered: Range | None,
    shot: Range | None,
    requested: Sequence[str] | None = None,
) -> list[str]:
    """Every reason the submission of ``settings`` must stop.

    Args:
        settings: The entity's resolved settings.
        off: The departments turned off on the entity.
        rendered: The frames its renders on disk cover, None when none.
        shot: The shot's range with its rolls, None when it has none.
        requested: The channels checked for the batch, for the message of a
            render left with none.
    """
    found = list(turned_off_problems(settings, off))
    render, comp = settings.get('render'), settings.get('comp')
    ranges, frame_list_error = frame_list(settings)
    if frame_list_error is not None:
        found.append(frame_list_error)
    found.extend(repair_problems(settings))
    found.extend(playblast_problems(settings))
    repairing = repair.is_repair(into_version(settings))
    if comp and frame_ranges.is_multi(ranges) and not repairing:
        found.append(
            f"Comp follows a published render, and "
            f"{frame_ranges.NOT_PUBLISHED}: untick Comp, or render one range"
        )
    if comp and render and settings.get('render_mode') not in FULL_RENDER_MODES:
        found.append(
            "Comp waits for the full render: tick Full range in the Render "
            "settings, or untick Render to comp the renders on disk"
        )
    if comp:
        follows = comp_follows(settings, rendered, shot)
        if follows is not None:
            found.extend(comp_frame_problems(
                comp_frames(
                    settings.get('comp_first_frame'), settings.get('comp_last_frame'),
                    follows,
                ),
                # Beside a stepped or check render, frames past it hold
                # its first and last frame (Soren, 2026-11-24).
                follows, inside=(bool(render) and not repairing
                                 and not comp_holds_render(settings)),
            ))
    if render and not settings.get(CHANNELS_KEY):
        checked = list(requested or ())
        if checked:
            found.append(
                f"defines none of the checked channels "
                f"({channel_list_text(checked)}), so it has nothing to "
                f"render; check one of its channels or untick Render"
            )
        else:
            found.append("no channel checked to render")
    return found
