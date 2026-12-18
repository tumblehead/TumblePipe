//! A clip double-clicked on the tracks opens in the Frames mode
//! (t-cb51a11b; Remy in #cinedex__rfe, decided 2026-12-16): the frames of
//! the version the clip plays, its layer (AOV) shown, the playhead on the
//! frame under the double-click. Frames' own AOV and Version choosers then
//! step around them. Esc, or the Cut on the modes switch, goes back to the
//! cut, its playhead where it was (the frames never move it).
//!
//! A shot's clip opens the take its rule resolves to: a render's frames
//! folder, a playblast's movie, a stack's top layer shown. A media clip
//! opens its file. A clip with nothing to show (a slug, a planned shot, no
//! take, still opening) says so on the status line and the cut stays.

use std::path::PathBuf;

use primer::prelude::*;
use th_edit::document::{ClipRef, Frame as EditFrame, Source, TrackKind, WorkingEdit};
use th_media::ExrView;

use super::entries::{Entry, EntryState};
use super::opening::ConfigText;
use super::{Editor, FRAMES, Message, source_name};
use crate::frames_view::{self, FramesView};
use crate::reel::{Fill, Reel};

/// Where the Frames playhead starts on what a clip opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// The slot of this frame number (a folder of numbered frames).
    Number(i64),
    /// The movie's picture at this index.
    Index(usize),
}

/// What double-clicking a clip opens in the Frames mode.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    pub(crate) source: frames_view::Source,
    /// The layer the clip shows, for frames whose files have it.
    pub(crate) view: Option<ExrView>,
    pub(crate) start: Start,
    /// The clip's name, for the status line.
    pub(crate) name: String,
}

/// What was read off the UI thread for a clip's frames.
#[derive(Debug, Clone)]
pub(crate) struct Read {
    wanted: Wanted,
    reel: Reel,
    config: ConfigText,
}

/// The clip's source and where it sits: (source, at, source in, duration).
fn placed(edit: &WorkingEdit, clip: ClipRef) -> Option<(&Source, EditFrame, EditFrame, EditFrame)> {
    match clip.track.kind {
        TrackKind::Video => edit.video.get(clip.track.index)?.clips.get(clip.index).map(|c| (&c.source, c.at, c.source_in, c.duration)),
        TrackKind::Audio => edit.audio.get(clip.track.index)?.clips.get(clip.index).map(|c| (&c.source, c.at, c.source_in, c.duration)),
    }
}

/// Where a take's frames are on disk and the frame numbers it is to have:
/// (path, fill, numbered). Numbered frames (EXRs, a live playblast's
/// JPGs) are found by their number; a movie's by its index. A stack opens
/// its top layer not hidden (`hidden`, a bit per layer from the bottom).
pub(crate) fn take_frames(media: &th_playlist::Media, hidden: u64) -> Option<(PathBuf, Fill, bool)> {
    match media {
        th_playlist::Media::Movie { path } => Some((PathBuf::from(path), Fill::Span, false)),
        th_playlist::Media::Exr { frames, .. } => {
            let numbers = (0..frames.count()).map(|i| frames.number(i)).collect();
            Some((PathBuf::from(&frames.directory), Fill::List(numbers), true))
        }
        th_playlist::Media::Live { frames } => Some((PathBuf::from(&frames.directory), Fill::Span, true)),
        th_playlist::Media::Stack { layers } => {
            let shown = |i: &usize| *i >= 64 || hidden & (1u64 << *i) == 0;
            let top = (0..layers.len()).rev().find(shown).or(layers.len().checked_sub(1))?;
            take_frames(&layers[top].media, 0)
        }
    }
}

