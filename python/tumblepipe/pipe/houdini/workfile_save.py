"""Save the loaded scene as the next workfile version.

The Houdini half of the workfile commit: ``pipe.paths`` allocates the
version, ``pipe.context`` writes its lineage, and this saves the hip in
between. Kept out of ``pipe.context`` so the core stays importable, and
testable, without a Houdini session.
"""

import logging
from dataclasses import dataclass
from pathlib import Path

import hou

from tumblepipe.pipe.context import (
    save_context,
    save_entity_context,
    workfile_context,
)
from tumblepipe.pipe.paths import (
    Context,
    newer_saved_version,
    release_reserved_version,
    reserve_next_hip_file_path,
)
from tumblepipe.pipe.paths.workspace import is_reservation_stub
from tumblepipe.pipe.houdini import context_options
from tumblepipe.util.io import load_json_if_exists
from tumblepipe.util.uri import Uri

logger = logging.getLogger(__name__)


def save_hip_file(next_path: Path, context: Context | None = None) -> Path:
    """``hou.hipFile.save`` into ``next_path`` and return where the hip landed.

    ``context`` is the workfile being saved (``workfile_context``): its
    entity, department and version are set as context options first
    (:mod:`context_options`), so the hip carries ``@asset``, ``@shot`` and
    the rest for whoever opens it, a farm job included.

    Houdini does not honour a requested extension the session's license is not
    allowed to write: an Education or Apprentice session asked to save
    ``foo.hip`` silently writes ``foo.hipnc`` instead. Every workfile commit
    must therefore record the extension from the file Houdini *reports having
    saved*, not from the path it was asked for — a sidecar built from the
    request points ``get_hip_file_path`` at a ``.hip`` that never existed, and
    the version can never be reopened from the browser (Rates, TumblePipe
    1.44.2 on Houdini Education).

    The predicted path (``session_nc_type``) is still worth getting right —
    it names the file the artist sees — but this is the safety net for the
    license categories the prediction does not know about. A rewrite is
    logged at warning level so the mismatch is visible, not silently absorbed.

    Raises RuntimeError when Houdini reports a file other than the one asked
    for (beyond its extension): the version would be recorded against a file
    that is not where the scene went.
    """
    next_path = Path(next_path)
    context_options.apply(context)
    hou.hipFile.save(next_path.as_posix())
    saved = Path(hou.hipFile.path())
    if saved.stem != next_path.stem:
        raise RuntimeError(
            f"asked Houdini to save {next_path}, but it reports the scene "
            f"as {saved}"
        )
    if saved.suffix != next_path.suffix:
        logger.warning(
            f"Houdini saved {next_path.name} as {saved.name} (license-driven "
            f"extension rewrite); recording the extension actually on disk"
        )
        return next_path.with_suffix(saved.suffix)
    return next_path


def commit_next_workfile(
    entity_uri: Uri,
    department_name: str,
    prev_context: Context = None,
    nc_type: str = None,
    note: str = "",
) -> Path:
    """Reserve, save the loaded hip into, and record the next workfile version.

    The single implementation every workfile-save path shares, so version
    allocation and the three-step commit are done one correct way:

    1. atomically reserve the next version (:func:`reserve_next_hip_file_path`),
       so two concurrent saves never pick the same number;
    2. ``hou.hipFile.save`` the loaded scene into it (:func:`save_hip_file`,
       so the recorded extension is the one Houdini actually wrote);
    3. write the ``_context`` lineage entry, then the ``context.json`` pointer
       **last** — so a crash always leaves the pointer at or below a
       fully-committed version, never ahead of a missing one.

    Rollback is deliberately narrow: if the *hip save* fails the reservation is
    released (the number is reusable). If the hip saved but the bookkeeping
    afterward fails, the file is **kept** — the artist's work is real — and the
    reader reconciliation plus ``verify_context_chain`` recover the pointer and
    chain rather than discarding a genuine save.

    ``prev_context`` records provenance; pass the loaded scene's context on an
    incremental save, or None (a fresh create / farm publish) to let
    :func:`save_context` derive the predecessor from disk.

    ``note`` is the artist's free-text "what changed" for this version, shown
    in the asset browser's Note column. Collect it *before* calling this — the
    version is reserved on the first line, so prompting from in here would hold
    a reservation open for as long as a dialog sits on screen, and a cancel
    would have to unwind a commit already in flight. Returns the saved path.
    """
    next_path = reserve_next_hip_file_path(entity_uri, department_name, nc_type=nc_type)
    try:
        next_path = save_hip_file(
            next_path, workfile_context(entity_uri, department_name, next_path),
        )
    except BaseException:
        release_reserved_version(next_path)
        raise

    workspace = next_path.parent
    _write_pending_entries(workspace)

    next_context = workfile_context(entity_uri, department_name, next_path)
    pending = _PendingEntry(
        hip_path=next_path,
        prev_context=prev_context,
        next_context=next_context,
        houdini_version=hou.applicationVersionString(),
        note=note,
    )
    try:
        pending.write()
    except OSError as exc:
        # The pointer stays where it was: it is written last so it never
        # names a version whose entry is missing.
        _pending_entries[(workspace, next_context.version_name)] = pending
        raise WorkfileHistoryError(next_path, exc, entry_pending=True) from exc
    try:
        save_entity_context(workspace, next_context)
    except OSError as exc:
        raise WorkfileHistoryError(next_path, exc, entry_pending=False) from exc
    return next_path


