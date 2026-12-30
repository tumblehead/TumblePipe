"""``python -m tumblepipe.tools.entities_mcp``: the entities command line
(``tools.entities``) as an MCP server on stdio, for agents (TumbleDesk).

    python -m tumblepipe.tools.entities_mcp [--project P] [--config C]

Each tool is one of the command line's commands and answers its JSON: the
same functions run, so the rules are the Asset Browser's and the Entity
Editor's, as they are for the command line. A refusal or failure is a tool
result with ``isError`` and the command line's ``{"error", "kind"}``; bad
arguments (a missing or unknown one, a wrong type) are ``kind: usage``.

Every tool takes ``project`` and ``config``, which default to the server's
own: ``--project`` / ``--config``, else ``$TH_PROJECT_PATH`` and
``$TH_CONFIG_PATH`` as they were at start (a call's project never becomes
the next call's). The config is read again when its files change, so writes
made in Houdini meanwhile are seen.

The protocol is MCP's stdio transport: JSON-RPC 2.0, one message per line
(UTF-8). No dependencies beyond Python 3.11, so any Python with TumblePipe's
``python/`` folder on ``PYTHONPATH`` serves it. Nothing but protocol
messages goes to stdout: anything else written there while a tool runs goes
to stderr. Only writes log to the project's log, as for the command line.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import re
import sys
from types import SimpleNamespace
from typing import Any, Callable

from tumblepipe.tools import entities

SERVER_NAME = 'tumblepipe-entities'
#: MCP revisions this server speaks, newest first. A client asking for
#: another gets the newest, as the spec has it.
PROTOCOL_VERSIONS = ('2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05')

# JSON-RPC error codes.
PARSE_ERROR = -32700
INVALID_REQUEST = -32600
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602

_INSTRUCTIONS = (
    "Lists, adds and renames a TumblePipe project's sequences, shots, "
    'categories, assets, edits and departments, and lists and adds the '
    'channels of shots and assets, by the Asset Browser\'s rules. URIs look '
    'like entity:/shots/SQ010/SH010, entity:/assets/CHAR/hero or '
    'entity:/edits/Main. An entity, edit or department with files on disk is '
    'not renamed. Use '
    'dry_run on add_shot / add_shots to see the plan first.'
)


# --------------------------------------------------------------------------- #
# The tools
# --------------------------------------------------------------------------- #

_PROJECT = {
    'project': {'type': 'string', 'description': "The project folder (default: the server's project)."},
    'config': {'type': 'string', 'description': 'Its config folder (default: <project>/_config).'},
}
_CONTEXT = {'type': 'string', 'enum': list(entities.CONTEXTS)}
_NAME = {'type': 'string', 'description': 'Letters and digits.'}
_DRY_RUN = {'type': 'boolean', 'description': 'Plan only, write nothing (default false).'}
_ROW = {
    'type': 'object',
    'properties': {
        'sequence': {'type': 'string', 'description': 'Not needed when shots are flat.'},
        'shot': {'type': 'string'},
        'frame_start': {'type': 'integer', 'description': f'Default {entities.DEFAULT_FRAME_START}.'},
        'frame_end': {'type': 'integer', 'description': f'Default {entities.DEFAULT_FRAME_END}.'},
    },
    'required': ['shot'],
}


class Tool:
    """One MCP tool: its name, description, arguments (JSON Schema
    properties and which are required), MCP annotations, and the command
    line arguments a call stands for (``args(arguments) -> dict``)."""

    def __init__(self, name: str, title: str, description: str, properties: dict,
                 required: tuple[str, ...], args: Callable[[dict], dict], *,
                 read_only: bool, idempotent: bool = False):
        self.name, self.title, self.description = name, title, description
        self.properties = {**properties, **_PROJECT}
        self.required = required
        self.args = args
        self.read_only, self.idempotent = read_only, idempotent

    def listing(self) -> dict:
        return {
            'name': self.name,
            'title': self.title,
            'description': self.description,
            'inputSchema': {
                'type': 'object',
                'properties': self.properties,
                'required': list(self.required),
                'additionalProperties': False,
            },
            'annotations': {
                'title': self.title,
                'readOnlyHint': self.read_only,
                'destructiveHint': False,
                'idempotentHint': self.read_only or self.idempotent,
                'openWorldHint': False,
            },
        }


def _add(kind: str, **more) -> Callable[[dict], dict]:
    return lambda a: {'command': 'add', 'kind': kind, 'name': a.get('name'), **{
        key: a.get(field, default) for key, (field, default) in more.items()
    }}


TOOLS: tuple[Tool, ...] = (
    Tool(
        'list_entities', 'List entities',
        'Every sequence with its shots (and their frame ranges), every category with '
        'its assets, the empty ones too, in the project\'s order; each shot\'s and '
        'asset\'s channels besides default ("channels" on it, and all of them by URI '
        'in the top-level "channels"); the edits, with which is the master edit; each '
        'kind\'s implicit bucket when it is flat ("flat"); both department pools in '
        'pool order, retired departments included; the project\'s farm pools and default '
        'pool ("farm"); and on each shot, asset, sequence and category "farm_pool" (the '
        'pool its jobs go to) and "farm_pool_own" (what it sets itself, null: inherited).',
        {}, (), lambda a: {'command': 'list'}, read_only=True,
    ),
    Tool(
        'add_sequence', 'Add sequence', 'An empty sequence.',
        {'name': _NAME}, ('name',), _add('sequence'), read_only=False,
    ),
    Tool(
        'add_category', 'Add category', 'An empty asset category.',
        {'name': _NAME}, ('name',), _add('category'), read_only=False,
    ),
    Tool(
        'add_asset', 'Add asset',
        'An asset, its category too when that is new. category is not needed when '
        'assets are flat.',
        {'name': _NAME, 'category': {'type': 'string'}}, ('name',),
        _add('asset', category=('category', None)), read_only=False,
    ),
    Tool(
        'add_shot', 'Add shot',
        'A shot, its sequence too when that is new; it joins every Multi that lists '
        f'its sequence. Without a range it gets {entities.DEFAULT_FRAME_START}-'
        f'{entities.DEFAULT_FRAME_END}. sequence is not needed when shots are flat.',
        {
            'name': _NAME, 'sequence': {'type': 'string'},
            'frame_start': {'type': 'integer'}, 'frame_end': {'type': 'integer'},
            'dry_run': _DRY_RUN,
        },
        ('name',),
        _add('shot', sequence=('sequence', None), start=('frame_start', None),
             end=('frame_end', None), dry_run=('dry_run', False)),
        read_only=False,
    ),
    Tool(
        'add_shots', 'Add shots',
        'Many shots, as Import Shots from CSV makes them: rows that exist or repeat '
        'are skipped and rows the rules refuse are reported (each row\'s "status" and '
        '"reason"); missing sequences are made first. A dry run reports exactly what '
        'the real run then does.',
        {'rows': {'type': 'array', 'items': _ROW}, 'dry_run': _DRY_RUN}, ('rows',),
        lambda a: {'command': 'add', 'kind': 'shots', 'rows': a.get('rows'),
                   'dry_run': a.get('dry_run', False)},
        read_only=False,
    ),
    Tool(
        'add_edit', 'Add edit', 'An empty edit, for the editor (Cinedex) to open and save.',
        {'name': _NAME}, ('name',), _add('edit'), read_only=False,
    ),
    Tool(
        'add_channel', 'Add channel',
        'A channel on a shot or an asset (uri like entity:/shots/SQ010/SH010), '
        'besides its default one.',
        {'uri': {'type': 'string'}, 'name': _NAME}, ('uri', 'name'),
        lambda a: {'command': 'add', 'kind': 'channel', 'uri': a.get('uri'), 'name': a.get('name')},
        read_only=False,
    ),
    Tool(
        'rename_entity', 'Rename entity',
        'Renames a sequence, shot, category, asset or edit (uri like '
        'entity:/shots/SQ010/SH010 or entity:/edits/Main). Every Multi listing it '
        'follows; the master edit stays master. Refused when it has files on disk, and '
        'for a flat project\'s implicit bucket.',
        {'uri': {'type': 'string'}, 'new_name': _NAME}, ('uri', 'new_name'),
        lambda a: {'command': 'rename', 'uri': a.get('uri'), 'new_name': a.get('new_name')},
        read_only=False,
    ),
    Tool(
        'set_farm_pool', 'Set farm pool',
        'The farm pool a shot, asset, sequence or category sends its jobs to (uri like '
        'entity:/shots/SQ010/SH010), one of the project\'s pools. Leave pool out (or '
        'empty) to inherit the group\'s or the project default again.',
        {'uri': {'type': 'string'}, 'pool': {'type': 'string'}}, ('uri',),
        lambda a: {'command': 'pool', 'uri': a.get('uri'), 'pool': a.get('pool')},
        read_only=False, idempotent=True,
    ),
    Tool(
        'list_departments', 'List departments',
        'The department pools in pool order, retired ones included (both, or one context).',
        {'context': _CONTEXT}, (),
        lambda a: {'command': 'departments', 'action': 'list', 'context': a.get('context')},
        read_only=True,
    ),
    Tool(
        'rename_department', 'Rename department',
        'Renames a department in its place in the pool; every entity and Multi of that '
        'context listing it follows. For a department nothing has used yet: refused when '
        'any folder of that name holds a file.',
        {'context': _CONTEXT, 'old': {'type': 'string'}, 'new': _NAME},
        ('context', 'old', 'new'),
        lambda a: {'command': 'departments', 'action': 'rename', 'context': a.get('context'),
                   'old': a.get('old'), 'new': a.get('new')},
        read_only=False,
    ),
)
_BY_NAME = {tool.name: tool for tool in TOOLS}

_TYPES: dict[str, Callable[[Any], bool]] = {
    'string': lambda v: isinstance(v, str),
    'integer': lambda v: isinstance(v, int) and not isinstance(v, bool),
    'boolean': lambda v: isinstance(v, bool),
    'array': lambda v: isinstance(v, list),
    'object': lambda v: isinstance(v, dict),
}


def check_arguments(tool: Tool, arguments: Any) -> None:
    """Refuse (``UsageError``) arguments the tool's schema does not allow:
    not an object, one missing or unknown, a wrong type or a value outside
    its enum. A row's own fields are ``add_shots``' to check."""
    if not isinstance(arguments, dict):
        raise entities.UsageError('arguments must be an object')
    unknown = sorted(set(arguments) - set(tool.properties))
    if unknown:
        raise entities.UsageError(f"{tool.name}: unknown argument(s): {', '.join(unknown)}")
    missing = [key for key in tool.required if key not in arguments]
    if missing:
        raise entities.UsageError(f"{tool.name}: missing argument(s): {', '.join(missing)}")
    for key, value in arguments.items():
        schema = tool.properties[key]
        if not _TYPES[schema['type']](value):
            raise entities.UsageError(f'{tool.name}: {key} must be a {schema["type"]}')
        if 'enum' in schema and value not in schema['enum']:
            raise entities.UsageError(f"{tool.name}: {key} must be one of {', '.join(schema['enum'])}")


# --------------------------------------------------------------------------- #
# The server
# --------------------------------------------------------------------------- #


class RpcError(Exception):
    def __init__(self, code: int, message: str):
        super().__init__(message)
        self.code = code


def _default_project(project: str | None, config: str | None) -> tuple[str | None, str | None]:
    """The server's project and config, fixed at start: the arguments, else
    the environment (``TH_CONFIG_PATH`` only with ``TH_PROJECT_PATH``)."""
    if project:
        return project, config
    env_project = os.environ.get('TH_PROJECT_PATH', '').strip() or None
    env_config = os.environ.get('TH_CONFIG_PATH', '').strip() or None
    return env_project, config or (env_config if env_project else None)


class Server:
    """The MCP methods, one JSON-RPC message in, its reply (or ``None``
    for a notification) out. Transport-free, so tests drive it directly."""

    def __init__(self, project: str | None = None, config: str | None = None,
                 on_write: Callable[[], None] | None = None):
        self.project, self.config = _default_project(project, config)
        self.on_write = on_write

    # -- tools -------------------------------------------------------------- #

    def call_tool(self, name: str, arguments: Any) -> tuple[dict, int]:
        """The tool's JSON result and the command line's exit code for it."""
        tool = _BY_NAME[name]

        def call() -> dict:
            check_arguments(tool, arguments)
            project, config = arguments.get('project'), arguments.get('config')
            if not project:
                project, config = self.project, config or self.config
            if not project:
                raise entities.UsageError(
                    'no project: pass project, or start the server with --project '
                    'or TH_PROJECT_PATH set'
                )
            args = SimpleNamespace(project=project, config=config, **tool.args(arguments))
            return entities.run(args, self.on_write)

        return entities.outcome(call)

    # -- methods ------------------------------------------------------------ #

    def _initialize(self, params: dict) -> dict:
        asked = params.get('protocolVersion')
        return {
            'protocolVersion': asked if asked in PROTOCOL_VERSIONS else PROTOCOL_VERSIONS[0],
            'capabilities': {'tools': {'listChanged': False}},
            'serverInfo': {'name': SERVER_NAME, 'title': 'TumblePipe entities', 'version': _version()},
            'instructions': _INSTRUCTIONS,
        }

    def _tools_call(self, params: dict) -> dict:
        name = params.get('name')
        if name not in _BY_NAME:
            raise RpcError(INVALID_PARAMS, f'unknown tool: {name}')
        arguments = params.get('arguments')
        result, code = self.call_tool(name, {} if arguments is None else arguments)
        return {
            'content': [{'type': 'text', 'text': json.dumps(result)}],
            'structuredContent': result,
            'isError': code != 0,
        }

    def _method(self, method: str) -> Callable[[dict], dict]:
        return {
            'initialize': self._initialize,
            'ping': lambda params: {},
            'tools/list': lambda params: {'tools': [tool.listing() for tool in TOOLS]},
            'tools/call': self._tools_call,
        }.get(method) or _no_method(method)

    def handle(self, message: Any) -> dict | None:
        """The reply to one JSON-RPC message; ``None`` for a notification
        or a response (this server sends no requests)."""
        if not isinstance(message, dict) or message.get('jsonrpc') != '2.0':
            return _error(None, INVALID_REQUEST, 'not a JSON-RPC 2.0 message')
        if 'method' not in message:
            return None  # a response: nothing asked it
        is_request = 'id' in message
        msg_id = message.get('id')
        method, params = message['method'], message.get('params') or {}
        if not isinstance(method, str) or not isinstance(params, dict):
            return _error(msg_id, INVALID_REQUEST, 'method must be a string, params an object') if is_request else None
        if not is_request:
            return None  # notifications/initialized, cancelled, ...: nothing to answer
        try:
            return {'jsonrpc': '2.0', 'id': msg_id, 'result': self._method(method)(params)}
        except RpcError as exc:
            return _error(msg_id, exc.code, str(exc))

    def handle_line(self, line: str) -> list[dict]:
        """The replies to one line of the stream: a message or a batch."""
        try:
            message = json.loads(line)
        except json.JSONDecodeError as exc:
            return [_error(None, PARSE_ERROR, f'not JSON: {exc}')]
        if isinstance(message, list):
            replies = [self.handle(item) for item in message] if message else [
                _error(None, INVALID_REQUEST, 'empty batch')]
        else:
            replies = [self.handle(message)]
        return [reply for reply in replies if reply is not None]


def _no_method(method: str):
    def fail(params):
        raise RpcError(METHOD_NOT_FOUND, f'method not found: {method}')
    return fail


def _error(msg_id, code: int, message: str) -> dict:
    return {'jsonrpc': '2.0', 'id': msg_id, 'error': {'code': code, 'message': message}}


def _version() -> str:
    """TumblePipe's version, from its ``hpm.toml``; ``unknown`` without one."""
    try:
        text = (entities.PACKAGE_ROOT / 'hpm.toml').read_text(encoding='utf-8')
    except OSError:
        return 'unknown'
    found = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    return found.group(1) if found else 'unknown'


