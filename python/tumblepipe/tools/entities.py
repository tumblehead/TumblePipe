"""``python -m tumblepipe.tools.entities``: list, add and rename a project's
sequences, shots, categories, assets, edits, channels and departments, as
JSON.

    python -m tumblepipe.tools.entities [--project P] [--config C] list
    python -m tumblepipe.tools.entities add sequence NAME
    python -m tumblepipe.tools.entities add category NAME
    python -m tumblepipe.tools.entities add asset NAME [--category C]
    python -m tumblepipe.tools.entities add shot NAME [--sequence S]
                                        [--start N] [--end N] [--dry-run]
    python -m tumblepipe.tools.entities add shots --rows FILE|- [--dry-run]
    python -m tumblepipe.tools.entities add edit NAME
    python -m tumblepipe.tools.entities add channel URI NAME
    python -m tumblepipe.tools.entities rename URI NEW_NAME
    python -m tumblepipe.tools.entities pool URI [POOL]
    python -m tumblepipe.tools.entities departments list [--context shots|assets]
    python -m tumblepipe.tools.entities departments rename CONTEXT OLD NEW

For tools that drive a project from outside Houdini (TumbleDesk): every
write goes through the functions the Asset Browser and the Entity Editor
use, so the rules cannot drift (names are letters and digits, no case-only
twins, a category and a sequence never share a name, an entity with files is
not renamed, a flat project's shots go into its implicit sequence, a new shot
joins the Multis listing its sequence, an edit with files is not renamed and
the master edit stays master under its new name, a channel is letters and
digits and never ``default``, a farm pool is one the project lists).

``project`` defaults to ``$TH_PROJECT_PATH``; its config to
``$TH_CONFIG_PATH`` when the project came from the environment, else
``<project>/_config``. ``TH_PIPELINE_PATH`` defaults to this package's own
root. Only writes are logged to the project's log (a line per add or
rename); a list or a dry run logs nothing, and ``CI=true`` turns the log off
as for every tool.

Output is one JSON object on stdout (``--json`` is accepted and changes
nothing: JSON is the only format). Exit 0 on success; 2 when the request is
refused (a name the rules refuse, an entity that exists or has files, bad
arguments), with ``{"error": ..., "kind": "refused"|"usage"}``; 1 when
something failed, with ``{"error": ..., "kind": "failed"}``.
"""

from __future__ import annotations

import argparse
import json
import logging
import os
import sys
from pathlib import Path

#: The New Shot form's frame range, for a shot given none.
DEFAULT_FRAME_START = 1001
DEFAULT_FRAME_END = 1100
CONTEXTS = ('shots', 'assets')

log = logging.getLogger(__name__)
#: The repository root this module ships in (``python/tumblepipe/tools``).
PACKAGE_ROOT = Path(__file__).resolve().parents[3]


class Refused(ValueError):
    """The request breaks a rule; nothing was written."""


class UsageError(Exception):
    """Bad arguments."""


# --------------------------------------------------------------------------- #
# The project
# --------------------------------------------------------------------------- #


def use_project(project: str | None, config: str | None) -> None:
    """Point the active project (``TH_*``) at ``project``, before anything
    builds the client. ``entity_files`` works on the active project."""
    from tumblepipe.api import reset_default_client
    env_project = os.environ.get('TH_PROJECT_PATH', '').strip()
    if not project and not env_project:
        raise UsageError('no project: pass --project or set TH_PROJECT_PATH')
    if project:
        project_path = Path(project).resolve()
        config_path = Path(config).resolve() if config else project_path / '_config'
    else:
        project_path = Path(env_project)
        env_config = os.environ.get('TH_CONFIG_PATH', '').strip()
        config_path = (
            Path(config).resolve() if config
            else Path(env_config) if env_config
            else project_path / '_config'
        )
    if not project_path.is_dir():
        raise UsageError(f'no project folder at {project_path}')
    if not config_path.is_dir():
        raise UsageError(f'no config folder at {config_path}')
    wanted = {'TH_PROJECT_PATH': str(project_path), 'TH_CONFIG_PATH': str(config_path)}
    if not os.environ.get('TH_PIPELINE_PATH', '').strip():
        wanted['TH_PIPELINE_PATH'] = str(PACKAGE_ROOT)
    if any(os.environ.get(key) != value for key, value in wanted.items()):
        os.environ.update(wanted)
        reset_default_client()


