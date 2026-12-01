"""Drive Capture Region's overlay (TP #129) headless.

Runs offscreen with real PySide6 and no Houdini (the ``qt`` preflight stage),
the tests' headless ``hou`` standing in for the status bar. Each overlay is
handed a screenshot of its own: a picture twice the overlay's size, as a
200 % display grabs, painted so every pixel says where it came from.

Covers: a drag marks a square by default and the grab is the screenshot's
pixels under it at device resolution; Shift marks a free rectangle; a click
without a drag keeps waiting; Esc and a right-click cancel and close every
screen's overlay; the grab saved through the thumbnail manager is a 512 x 512
PNG (long edge 512 for a free rectangle), and the card is refreshed. Exits 1
on a failure.
"""

import os
import sys
import tempfile
from pathlib import Path

os.environ.setdefault('QT_QPA_PLATFORM', 'offscreen')
REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'tests'))
sys.path.insert(0, str(REPO / 'python'))

import _harness  # noqa: E402  (temp project + TH_* env)

_harness.use_stubs()

from PySide6.QtCore import QPoint, QRect, Qt  # noqa: E402
from PySide6.QtGui import QColor, QImage, QPixmap  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402
import shiboken6  # noqa: E402

_checks: list[tuple[str, bool, str]] = []


def check(what: str, ok: bool, detail: str = '') -> None:
    _checks.append((what, ok, detail))
    print(('OK   ' if ok else 'FAIL ') + what + (f'  ({detail})' if detail and not ok else ''), flush=True)


SCALE = 2
LOGICAL = QRect(0, 0, 400, 300)


def _picture(tag: int) -> QPixmap:
    """A screenshot whose pixel (x, y) is the colour (x % 256, y % 256, tag)."""
    w, h = LOGICAL.width() * SCALE, LOGICAL.height() * SCALE
    image = QImage(w, h, QImage.Format_RGB32)
    for y in range(h):
        for x in range(w):
            image.setPixelColor(x, y, QColor(x % 256, y % 256, tag))
    return QPixmap.fromImage(image)


def _session(shots):
    from tumblepipe.util.screen_region_qt import RegionGrab
    got: dict = {}
    grab = RegionGrab(lambda image: got.setdefault('image', image),
                      lambda: got.setdefault('cancelled', True))
    grab.start(shots)
    QApplication.processEvents()
    return grab, got


def _drag(widget, start: QPoint, end: QPoint, modifier=Qt.NoModifier) -> None:
    QTest.mousePress(widget, Qt.LeftButton, modifier, start)
    QTest.mouseMove(widget, end)
    QTest.mouseRelease(widget, Qt.LeftButton, modifier, end)
    QApplication.processEvents()


def main() -> int:
    app = QApplication.instance() or QApplication([])  # noqa: F841
    pictures = [_picture(10), _picture(20)]
    second = LOGICAL.translated(LOGICAL.width(), 0)

    # 1. A square, on the second screen, at 200 %.
    grab, got = _session([(LOGICAL, pictures[0]), (second, pictures[1])])
    overlays = grab.overlays
    check('1 one overlay per screen, each the screen\'s size',
          len(overlays) == 2 and all(o.width() == 400 and o.height() == 300 for o in overlays),
          str([(o.width(), o.height()) for o in overlays]))
    _drag(overlays[1], QPoint(50, 40), QPoint(150, 80))
    image = got.get('image')
    check('1 a drag marks a square (the longer drag), grabbed at device pixels',
          image is not None and (image.width(), image.height()) == (200, 200),
          'none' if image is None else f'{image.width()}x{image.height()}')
    if image is not None:
        corner = image.pixelColor(0, 0)
        far = image.pixelColor(199, 199)
        check('1 the grab is the second screen\'s pixels under the square',
              (corner.red(), corner.green(), corner.blue()) == (100, 80, 20)
              and (far.red(), far.green()) == ((100 + 199) % 256, (80 + 199) % 256),
              f'{corner.getRgb()} {far.getRgb()}')
    check('1 the overlays close once the region is marked',
          not grab.overlays and all(not shiboken6.isValid(o) or not o.isVisible() for o in overlays))

    # 2. Shift: a free rectangle, dragged up and to the left.
    grab, got = _session([(LOGICAL, pictures[0])])
    _drag(grab.overlays[0], QPoint(300, 200), QPoint(100, 150), Qt.ShiftModifier)
    image = got.get('image')
    check('2 Shift marks a free rectangle, whichever way it is dragged',
          image is not None and (image.width(), image.height()) == (400, 100),
          'none' if image is None else f'{image.width()}x{image.height()}')
    rect_image = image

    # 3. A click keeps waiting; Esc cancels.
    grab, got = _session([(LOGICAL, pictures[0]), (second, pictures[1])])
    overlays = grab.overlays
    _drag(overlays[0], QPoint(20, 20), QPoint(21, 21))
    check('3 a click without a drag is not a selection: the overlay stays',
          'image' not in got and len(grab.overlays) == 2)
    QTest.keyClick(overlays[0], Qt.Key_Escape)
    QApplication.processEvents()
    check('3 Esc cancels and closes every screen\'s overlay',
          got.get('cancelled') is True and 'image' not in got and not grab.overlays)

    # 4. A right-click cancels too.
    grab, got = _session([(LOGICAL, pictures[0])])
    QTest.mouseClick(grab.overlays[0], Qt.RightButton, Qt.NoModifier, QPoint(10, 10))
    QApplication.processEvents()
    check('4 a right-click cancels', got.get('cancelled') is True and not grab.overlays)

    # 5. Saved through the thumbnail manager.
    from tumblepipe.asset_browser.thumbnails import ThumbnailManager

    class Refresh:
        def __init__(self):
            self.ids = []

        def thumbnail(self, asset_id):
            self.ids.append(asset_id)

    with tempfile.TemporaryDirectory() as tmp:
        refresh = Refresh()
        manager = ThumbnailManager(entity_dir=lambda aid: Path(tmp) / aid, refresh=refresh)
        square = QImage(200, 200, QImage.Format_RGB32)
        square.fill(QColor(1, 2, 3))
        manager.save_region('a', square)
        saved = QImage(str(Path(tmp) / 'a' / 'thumbnail.png'))
        check('5 a square grab is saved as a 512 x 512 PNG and the card refreshed',
              (saved.width(), saved.height()) == (512, 512) and refresh.ids == ['a'],
              f'{saved.width()}x{saved.height()} {refresh.ids}')
        if rect_image is not None:
            manager.save_region('b', rect_image)
            saved = QImage(str(Path(tmp) / 'b' / 'thumbnail.png'))
            check('5 a free rectangle keeps its shape, long edge 512',
                  (saved.width(), saved.height()) == (512, 128),
                  f'{saved.width()}x{saved.height()}')

    failed = [name for name, ok, _ in _checks if not ok]
    print(f"--- {len(_checks) - len(failed)}/{len(_checks)} checks passed", flush=True)
    return 1 if failed else 0


if __name__ == '__main__':
    code = main()
    sys.stdout.flush()
    os._exit(code)