def newer_than_open(context: Context | None) -> str | None:
    """The version saved after the one this session has open (*context*),
    or ``None``: the open version is the latest, there is no context, or
    the workspace could not be read (logged; a slow share must not stop a
    save)."""
    if context is None:
        return None
    try:
        return newer_saved_version(
            context.entity_uri, context.department_name, context.version_name,
        )
    except Exception:  # noqa: BLE001  the check must never stop a save
        logger.warning("Could not look for a newer workfile version", exc_info=True)
        return None


class NewerVersionSaved(RuntimeError):
    """A newer version of the open workfile was saved after this session
    opened it, so a save here would put the older scene on top of it."""

    def __init__(self, context: Context, latest: str):
        self.open_version = context.version_name
        self.latest = latest
        super().__init__(
            f"{latest} was saved after {self.open_version}, the version "
            f"open in this Houdini (perhaps from another Houdini). Autosave "
            f"waits, so this scene does not become newer than {latest}. "
            f"Save to keep this scene as the newest version, or open {latest}."
        )


def confirm_save_over_newer(context: Context | None) -> bool:
    """Ask before a save that would put this session's scene on top of a
    newer version (:func:`newer_than_open`). True: go ahead and save.

    Saving is still offered: an artist who opened an older version on
    purpose, to go back to it, wants exactly that.
    """
    latest = newer_than_open(context)
    if latest is None:
        return True
    return _confirm(
        "Save as the newest version",
        f"{latest} was saved after {context.version_name}, the version you "
        f"have open (perhaps from another Houdini). Saving makes this scene "
        f"the newest version, so opening the {context.department_name} "
        f"workfile then loads it instead of {latest}. {latest} stays as it is.",
        "Save as Newest",
    )


def _confirm(title: str, consequence: str, verb: str) -> bool:
    """Ask with the UI kit's ``confirm``: ``Cancel`` · *verb*, Cancel the
    default (the kit makes Cancel the default for a risky verb, which it
    outlines). True when the artist chose *verb*. A seam the tests replace."""
    from tumbletrove.common import kit
    return kit.confirm(title, consequence, verb, destructive=True)


@dataclass(frozen=True)
class _PendingEntry:
    """What ``save_context`` was given for a saved hip, kept so the entry can
    be written again with the artist's real note and lineage."""

    hip_path: Path
    prev_context: Context | None
    next_context: Context
    houdini_version: str
    note: str

    def write(self) -> None:
        save_context(
            self.hip_path.parent, self.prev_context, self.next_context,
            houdini_version=self.houdini_version,
            file_extension=self.hip_path.suffix.lstrip("."),
            note=self.note,
        )


#: (workspace, version) -> the ``_context`` entry this session saved a hip
#: for but could not write (issue #21). The session's next save in that
#: workspace writes it; a session that ends first leaves it to
#: ``verify_context_chain --repair``, which synthesizes one without the note.
_pending_entries: dict[tuple[Path, str], _PendingEntry] = {}


def _write_pending_entries(workspace: Path) -> None:
    """Write the entries a failed save in ``workspace`` left pending.

    Only over a reservation claim or nothing: an entry already there (a
    repair ran meanwhile) is a valid one and is kept. One still locked stays
    pending for the save after; it never fails this save.
    """
    for key in [key for key in _pending_entries if key[0] == workspace]:
        pending = _pending_entries[key]
        entry_path = workspace / "_context" / f"{key[1]}.json"
        try:
            entry = load_json_if_exists(entry_path)
            missing = not isinstance(entry, dict) or is_reservation_stub(entry)
            if missing and pending.hip_path.exists():
                pending.write()
                logger.info(f"wrote the pending history entry of {key[1]}")
        except (OSError, ValueError) as exc:
            logger.warning(
                f"the history entry of {key[1]} still could not be written "
                f"({exc}); trying again at the next save"
            )
            continue
        del _pending_entries[key]


class WorkfileHistoryError(RuntimeError):
    """The hip saved, but its version history (the ``_context`` entry or the
    ``context.json`` pointer) could not be written.

    The raw OSError names the temp file ``store_json`` renames into place
    (``_context\\tmpXXXX.json``), which tells the artist nothing; a reader
    on Windows or SMB holding the entry past ``REPLACE_TIMEOUT`` raised it
    as a bare WinError 32 (issue #21). This names the version that saved,
    says the work is safe, and what happens next.

    ``entry_pending``: the ``_context`` entry failed and is kept for the
    session's next save; otherwise only the pointer failed, which that save
    moves past anyway.
    """

    def __init__(self, hip_path: Path, cause: OSError, entry_pending: bool):
        self.hip_path = Path(hip_path)
        self.cause = cause
        self.entry_pending = entry_pending
        version = self.hip_path.stem.rsplit("_", 1)[-1]
        if isinstance(cause, PermissionError):
            why = (
                "another program has the workspace's history open "
                f"({cause.strerror or cause})"
            )
        else:
            why = f"{type(cause).__name__}: {cause.strerror or cause}"
        if entry_pending:
            then = (
                "Its history entry is written at your next save in this "
                "Houdini session. If you close Houdini before saving again, "
                f'run scripts/verify_context_chain.py "{self.hip_path.parent}" '
                "--repair, or ask your pipeline TD."
            )
        else:
            then = (
                "Until your next save the browser may show the version "
                f"before {version} as the latest."
            )
        super().__init__(
            f"{version} was saved to {self.hip_path.name}, but its version "
            f"history could not be written: {why}. Your work is in that "
            f"file. {then}"
        )