def _config():
    from tumblepipe.api import default_client
    return default_client().config


def _entity_paths(config) -> set[tuple[str, ...]]:
    """The leaf entities, as the browser's creation check reads them."""
    return {tuple(uri.segments) for uri in config.list_entity_uris(None, closure=True)}


def _exists(config, segments) -> bool:
    """Whether ``entity:/<segments>`` is in the tree, leaf or not."""
    node = config.root('entity') or {}
    for step in segments:
        node = (node.get('children') or {}).get(step)
        if node is None:
            return False
    return True


def _uri(text: str):
    from tumblepipe.util.uri import Uri
    try:
        return Uri.parse(text)
    except ValueError as exc:
        raise Refused(str(exc)) from None


def _join(*segments: str):
    """``entity:/<segments>``; a segment a URI cannot hold is refused."""
    from tumblepipe.util.uri import Uri
    try:
        return Uri.parse('entity:/') / list(segments)
    except ValueError:
        raise Refused(
            f"'{'/'.join(segments)}' is not a valid name (letters and digits only)"
        ) from None


# --------------------------------------------------------------------------- #
# list
# --------------------------------------------------------------------------- #


def _department_json(department) -> dict:
    return {
        'name': department.name,
        'independent': department.independent,
        'publishable': department.publishable,
        'renderable': department.renderable,
        'generated': department.generated,
        'enabled': department.enabled,
        'short': department.short,
    }


def list_departments(config, contexts=CONTEXTS) -> dict:
    """Each context's pool in pool order, retired departments included."""
    from tumblepipe.config.department import list_departments_in
    return {
        context: [
            _department_json(d)
            for d in list_departments_in(config, context, include_disabled=True)
        ]
        for context in contexts
    }


def list_entities(config) -> dict:
    """Every sequence with its shots and every category with its assets,
    in the project's order, empty ones included; the flat kinds' implicit
    buckets; and the department pools."""
    from tumblepipe.config import flat_entities
    with config.coherent():
        tree = config.root('entity') or {}
        contexts = tree.get('children') or {}

        def buckets(context: str, leaf_key: str, leaf) -> list[dict]:
            out = []
            for bucket, node in (contexts.get(context, {}).get('children') or {}).items():
                uri = f'entity:/{context}/{bucket}'
                out.append({
                    'name': bucket,
                    'uri': uri,
                    **_pool_json(config, uri),
                    leaf_key: [
                        leaf(context, bucket, name)
                        for name in (node.get('children') or {})
                    ],
                })
            return out

        channels: dict[str, list[str]] = {}

        def own_channels(uri: str, props) -> list[str]:
            names = _channel_names(props)
            if names:
                channels[uri] = names
            return names

        def shot(context, sequence, name) -> dict:
            uri = f'entity:/{context}/{sequence}/{name}'
            props = config.get_properties(_uri(uri)) or {}
            return {
                'name': name, 'uri': uri,
                'frame_start': props.get('frame_start'),
                'frame_end': props.get('frame_end'),
                'channels': own_channels(uri, props),
                **_pool_json(config, uri, props),
            }

        def asset(context, category, name) -> dict:
            uri = f'entity:/{context}/{category}/{name}'
            props = config.get_properties(_uri(uri)) or {}
            return {
                'name': name, 'uri': uri, 'channels': own_channels(uri, props),
                **_pool_json(config, uri, props),
            }

        return {
            'sequences': buckets('shots', 'shots', shot),
            'categories': buckets('assets', 'assets', asset),
            'flat': {kind: flat_entities.flat_bucket_in(config, kind) for kind in CONTEXTS},
            'edits': list_edits(),
            'channels': channels,
            'departments': list_departments(config),
            'farm': _farm_json(config),
        }


