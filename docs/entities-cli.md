# Entities from the command line

`python -m tumblepipe.tools.entities` lists, adds and renames a project's
sequences, shots, categories, assets, edits and departments, and the
channels of shots and assets, and prints JSON. It is
for tools that drive a project from outside Houdini, such as TumbleDesk.

Every write goes through the same functions the Asset Browser and the
[Entity Editor](asset-browser/entity-editor.md) use, so the rules are the
same:

- names are letters and digits, and two names may not differ only by case;
- a category and a sequence never share a name;
- a flat project's shots and assets go into its implicit sequence or category;
- a new shot joins every Multi that lists its sequence;
- an entity, an edit or a department with files on disk is not renamed;
- the master edit stays the master edit when it is renamed;
- a channel name is letters and digits, and never `default`, which every
  shot and asset already has.

## Running it

```bash
python -m tumblepipe.tools.entities [--project FOLDER] [--config FOLDER] COMMAND
```

The project defaults to `$TH_PROJECT_PATH`. Its config folder defaults to
`$TH_CONFIG_PATH`, else `<project>/_config`. `TH_PIPELINE_PATH` defaults to
the package the command runs from. Houdini is not needed: any Python 3.11 or
newer with TumblePipe's `python/` folder on `PYTHONPATH` runs it.

| Command | What it does |
|---|---|
| `list` | Every sequence with its shots (and their frame ranges), every category with its assets, the empty ones too, in the project's order. Each shot and asset has its `channels` besides `default`; the top-level `channels` has them all by URI. `edits` lists the edits as `{"name", "master"}`. Also each kind's implicit bucket when it is flat, and both department pools in pool order, retired departments included. |
| `add sequence NAME` | An empty sequence. |
| `add category NAME` | An empty category. |
| `add asset NAME --category C` | An asset. `--category` is not needed when assets are flat. |
| `add shot NAME --sequence S [--start N] [--end N] [--dry-run]` | A shot, its sequence too when that is new. Without a range it gets New Shot's 1001-1100. `--sequence` is not needed when shots are flat. |
| `add shots --rows FILE [--dry-run]` | Many shots from a JSON list of `{"sequence", "shot", "frame_start", "frame_end"}` (`-` reads standard input). Rows that exist or repeat are skipped and rows the rules refuse are reported, as **Import Shots from CSV...** does. |
| `add edit NAME` | An empty edit, for the editor to open and save. |
| `add channel URI NAME` | A channel on a shot or an asset (`entity:/assets/CHAR/hero`). Prints `{"channel": {"uri", "name"}}`. |
| `rename URI NEW_NAME` | Renames a sequence, shot, category, asset or edit (`entity:/shots/SQ010/SH010`, `entity:/edits/Main`). Every Multi listing it follows. A flat project's implicit bucket is not renamed. |
| `departments list [--context shots\|assets]` | The department pools. |
| `departments rename CONTEXT OLD NEW` | Renames a department in its place in the pool. Every entity and Multi of that context that lists it follows. |

`--dry-run` plans and writes nothing; the plan it prints is exactly what the
real run then does.

## Output and exit codes

The command prints one JSON object on standard output. `--json` is accepted
and changes nothing: JSON is the only format.

| Exit | Meaning | Output |
|---|---|---|
| 0 | Done | The result, e.g. `{"created": [...]}` or `{"renamed": {"from": ..., "to": ...}}` |
| 2 | Refused: a name the rules refuse, an entity that exists or has files, bad arguments. Nothing was written. | `{"error": "...", "kind": "refused"}` or `"kind": "usage"` |
| 1 | Something failed | `{"error": "...", "kind": "failed"}` |

`list` and dry runs write nothing, not even a log. An add or a rename writes a
line to the project's log (`export/other/logs/`), like the other tools;
`CI=true` turns that log off.

## As MCP tools

`python -m tumblepipe.tools.entities_mcp` serves the same commands as an MCP
server on standard input and output, for agents (TumbleDesk, Claude Code). It
needs nothing the command line does not.

```jsonc
{
  "mcpServers": {
    "tumblepipe-entities": {
      "command": "python",
      "args": ["-m", "tumblepipe.tools.entities_mcp", "--project", "P:/MyShow"],
      "env": { "PYTHONPATH": "<TumblePipe>/python" }
    }
  }
}
```

| Tool | Command |
|---|---|
| `list_entities` | `list` |
| `add_sequence`, `add_category` | `add sequence`, `add category` (`name`) |
| `add_asset` | `add asset` (`name`, `category`) |
| `add_shot` | `add shot` (`name`, `sequence`, `frame_start`, `frame_end`, `dry_run`) |
| `add_shots` | `add shots` (`rows`: the list itself, `dry_run`) |
| `add_edit` | `add edit` (`name`) |
| `add_channel` | `add channel` (`uri`, `name`) |
| `rename_entity` | `rename` (`uri`, `new_name`) |
| `list_departments` | `departments list` (`context`) |
| `rename_department` | `departments rename` (`context`, `old`, `new`) |

Each tool answers the command's JSON. A refusal or failure comes back as an
error result with the same `{"error", "kind"}`; an argument the tool does not
take, a missing one or one of the wrong type is `"kind": "usage"`.

Every tool also takes `project` and `config`. Without them a call works on the
server's project: `--project` and `--config`, else `$TH_PROJECT_PATH` and
`$TH_CONFIG_PATH` as they were when it started. The server reads the config
again when its files change, so changes made in Houdini meanwhile are seen.
Writes are logged as for the command line.

## Renaming a department

A department is a folder in every workfile and export path, and scenes name
it inside. So a department rename is for a department nothing has used yet,
such as a typo fixed right after adding it. It is refused when any folder of
that name in the context's workfiles, exports, renders or Multis holds a
file. To stop using a department that has work, turn it off in the pool
instead, in the [department pool editor](asset-browser/settings.md#the-department-pool-editor).
