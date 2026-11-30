//! The editor's side of `crate::rendering`: which shots the cut has, the
//! poll that looks at their unfinished renders (on the previews' tick, off
//! the UI thread), and the strips its video clips show.

use primer::prelude::*;
use th_edit::document::{Source, TrackKind};
use th_media::FrameKey;

use super::entries::EntryState;
use super::{Editor, Message};
use crate::rendering::{self, Landed, Strip, Unfinished};

impl Editor {
    /// Start this poll's look at the cut's unfinished renders, if any is
    /// due and none is out.
    pub(super) fn poll_rendering(&mut self) -> Command<Message> {
        let shots = rendering::shots_of(self.doc.edit.video.iter().flat_map(|track| track.clips.iter().map(|clip| &clip.source)));
        let jobs = self.rendering.plan(&shots);
        if jobs.is_empty() {
            return Command::none();
        }
        let paths = self.paths.clone();
        Command::perform_blocking(move || rendering::run(paths.open(), jobs), Message::Rendering)
    }

    /// A poll of the render watch is back with `found`. A clip playing
    /// a version still rendering (#114) reads the frames of it that landed
    /// again, so they show in place of "not rendered yet"; once it is
    /// finished (or nothing is on its way any more) the clip is resolved
    /// again and plays the finished take. Then the watch takes it in.
    pub(super) fn follow_coming(&mut self, found: rendering::Found) -> Command<Message> {
        let shown: Vec<FrameKey> = self.engine.layers(self.position).iter().map(|l| l.key).collect();
        let mut again = Vec::new();
        for index in 0..self.entries.len() {
            let entry = &mut self.entries[index];
            let Source::Shot { shot, .. } = &entry.source else { continue };
            let Some((_, looked)) = found.iter().find(|(s, _)| s == shot) else { continue };
            if entry.refreshing {
                continue;
            }
            let EntryState::Ready { resolved, .. } = &mut entry.state else { continue };
            let take = resolved.take;
            let Some((at, playing)) = &mut resolved.coming else { continue };
            match rendering::landed(playing, looked.as_ref()) {
                Landed::Nothing => {}
                Landed::Frames(indices) => {
                    // Its frames are the engine's only while it plays.
                    if take == Some(*at) {
                        let source = index + 1;
                        self.reshow |= shown.iter().any(|k| k.source == source && indices.contains(&k.index));
                        self.engine.forget_frames(source, &indices);
                    }
                    if let Some(looked) = looked {
                        playing.there.clone_from(&looked.there);
                    }
                }
                Landed::Resolve => again.push(index),
            }
        }
        self.rendering.apply(found);
        let command = self.refresh_entries(again);
        self.refresh_shown();
        command
    }

    /// The render `source`'s clips show the frames of: the version still
    /// rendering it plays (#114), else the one its shot waits for.
    pub(super) fn coming_of(&self, source: &Source) -> Option<&Unfinished> {
        let playing = self.entry_of(source).and_then(|i| self.entries[i].resolved()).and_then(|r| r.playing_coming());
        playing.or_else(|| self.rendering.of_source(source))
    }

    /// The strip of every video clip shown whose shot waits for a render.
    pub(super) fn render_strips(&self) -> Vec<Strip> {
        let edit = &self.doc.edit;
        let mut strips = Vec::new();
        for track in self.shown_tracks().into_iter().filter(|t| t.kind == TrackKind::Video) {
            for clip in &edit.video[track.index].clips {
                let Source::Shot { .. } = &clip.source else { continue };
                if let Some(unfinished) = self.coming_of(&clip.source) {
                    strips.extend(rendering::strip(unfinished, track, clip.at, clip.source_in, clip.duration));
                }
            }
        }
        strips
    }
}
