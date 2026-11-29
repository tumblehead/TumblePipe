#!/usr/bin/env python3
"""Open the Farm Submit grid from TumbleTrove Desktop, without starting Houdini.

Run by the **Farm Submit** button in the Desktop's per-project Scripts panel
(``[scripts.farm]`` in hpm.toml). Standard library only: it runs in the
uv-managed Python the script entry asks for, and hands off to Houdini's own
bundled Python — which carries PySide6 and ``pxr`` and takes no licence — to
run ``python -m tumblepipe.farm_app``.

What the Desktop gives a script (``run_project_script``, houdini-hub-desktop
``src-tauri/src/commands/project/scripts.rs``): the working directory is the
Desktop project dir; the environment carries ``HOUDINI_PACKAGE_DIR`` (the
project's generated ``<owner>.<package>.json`` Houdini package files), the
project's own env vars and ``HPM_PACKAGE_ROOT``. It does *not* carry
TumblePipe's ``[runtime]`` values (``TH_PIPELINE_PATH``, ``OCIO``, the
resolver's ``PXR_PLUGINPATH_NAME``…), which only Houdini applies from those
package files, nor any Houdini install path. So this launcher:

1. finds a Houdini install that satisfies both the project's and
   TumblePipe's ``[compat] houdini`` ranges (``$HFS`` wins when set);
2. replays every package file the way Houdini's package loader would, so the
   Farm Submit window sees exactly the environment a Houdini session would,
   including the ``{"houdini_os == 'windows'": ...}`` entries hpm writes for
   the resolver's ``PXR_PLUGINPATH_NAME`` (only those that hold are kept);
3. starts the window in that Houdini's bundled Python and waits for it, so
   the Desktop's running state and Cancel keep meaning something.

``TH_USER`` comes from ``TT_USER_NAME``, which the Desktop does not yet pass
to scripts; until it does, submissions made from here carry no user name.

    python scripts/farm_launcher.py [--app farm|manager|archive|restore|rebuild|cleanup|edits]
                                    [--context shots|assets] [--dry-run]

``--app`` picks what runs: the Farm Submit grid (default), the Farm Manager
(``tumblepipe.farm.manager``: local and farm jobs, their logs), the project
archive window (``tumblepipe.archive.app``) on its Archive or Restore tab,
``rebuild``, which re-makes a restored project's left-out caches in hython,
``cleanup``, the Clean Up Project window (the package's ``cleanup``
executable, ``$TH_CLEANUP`` for a dev build, else ``tumblepipe.cleanup.app``;
``prune`` still opens it), or
``edits``, the editor on the project's master edit, else on every shot
(``tumblepipe.editor_app``).
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

try:
    import tomllib
except ImportError:  # Python < 3.11
    tomllib = None

PACKAGE_ROOT = Path(__file__).resolve().parents[1]

#: The windows this launcher can open, as `python -m` arguments.
APPS = {
    'farm': ('tumblepipe.farm_app',),
    'manager': ('tumblepipe.farm.manager',),
    'archive': ('tumblepipe.archive.app',),
    'restore': ('tumblepipe.archive.app', '--restore'),
    'rebuild': ('tumblepipe.archive', 'rebuild'),
    'cleanup': ('tumblepipe.cleanup.app',),
    # What Clean Up Project was called while it only pruned exports.
    'prune': ('tumblepipe.cleanup.app',),
    'edits': ('tumblepipe.editor_app',),
}

#: The windows that are a native executable of the package's
#: (``bin/<platform>/``, built by ``.ci/build_player.py``), as the
#: executable and the variable naming a dev build of it. The Python window
#: in ``APPS`` runs where the executable is not there (a source checkout
#: that has not built it).
BINARIES = {
    'cleanup': ('cleanup', 'TH_CLEANUP'),
    'prune': ('cleanup', 'TH_CLEANUP'),
}


def package_platform(system: str = sys.platform) -> str | None:
    """The ``bin/`` folder of this platform's executables."""
    return {'win32': 'windows-x86_64', 'darwin': 'macos-aarch64', 'linux': 'linux-x86_64'}.get(system)


def native_app(app: str, env: dict, root: Path = PACKAGE_ROOT, system: str = sys.platform) -> Path | None:
    """The executable ``app`` runs as: its dev build when the variable
    names one, else the package's; None when ``app`` has none or it is not
    built (the Python window then runs)."""
    if app not in BINARIES:
        return None
    name, override = BINARIES[app]
    given = env.get(override, '').strip()
    if given:
        return Path(given)
    folder = package_platform(system)
    if folder is None:
        return None
    exe = root / 'bin' / folder / (name + ('.exe' if system == 'win32' else ''))
    return exe if exe.is_file() else None