/// What double-clicking `clip` of `edit` at edit frame `frame` opens, the
/// sources resolved as `entries` have them; else what the status line
/// says instead.
pub(super) fn wanted(edit: &WorkingEdit, entries: &[Entry], clip: ClipRef, frame: usize) -> Result<Wanted, String> {
    let Some((source, at, source_in, duration)) = placed(edit, clip) else {
        return Err("That clip is no longer in the cut".into());
    };
    let name = source_name(source);
    if let Source::Slug { .. } = source {
        return Err(format!("{name} has no frames to open in Frames"));
    }
    let entry = entries.iter().find(|e| &e.source == source);
    let (resolved, view, hidden) = match entry.map(|e| &e.state) {
        None | Some(EntryState::Resolving) => return Err(format!("{name} is still opening: double-click it again in a moment")),
        Some(EntryState::Failed(e)) => return Err(format!("{name} cannot be opened in Frames: {e}")),
        Some(EntryState::Ready { resolved, view, hidden, .. }) => (resolved, view, *hidden),
    };
    let nothing = |why: &str| format!("{name} has nothing rendered to open in Frames ({why})");
    if let Some(why) = &resolved.nothing {
        return Err(nothing(why));
    }
    let Some(take) = resolved.take.and_then(|t| resolved.takes.get(t)) else { return Err(nothing("no take")) };
    let Some(media) = resolved.media.as_ref() else { return Err(format!("{name} is sound only: it has no pictures to open in Frames")) };
    let Some((path, fill, numbered)) = take_frames(&take.media, hidden) else { return Err(nothing("no frames")) };
    // The source frame under the double-click, within the clip.
    let offset = (frame as EditFrame - at).clamp(0, (duration - 1).max(0));
    let number = source_in + offset;
    let start = if numbered {
        Start::Number(number)
    } else {
        Start::Index(media.index_at(number, resolved.first).unwrap_or_else(|| usize::try_from(number - resolved.first).unwrap_or(0)))
    };
    let view = numbered.then(|| view.clone());
    Ok(Wanted { source: frames_view::Source { path, fill }, view, start, name })
}

/// Where the Frames playhead goes for `start` on `reel`.
pub(crate) fn position(reel: &Reel, start: Start) -> usize {
    match start {
        Start::Number(number) => reel.position_of(Some(number)),
        Start::Index(index) => index.min(reel.len().saturating_sub(1)),
    }
}

/// Read what `wanted` opens and the OCIO config at `ocio`: off the UI
/// thread.
pub(super) fn read(wanted: Wanted, ocio: &str) -> Result<Box<Read>, String> {
    let reel = wanted.source.read_or_wait()?;
    let config = ConfigText::read(ocio)?;
    Ok(Box::new(Read { wanted, reel, config }))
}

impl Editor {
    /// A clip double-clicked: read what it opens off the UI thread (a
    /// folder listing on the file server), or say why there is nothing.
    pub(super) fn open_clip(&mut self, clip: ClipRef, frame: usize) -> Command<Message> {
        let wanted = match wanted(&self.doc.edit, &self.entries, clip, frame) {
            Ok(wanted) => wanted,
            Err(why) => {
                self.status = Some((why, true));
                return Command::none();
            }
        };
        self.clip_frames_asked += 1;
        let (asked, ocio) = (self.clip_frames_asked, self.ocio.clone());
        self.status = Some((format!("Opening {} in Frames…", wanted.name), false));
        Command::perform_blocking(move || read(wanted, &ocio), move |read| Message::ClipFrames(asked, read))
    }

    /// A clip's frames read: shown in the Frames mode, in place of any
    /// frames it showed. An answer to an older double-click is dropped.
    pub(super) fn clip_frames_read(&mut self, asked: u64, read: Result<Box<Read>, String>) -> Command<Message> {
        if asked != self.clip_frames_asked {
            return Command::none();
        }
        let read = match read {
            Ok(read) => *read,
            Err(e) => {
                self.status = Some((format!("Cannot open in Frames: {e}"), true));
                return Command::none();
            }
        };
        let colour = match read.config.colour(&self.ocio) {
            Ok(colour) => colour,
            Err(e) => {
                self.status = Some((format!("Cannot open in Frames: {e}"), true));
                return Command::none();
            }
        };
        let Read { wanted, reel, .. } = read;
        let at = position(&reel, wanted.start);
        let shown = (self.display.display.as_str(), self.display.view.as_str(), self.display.exposure);
        let mut frames = FramesView::new(wanted.source, reel, colour, self.fps()).starting(at, wanted.view, Some(shown));
        let start = frames.update(frames_view::Message::Start).map(Message::frames);
        if let Some(old) = self.frames.as_mut().filter(|f| f.playing()) {
            drop(old.update(frames_view::Message::TogglePlay));
        }
        self.frames = Some(frames);
        self.frames_from_clip = true;
        let mode = self.handle(Message::Mode(FRAMES));
        self.status = Some((format!("{} in Frames: Esc goes back to the cut", wanted.name), false));
        Command::batch([start, mode])
    }
}
