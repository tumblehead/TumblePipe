//! Frame-accurate decoding for the sequence player.
//!
//! Everything is addressed by **frame index** (0-based, display order), never
//! by time: media knows how many frames it has and decodes any one of them
//! exactly. Seconds only appear where the player turns a clock into an index.
//!
//! - [`Media`]: a clip's media, opened and described once, read-only after.
//! - [`MovieIndex`] and [`MovieDecoder`]: a movie file through the vendored
//!   FFmpeg. The index maps a frame index to an exact timestamp and to the
//!   keyframe it must be decoded from; a decoder holds one reader's state.
//! - [`ExrSequence`]: one EXR per frame; any layer and channel of it.
//! - [`JpgSequence`]: one JPG per frame, a live playblast's, read while
//!   husk is still writing them (a frame not there yet is pending).
//! - [`composite`]: render layers stacked into one picture ("over").
//! - [`proxy`]: a small picture of a frame, for the timeline.
//! - [`colour_strip`]: a frame's average colour, and a film's frames'
//!   colours side by side as one strip.
//! - [`FrameBuffer`]: the decoded frames kept in memory under a byte budget,
//!   which is what makes stepping instant once a frame has been seen.
//! - [`sound`]: a file's audio decoded whole, and the mix of an edit's audio
//!   clips.

mod aov_rows;
mod buffer;
pub mod colour_strip;
pub mod composite;
mod exr_sequence;
mod frame;
mod jpg_sequence;
mod media;
mod movie;
pub mod sound;
mod thumbnail;

pub use aov_rows::{AovRow, AovTarget, UNNAMED, aov_rows, aov_selected};
pub use buffer::{FrameBuffer, FrameKey};
pub use exr_sequence::{ExrHeader, ExrLayer, ExrSequence, ExrView, LayerKind, layer_kind};
pub use frame::{Frame, Pixels, YuvMatrix};
pub use jpg_sequence::{JpgSequence, decode_jpg};
pub use media::{Media, Under};
pub use movie::{MovieDecoder, MovieIndex, START_FRAME_KEY, is_rgba_format, parse_start_frame, undecodable, unsupported};
pub use th_playlist::frame_ranges::{FRAME_RANGES_KEY, FrameRanges, Run};
pub use thumbnail::{Proxy, Thumbnail, fit, proxy};

/// Why media could not open or decode.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {message}")]
    Open { path: String, message: String },
    #[error("frame {index} is out of range (the media has {count})")]
    OutOfRange { index: usize, count: usize },
    #[error("decoding frame {index}: {message}")]
    Decode { index: usize, message: String },
    /// A decode stopped because it was no longer wanted.
    #[error("decoding frame {index}: no longer wanted")]
    Cancelled { index: usize },
    /// A live playblast's frame its render has not reached yet.
    #[error("frame {index} is not rendered yet")]
    Pending { index: usize },
}

pub type Result<T> = std::result::Result<T, Error>;