_VAR = re.compile(r'\$\{(\w+)\}|\$(\w+)')


# ── version ranges ────────────────────────────────────────

def parse_version(text: str) -> tuple[int, ...]:
    return tuple(int(part) for part in re.findall(r'\d+', text))


def _compare(left: tuple, right: tuple) -> int:
    # Compare on the requirement's own precision: "<23" means major < 23,
    # and 22.0.368 satisfies ">=22.0".
    left = left[:len(right)]
    return (left > right) - (left < right)


def satisfies(version: tuple[int, ...], requirement: str) -> bool:
    """Whether ``version`` meets a Cargo-style ``">=22, <23"`` requirement."""
    for clause in (c.strip() for c in requirement.split(',')):
        if not clause:
            continue
        match = re.fullmatch(r'(>=|<=|==|=|>|<)?\s*([\d.]+)', clause)
        if match is None:
            raise ValueError(f'Unsupported version requirement: {clause!r}')
        op = match.group(1) or '>='
        cmp = _compare(version, parse_version(match.group(2)))
        ok = {
            '>=': cmp >= 0, '>': cmp > 0, '<=': cmp <= 0, '<': cmp < 0,
            '==': cmp == 0, '=': cmp == 0,
        }[op]
        if not ok:
            return False
    return True


def read_compat(manifest: Path) -> str | None:
    """The ``[compat] houdini`` requirement of an hpm.toml, if any."""
    if tomllib is None or not manifest.is_file():
        return None
    with open(manifest, 'rb') as handle:
        data = tomllib.load(handle)
    return (data.get('compat') or {}).get('houdini')


# ── finding Houdini ───────────────────────────────────────

def windows_install_roots() -> list[Path]:
    """Where a Windows Houdini is installed: SideFX's default folder, and
    each drive's root (``C:/Houdini 22.0.466``: an install given its own
    folder), as ``tumblepipe.apps.houdini`` scans."""
    default = Path(os.environ.get('ProgramFiles', r'C:\Program Files')) / 'Side Effects Software'
    return [default] + [Path(f'{drive}:/') for drive in 'CDEFGH']


def installed_houdinis() -> list[tuple[tuple[int, ...], Path]]:
    """``(version, HFS)`` for every Houdini in the standard install places."""
    found = []
    system = platform.system()
    if system == 'Windows':
        for root in windows_install_roots():
            for path in root.glob('Houdini *') if root.is_dir() else []:
                found.append((parse_version(path.name), path))
    elif system == 'Linux':
        for path in Path('/opt').glob('hfs*'):
            found.append((parse_version(path.name), path))
    elif system == 'Darwin':
        for path in Path('/Applications/Houdini').glob('Houdini*'):
            hfs = path / 'Frameworks' / 'Houdini.framework' / 'Versions' / 'Current' / 'Resources'
            found.append((parse_version(path.name), hfs))
    return [(v, p) for v, p in found if len(v) >= 2 and p.is_dir()]


def hfs_version(hfs: Path) -> tuple[int, ...]:
    """The Houdini version an ``$HFS`` names: its own folder on Windows and
    Linux (``Houdini 22.0.457``, ``hfs22.0.457``); on macOS, where ``$HFS``
    is ``Houdini22.0.457/Frameworks/Houdini.framework/Versions/22.0/Resources``,
    the ``Houdini…`` folder above it. ``(0,)`` when none names one."""
    version = parse_version(hfs.name)
    if len(version) >= 2:
        return version
    for parent in hfs.parents:
        if parent.name.lower().startswith(('houdini', 'hfs')):
            version = parse_version(parent.name)
            if len(version) >= 2:
                return version
    return (0,)


def choose_houdini(requirements: list[str], env: dict) -> tuple[tuple[int, ...], Path]:
    """``$HFS`` when set, else the newest install meeting every requirement."""
    if env.get('HFS'):
        hfs = Path(env['HFS'])
        return hfs_version(hfs), hfs
    candidates = [
        (version, hfs) for version, hfs in installed_houdinis()
        if all(satisfies(version, r) for r in requirements if r)
    ]
    if not candidates:
        raise SystemExit(
            'No installed Houdini satisfies '
            + ' and '.join(repr(r) for r in requirements if r)
            + '. Install one, or set HFS to the Houdini to use.'
        )
    return max(candidates)


