"""th::export_comp: the end of a comp, and its Submit.

The comp's ``export_layer``: one RGBA input, rendered by the node's own
``render`` ROP on the farm. Layer ``comp`` is the merged comp, written as the
composite version's cross-channel layer (``composite/slapcomp/v####``, where
the review MP4, the daily, the notify and the edit's take picker look); a
channel name writes a per-channel output into that channel's folder.

**Submit** asks Run on (Render farm / This machine) and submits *every*
export_comp in the workfile as one composite version per shot (a Multi's
workfile holds one set per member). It freezes the imports: each
import_render on ``latest`` is pinned, in the job, to the version it resolved
here, so the farm renders what the artist saw; the workfile itself is not
changed. Before it submits, it lists the shot channels no import reads and
asks.

An import reading a check render (Farm Submit's Check render) is frozen on any
frames (Soren, 2026-11-23: a Step 1 comp of a Step 2 render; 2026-11-24: a
comp longer than the check render); a frame the check render lacks is held
from its nearest rendered frame, its first before its range and its last
after it, as the import holds it here (``comp.held_frames``), and Submit
names the held frames before it sends; an import whose Missing Frames is
Empty leaves them black, and Submit says that instead
(``comp.missing_note``). Such a comp, and any comp with **Check Comp**
ticked, is a check comp: never published, no daily, Copy to Edit skipped
(``comp.is_check_comp``), and Submit says so before it sends. The Step alone
makes none (TP #134, comps as renders): a stepped comp publishes, complete
on its step. A node from before Check Comp has it off.

A shot no import_render reads (a slap comp in the render scene) has
nothing to comp on its own: it comps the render of the same Farm Submit
(#80), so Submit refuses with :class:`NoRenderToComp` and offers to open
Farm Submit with the shot's Render and Comp ticked.
"""

from dataclasses import dataclass, field
from pathlib import Path
import shutil

import hou

from tumblepipe.api import path_str, get_user_name, api, project_temp_dir
from tumblepipe.config.channels import list_channels
from tumblepipe.farm.specs import preview_frames
from tumblepipe.util.uri import Uri
from tumblepipe.pipe import comp, hold_frames
import tumblepipe.pipe.houdini.nodes as ns
from tumblepipe.pipe.houdini.entity_node import EntityNode
from tumblepipe.pipe.houdini.farm_node import FarmNode
from tumblepipe.pipe.houdini.frame_range import FrameRangeNode, FrameRangeSource
from tumblepipe.pipe.houdini.nodes import button

TYPE_NAME = 'export_comp'

# The ROP inside the node that the composite worker renders.
RENDER_NODE = 'render'

# The Discord channels the composite job's notifies post to.
FULL_DISCORD_CHANNEL = 'comp'
PREVIEW_DISCORD_CHANNEL = 'previews'


