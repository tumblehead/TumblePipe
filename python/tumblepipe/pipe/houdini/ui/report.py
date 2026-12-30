"""Putting a failure in front of the artist, and running on the main thread.

The one path for an *artist-initiated* action that failed — a button, a
menu entry, a node's Execute — to reach the artist: :func:`report_failure`
logs it, names the log file, and shows the error, from whichever thread it
was raised on. :func:`reporting` makes a callback (a menu entry, a button)
its own boundary that does so. :func:`run_in_background` runs an action's
slow part off the main thread and its outcome back on it, under one such
boundary.
"""

from __future__ import annotations

import logging
import time
from typing import Callable, TypeVar

log = logging.getLogger(__name__)

T = TypeVar("T")


def run_on_main_thread(func: Callable, *args, **kwargs) -> None:
    """Schedule ``func(*args, **kwargs)`` on Houdini's main thread.

    Thin wrapper around
    ``tumbletrove.common.gui.gui_dispatch`` that accepts args
    and kwargs explicitly instead of forcing callers to construct a
    closure with default-arg capture (``def _do(p=path): ...``).
    """
    from tumbletrove.common.gui import gui_dispatch
    if args or kwargs:
        gui_dispatch(lambda: func(*args, **kwargs))
    else:
        gui_dispatch(func)


def _inside_loop_callback() -> bool:
    """True when an event-loop callback is still running below this call.

    Houdini runs no other event-loop callback until that one returns, so a
    window it opened with ``exec_()`` would wait for a new one forever.
    """
    import sys
    frame = sys._getframe(1)
    while frame is not None:
        name = frame.f_code.co_filename.replace("\\", "/")
        where = (name.rsplit("/", 1)[-1], frame.f_code.co_name)
        if where in (("hdefereval.py", "_processDeferred"), ("gui.py", "_cb")):
            return True
        frame = frame.f_back
    return False


def _under_nested_qt_loop() -> bool:
    """True while a window opened with ``exec_()`` waits below this call.

    That window runs Qt's event loop, not Houdini's, so no event-loop
    callback runs until it closes: an export window opened from a node's
    button stayed at "Executing..." and exported only once closed (seen in
    Houdini 22.0.508, 2026-12-24). Houdini pumps Qt from a loop of its own,
    so outside such a window Qt's loop level is 0.
    """
    from PySide6.QtCore import QThread
    return QThread.currentThread().loopLevel() > 0


def run_from_houdini_loop(func: Callable[[], object]) -> None:
    """Hand ``func`` from a Qt timer over to Houdini's own event loop.

    A ``QTimer`` can fire in the middle of a cook, where some ``hou`` calls
    never return; Houdini's loop runs ``func`` once it is idle. ``func`` runs
    here and now where that loop cannot: without a graphical Houdini, under
    a window opened with ``exec_()`` (:func:`_under_nested_qt_loop`), or
    inside one of its callbacks (:func:`_inside_loop_callback`).
    """
    try:
        import hdefereval
    except ImportError:  # it refuses to import without a UI
        func()
        return
    if _under_nested_qt_loop() or _inside_loop_callback():
        func()
        return
    hdefereval.executeDeferred(func)


#: How long a scene swap waits for Houdini to return to its own event loop
#: (a viewport pick to unwind, a modal script to finish) before giving up.
SCENE_SWAP_WAIT_SECONDS = 10.0

#: The scene viewer state a HOM selection (``selectSceneGraph``,
#: ``selectGeometry``, a LOP parm's prim-pick arrow ...) waits in.
_PICK_STATE = "scriptselect"