def _pool_json(config, uri: str, props=None) -> dict:
    """An entity's farm pool: ``farm_pool`` what its jobs go to (its own,
    else its group's, else the project default; None when nothing sets
    one), ``farm_pool_own`` what it sets itself (None: it inherits)."""
    from tumblepipe.config import render_config as rc
    from tumblepipe.config.entity_sheet import FARM_POOL
    if props is None:
        props = config.get_properties(_uri(uri)) or {}
    own = config.get_own_properties(_uri(uri)) or {}
    pool, own_pool = rc.read_field(props, FARM_POOL, None), rc.read_field(own, FARM_POOL, None)
    return {
        'farm_pool': pool if isinstance(pool, str) and pool else None,
        'farm_pool_own': own_pool if isinstance(own_pool, str) and own_pool else None,
    }


def _farm_json(config) -> dict:
    """The project's farm pools and its default pool."""
    from tumblepipe.config import farm
    return {
        'pools': [pool.name for pool in farm.list_pools_in(config)],
        'default_pool': farm.get_default_pool_in(config),
    }


def _channel_names(props) -> list[str]:
    """An entity's own channels besides the implicit ``default`` (the old
    "variants"), as the config stores them."""
    from tumblepipe.config.channels import DEFAULT_CHANNEL, read_channel_names
    return [
        name for name in read_channel_names(props)
        if isinstance(name, str) and name and name != DEFAULT_CHANNEL
    ]


def list_edits() -> list[dict]:
    """The project's edits by name, each with whether it is the master edit
    (a ``master_edit`` naming no edit counts as none)."""
    from tumblepipe.pipe import edits
    from tumblepipe.api import default_client
    client = default_client()
    try:
        master = edits.master_edit(client)
    except ValueError:
        master = None
    return [{'name': name, 'master': name == master} for name in edits.list_edits(client)]


# --------------------------------------------------------------------------- #
# add
# --------------------------------------------------------------------------- #


def add_bucket(config, kind: str, name: str) -> dict:
    """A new, empty sequence or category, refused as the browser's New
    Sequence / New Category refuses it (``creation_check``)."""
    from tumblepipe.asset_browser import creation_check
    option, root = {'sequence': ('new_sequence', 'shots'), 'category': ('new_category', 'assets')}[kind]
    name = name.strip()
    if not name:
        raise Refused(f'{kind.capitalize()} name is required')
    problems = creation_check.creation_problems(option, {kind: name}, _entity_paths(config))
    if problems:
        raise Refused('\n'.join(problems.values()))
    uri = _join(root, name)
    config.add_entity(uri, {})
    return {'created': [str(uri)]}


def add_asset(config, name: str, category: str | None) -> dict:
    """A new asset, as the browser's New Asset makes it: in the project's
    implicit category when assets are flat."""
    from tumblepipe.asset_browser import creation_check
    from tumblepipe.config import flat_entities
    bucket = flat_entities.flat_bucket_in(config, 'assets')
    fields = creation_check.with_flat_bucket(
        'new_asset', {'name': (name or '').strip(), 'category': (category or '').strip()}, bucket,
    )
    name, category = fields['name'], fields['category']
    if not name:
        raise Refused('Asset name is required')
    if not category:
        raise Refused('Category is required (--category)')
    entities = _entity_paths(config)
    problems = creation_check.creation_problems(
        'new_asset', fields, entities, flat=bucket is not None,
    )
    if problems:
        raise Refused('\n'.join(problems.values()))
    created = []
    if not _exists(config, ('assets', category)):
        created.append(str(_join('assets', category)))
    uri = _join('assets', category, name)
    config.add_entity(uri, {'name': name})
    created.append(str(uri))
    return {'created': created}


def _shot_rows(raw: list) -> list:
    from tumblepipe.config.shot_batch import ShotRow
    if not isinstance(raw, list):
        raise UsageError('rows must be a JSON list of {sequence, shot, frame_start, frame_end}')
    rows = []
    for index, item in enumerate(raw):
        if not isinstance(item, dict) or not isinstance(item.get('shot'), str):
            raise UsageError(f'row {index + 1}: needs a "shot" name')
        start, end = item.get('frame_start'), item.get('frame_end')
        for value in (start, end):
            if value is not None and (not isinstance(value, int) or isinstance(value, bool)):
                raise UsageError(f'row {index + 1}: frames must be whole numbers')
        rows.append(ShotRow(
            str(item.get('sequence') or '').strip(), item['shot'].strip(),
            DEFAULT_FRAME_START if start is None else start,
            DEFAULT_FRAME_END if end is None else end,
        ))
    return rows