def houdini_python(hfs: Path) -> Path:
    """The bundled interpreter that matches Houdini's own ``python3.XXlibs``.

    A Houdini ships several (22.0 has python310, python311 and python313);
    only the one Houdini itself runs carries PySide6 and ``pxr``.
    """
    libs = sorted((hfs / 'houdini').glob('python3.*libs'))
    if not libs:
        raise SystemExit(f'No python3.*libs under {hfs / "houdini"}; is {hfs} a Houdini install?')
    minor = libs[-1].name[len('python3.'):-len('libs')]
    candidates = [
        hfs / f'python3{minor}' / 'python.exe',
        hfs / 'python' / 'bin' / f'python3.{minor}',
        hfs / 'python' / 'bin' / 'python3',
    ]
    # macOS: HFS is <app>/Frameworks/Houdini.framework/Versions/<v>/Resources
    # and Python.framework sits beside Houdini.framework.
    if len(hfs.parents) > 3:
        candidates.append(
            hfs.parents[3] / 'Python.framework' / 'Versions' / f'3.{minor}'
            / 'bin' / f'python3.{minor}'
        )
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    raise SystemExit(f"Houdini's Python 3.{minor} was not found under {hfs}")


def forced_site_packages(python: Path) -> list[str]:
    """Where Houdini keeps PySide6 for that interpreter, which is not on its
    own ``sys.path``: ``python313/lib/site-packages-forced`` on Windows,
    ``<prefix>/lib/python3.13/site-packages-forced`` beside ``bin/`` on
    macOS (seen in 22.0.466's Python.framework) and Linux. Without it the
    Farm Submit grid failed on macOS with "No module named 'PySide6'"
    (Martin, 2026-11-11)."""
    candidates = [python.parent / 'lib' / 'site-packages-forced']
    candidates += sorted(
        (python.parent.parent / 'lib').glob('python3*/site-packages-forced')
    )
    return [str(path) for path in candidates if path.is_dir()]


def macos_frameworks(hfs: Path) -> Path | None:
    """The Houdini app's ``Frameworks`` folder when ``hfs`` is a macOS HFS
    (``<app>/Frameworks/Houdini.framework/Versions/<v>/Resources``)."""
    parents = hfs.parents
    if len(parents) > 3 and parents[2].name == 'Houdini.framework':
        return parents[3]
    return None


# ── replaying the Houdini package files ───────────────────

def expand(value: str, env: dict) -> str:
    """``$VAR`` / ``${VAR}`` from ``env``; unknown names are left as written."""
    def replace(match):
        name = match.group(1) or match.group(2)
        return env.get(name, match.group(0))
    return _VAR.sub(replace, value)


def houdini_os() -> str:
    """This machine as a package condition names it."""
    return {'Windows': 'windows', 'Darwin': 'macos'}.get(platform.system(), 'linux')


def conditions_context(env: dict, python: Path | None = None) -> dict:
    """The variables a package condition may test, for this Houdini:
    ``houdini_os``, ``houdini_version`` (from ``HOUDINI_VERSION``) and
    ``houdini_python`` (``python3.13``, from ``python``'s folder name)."""
    context = {'houdini_os': houdini_os(), 'houdini_version': env.get('HOUDINI_VERSION', '')}
    if python is not None:
        digits = re.search(r'python3\.?(\d+)', str(python))
        if digits:
            context['houdini_python'] = f'python3.{digits.group(1)}'
    return context


def _condition_compare(op, left: str, right: str) -> bool:
    """One comparison of a condition. Dotted numbers compare as versions at
    the shorter one's precision (``22.0.508 >= 22.0``, ``22.0.508 == 22.0``),
    as ``satisfies`` does; anything else as text."""
    import ast
    a, b = parse_version(left), parse_version(right)
    if a and b and re.fullmatch(r'[\d.]+', left) and re.fullmatch(r'[\d.]+', right):
        size = min(len(a), len(b))
        left, right = a[:size], b[:size]
    return {
        ast.Eq: lambda: left == right, ast.NotEq: lambda: left != right,
        ast.Lt: lambda: left < right, ast.LtE: lambda: left <= right,
        ast.Gt: lambda: left > right, ast.GtE: lambda: left >= right,
    }[type(op)]()