class ExportComp(FrameRangeNode, FarmNode, EntityNode):

    ENTITY_CONTEXTS = ('shots',)

    def list_layer_names(self) -> list[str]:
        """The Layer menu: the merged comp, then the shot's channels."""
        shot_uri = self.get_entity_uri()
        channels = list_channels(shot_uri) if shot_uri is not None else []
        return [comp.MERGED_LAYER] + channels

    def get_layer_name(self) -> str:
        layer = self.parm('layer').eval()
        if layer == comp.MERGED_LAYER: return layer
        shot_uri = self.require_entity_uri()
        if layer not in list_channels(shot_uri):
            raise self._error(
                f"layer '{layer}' is neither '{comp.MERGED_LAYER}' nor a "
                f'channel of {shot_uri}'
            )
        return layer

    def set_layer_name(self, layer: str):
        self.parm('layer').set(layer)

    def get_step_size(self) -> int:
        return max(1, self.parm('stepsize').eval())

    def get_preview_frames(self) -> bool:
        return bool(self.parm('preview_frames').eval())

    def get_preview_frame_list(self) -> str:
        """The Preview Frames List text (empty: first, middle and last). A
        node made before the parm existed has none."""
        parm = self.parm('preview_frame_list')
        return '' if parm is None else parm.eval()

    def preview_for(self, first_frame: int, last_frame: int) -> preview_frames.PreviewFrames:
        """What the Preview Frames List asks for over the comp's frames, on
        the node's step (``farm.specs.preview_frames.parse``)."""
        return preview_frames.parse(
            self.get_preview_frame_list(), first_frame, last_frame, self.get_step_size()
        )

    def preview_warnings(self) -> list[str]:
        """What the Preview Frames List drops over the node's Frame Range
        (a Submit reads it against the frames it comps: with From Config,
        what the renders cover); none while Preview Frames is off."""
        if not self.get_preview_frames(): return []
        try:
            frames = self.get_frame_range().full_range()
        except Exception:
            # No shot or range yet (a fresh node, an unset entity): nothing
            # to check against. Submit checks again over its real frames.
            return []
        return list(self.preview_for(frames.first_frame, frames.last_frame).warnings)

    def get_copy_to_edit(self) -> bool:
        return bool(self.parm('copy_to_edit').eval())

    def get_check_comp(self) -> bool:
        """**Check Comp** (TP #134, comps as renders): a comp to look at,
        never published, on any Step. Off on a node saved before the parm
        existed: its comp publishes unless it reads a check render."""
        parm = self.parm('check_comp')
        return False if parm is None else bool(parm.eval())

    def render_node(self):
        return self.native().node(RENDER_NODE)

    def _imports(self, shot_uri: Uri, imports=None) -> list:
        """The import_renders of ``shot_uri``: from ``imports``
        (:func:`imports_by_shot`) when given, else found in the scene."""
        if imports is not None:
            return imports.get(shot_uri, [])
        from tumblepipe.pipe.houdini.cops.import_render import find_imports
        return find_imports(shot_uri)

    def reads_imports(self, imports=None) -> bool:
        """Whether a th::import_render reads the node's shot. Without one
        (a slap comp in the render scene, #80) the comp reads the render
        of its Farm Submit instead. ``imports``: as :meth:`_imports`."""
        shot_uri = self.get_entity_uri()
        return shot_uri is None or bool(self._imports(shot_uri, imports))

    def unread_channels(self, imports=None) -> list[str]:
        """The shot's channels no import_render of the shot reads; only a
        merged comp (Layer ``comp``) checks, and only one that reads
        imports at all: a comp of its Farm Submit's render reads the
        channels that render renders (#80). ``imports``: as
        :meth:`_imports`."""
        if self.parm('layer').eval() != comp.MERGED_LAYER: return []
        shot_uri = self.get_entity_uri()
        if shot_uri is None: return []
        found = self._imports(shot_uri, imports)
        if not found: return []
        read = [
            channel for node in found
            for channel in node.read_channels()
        ]
        return comp.unread_channels(list_channels(shot_uri), read)

    def refresh_warning(self, imports=None) -> str:
        """Show the unread-channel and Preview Frames List warnings on the
        node (empty when none), or the note that it comps its Farm
        Submit's render when no import reads its shot. ``imports``: the
        scene's import_renders by shot (:func:`imports_by_shot`), so a
        re-check of every export lists them once."""
        try:
            warning = comp.unread_warning(self.unread_channels(imports))
            if not self.reads_imports(imports):
                warning = comp.SCENE_COMP_NOTE
        except ns.NodeError:
            warning = ''
        warning = '\n'.join(line for line in [warning, *self.preview_warnings()] if line)
        # Only what changed is written: it runs after a workfile loads, and
        # a set of the value a parm holds marks the scene changed.
        parm = self.parm('warning')
        if parm.eval() != warning:
            parm.set(warning)
        native = self.native()
        if warning:
            comment = f'Warning: {warning}'
            if native.comment() != comment:
                ns.set_node_comment(native, comment)
        elif native.comment().startswith('Warning: '):
            native.setComment('')
        return warning

    def _update_labels(self):
        self.parm('entity_label').set(self._entity_label())

    def open_location(self):
        shot_uri = self.require_entity_uri()
        root = api.storage.resolve(
            Uri.parse('render:/render') / shot_uri.segments / comp.COMPOSITE_DEPARTMENT
            / comp.output_folder(self.get_layer_name())
        )
        if not root.exists():
            raise self._error(f'{path_str(root)} does not exist yet')
        hou.ui.showInFileBrowser(path_str(root))