def _planned_json(planned) -> dict:
    row = planned.row
    out = {
        'uri': f'entity:/shots/{row.sequence}/{row.shot}',
        'sequence': row.sequence, 'shot': row.shot,
        'frame_start': row.frame_start, 'frame_end': row.frame_end,
        'status': planned.status.value,
    }
    if planned.reason:
        out['reason'] = planned.reason
    return out


def add_shots(config, rows: list, dry_run: bool = False) -> dict:
    """New shots, through ``shot_batch`` as Import Shots from CSV makes
    them: a flat project's go into its implicit sequence, missing sequences
    are made first, rows that exist or repeat are skipped, rows the rules
    refuse are reported and not written, and each new shot joins the Multis
    listing its sequence."""
    from tumblepipe.config import flat_entities, shot_batch
    from tumblepipe.config.groups import place_new_members_in
    bucket = flat_entities.flat_bucket_in(config, 'shots')
    plan = shot_batch.plan(rows, shot_batch.snapshot(config), flat_bucket=bucket)
    out = {
        'dry_run': dry_run,
        'sequences_created': [f'entity:/shots/{s}' for s in plan.sequences_to_create],
        'shots': [_planned_json(p) for p in plan.shots],
    }
    if dry_run:
        out['created'] = []
        return out
    created = shot_batch.create(config, plan)
    place_new_members_in(config, created)
    out['created'] = [str(uri) for uri in created]
    return out


def add_shot(config, name: str, sequence: str | None, start, end, dry_run: bool) -> dict:
    """One shot (:func:`add_shots`), refused when the plan skips or refuses it."""
    from tumblepipe.config import flat_entities
    from tumblepipe.config.shot_batch import ShotRow
    sequence = (sequence or '').strip()
    if not sequence and flat_entities.flat_bucket_in(config, 'shots') is None:
        raise Refused('Sequence is required (--sequence)')
    row = ShotRow(
        sequence, (name or '').strip(),
        DEFAULT_FRAME_START if start is None else start,
        DEFAULT_FRAME_END if end is None else end,
    )
    planned = add_shots(config, [row], dry_run=True)['shots'][0]
    if planned['status'] != 'new':
        raise Refused(planned.get('reason') or f"{planned['uri']}: {planned['status']}")
    return add_shots(config, [row], dry_run)


def add_edit(name: str) -> dict:
    """A new, empty edit, as the browser's New Edit makes it
    (``pipe.edits.create_edit``): refused for a name the entity rule refuses
    or an edit of that name, or a case variant of it."""
    from tumblepipe.pipe import edits
    from tumblepipe.api import default_client
    name = (name or '').strip()
    if name:
        _join('edits', name)  # refuses a name a URI cannot hold
    uri = edits.create_edit(name, default_client())
    return {'created': [str(uri)]}


def add_channel(config, uri_text: str, name: str) -> dict:
    """A new channel on a shot or an asset (``config.channels``): refused
    for a name the entity rule refuses, ``default`` (every entity has it),
    or one the entity has already."""
    from tumblepipe.config import channels
    from tumblepipe.config.entities import is_terminal_entity
    uri = _uri(uri_text)
    segments = uri.segments
    if (
        uri.purpose != 'entity' or len(segments) < 3 or segments[0] not in CONTEXTS
        or not _exists(config, segments) or not is_terminal_entity(config, uri)
    ):
        raise Refused(
            f'{uri_text}: not a shot or asset of the project '
            '(entity:/shots/SEQ/SHOT or entity:/assets/CATEGORY/ASSET)'
        )
    name = (name or '').strip()
    problem = channels.channel_name_problem(name)
    if problem:
        raise Refused(problem)
    channels.add_channel_in(config, uri, name)
    return {'channel': {'uri': str(uri), 'name': name}}


