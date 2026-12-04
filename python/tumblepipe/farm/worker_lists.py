"""Which workers may take each step's jobs, chosen at Farm Submit (#144).

Remy, 2026-12-02 (tumblepipe__rfe): "We need options to exclude certain
workers from certain jobs". The Farm Manager edits the worker list of jobs
already on the farm (``farm.manager.workers``); this is the list a job is
*submitted* with, set per step in Farm Submit's Workers... setting.

A step is what the artist submits (:data:`STEPS`): Publish, Render, Denoise,
Comp, Playblast and Movies and posts, each a set of the farm's job kinds
(the ``farm_job('<kind>', ...)`` of ``farm/jobs``). A step's list is a
:class:`~tumblepipe.farm.manager.workers.WorkerList`: a *deny list* (every
worker but the listed ones; one added to the farm later may take the job)
or an *allow list* (only the listed ones).

How it travels. The submission puts the lists in the environment
(:func:`using`, under :data:`ENV`, :func:`encode`d) while it builds its jobs, and
``farm.deadline.farm_job`` gives every job it builds both its step's list,
as the job info's ``Whitelist`` or ``Blacklist`` (Deadline applies it from
the moment the job exists), and the lists themselves, in the job's env file.
Deadline hands a job's env file to its task, so a farm job that submits
more (the stage job its renders, a render its denoise and comp, the collapse
job its preview, an export its render) builds them with the same lists:
nothing is edited afterwards. The local farm ignores them: this machine
runs every job itself.

Pure and import-light: farm workers import it.
"""

from __future__ import annotations

import contextlib
import os
from dataclasses import dataclass
from typing import Iterator, Mapping, MutableMapping

from tumblepipe.farm.manager.workers import WorkerList, split_names

#: The environment variable the lists travel in (:func:`encode`).
ENV = 'TH_FARM_WORKER_LISTS'


@dataclass(frozen=True)
class Step:
    key: str
    label: str
    kinds: tuple[str, ...]  # the farm job kinds (``farm/jobs``) of the step
    tip: str


STEPS = (
    Step('publish', 'Publish', ('publish', 'export', 'build'),
         "Exporting the workfile's departments, and building the staged USD after"),
    Step('render', 'Render', ('stage', 'collapse', 'render', 'slapcomp', 'sync'),
         'The render: building its stages, husk, the slap comp and Copy to edit'),
    Step('denoise', 'Denoise', ('denoise',), "Denoising the render's frames"),
    Step('comp', 'Comp', ('composite',), 'The comp of the rendered frames'),
    Step('playblast', 'Playblast', ('playblast',), 'The playblast'),
    Step('movie', 'Movies and posts', ('mp4', 'notify', 'edit_render'),
         'The review movies, the Discord posts and Render Edit'),
)
STEP_KEYS = tuple(step.key for step in STEPS)
_BY_KIND = {kind: step.key for step in STEPS for kind in step.kinds}
_BY_KEY = {step.key: step for step in STEPS}

#: Why the setting is greyed for This machine.
LOCAL_TIP = 'This machine runs every job itself: worker lists are for the render farm.'
#: Why it is greyed without a Deadline Client.
NO_CLIENT_TIP = "No Deadline Client on this machine, so the farm's workers cannot be read."

Lists = dict  # {step key: WorkerList}, each with at least one worker

#: What a worker name in a list cannot hold (:func:`_names`).
UNUSABLE = ',=;:\r\n'


def step_of(kind: str) -> str | None:
    """The step a farm job kind belongs to; None for a kind no step names."""
    return _BY_KIND.get(kind)


def _names(value) -> tuple[str, ...]:
    """Worker names that a Deadline list can carry: no comma (the list's
    separator), ``=`` or line break (a job info line), ``;`` or ``:``
    (:func:`encode`'s), each once."""
    if not isinstance(value, (list, tuple)):
        return ()
    usable = [
        name for name in value
        if isinstance(name, str) and not any(c in name for c in UNUSABLE)
    ]
    return split_names(usable)


def normalize(value) -> Lists:
    """The lists of ``value`` (:func:`to_json`'s shape, from a prefs file, a
    submission or the environment) that a job can be submitted with: known
    steps, a bool ``allow`` and usable names. A step with no names has no
    list. Never raises: anything else is dropped."""
    if not isinstance(value, Mapping):
        return {}
    lists = {}
    for key in STEP_KEYS:
        entry = value.get(key)
        if not isinstance(entry, Mapping):
            continue
        names = _names(entry.get('workers'))
        allow = entry.get('allow')
        if names and isinstance(allow, bool):
            lists[key] = WorkerList(names, allow)
    return lists


def to_json(lists: Mapping[str, WorkerList]) -> dict:
    """``lists`` as plain JSON, in :data:`STEPS` order."""
    return {
        key: {'allow': bool(lists[key].allow), 'workers': list(lists[key].workers)}
        for key in STEP_KEYS if key in lists and lists[key].workers
    }


def encode(lists: Mapping[str, WorkerList]) -> str:
    """``lists`` as one env file value: ``render:deny:a,b;comp:allow:c``.
    Plain text, no quotes, so any ``KEY=VALUE`` reader keeps it whole."""
    return ';'.join(
        f"{key}:{'allow' if entry['allow'] else 'deny'}:{','.join(entry['workers'])}"
        for key, entry in to_json(lists).items()
    )


def decode(text: str) -> Lists:
    """The lists :func:`encode` wrote. A value it did not write raises: a
    job must not quietly run on every worker because its lists were garbled."""
    lists: Lists = {}
    for part in text.strip().split(';') if text.strip() else ():
        key, kind, names = (part.split(':', 2) + ['', ''])[:3]
        key = key.strip()
        workers = _names(names.split(','))
        if key not in _BY_KEY or key in lists or kind.strip() not in ('allow', 'deny') or not workers:
            raise ValueError(f'{ENV} is not the worker lists a submission writes: {text!r}')
        lists[key] = WorkerList(workers, kind.strip() == 'allow')
    return lists