def find_exports() -> list[ExportComp]:
    return [ExportComp(native) for native in ns.list_by_node_type(TYPE_NAME, 'Cop')]


def imports_by_shot() -> dict:
    """The scene's import_renders, ``{shot Uri: [ImportRender]}``, in
    scene order; one whose Entity does not resolve is left out, as
    ``find_imports(shot_uri)`` leaves it out."""
    from tumblepipe.pipe.houdini.cops.import_render import find_imports
    found: dict = {}
    for node in find_imports():
        try:
            shot_uri = node.get_entity_uri()
        except ns.NodeError:
            continue
        found.setdefault(shot_uri, []).append(node)
    return found


def refresh_warnings():
    """Re-check every export_comp's unread channels, listing the scene's
    imports once for all of them."""
    exports = find_exports()
    if not exports: return
    # One stamp of each config file for all of them: an Entity resolve
    # stats its file otherwise (~8 ms each on an SMB share).
    with api.config.coherent():
        imports = imports_by_shot()
        for node in exports:
            node.refresh_warning(imports)


###############################################################################
# Submit
###############################################################################
class NoRenderToComp(ns.NodeError):
    """A Submit of a shot no th::import_render reads: such a comp reads the
    render of the same Farm Submit (#80), and this Submit renders none."""

    def __init__(self, message: str, shot_uri: Uri):
        super().__init__(message)
        self.shot_uri = shot_uri


@dataclass
class ShotSubmit:
    """One composite version: a shot's export_comps and its frozen imports."""
    shot_uri: Uri
    settings: ExportComp
    exports: list = field(default_factory=list)     # [{node_path, layer}]
    plan: dict = field(default_factory=dict)        # comp.freeze_plan
    unread: list = field(default_factory=list)
    # The frames every frozen read covers, but for reads whose import
    # holds missing frames (comp.holding_covered_range), None when
    # unknown: what From Context comps (#43).
    covered: tuple | None = None
    # {channel: (first, last)} of the reads whose import leaves missing
    # frames empty (None where the range is not known): a comp frame past
    # one comps over empty input (outside_renders).
    empty_reads: dict = field(default_factory=dict)
    # An import reads a check render: the comp is a check comp, never
    # published (comp.is_check_comp).
    reads_check_render: bool = False
    # The frames of the comp a check render it reads lacks, held from the
    # nearest rendered frame (its first or last outside its range), or
    # black where the import's Missing Frames is Empty (comp.missing_note);
    # empty when none.
    held: str = ''