def set_pool(config, uri_text: str, pool: str | None) -> dict:
    """Set the farm pool of a shot, asset, sequence or category, as the
    Entity Editor's Farm pool column does: its jobs go there unless a node
    picks another. No ``pool`` (or '') drops its own, so it inherits its
    group's or the project's default again. Refused for a name Deadline
    would not keep, and for a pool the project does not list (when it lists
    any)."""
    from tumblepipe.config import farm
    from tumblepipe.config import render_config as rc
    from tumblepipe.config.entity_sheet import FARM_POOL
    uri = _uri(uri_text)
    segments = uri.segments
    if (
        uri.purpose != 'entity' or len(segments) not in (2, 3)
        or segments[0] not in CONTEXTS or not _exists(config, segments)
    ):
        raise Refused(
            f'{uri_text}: not a sequence, shot, category or asset of the project'
        )
    pool = (pool or '').strip()
    if pool:
        problem = farm.pool_name_problem(pool)
        if problem:
            raise Refused(problem)
        pools = [p.name for p in farm.list_pools_in(config)]
        if pools and pool not in pools:
            raise Refused(f"No farm pool '{pool}' in the project (its pools: {', '.join(pools)})")
    own = dict(config.get_own_properties(uri) or {})
    if pool:
        rc.write_field(own, FARM_POOL, pool)
    else:
        rc.clear_field(own, FARM_POOL)
    config.set_own_properties(uri, own)
    return {'pool': {'uri': str(uri), **_pool_json(config, str(uri))}}


# --------------------------------------------------------------------------- #
# rename
# --------------------------------------------------------------------------- #


def rename(config, uri_text: str, new_name: str) -> dict:
    """Rename a sequence, shot, category or asset, as the Entity Editor
    does (``pipe.entity_files.rename_entity``: refused when it has files,
    and every Multi listing it follows), or an edit as the browser does
    (``pipe.edits.rename_edit``: refused when it has files; the master edit
    stays master). A sequence or category may not take
    a name the other kind has, nor may a flat project's implicit bucket be
    renamed (the project names it); in a flat list a name is taken in every
    bucket."""
    from tumblepipe.asset_browser import creation_check
    from tumblepipe.config import flat_entities
    from tumblepipe.config.shot_batch import name_problem
    from tumblepipe.pipe import entity_files
    from tumblepipe.pipe import edits
    uri = _uri(uri_text)
    segments = uri.segments
    if edits.is_edit_uri(uri):
        return rename_edit(uri, new_name)
    if uri.purpose != 'entity' or len(segments) not in (2, 3) or segments[0] not in CONTEXTS:
        raise Refused(
            f'{uri_text}: not a sequence, shot, category, asset or edit '
            '(entity:/shots/SEQ[/SHOT], entity:/assets/CATEGORY[/ASSET] or entity:/edits/EDIT)'
        )
    if not _exists(config, segments):
        raise Refused(f'{uri_text} does not exist')
    entities = _entity_paths(config)
    new_name = (new_name or '').strip()
    context = segments[0]
    bucket = flat_entities.flat_bucket_in(config, context)
    if len(segments) == 2:
        kind = 'sequence' if context == 'shots' else 'category'
        if bucket == segments[1]:
            raise Refused(
                f"'{bucket}' is the project's implicit {kind} (its {context} are "
                'listed flat), so it cannot be renamed'
            )
        problem = creation_check.bucket_problem(kind, new_name, entities)
    else:
        kind = 'shot' if context == 'shots' else 'asset'
        problem = name_problem(kind, new_name)
        taken = flat_entities.name_taken(context, new_name, entities) if bucket else None
        if not problem and taken is not None and new_name != segments[2]:
            problem = f"{kind.capitalize()} '{new_name}' already exists (in {taken})"
    if problem:
        raise Refused(problem)
    _join(*segments[:-1], new_name)  # refuses a name a URI cannot hold
    new_uri = entity_files.rename_entity(uri, new_name)
    return {'renamed': {'from': str(uri), 'to': str(new_uri)}}


