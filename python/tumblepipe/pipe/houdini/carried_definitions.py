"""Saved scenes carry the ``th::`` nodes an artist's work sits in.

A model lives inside an editable part of a ``th::`` node (``EditableNodes``).
A Houdini without TumblePipe does not know that part: it dropped what was in
it on load, without a word, and the next save lost it (audit BV, 2026-12-24).
With the node's definition in the file, that Houdini still knows the node.

* **After every save** a copy of each such definition in use is put in the
  file just written, where Houdini keeps the definitions a scene brings along
  (the ``.defotl`` section). Definitions already there are someone's own and
  stay. The copy has a section of its own (:data:`MARK`) and is dated 1970,
  so it never looks newer than an installed one.
* **After every load** the marked copies are taken out of the open scene
  again where the node is installed: a session with TumblePipe only ever uses
  the installed nodes.

The file is edited, not the session, because Houdini's own ways do not do
(22.0.466): "Save Operator Definitions to Hip File" puts every recipe Houdini
ships in every scene, 25 MB a save, and a copy made the current definition
brings up a window on every save that no script can turn off.

Upkeep: a failure is logged and never stops a save or a load.
"""

import logging
import os
import shutil
import tempfile
from pathlib import Path

from tumblepipe.util.io import replace_file

log = logging.getLogger(__name__)

EMBEDDED = "Embedded"
MARK = "TumblePipeCarried"

# A hip is a cpio archive in the portable ASCII form: a 76 byte header of
# octal fields, the name with a closing NUL, then the data, no padding.
_MAGIC = b"070707"
_HEADER = 76
_SECTION = ".defotl"
#: Houdini reads the sections in order, so the definitions stand before these
#: (and so before every node), as it writes them itself.
_BEFORE = (".OPlibraries", ".OPpreferences", ".OPfallbacks", ".OPdummydefs")


# --- the file --------------------------------------------------------------

def _find_section(handle) -> tuple[int, int, int] | None:
    """Where the definitions are, or go, in an open hip: ``(start, data,
    end)``, all three the same when it has none; None when it is no hip we
    can read."""
    position = 0
    while True:
        handle.seek(position)
        header = handle.read(_HEADER)
        if len(header) < _HEADER or not header.startswith(_MAGIC):
            return None
        name_size, size = int(header[59:65], 8), int(header[65:76], 8)
        name = handle.read(name_size).rstrip(b"\0").decode("latin-1")
        data = position + _HEADER + name_size
        if name == _SECTION:
            return position, data, data + size
        if name in _BEFORE:
            return position, position, position
        if not name.startswith("."):  # a node, or the trailer
            return None
        position = data + size


def _section(library: bytes) -> bytes:
    name = _SECTION.encode() + b"\0"
    fields = (0, 0, 0o100666, 0, 0, 1, 0)  # dev ino mode uid gid nlink rdev
    header = (_MAGIC + b"".join(b"%06o" % field for field in fields)
              + b"%011o%06o%011o" % (0, len(name), len(library)))
    return header + name + library


def put_definitions(path: Path, library_with) -> bool:
    """Set the definitions the hip at *path* brings along to
    ``library_with(present)``: the bytes of an asset library, given those of
    the one in the file (empty when it has none). None leaves the file alone.

    Written beside it and renamed over it, so a failure leaves the file as
    Houdini saved it. Returns whether the file was changed."""
    path = Path(path)
    with open(path, "rb") as source:
        found = _find_section(source)
        if found is None:
            return False
        start, data, end = found
        source.seek(data)
        library = library_with(source.read(end - data))
        if library is None:
            return False
        fd, temporary = tempfile.mkstemp(prefix=f".{path.name}.", suffix=".tmp", dir=path.parent)
        try:
            with os.fdopen(fd, "wb") as target:
                source.seek(0)
                target.write(source.read(start))
                target.write(_section(library))
                source.seek(end)
                shutil.copyfileobj(source, target, 8 * 1024 * 1024)
            source.close()  # Windows renames over no open file
            # Its time too: the file is as Houdini saved it, not edited since.
            shutil.copystat(path, temporary)
            replace_file(temporary, str(path))
        except BaseException:
            Path(temporary).unlink(missing_ok=True)
            raise
    return True


# --- the definitions -------------------------------------------------------

def _key(definition) -> tuple[str, str]:
    return definition.nodeTypeCategory().name(), definition.nodeTypeName()


def _in_use() -> list:
    """The installed ``th::`` definitions with an editable part that a node
    in the scene uses."""
    import hou

    found = []
    for category in hou.nodeTypeCategories().values():
        for name, node_type in category.nodeTypes().items():
            if not name.startswith("th::"):
                continue
            definition = node_type.definition()
            if (definition is not None
                    and definition.libraryFilePath() != EMBEDDED
                    and "EditableNodes" in definition.sections()
                    and node_type.instances()):
                found.append(definition)
    return found


def _library(definitions, present: bytes) -> bytes | None:
    """An asset library with *present*'s definitions and a marked copy of
    each of *definitions* it does not have; None when it has them all."""
    import hou

    with tempfile.TemporaryDirectory(prefix="th-carried-", ignore_cleanup_errors=True) as folder:
        path = (Path(folder) / "carried.hda").as_posix()
        there = set()
        if present:
            Path(path).write_bytes(present)
            there = {_key(d) for d in hou.hda.definitionsInFile(path)}
        missing = [d for d in definitions if _key(d) not in there]
        if not missing:
            return None
        for definition in missing:
            definition.copyToHDAFile(path)
        for copy in hou.hda.definitionsInFile(path):
            if _key(copy) not in there:
                copy.addSection(MARK, "1")
                copy.setModificationTime(0)
        return Path(path).read_bytes()


def carry(path: str) -> bool:
    """Put the definitions the open scene needs in its file at *path*."""
    definitions = _in_use()
    if not definitions:
        return False
    return put_definitions(Path(path), lambda present: _library(definitions, present))


def drop() -> int:
    """Take the carried copies of installed nodes out of the open scene."""
    import hou

    if EMBEDDED not in hou.hda.loadedFiles():
        return 0
    count = 0
    for copy in list(hou.hda.definitionsInFile(EMBEDDED)):
        if MARK not in copy.sections():
            continue
        installed = [d for d in copy.nodeType().allInstalledDefinitions()
                     if d.libraryFilePath() != EMBEDDED]
        if not installed:
            continue
        if copy.isCurrent():
            installed[0].setIsPreferred(True)
        copy.destroy()
        count += 1
    return count


# --- the hip file callback -------------------------------------------------

def on_hip_file_event(event_type) -> None:
    import hou

    kinds = hou.hipFileEventType
    try:
        if event_type == kinds.AfterSave:
            carry(hou.hipFile.path())
        elif event_type in (kinds.AfterLoad, kinds.AfterMerge):
            drop()
    except Exception:
        log.exception("Carrying node definitions in the scene (%s) failed", event_type)


def register() -> None:
    """Install the callback. Safe to call more than once."""
    import hou

    for callback in hou.hipFile.eventCallbacks():
        if (getattr(callback, "__module__", None) == __name__
                and getattr(callback, "__name__", None) == "on_hip_file_event"):
            hou.hipFile.removeEventCallback(callback)
    hou.hipFile.addEventCallback(on_hip_file_event)