def plan_submits(clicked: ExportComp) -> list[ShotSubmit]:
    """What a Submit from ``clicked`` sends: one ShotSubmit per shot with an
    export_comp in the workfile, each export_comp in exactly one, each
    shot's imports resolved and frozen. Raises the node error of the first
    import or export that does not resolve, and of an import reading a
    check render whose frames are not known (``comp.check_render_refusal``;
    the comp's frames, :func:`comp_frames`, outside a check render's range
    hold its first and last frame)."""
    from tumblepipe.pipe.houdini.cops.import_render import (
        find_imports,
        held_export_refresh,
    )
    clicked_shot = clicked.require_entity_uri()
    submits: dict[str, ShotSubmit] = dict()
    for node in find_exports():
        shot_uri = node.require_entity_uri()
        key = str(shot_uri)
        if key not in submits:
            submits[key] = ShotSubmit(shot_uri, node)
        if shot_uri == clicked_shot:
            submits[key].settings = clicked
        layer = node.get_layer_name()
        if any(export['layer'] == layer for export in submits[key].exports):
            raise node._error(
                f"another export_comp of {shot_uri} already writes layer "
                f"'{layer}'; one layer, one node"
            )
        submits[key].exports.append(dict(node_path = node.path(), layer = layer))
        submits[key].unread += [
            channel for channel in node.unread_channels()
            if channel not in submits[key].unread
        ]
    for submit in submits.values():
        states, node_reads = [], []
        with held_export_refresh():
            for node in find_imports(submit.shot_uri):
                resolved_reads, node_states = node.resolve_states()
                node_reads.append((node, resolved_reads))
                states += node_states
        if not states:
            # A comp with no import reads the render of its Farm Submit
            # (#80); this Submit renders nothing.
            raise NoRenderToComp(
                f'{submit.settings.path()}: {comp.no_render_message(submit.shot_uri)}',
                submit.shot_uri,
            )
        submit.plan = comp.freeze_plan(states)
        try:
            reads = comp.provenance(submit.plan)
        except comp.CompError as error:
            raise submit.settings._error(str(error)) from None
        # From Config: a read whose import holds missing frames (a check
        # render or a published stepped one on Automatic, TP #134; any read
        # on Hold) shows its first and last frame past its range, so it
        # does not narrow it (Soren, 2026-11-24).
        holding = comp.read_holds(
            (channel, hold_frames.holds(node.get_missing_setting(), comp.hold_step(resolved)))
            for node, resolved_reads in node_reads for channel, resolved in resolved_reads.items()
        )
        ranges = _read_ranges(submit.shot_uri, reads)
        submit.covered = comp.holding_covered_range(
            (ranges.get(channel), holding.get(channel, False)) for channel in reads
        )
        submit.empty_reads = {
            channel: ranges.get(channel) for channel in reads
            if not holding.get(channel, False)
        }
        # A check render is comped on any frames, the frames it lacks held
        # (Soren, 2026-11-23/24): known now, From Config being what the
        # reads cover. A check render with no recorded range is refused;
        # the first import reading one says so.
        frames = comp_frames(submit)
        every = [resolved for _, resolved_reads in node_reads for resolved in resolved_reads.values()]
        refusal = comp.check_render_refusal(every, frames)
        if refusal:
            short = next(
                node for node, resolved_reads in node_reads
                if comp.check_render_refusal(resolved_reads.values(), frames)
            )
            raise short._error(refusal)
        submit.reads_check_render = any(resolved.check_step is not None for resolved in every)
        submit.held = comp.missing_note(
            [(node.get_missing_setting(), resolved)
             for node, resolved_reads in node_reads for resolved in resolved_reads.values()],
            frames,
        )
    return list(submits.values())


def _read_ranges(shot_uri: Uri, reads: dict) -> dict:
    """``{channel: (first, last)}`` each of ``reads`` (``comp.provenance``)
    rendered, from the frame stacks on disk (``comp.read_ranges``). From
    Config is what they cover, but for the reads whose import holds
    (``comp.holding_covered_range``)."""
    from tumblepipe.pipe.paths import get_render_context
    renders = get_render_context(shot_uri, purpose = 'render').renders
    return comp.read_ranges(renders, reads)


def comp_range(submit: ShotSubmit) -> tuple[int, int]:
    """The frames ``submit`` comps: with Frame Range From Context, the
    frames every read covers (the renders' ranges, which can be shorter
    than the shot's with its roll), but for a read whose import holds
    missing frames, which shows its first and last frame past its range
    (a check render on Automatic: Antoine's one-frame BG beside a 185-frame
    render comped one frame, 2026-11-24); else the shot's; any other
    source as the node says."""
    node = submit.settings
    if node.get_frame_range_source() == FrameRangeSource.ENTITY and submit.covered is not None:
        return submit.covered
    render_range = node.get_frame_range().full_range()
    return render_range.first_frame, render_range.last_frame


def comp_frames(submit: ShotSubmit) -> comp.Frames:
    """Every frame ``submit`` renders, ``(first, last, step)``: its range
    (:func:`comp_range`) on the node's Step."""
    first, last = comp_range(submit)
    return first, last, submit.settings.get_step_size()