def rename_edit(uri, new_name: str) -> dict:
    """``pipe.edits.rename_edit`` of edit ``uri``."""
    from tumblepipe.pipe import edits
    from tumblepipe.api import default_client
    new_name = (new_name or '').strip()
    if new_name:
        _join('edits', new_name)  # refuses a name a URI cannot hold
    new_uri = edits.rename_edit(edits.edit_name(uri), new_name, default_client())
    return {'renamed': {'from': str(uri), 'to': str(new_uri)}}


def rename_department(context: str, old: str, new: str) -> dict:
    """``pipe.entity_files.rename_department``: refused when the department
    has files; every list in the config naming it follows."""
    from tumblepipe.pipe import entity_files
    entity_files.rename_department(context, old, new)
    return {'renamed': {'context': context, 'from': old, 'to': new}}


# --------------------------------------------------------------------------- #
# CLI
# --------------------------------------------------------------------------- #


class _Parser(argparse.ArgumentParser):
    def error(self, message):
        raise UsageError(message)


def _parser() -> argparse.ArgumentParser:
    def options(default):
        # Accepted before or after the command. A sub-command's defaults
        # would overwrite what was given before it, so there they are
        # SUPPRESSed and only the top level sets them.
        out = argparse.ArgumentParser(add_help=False)
        out.add_argument('--project', default=default,
                         help='project folder (default: $TH_PROJECT_PATH)')
        out.add_argument('--config', default=default,
                         help='config folder (default: <project>/_config)')
        out.add_argument('--json', action='store_true', default=default or False,
                         help='JSON output (the only format; accepted for clarity)')
        return out

    common = options(argparse.SUPPRESS)
    parser = _Parser(prog='python -m tumblepipe.tools.entities', parents=[options(None)])
    commands = parser.add_subparsers(dest='command', required=True, parser_class=_Parser)

    commands.add_parser('list', parents=[common],
                        help='sequences, shots, categories, assets, edits, channels, departments')

    add = commands.add_parser('add', parents=[common], help='add an entity')
    kinds = add.add_subparsers(dest='kind', required=True, parser_class=_Parser)
    for kind in ('sequence', 'category'):
        sub = kinds.add_parser(kind, parents=[common], help=f'an empty {kind}')
        sub.add_argument('name')
    sub = kinds.add_parser('asset', parents=[common], help='an asset')
    sub.add_argument('name')
    sub.add_argument('--category', help='its category (not needed when assets are flat)')
    sub = kinds.add_parser('shot', parents=[common], help='a shot')
    sub.add_argument('name')
    sub.add_argument('--sequence', help='its sequence (not needed when shots are flat)')
    sub.add_argument('--start', type=int, help=f'first frame (default {DEFAULT_FRAME_START})')
    sub.add_argument('--end', type=int, help=f'last frame (default {DEFAULT_FRAME_END})')
    sub.add_argument('--dry-run', action='store_true', help='plan only, write nothing')
    sub = kinds.add_parser('shots', parents=[common], help='many shots from JSON rows')
    sub.add_argument('--rows', required=True,
                     help='a JSON file (or - for stdin): [{"sequence", "shot", '
                          '"frame_start", "frame_end"}, ...]')
    sub.add_argument('--dry-run', action='store_true', help='plan only, write nothing')
    sub = kinds.add_parser('edit', parents=[common], help='an empty edit')
    sub.add_argument('name')
    sub = kinds.add_parser('channel', parents=[common], help="a channel on a shot or an asset")
    sub.add_argument('uri', help='entity:/shots/SEQ/SHOT or entity:/assets/CATEGORY/ASSET')
    sub.add_argument('name')

    sub = commands.add_parser('rename', parents=[common], help='rename an entity')
    sub.add_argument('uri', help='entity:/shots/SEQ[/SHOT], entity:/assets/CATEGORY[/ASSET] '
                                 'or entity:/edits/EDIT')
    sub.add_argument('new_name')

    sub = commands.add_parser('pool', parents=[common],
                              help="set a shot's, asset's or group's farm pool")
    sub.add_argument('uri', help='entity:/shots/SEQ[/SHOT] or entity:/assets/CATEGORY[/ASSET]')
    sub.add_argument('pool', nargs='?', default=None,
                     help='one of the project pools; left out, it inherits again')

    departments = commands.add_parser('departments', parents=[common], help='department pools')
    actions = departments.add_subparsers(dest='action', required=True, parser_class=_Parser)
    sub = actions.add_parser('list', parents=[common], help='the pools, in pool order')
    sub.add_argument('--context', choices=CONTEXTS)
    sub = actions.add_parser('rename', parents=[common], help='rename an unused department')
    sub.add_argument('context', choices=CONTEXTS)
    sub.add_argument('old')
    sub.add_argument('new')
    return parser


