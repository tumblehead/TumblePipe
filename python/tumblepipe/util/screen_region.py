"""The arithmetic of marking a region of the screen, like a snipping tool.

Pure (no Qt), so the property suite pins it; ``screen_region_qt`` draws the
overlay and calls these. Three steps:

- :func:`drag_rect` turns the press point and the cursor into the marked
  rectangle, in the overlay's logical coordinates: a square by default
  (a thumbnail is square), a free rectangle while Shift is held, never
  leaving the screen.
- :func:`to_pixels` maps that rectangle onto the screenshot, which holds
  device pixels: on a 150 % display a 100-point-wide overlay shows a
  150-pixel-wide picture. The scale comes from the picture's real size, not
  from a reported scale factor, so a screen whose factor Qt reports wrong
  still crops what the artist saw.
- :func:`thumbnail_size` is the size the grab is saved at: 512 x 512 for a
  square, as **Capture Viewport** flipbooks, and the long edge 512 with the
  shape kept for a free rectangle.
"""

from __future__ import annotations

from dataclasses import dataclass

#: The long edge of a captured thumbnail, as Capture Viewport's flipbook.
THUMBNAIL_EDGE = 512

#: A marked region narrower or shorter than this (in logical points) is a
#: click, not a selection: the overlay keeps waiting for a drag.
MIN_SIDE = 4


@dataclass(frozen=True)
class Rect:
    """A rectangle: top-left ``(x, y)``, ``w`` wide and ``h`` high, the
    right edge at ``x + w`` (not part of it)."""

    x: int
    y: int
    w: int
    h: int

    @property
    def right(self) -> int:
        return self.x + self.w

    @property
    def bottom(self) -> int:
        return self.y + self.h

    def contains(self, other: "Rect") -> bool:
        """Whether *other* lies inside this rectangle."""
        return (
            self.x <= other.x and self.y <= other.y
            and other.right <= self.right and other.bottom <= self.bottom
        )


def _clamp(value: int, low: int, high: int) -> int:
    return max(low, min(high, value))


def drag_rect(
    anchor: tuple[int, int],
    cursor: tuple[int, int],
    bounds: Rect,
    *,
    square: bool = True,
) -> Rect:
    """The rectangle marked by dragging from *anchor* to *cursor*, inside
    *bounds* (the screen).

    Either corner may be the top-left one: a drag up and to the left marks
    the same rectangle as the drag back down. Both points are first held
    inside *bounds*, so a drag past the screen's edge stops at it.

    With *square*, the side is the longer of the two drag distances,
    growing from *anchor* towards *cursor*, and shrinks to what fits
    between *anchor* and the screen's edges in that direction: the square
    stays a square at the edge rather than being cut into a rectangle.
    """
    ax = _clamp(anchor[0], bounds.x, bounds.right)
    ay = _clamp(anchor[1], bounds.y, bounds.bottom)
    cx = _clamp(cursor[0], bounds.x, bounds.right)
    cy = _clamp(cursor[1], bounds.y, bounds.bottom)
    if not square:
        return Rect(min(ax, cx), min(ay, cy), abs(cx - ax), abs(cy - ay))
    # The cursor unclamped tells the direction and the wanted side; the
    # room left in that direction caps it.
    dx = cursor[0] - ax
    dy = cursor[1] - ay
    right = dx >= 0
    down = dy >= 0
    room_x = (bounds.right - ax) if right else (ax - bounds.x)
    room_y = (bounds.bottom - ay) if down else (ay - bounds.y)
    side = min(max(abs(dx), abs(dy)), room_x, room_y)
    return Rect(
        ax if right else ax - side,
        ay if down else ay - side,
        side, side,
    )


def is_selection(rect: Rect) -> bool:
    """Whether *rect* is a marked region rather than a stray click."""
    return rect.w >= MIN_SIDE and rect.h >= MIN_SIDE


def to_pixels(rect: Rect, logical: Rect, pixels: tuple[int, int]) -> Rect:
    """*rect* (logical, inside *logical*: the overlay's rectangle) as the
    pixels it covers in a screenshot of *pixels* ``(width, height)``.

    Each edge is scaled on its own and rounded, so two rectangles that
    share an edge share it in pixels too, and the result never leaves the
    screenshot. A whole-number scale (100 %, 200 %) maps exactly.
    """
    pw, ph = pixels
    sx = pw / logical.w if logical.w else 1.0
    sy = ph / logical.h if logical.h else 1.0

    def edge(value: int, origin: int, scale: float, limit: int) -> int:
        return _clamp(round((value - origin) * scale), 0, limit)

    left = edge(rect.x, logical.x, sx, pw)
    top = edge(rect.y, logical.y, sy, ph)
    right = edge(rect.right, logical.x, sx, pw)
    bottom = edge(rect.bottom, logical.y, sy, ph)
    return Rect(left, top, right - left, bottom - top)


def thumbnail_size(width: int, height: int, edge: int = THUMBNAIL_EDGE) -> tuple[int, int]:
    """The size a *width* x *height* grab is saved at: *edge* x *edge* for
    a square (what Capture Viewport writes), otherwise the long side *edge*
    and the short one scaled to keep the shape, never below one pixel."""
    if width <= 0 or height <= 0:
        return (edge, edge)
    if width == height:
        return (edge, edge)
    if width > height:
        return (edge, max(1, round(height * edge / width)))
    return (max(1, round(width * edge / height)), edge)