def job_config(submit: ShotSubmit, department: str, input_path: str) -> dict:
    """The composite pipeline's config for one ShotSubmit."""
    node = submit.settings
    first_frame, last_frame = comp_range(submit)
    tasks = dict(full_composite = dict(channel_name = FULL_DISCORD_CHANNEL))
    preview_entry = {}
    if node.get_preview_frames():
        tasks['partial_composite'] = dict(channel_name = PREVIEW_DISCORD_CHANNEL)
        preview_entry = preview_frames.config_entry(node.preview_for(first_frame, last_frame))
    return dict(
        entity = dict(uri = str(submit.shot_uri), department = department),
        settings = dict(
            user_name = get_user_name(),
            purpose = 'render',
            priority = node.get_priority(),
            pool_name = node.get_pool_name(submit.shot_uri),
            input_path = input_path,
            first_frame = first_frame,
            last_frame = last_frame,
            step_size = node.get_step_size(),
            batch_size = node.get_batch_size(),
            copy_to_edit = node.get_copy_to_edit(),
            reads_check_render = submit.reads_check_render,
            check_comp = node.get_check_comp(),
            **preview_entry,
        ),
        exports = submit.exports,
        imports = submit.plan,
        tasks = tasks,
    )


def outside_renders(submits: list[ShotSubmit]) -> list[str]:
    """A line per shot with a comp frame past a read whose import leaves
    missing frames empty (``ShotSubmit.empty_reads``): those frames comp
    over empty input (#43). A read whose import holds shows its first or
    last frame there, and a read of unknown range vouches for nothing, so
    neither makes a line; the frames are the comp's on its Step."""
    lines = []
    for submit in submits:
        frames = comp_frames(submit)
        if not any(comp.uncovered_frames(comp.frames_of(frames), submit.empty_reads).values()):
            continue
        cover = comp.covered_range(r for r in submit.empty_reads.values() if r is not None)
        covers = ('share no frame' if cover is None
                  else f'cover {cover[0]}-{cover[1]}')
        lines.append(
            f'{submit.shot_uri}: the comp is {frames[0]}-{frames[1]}, the renders '
            f'it reads {covers}'
        )
    return lines


def preview_drops(submits: list[ShotSubmit]) -> list[str]:
    """A line per Preview Frames List warning of each shot, read against
    the frames the shot comps (``comp_range``)."""
    lines = []
    for submit in submits:
        node = submit.settings
        if not node.get_preview_frames(): continue
        preview = node.preview_for(*comp_range(submit))
        lines += [f'{submit.shot_uri}: {warning}' for warning in preview.warnings]
    return lines


def check_comps(submits: list[ShotSubmit]) -> list[str]:
    """A line per shot whose comp is a check comp (``comp.is_check_comp``:
    Check Comp ticked, or reading a check render; not its Step): written to
    look at, never published, so no daily, and Copy to Edit skipped. A
    comp that holds frames of a check render names them, and those an
    import on Missing Frames Empty leaves black (``comp.missing_note``)."""
    lines = []
    for submit in submits:
        node = submit.settings
        note = comp.check_comp_note(
            node.get_check_comp(), submit.reads_check_render, node.get_copy_to_edit(),
            submit.held,
        )
        if note:
            lines.append(f'{submit.shot_uri}: {note}')
    return lines


def _confirm_unread(submits: list[ShotSubmit]) -> bool:
    lines = [
        f'{submit.shot_uri}: {", ".join(submit.unread)}'
        for submit in submits if submit.unread
    ]
    outside = outside_renders(submits)
    drops = preview_drops(submits)
    checks = check_comps(submits)
    if not lines and not outside and not drops and not checks: return True
    if not hou.isUIAvailable(): return True
    message = ''
    if lines:
        message += (
            'These shot channels are not read by any th::import_render in '
            'the comp, so they will not be in it:\n\n' + '\n'.join(lines) + '\n\n'
            'Add an import_render column for each (or make the next version '
            'from the template), or submit without them.'
        )
    if outside:
        message += ('\n\n' if message else '') + (
            'These comps reach past the frames their renders cover; those '
            'frames comp over empty (transparent black) input:\n\n'
            + '\n'.join(outside) + '\n\n'
            'Set Frame Range to From Context to comp what was rendered.'
        )
    if drops:
        message += ('\n\n' if message else '') + (
            'The Preview Frames List drops these frames:\n\n'
            + '\n'.join(drops) + '\n\n'
            'Previews use the frames that are left (first, middle and last '
            'when none are).'
        )
    if checks:
        message += ('\n\n' if message else '') + (
            'These comps are check comps:\n\n' + '\n'.join(checks) + '\n\n'
            'A check comp is a composite version to look at, never the '
            "shot's comp. For one that publishes, untick Check Comp and "
            'comp from published renders.'
        )
        if any(submit.held for submit in submits):
            message += (
                ' A held frame shows the nearest frame the check render '
                'has (th::import_render\'s Missing Frames).'
            )
    choice = hou.ui.displayMessage(
        message,
        buttons = ('Submit anyway', 'Cancel'),
        default_choice = 1, close_choice = 1,
        severity = hou.severityType.Warning,
        title = 'Submit Composite',
    )
    return choice == 0