def _read_rows(source: str) -> list:
    try:
        text = sys.stdin.read() if source == '-' else Path(source).read_text(encoding='utf-8')
        return json.loads(text)
    except (OSError, json.JSONDecodeError) as exc:
        raise UsageError(f'cannot read rows from {source}: {exc}') from None


def _is_write(args) -> bool:
    if args.command == 'list':
        return False
    if args.command == 'departments':
        return args.action == 'rename'
    return not getattr(args, 'dry_run', False)


def run(args, on_write=None) -> dict:
    """The command ``args`` asks for; ``on_write`` is called before a
    write (``__main__`` sets up logging there, so a read logs nothing)."""
    use_project(args.project, args.config)
    config = _config()
    if on_write is not None and _is_write(args):
        on_write()
    if args.command == 'list':
        return list_entities(config)
    if args.command == 'add':
        if args.kind in ('sequence', 'category'):
            result = add_bucket(config, args.kind, args.name)
        elif args.kind == 'asset':
            result = add_asset(config, args.name, args.category)
        elif args.kind == 'shot':
            result = add_shot(config, args.name, args.sequence, args.start, args.end, args.dry_run)
        elif args.kind == 'edit':
            result = add_edit(args.name)
        elif args.kind == 'channel':
            result = add_channel(config, args.uri, args.name)
            log.info("Added channel '%s' to %s", result['channel']['name'], result['channel']['uri'])
            return result
        else:
            # The MCP server hands the rows themselves; the command line a file.
            rows = args.rows if isinstance(args.rows, list) else _read_rows(args.rows)
            result = add_shots(config, _shot_rows(rows), args.dry_run)
        if result.get('created'):
            log.info('Added %s', ', '.join(result['created']))
        return result
    if args.command == 'pool':
        result = set_pool(config, args.uri, args.pool)
        log.info('Farm pool of %s: %s', result['pool']['uri'],
                 result['pool']['farm_pool_own'] or 'inherited')
        return result
    if args.command == 'rename':
        result = rename(config, args.uri, args.new_name)
    elif args.action == 'list':
        contexts = (args.context,) if args.context else CONTEXTS
        return {'departments': list_departments(config, contexts)}
    else:
        result = rename_department(args.context, args.old, args.new)
    renamed = result['renamed']
    log.info('Renamed %s%s to %s', f"{renamed['context']} department " if 'context' in renamed else '',
             renamed['from'], renamed['to'])
    return result


def outcome(call) -> tuple[dict, int]:
    """``call()``'s result and exit code: 0 done; 2 refused or bad usage,
    1 failed, each as ``{"error", "kind"}``. The command line and the MCP
    server (``entities_mcp``) answer alike through it."""
    try:
        return call(), 0
    except UsageError as exc:
        return {'error': str(exc), 'kind': 'usage'}, 2
    except ValueError as exc:
        # The store's and entity_files' refusals are ValueErrors.
        return {'error': str(exc), 'kind': 'refused'}, 2
    except Exception as exc:  # noqa: BLE001 - reported as JSON, not a traceback
        return {'error': f'{type(exc).__name__}: {exc}', 'kind': 'failed'}, 1


def main(argv: list[str] | None = None, on_write=None) -> int:
    """Run the command line ``argv``, print its JSON, return the exit code."""
    result, code = outcome(lambda: run(_parser().parse_args(argv), on_write))
    sys.stdout.write(json.dumps(result, indent=2) + '\n')
    sys.stdout.flush()
    return code


def _log_writes() -> None:
    """The project log, for writes only: a list run by a tool every few
    seconds would fill it with nothing."""
    from tumblepipe.util.logging import setup_logging
    setup_logging()


if __name__ == '__main__':
    sys.exit(main(on_write=_log_writes))