def _nested_python() -> bool:
    """True when Python code is still running *under* this event-loop tick.

    ``hou.ui`` event-loop callbacks also fire from the nested event loops
    Houdini runs while a script waits: a viewport pick
    (``SceneViewer.selectSceneGraph``) pumps events until the artist
    presses Enter or Esc, and a dispatched callback then runs inside it,
    with the waiting script on the stack below. A tick from Houdini's own
    event loop has nothing below the dispatcher's frames.
    """
    import sys
    here = __file__.replace("\\", "/")
    frame = sys._getframe(1)
    while frame is not None:
        name = frame.f_code.co_filename.replace("\\", "/")
        if name != here and not name.endswith("tumbletrove/common/gui.py"):
            return True
        frame = frame.f_back
    return False


def _picking_viewers() -> list:
    """Scene viewers waiting in a HOM selection (a pending viewport pick).

    A pane that cannot say what state it is in (closed under us, or any
    other ``hou.Error``) is not counted: one broken pane must not cost the
    swap, and a script still waiting on it is seen by
    :func:`_nested_python` all the same.
    """
    import hou
    viewers = []
    for pane in hou.ui.paneTabs():
        if isinstance(pane, hou.SceneViewer):
            try:
                if pane.currentState() == _PICK_STATE:
                    viewers.append(pane)
            except hou.Error as exc:
                log.debug("Reading a scene viewer's state: %s", exc)
    return viewers


#: The clock a scene swap's deadline reads (a test stands in its own).
_clock = time.monotonic


def scene_swap(
    action: str, func: Callable[[], object],
    on_skip: Callable[[], object] | None = None,
) -> Callable[[], None]:
    """Wrap a scene swap (``hou.hipFile.load`` / ``clear``) so that, given
    to :func:`run_on_main_thread`, it runs from Houdini's own event loop only.

    A plain main-thread tick can land inside a viewport pick a parm button
    started (the arrow beside a LOP primitive pattern): the pick's
    ``selectSceneGraph`` pumps events while it waits, so a load there tears
    the scene down under a selection, a viewer and a parm dialog that still
    point into it - a crash in Houdini (``DM_UVMenu`` reading a deleted node
    during ``clearNetwork``, crash report cr_b6781a991e0c823d). The wrapped
    tick cancels a pending pick first, as Esc would, and runs ``func`` only
    once no script is waiting below it. If Houdini does not get back to its
    event loop within :data:`SCENE_SWAP_WAIT_SECONDS` of the first tick (a
    modal script still open), ``func`` is not run, the artist is told why,
    and ``on_skip`` runs instead: what ``func`` would have settled on its
    way out (a refresh, an answer a caller waits for) is settled there. The
    wait starts at the first tick, not here: a tick late to arrive has not
    waited for anything yet. Without a UI (hython, tests) there is no pick
    to wait for and ``func`` runs as is.

    Usage: ``run_on_main_thread(scene_swap("Opening x.hip", _do_load))``.
    """
    deadline: float | None = None

    def _tick() -> None:
        nonlocal deadline
        import hou
        if not hou.isUIAvailable():
            func()
            return
        if deadline is None:
            deadline = _clock() + SCENE_SWAP_WAIT_SECONDS
        picking = _picking_viewers()
        if picking or _nested_python():
            if _clock() > deadline:
                log.warning("%s: Houdini stayed busy, not run", action)
                hou.ui.setStatusMessage(
                    f"{action}: not done - finish or cancel the viewport "
                    "selection (or close the open dialog), then try again.",
                    severity=hou.severityType.Warning,
                )
                if on_skip is not None:
                    try:
                        on_skip()
                    except Exception as exc:  # noqa: BLE001  its own boundary
                        report_failure(action, exc)
                return
            # Re-arm before cancelling: leaving the pick state can raise
            # hou.OperationInterrupted into this tick.
            run_on_main_thread(_tick)
            for viewer in picking:
                try:
                    viewer.enterViewState()
                except Exception as exc:  # noqa: BLE001
                    log.debug("Cancelling the viewport pick: %s", exc)
            return
        func()

    return _tick