def condition_holds(condition: str, context: dict) -> bool:
    """Whether a Houdini package condition (``"houdini_os == 'windows'"``,
    ``"houdini_version >= '22.0' and houdini_python == 'python3.11'"``)
    holds. Read, never run: only names from ``context``, quoted text,
    numbers, comparisons, ``and`` / ``or`` / ``not`` and brackets. Anything
    else, or a name ``context`` lacks, does not hold."""
    import ast

    def value(node) -> str:
        if isinstance(node, ast.Name) and node.id in context:
            return str(context[node.id])
        if isinstance(node, ast.Constant) and isinstance(node.value, (str, int, float)):
            return str(node.value)
        raise ValueError(node)

    def holds(node) -> bool:
        if isinstance(node, ast.BoolOp):
            results = (holds(v) for v in node.values)
            return all(results) if isinstance(node.op, ast.And) else any(results)
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.Not):
            return not holds(node.operand)
        if isinstance(node, ast.Compare):
            left = value(node.left)
            for op, comparator in zip(node.ops, node.comparators):
                right = value(comparator)
                if not _condition_compare(op, left, right):
                    return False
                left = right
            return True
        raise ValueError(node)

    try:
        return holds(ast.parse(condition, mode='eval').body)
    except (SyntaxError, ValueError, KeyError, TypeError):
        return False


def conditional_values(value, context: dict) -> list[str]:
    """A package value as the strings Houdini keeps: a plain string, or a
    list whose items are strings or ``{"<condition>": value}`` maps, each
    kept only where its condition holds (the form hpm writes per OS)."""
    items = value if isinstance(value, list) else [value]
    kept: list[str] = []
    for item in items:
        if isinstance(item, dict):
            for condition, inner in item.items():
                if condition_holds(condition, context):
                    kept += conditional_values(inner, context)
        elif item is not None:
            kept.append(str(item))
    return kept


def apply_package(data: dict, env: dict, context: dict | None = None) -> set[str]:
    """Apply one Houdini package file's ``env`` entries to ``env``, in order.

    ``{"VAR": "value"}`` sets; ``{"VAR": {"method": "prepend"|"append"|"set",
    "value": str | [str, ...]}}`` does what it says, path-joined. A value
    item may be ``{"<condition>": value}`` (``houdini_os == 'windows'``),
    kept only where the condition holds for ``context``
    (:func:`conditions_context`); a variable none of whose items hold is
    left alone. Returns the names it set.
    """
    if context is None:
        context = conditions_context(env)
    names: set[str] = set()
    entries = data.get('env') or []
    if isinstance(entries, dict):
        entries = [entries]
    for entry in entries:
        for name, spec in entry.items():
            if isinstance(spec, dict) and ('value' in spec or 'method' in spec):
                method = spec.get('method', 'set')
                value = spec.get('value', '')
            else:
                method, value = 'set', spec
            values = conditional_values(value, context)
            if not values and (value not in ('', [], None) or method in ('prepend', 'append')):
                # Every item was for another OS or Houdini, or there is
                # nothing to add: an empty entry would put a blank path in
                # the search list.
                continue
            text = os.pathsep.join(expand(v, env) for v in values)
            existing = env.get(name)
            if method == 'prepend' and existing:
                env[name] = text + os.pathsep + existing
            elif method == 'append' and existing:
                env[name] = existing + os.pathsep + text
            else:
                env[name] = text
            names.add(name)
    return names


def blank_unresolved(env: dict, names: set[str]) -> None:
    """Expand what is still unresolved in ``names`` to empty, as Houdini does.

    A package may name a variable nothing sets: TumblePipe wires
    ``TH_USER = $TT_USER_NAME``, and the Desktop does not pass
    ``TT_USER_NAME`` to scripts. Houdini expands that to "", which
    ``get_user_name`` reads as unattributed; left as written, every farm
    job was submitted by the user ``$TT_USER_NAME``. Only package-set
    names: the inherited environment is not Houdini's to expand (Windows'
    own ``PROMPT=$P$G``).
    """
    for name in names:
        value = env.get(name)
        if value and '$' in value:
            env[name] = _VAR.sub('', value)


def resolve_references(env: dict, passes: int = 8) -> None:
    """Expand ``$VAR`` references left in values once every package is in.

    Houdini resolves package variables after loading all of them, so a
    package may name a variable a later file sets: TumblePipe's
    ``TH_CONFIG_PATH = $TH_PROJECT_PATH/_config`` comes before the project's
    overrides file supplies ``TH_PROJECT_PATH``. Repeats until nothing
    changes (a chain), bounded so a self-reference cannot loop.
    """
    for _ in range(passes):
        changed = False
        for name, value in list(env.items()):
            if '$' not in value:
                continue
            expanded = expand(value, env)
            if expanded != value:
                env[name] = expanded
                changed = True
        if not changed:
            return


