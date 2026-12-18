//! The editor's side of a clip's Details… (#115, `crate::clip_details`):
//! the facts it has at hand gathered, the dialog opened on them at once,
//! and when and by whom the media was written, and its comp looks, read
//! off the UI thread.

use primer::prelude::*;
use th_edit::document::{ClipRef, Source};

use super::entries::EntryState;
use super::file_dialogs::Dialog;
use super::footer::Footer;
use super::{Editor, Message, clip_source, source_name};
use crate::clip_details::{self, Facts, FileFacts};
use crate::look;

/// A Details… dialog: the clip's name, what is known, whether the file
/// facts are still being read, and the read's key (a dialog opened again
/// meanwhile is not filled by the read before).
#[derive(Debug, Clone)]
pub(crate) struct Details {
    pub(crate) title: String,
    pub(crate) facts: Facts,
    pub(crate) reading: bool,
    pub(crate) key: u64,
}

impl Editor {
    /// What the editor has at hand of the media behind `clip`, a shot's or
    /// a media item's, and that media: None for a clip with nothing
    /// playing (a slug, a shot with no take yet).
    pub(super) fn details_of(&self, clip: ClipRef) -> Option<(String, Facts, th_playlist::Media)> {
        let source = clip_source(&self.doc.edit, clip)?;
        if matches!(source, Source::Slug { .. }) {
            return None;
        }
        let index = self.entry_of(source)?;
        let EntryState::Ready { resolved, lut, .. } = &self.entries[index].state else { return None };
        let shown = resolved.take?;
        let take = resolved.takes.get(shown)?;
        let mut facts = clip_details::take_facts(take);
        if let Some((playing, coming)) = &resolved.coming
            && *playing == shown
        {
            facts.rendering = Some((coming.there.len(), coming.expected.len()));
        }
        if let Some(media) = &resolved.media {
            facts.rate = Some(media.rate());
            if facts.frames.is_none() && media.frame_count() > 0 {
                let count = media.frame_count();
                let first = resolved.first;
                facts.frames = Some((first, first + count as i64 - 1, count));
            }
            facts.colour_space = media.colour_space().map(str::to_owned);
            // Shown through the display transform only when it has one.
            if facts.colour_space.is_some() && matches!(lut, Ok(Some(_))) {
                facts.display = Some((self.display.display.clone(), self.display.view.clone()));
            }
        }
        facts.resolution = self.engine.frame_size(index + 1);
        if let Source::Shot { shot, .. } = source
            && let Some(job) = self.farm_jobs.latest(shot)
            && let Some(ran) = job.ran(chrono::Utc::now().timestamp())
        {
            facts.farm = Some((job.name.clone(), ran, job.status == th_pipe::farm_jobs::Status::Rendering));
        }
        Some((source_name(source), facts, take.media.clone()))
    }

    /// Open `clip`'s Details… on what is at hand, and read when and by
    /// whom its media was written in the background.
    pub(super) fn open_details(&mut self, clip: ClipRef) -> Command<Message> {
        let Some((title, facts, media)) = self.details_of(clip) else { return Command::none() };
        self.details_key += 1;
        let key = self.details_key;
        self.dialog = Some(Dialog::Details(Box::new(Details { title, facts, reading: true, key })));
        Command::perform_blocking(move || clip_details::read_file_facts(&media), move |facts| Message::DetailsRead(key, facts))
    }

    /// The file facts of the dialog opened as `key` are in.
    pub(super) fn details_read(&mut self, key: u64, read: FileFacts) {
        if let Some(Dialog::Details(details)) = &mut self.dialog
            && details.key == key
        {
            details.facts.written = read.written;
            details.facts.by = read.by;
            details.facts.comp_looks = read.comp_looks;
            details.reading = false;
        }
    }
}

/// The dialog: a heading, the rows as label and value, a line while the
/// file facts are read, and Close.
pub(super) fn element(details: &Details) -> Element<Message> {
    let mut page = column().spacing(6.0).padding(16.0).width(Length::fixed(primer::widget::SHEET_WIDTH));
    page = page.push(text(format!("{} \u{b7} Details", details.title)).font_size(look::TITLE).semibold().color(look::text()));
    let mut grid = column().spacing(4.0);
    for (label, value) in clip_details::rows(&details.facts) {
        let label = container(text(label.to_owned()).font_size(look::SMALL).color(look::quiet())).width(Length::fixed(110.0));
        grid = grid.push(row().spacing(8.0).push(label).push(text(value).font_size(look::SMALL).color(look::text())));
    }
    page = page.push(grid);
    page = page.push(text(clip_details::FRAMES_TIP.to_owned()).font_size(look::SMALL).color(look::quiet()));
    if details.reading {
        page = page.push(text(clip_details::READING.to_owned()).font_size(look::SMALL).color(look::quiet()));
    }
    container(page.push(footer().element())).surface().border_radius(6.0).into()
}

/// Close, in the Cancel role: the dialog only shows.
pub(super) fn footer() -> Footer<Message> {
    Footer::new().cancel("details close", "Close", Message::Dismiss)
}