def submit(node: ExportComp, submits: list[ShotSubmit] | None = None):
    """Submit every export_comp of the workfile, one composite version per
    shot, frozen to the imports' versions now."""
    from tumblepipe.farm.pipelines import composite as composite_job
    from tumblepipe.pipe.houdini.scene_context import scene_context
    if submits is None:
        submits = plan_submits(node)
    context = scene_context()
    department = (
        context.department_name if context is not None
        else comp.COMPOSITE_DEPARTMENT
    )
    hou.hipFile.save()
    workfile_path = Path(hou.hipFile.path())
    for shot_submit in submits:
        with project_temp_dir() as temp_dir:
            input_path = Path(temp_dir) / 'workfile.hip'
            shutil.copyfile(workfile_path, input_path)
            relative_input_path = input_path.relative_to(temp_dir)
            composite_job.submit(
                job_config(shot_submit, department, path_str(relative_input_path)),
                {input_path: relative_input_path},
            )


def create(scene, name):
    return ns.create_node(scene, name, ExportComp, TYPE_NAME, 'Cop')


def on_created(raw_node):
    ns.set_node_style(raw_node, ns.SHAPE_NODE_EXPORT)
    node = ExportComp(raw_node)
    node._update_labels()
    node.refresh_warning()


_warnings_after_load = False


def on_loaded(raw_node):
    """Labels now; the warnings of every export_comp once, after the load
    (``pipe.houdini.after_load``). Each export re-checking its own while
    the scene loaded walked the scene for every one of them: 67 s of a
    74 s load of a 48-shot comp (2026-11-26)."""
    global _warnings_after_load
    ExportComp(raw_node)._update_labels()
    if _warnings_after_load: return
    _warnings_after_load = True

    def refresh():
        global _warnings_after_load
        try:
            refresh_warnings()
        finally:
            _warnings_after_load = False

    from tumblepipe.pipe.houdini import after_load
    after_load.run(refresh)


@button('Submit Composite')
def submit_kwargs(kwargs):
    from tumblepipe.pipe.houdini.ui import farm_submit
    node = ExportComp(kwargs['node'])
    try:
        submits = plan_submits(node)
    except NoRenderToComp as error:
        if not hou.isUIAvailable(): raise
        _offer_farm_submit(error)
        return
    if not _confirm_unread(submits): return
    shots = len(submits)
    farm_submit.submit(
        'the composite' if shots == 1 else f'the composites of {shots} shots',
        'Submit Composite',
        lambda: submit(node, submits),
    )


def _offer_farm_submit(error: NoRenderToComp):
    """Say why the Submit has nothing to comp, and offer Farm Submit with
    the shot's Render and Comp ticked: there the comp reads that render."""
    from tumblepipe.pipe.houdini.ui import farm_submit
    from tumblepipe.pipe.houdini.scene_context import scene_context
    choice = hou.ui.displayMessage(
        str(error),
        buttons = ('Open Farm Submit', 'Cancel'),
        default_choice = 0, close_choice = 1,
        severity = hou.severityType.Warning,
        title = 'Submit Composite',
    )
    if choice != 0: return
    context = scene_context()
    farm_submit.open_comp_grid(
        error.shot_uri,
        department = context.department_name if context is not None else None,
    )


@button('Open Folder')
def open_location(kwargs):
    node = ExportComp(kwargs['node'])
    node.open_location()


@button('Export Comp')
def select_entity(kwargs):
    node = ExportComp(kwargs['node'])
    if node.pick_entity('Select Shot', contexts=('shots',)):
        node.refresh_warning()


@button('Export Comp')
def refresh(kwargs):
    ExportComp(kwargs['node']).refresh_warning()