def current(environ: Mapping[str, str] | None = None) -> Lists:
    """The lists this process submits with: those of the submission under
    way (:func:`using`), or on the farm, those of the job running."""
    environ = os.environ if environ is None else environ
    text = environ.get(ENV, '')
    return decode(text) if text.strip() else {}


@contextlib.contextmanager
def using(lists: Mapping[str, WorkerList], environ: MutableMapping[str, str] | None = None) -> Iterator[None]:
    """Submit with ``lists`` (none: no list) inside the block; the
    environment is as it was after."""
    environ = os.environ if environ is None else environ
    before = environ.get(ENV)
    if lists:
        environ[ENV] = encode(lists)
    else:
        environ.pop(ENV, None)
    try:
        yield
    finally:
        if before is None:
            environ.pop(ENV, None)
        else:
            environ[ENV] = before


def job_list(lists: Mapping[str, WorkerList], kind: str) -> WorkerList | None:
    """The list a ``kind`` job is submitted with; None when its step has none."""
    step = step_of(kind)
    return lists.get(step) if step is not None else None


def job_info(listed: WorkerList | None) -> dict[str, str]:
    """The job info keys of a job's list: ``Whitelist`` for an allow list,
    ``Blacklist`` for a deny list, nothing without one."""
    if listed is None or not listed.workers:
        return {}
    return {('Whitelist' if listed.allow else 'Blacklist'): ','.join(listed.workers)}


def for_backend(lists: Mapping[str, WorkerList], backend: str) -> Lists:
    """The lists a submission to ``backend`` carries: none on this machine."""
    from tumblepipe.farm.backend import LOCAL, normalize as backend_normalize
    return {} if backend_normalize(backend) == LOCAL else dict(lists)


def attach(configs: list[dict], lists: Mapping[str, WorkerList], backend: str) -> list[dict]:
    """Farm Submit's row ``configs`` with the lists in each row's settings
    (``worker_lists``, read by ``batch_submit``); none for this machine.
    The configs given are not changed."""
    carried = to_json(for_backend(lists, backend))
    out = []
    for config in configs:
        settings = {k: v for k, v in config.get('settings', {}).items() if k != 'worker_lists'}
        if carried:
            settings['worker_lists'] = carried
        out.append({**config, 'settings': settings})
    return out


def describe(listed: WorkerList) -> str:
    """One list, for a reader: ``not on a, b`` or ``only on a``."""
    return ('only on ' if listed.allow else 'not on ') + ', '.join(listed.workers)


def summary(lists: Mapping[str, WorkerList]) -> str:
    """The lists for the review and the button's tip, one step a line."""
    if not lists:
        return 'Every worker may take every step'
    return '\n'.join(
        f'{_BY_KEY[key].label}: {describe(lists[key])}' for key in STEP_KEYS if key in lists
    )


def button_text(lists: Mapping[str, WorkerList]) -> str:
    """The Workers... button: which steps have a list."""
    if not lists:
        return 'Workers: all'
    return 'Workers: ' + ', '.join(_BY_KEY[key].label for key in STEP_KEYS if key in lists)


def where_text(lists: Mapping[str, WorkerList]) -> str:
    """What the review's "where" line adds; '' without lists."""
    if not lists:
        return ''
    return ', with worker lists for ' + ', '.join(
        _BY_KEY[key].label for key in STEP_KEYS if key in lists
    )


def setting_state(backend: str, problem: str | None, lists: Mapping[str, WorkerList]) -> tuple[bool, str]:
    """Whether Farm Submit's Workers... can be used, and its tip: greyed,
    with why, for this machine and without a Deadline Client (``problem``,
    ``farm.backend.setup_problem``)."""
    from tumblepipe.farm.backend import LOCAL, normalize as backend_normalize
    if backend_normalize(backend) == LOCAL:
        return False, LOCAL_TIP
    if problem:
        return False, f'{NO_CLIENT_TIP}\n{problem}'
    return True, (
        "Which of the farm's workers may take each step's jobs, from the moment "
        'they are submitted; the jobs those jobs submit (the renders after a stage, '
        'say) follow the same lists.\n' + summary(lists)
    )


def from_ticks(ticked: Mapping[str, bool], allow: bool) -> WorkerList | None:
    """A step's list from the dialog's ticks (``{worker: may take it}``):
    the unticked workers as a deny list, or the ticked ones as an allow
    list. None when every worker may take it under a deny list."""
    names = tuple(name for name, on in ticked.items() if bool(on) == allow)
    if not names and not allow:
        return None
    return WorkerList(_names(list(names)), allow)


def dialog_names(farm_names, lists: Mapping[str, WorkerList]) -> list[str]:
    """The workers the dialog lists: the farm's, then any a list names that
    the farm no longer has (kept, so a remembered list is never cut short
    by a worker that is only away)."""
    names = list(split_names(list(farm_names)))
    known = {name.casefold() for name in names}
    for key in STEP_KEYS:
        for name in lists[key].workers if key in lists else ():
            if name.casefold() not in known:
                known.add(name.casefold())
                names.append(name)
    return names


def ticks(listed: WorkerList | None, names: list[str]) -> dict[str, bool]:
    """Which of ``names`` may take a step with ``listed``: the dialog's ticks."""
    listed_names = {name.casefold() for name in (listed.workers if listed else ())}
    allow = bool(listed and listed.allow)
    return {name: (name.casefold() in listed_names) == allow for name in names}
