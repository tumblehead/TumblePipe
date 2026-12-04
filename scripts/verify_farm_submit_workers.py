"""Headless verify: Farm Submit's Workers... setting (#144).

Needs PySide6 and TumbleTrove's Python on the path, no project, no licence,
no Deadline: the farm's workers come from a fake read.

    QT_QPA_PLATFORM=offscreen python scripts/verify_farm_submit_workers.py

Checks:
 1. The dialog opens at once, saying it reads the farm's workers; the read
    runs off the GUI thread, and once in, each worker shows with its state.
 2. A remembered list opens ticked as it was, its worker kept with "not on
    the farm" when the farm no longer lists it.
 3. Unticking a worker under Render makes a deny list of it; switching to
    "Only the ticked workers" makes an allow list of the ticked ones; the
    step list shows each step's list.
 4. An allow list with nothing ticked is refused: OK greys, with why.
 5. "Every worker" clears the step's list.
 6. A read that fails says why and still edits the remembered lists.
 7. The footer button: its text names the steps with lists; greyed with
    why for This machine and without a Deadline Client; the review's
    "where" says which steps have lists; every row Submit sends carries
    them, none to This machine.
"""

from __future__ import annotations

import os
import sys
import tempfile
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]


def main() -> int:
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    os.environ["HOUDINI_USER_PREF_DIR"] = tempfile.mkdtemp(prefix="farm_workers_verify_")
    python_dir = str(REPO / "python")
    if python_dir not in sys.path:
        sys.path.insert(0, python_dir)

    from PySide6.QtCore import Qt
    from PySide6.QtWidgets import QApplication, QComboBox, QDialogButtonBox, QPushButton, QWidget
    app = QApplication.instance() or QApplication([])

    from tumblepipe.asset_browser import submit_jobs_dialog as dialog_mod
    from tumblepipe.asset_browser.submit_workers import NOT_ON_FARM, WorkersDialog
    from tumblepipe.farm import worker_lists
    from tumblepipe.farm.manager.workers import WorkerList, WorkerRow

    results: list[bool] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        results.append(bool(ok))
        print(f"{'PASS' if ok else 'FAIL'}: {name}" + (f" — {detail}" if detail else ""), flush=True)

    def settle(dialog, timeout: float = 10.0) -> bool:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            app.processEvents()
            if not dialog.is_loading():
                app.processEvents()
                return True
            time.sleep(0.02)
        return False

    def tree_rows(dialog) -> dict[str, tuple[bool, str]]:
        tree = dialog._tree
        out = {}
        for i in range(tree.topLevelItemCount()):
            item = tree.topLevelItem(i)
            out[item.text(0)] = (item.checkState(0) == Qt.Checked, item.text(1))
        return out

    farm = [
        WorkerRow(name="gpu-01", state="Idle", enabled=True),
        WorkerRow(name="gpu-02", state="Rendering", enabled=True),
        WorkerRow(name="ws-03", state="Offline", enabled=True),
    ]
    gate = threading.Event()
    threads: list[str] = []

    def fetch():
        threads.append(threading.current_thread().name)
        gate.wait(5)
        return list(farm)

    # 1. opens at once, reads off the GUI thread
    remembered = {"render": WorkerList(("gpu-02", "old-box"), False)}
    started = time.monotonic()
    dialog = WorkersDialog(remembered, fetch=fetch)
    dialog.show()
    app.processEvents()
    opened = time.monotonic() - started
    check("1. opens before the read is in, saying so",
          opened < 1.0 and dialog.is_loading() and "Reading" in dialog._note.text(),
          f"{opened:.2f}s, note={dialog._note.text()!r}")
    gate.set()
    check("1. the read finishes", settle(dialog))
    check("1. read off the GUI thread", bool(threads) and threads[0] != threading.current_thread().name,
          f"{threads}")
    dialog.select_step("render")
    app.processEvents()
    rows = tree_rows(dialog)
    check("1. every farm worker shows with its state",
          all(name in rows for name in ("gpu-01", "gpu-02", "ws-03")) and rows["gpu-02"][1] != "",
          f"{rows}")

    # 2. remembered list opens as it was; a worker the farm lost is kept
    check("2. the remembered list is ticked as it was",
          rows["gpu-02"][0] is False and rows["gpu-01"][0] is True and rows["old-box"][0] is False,
          f"{rows}")
    check("2. a listed worker the farm lost shows as not on the farm", rows.get("old-box", (None, ""))[1] == NOT_ON_FARM)
    check("2. the lists are unchanged by opening", dialog.lists() == remembered, f"{dialog.lists()}")

    # 3. deny, then allow
    dialog.set_tick("gpu-01", False)
    app.processEvents()
    render = dialog.lists().get("render")
    check("3. unticking makes a deny list of the unticked",
          render is not None and not render.allow and set(render.workers) == {"gpu-01", "gpu-02", "old-box"},
          f"{render}")
    dialog.set_kind(True)
    app.processEvents()
    render = dialog.lists().get("render")
    check("3. Only the ticked workers makes an allow list of the ticked",
          render is not None and render.allow and set(render.workers) == {"ws-03"}, f"{render}")
    step_text = dialog._steps.item(worker_lists.STEP_KEYS.index("render")).text()
    check("3. the step list shows the step's list", "only on ws-03" in step_text, repr(step_text))

    # 4. an allow list with nothing ticked is refused
    dialog.set_tick("ws-03", False)
    app.processEvents()
    ok_button = dialog._buttons.button(QDialogButtonBox.Ok)
    check("4. nothing ticked under an allow list greys OK, with why",
          not ok_button.isEnabled() and "No worker would take Render" in dialog._warning.text(),
          dialog._warning.text())

    # 5. Every worker clears the step
    dialog._clear_step()
    app.processEvents()
    check("5. Every worker clears the step's list",
          "render" not in dialog.lists() and ok_button.isEnabled(), f"{dialog.lists()}")
    dialog.select_step("comp")
    dialog.set_tick("ws-03", False)
    app.processEvents()
    check("5. another step takes its own list",
          dialog.lists() == {"comp": WorkerList(("ws-03",), False)}, f"{dialog.lists()}")
    dialog.reject()

    # 6. a read that fails
    def broken():
        raise RuntimeError("deadlinecommand is not answering")

    failed = WorkersDialog(remembered, fetch=broken)
    settle(failed)
    failed.select_step("render")
    app.processEvents()
    check("6. a failed read says why", "not answering" in failed._note.text(), failed._note.text())
    failed.set_tick("gpu-02", True)
    app.processEvents()
    check("6. the remembered lists still edit",
          failed.lists() == {"render": WorkerList(("old-box",), False)}, f"{failed.lists()}")
    failed.reject()

    # 7. the footer button, the review line and the rows sent
    class Footer(QWidget):
        _update_workers_button = dialog_mod.SubmitJobsDialog._update_workers_button
        submitted_worker_lists = dialog_mod.SubmitJobsDialog.submitted_worker_lists
        set_worker_lists = dialog_mod.SubmitJobsDialog.set_worker_lists
        where_text = dialog_mod.SubmitJobsDialog.where_text
        backend = dialog_mod.SubmitJobsDialog.backend

        def __init__(self) -> None:
            super().__init__()
            self.ui = {"worker_lists": {}}
            self._worker_lists = {}
            self._workers_btn = QPushButton(self)
            self._backend = QComboBox(self)
            self._backend.addItem("Render farm", "farm")
            self._backend.addItem("This machine", "local")
            self._cleanup = type("C", (), {"isChecked": staticmethod(lambda: False)})()

    from tumblepipe.farm import backend as farm_backend
    saved_problem = farm_backend.setup_problem
    problem = [None]
    farm_backend.setup_problem = lambda backend, environ=None: problem[0]
    try:
        footer = Footer()
        footer._update_workers_button()
        check("7. no lists: the button says all workers", footer._workers_btn.text().startswith("Workers: all"),
              footer._workers_btn.text())
        lists = {"render": WorkerList(("gpu-01",), False), "comp": WorkerList(("ws-03",), True)}
        footer.set_worker_lists(lists)
        check("7. the button names the steps with lists",
              footer._workers_btn.text() == "Workers: Render, Comp…" and footer._workers_btn.isEnabled(),
              footer._workers_btn.text())
        check("7. its tip lists them", "Render: not on gpu-01" in footer._workers_btn.toolTip()
              and "Comp: only on ws-03" in footer._workers_btn.toolTip(), footer._workers_btn.toolTip())
        check("7. remembered for next time", worker_lists.normalize(footer.ui["worker_lists"]) == lists)
        check("7. the review says which steps have lists",
              "with worker lists for Render, Comp" in footer.where_text(), footer.where_text())
        rows_sent = worker_lists.attach([{"entity": {"uri": "entity:/shots/a/b"}, "settings": {}}],
                                        footer._worker_lists, footer.backend())
        check("7. every row sent carries them",
              worker_lists.normalize(rows_sent[0]["settings"].get("worker_lists")) == lists)
        footer._backend.setCurrentIndex(1)
        footer._update_workers_button()
        check("7. greyed for This machine, with why",
              not footer._workers_btn.isEnabled() and footer._workers_btn.toolTip() == worker_lists.LOCAL_TIP
              and "worker lists" not in footer.where_text(), footer._workers_btn.toolTip())
        rows_local = worker_lists.attach([{"entity": {}, "settings": {}}], footer._worker_lists, footer.backend())
        check("7. none sent to This machine", "worker_lists" not in rows_local[0]["settings"])
        footer._backend.setCurrentIndex(0)
        problem[0] = "Deadline is not set up on this machine."
        footer._update_workers_button()
        check("7. greyed without a Deadline Client, with why",
              not footer._workers_btn.isEnabled()
              and footer._workers_btn.toolTip().startswith(worker_lists.NO_CLIENT_TIP),
              footer._workers_btn.toolTip())
    finally:
        farm_backend.setup_problem = saved_problem

    failed_count = results.count(False)
    print(f"\n{len(results) - failed_count}/{len(results)} checks passed", flush=True)
    return 1 if failed_count else 0


if __name__ == "__main__":
    sys.exit(main())