def replay_packages(package_dir: Path, env: dict, context: dict | None = None) -> list[str]:
    """Apply every ``*.json`` in ``package_dir``, name order (``~`` sorts last,
    which is where hpm puts the project's own overrides), then resolve the
    references between them and blank what nothing set. Returns the file
    names applied."""
    applied = []
    names: set[str] = set()
    for path in sorted(package_dir.glob('*.json')):
        try:
            data = json.loads(path.read_text(encoding='utf-8'))
        except (OSError, ValueError):
            continue
        names |= apply_package(data, env, context)
        applied.append(path.name)
    resolve_references(env)
    blank_unresolved(env, names)
    return applied


# ── main ──────────────────────────────────────────────────

def build_env(base: dict, package_dir: Path, hfs: Path, version: tuple[int, ...],
              python: Path | None = None) -> dict:
    env = dict(base)
    env['HFS'] = str(hfs)
    env['HOUDINI_MAJOR_RELEASE'] = str(version[0]) if version else ''
    env['HOUDINI_MINOR_RELEASE'] = str(version[1]) if len(version) > 1 else ''
    env['HOUDINI_VERSION'] = '.'.join(str(v) for v in version)
    env['TH_HOUDINI_VERSION'] = env['HOUDINI_VERSION']
    # What Houdini derives from the TumbleTrove account; the Desktop passes
    # TT_USER_NAME to Houdini but not (yet) to scripts.
    if env.get('TT_USER_NAME'):
        env.setdefault('TH_USER', env['TT_USER_NAME'])
    replay_packages(package_dir, env, conditions_context(env, python))
    env['PATH'] = str(hfs / 'bin') + os.pathsep + env.get('PATH', '')
    # macOS: plugins built against Houdini (the tumbleResolver USD plugin)
    # link @rpath/Houdini.framework, which Houdini's own executable finds
    # and its bare Python does not: every Farm Submit from the Render
    # Manager failed "Failed to load plugin 'tumbleResolver'" (Martin,
    # 2026-11-11). dyld then looks in the app's Frameworks folder.
    frameworks = macos_frameworks(hfs)
    if frameworks is not None:
        existing = env.get('DYLD_FALLBACK_FRAMEWORK_PATH')
        env['DYLD_FALLBACK_FRAMEWORK_PATH'] = (
            str(frameworks) + (os.pathsep + existing if existing else '')
        )
    env['PYTHONUTF8'] = '1'
    return env


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog='farm_launcher')
    parser.add_argument('--context', choices=('shots', 'assets'), default='shots')
    parser.add_argument('--app', choices=tuple(APPS), default='farm',
                        help='which window to open (default: the Farm Submit grid)')
    parser.add_argument('--dry-run', action='store_true',
                        help='print what would run, without starting it')
    parser.add_argument('--run', metavar='SCRIPT',
                        help='run SCRIPT in the prepared Houdini Python instead '
                             'of the Farm Submit window (verify harnesses, debugging)')
    args = parser.parse_args(argv)

    package_dir = os.environ.get('HOUDINI_PACKAGE_DIR')
    if not package_dir or not Path(package_dir).is_dir():
        print('HOUDINI_PACKAGE_DIR is not set to the project\'s package folder. '
              'Run this from the TumbleTrove Desktop Scripts panel.', file=sys.stderr)
        return 2
    project_dir = Path(os.environ.get('TT_PROJECT_DIR') or Path(package_dir).parents[1])

    requirements = [
        read_compat(project_dir / 'hpm.toml'),
        read_compat(PACKAGE_ROOT / 'hpm.toml'),
    ]
    version, hfs = choose_houdini(requirements, os.environ)
    python = houdini_python(hfs)
    env = build_env(os.environ, Path(package_dir), hfs, version, python)
    pythonpath = [p for p in env.get('PYTHONPATH', '').split(os.pathsep) if p]
    env['PYTHONPATH'] = os.pathsep.join(
        [str(PACKAGE_ROOT / 'python')] + forced_site_packages(python) + pythonpath
    )
    if args.run:
        command = [str(python), str(Path(args.run).resolve())]
    elif args.app == 'farm':
        command = [str(python), '-m', 'tumblepipe.farm_app', '--context', args.context]
    elif (native := native_app(args.app, env)) is not None:
        # The executable opens its window with no arguments, on
        # TH_PROJECT_PATH from the replayed packages.
        command = [str(native)]
    else:
        command = [str(python), '-m', *APPS[args.app]]

    print(f'Houdini {".".join(map(str, version))} at {hfs}')
    print(f'Project: {env.get("TH_PROJECT_PATH", "<unset>")}')
    print('Running: ' + ' '.join(command))
    if args.dry_run:
        return 0
    # A neutral working directory: `-m` puts it first on sys.path.
    return subprocess.call(command, env=env, cwd=str(project_dir))


if __name__ == '__main__':
    sys.exit(main())