def serve(server: Server, stdin, stdout) -> None:
    """Answer each line of ``stdin`` (binary) on ``stdout`` (binary) until
    it ends. While a message is handled, ``sys.stdout`` is stderr, so a
    stray print cannot break the stream."""
    for raw in stdin:
        line = raw.decode('utf-8', errors='replace').strip()
        if not line:
            continue
        with contextlib.redirect_stdout(sys.stderr):
            replies = server.handle_line(line)
        for reply in replies:
            stdout.write(json.dumps(reply, separators=(',', ':')).encode('utf-8') + b'\n')
        stdout.flush()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog='python -m tumblepipe.tools.entities_mcp',
        description='The entities command line as an MCP server on stdio.',
    )
    parser.add_argument('--project', help='default project folder (default: $TH_PROJECT_PATH)')
    parser.add_argument('--config', help='its config folder (default: <project>/_config)')
    args = parser.parse_args(argv)

    def log_writes() -> None:
        # The project log, set up at a write only (as the command line
        # does), so a server that only lists makes no log folder. It is
        # idempotent: a later write sets nothing up twice.
        from tumblepipe.util.logging import setup_logging
        setup_logging()

    serve(Server(args.project, args.config, on_write=log_writes), sys.stdin.buffer, sys.stdout.buffer)
    return 0


if __name__ == '__main__':
    sys.exit(main())