def run_in_background(
    action: str, work: Callable[[], T], then: Callable[[T], object],
) -> None:
    """Run ``work()`` on a worker thread, then ``then(result)`` on the main one.

    For an artist's action whose slow part (a hython job, a share that takes
    its time) must not freeze Houdini, and whose outcome is shown with
    ``hou.ui`` afterwards. Both halves are one failure boundary reported as
    ``action``: whatever ``work`` or ``then`` raises reaches the artist.
    ``work`` must not touch ``hou`` or Qt — it is off the main thread.
    """
    import threading

    def _run() -> None:
        try:
            result = work()
        except Exception as exc:
            report_failure(action, exc)
            return
        run_on_main_thread(reporting(action, lambda: then(result)))

    threading.Thread(target=_run, name=f"th-bg: {action}", daemon=True).start()


def report_failure(action: str, exc: BaseException) -> None:
    """Put a failed artist-initiated action in front of the artist.

    An action handler runs behind a toolbar button or a menu entry with no
    console in sight, so an exception that is logged and nothing more reads
    as "the button does nothing" - which is exactly how a dead export window
    got reported. Every failure still lands in the log (this logs it); the
    dialog only guarantees it is *visible*, and names the log file so the
    full trace can be found afterwards.

    Only for actions the artist explicitly asked for. Background upkeep -
    detail/card repaints, cache invalidation, refresh hooks - is not
    reported from here: an error dialog the artist cannot act on is noise,
    and one raised from a repaint can fire repeatedly. It raises, into the
    action that triggered it or the host's own boundary - never swallowed.

    Safe to call from any thread, and never raises: a reporter that throws
    would replace the failure it was called to explain with a different one.

    It is the UI kit's Report (#152): the title names the act, then what
    happened, the log files one a line, and the traceback behind Show
    details. The kit logs the traceback, hops to the GUI thread when called
    off it, and shows the card without waiting (a second failure queues
    behind an open card); without a QApplication it falls back to Houdini's
    message box. When the kit cannot be loaded at all (no PySide6), the
    failure is logged here and Houdini's message box shows it.
    """
    try:
        from tumblepipe.util.logging import get_log_paths
        paths = [str(path) for path in get_log_paths()]
    except Exception:
        log.debug("no log paths for the %s failure report", action, exc_info=True)
        paths = []
    try:
        _show_report(action, exc, paths)
    except Exception:
        # The kit logs before anything else can fail, so a raise here means
        # it never ran: log the failure ourselves and say it the old way.
        log.error("%s failed", action, exc_info=exc)
        log.warning("the UI kit could not report the %s failure", action, exc_info=True)
        _message_box(action, exc, paths)


def _message_box(action: str, exc: BaseException, log_paths: list[str]) -> None:
    """Houdini's message box, when the UI kit is unavailable. Never raises."""
    try:
        import hou
        if not hou.isUIAvailable():
            return
        where = ("\n\nThe log is in:\n" + "\n".join(log_paths)) if log_paths else ""
        message = f"{action} failed: {type(exc).__name__}: {exc}{where}"
        run_on_main_thread(
            lambda: hou.ui.displayMessage(message, severity=hou.severityType.Error))
    except Exception:
        log.exception("Failed to report the %s failure to the user", action)


def _show_report(action: str, exc: BaseException, log_paths: list[str]) -> None:
    """Hand the failure to the UI kit's Report (a seam the tests replace)."""
    from tumbletrove.common import kit
    kit.report_failure(action, exc, log_paths=log_paths)


def reporting(action: str, fn: Callable[[], object]) -> Callable[[], None]:
    """``fn`` made its own failure boundary, reported as ``action``.

    For a callback Qt calls - a menu entry, a button, a checkbox, work
    hopped onto the main thread - where a raise reaches the console and
    nothing else, so the artist sees a control that did nothing.
    """

    def run(*_signal_args) -> None:
        try:
            fn()
        except Exception as exc:
            report_failure(action, exc)

    return run
