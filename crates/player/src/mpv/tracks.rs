//! On-demand track metadata. Only an open menu can submit a batch.
#![forbid(unsafe_code)]

use super::AUDIO_DECODERS;

const MAX_TRACKS_SCANNED: i64 = 64;
// Six scalar properties per track. Leave room in the 64-event UI pass for
// playback events and never fetch a whole node containing arbitrary tags.
const BATCH_SIZE: usize = 8;
const FIRST_BATCH_SIZE: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackKind {
    Audio,
    Subtitle,
}

#[derive(Default)]
pub(crate) struct MediaTrack {
    pub(crate) id: i64,
    pub(crate) language: Option<String>,
    pub(crate) external: bool,
    pub(crate) selected: bool,
}

pub(crate) enum TrackList<'a> {
    Unavailable,
    Available {
        tracks: &'a [MediaTrack],
        complete: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Field {
    Type,
    Codec,
    Id,
    Language,
    External,
    Selected,
}

#[derive(Clone, Copy)]
pub(super) enum Request {
    Count,
    Track(usize, Field),
}

pub(super) enum Value<'a> {
    Integer(i64),
    Flag(bool),
    Text(&'a [u8]),
    Unavailable,
}

#[derive(Default)]
struct Row {
    kind: Option<TrackKind>,
    codec: Option<TrackKind>,
    track: MediaTrack,
}

impl Row {
    fn set(&mut self, field: Field, value: Value<'_>) {
        match (field, value) {
            (Field::Type, Value::Text(b"audio")) => self.kind = Some(TrackKind::Audio),
            (Field::Type, Value::Text(b"sub")) => self.kind = Some(TrackKind::Subtitle),
            (Field::Codec, Value::Text(codec)) => {
                self.codec = if matches!(codec, b"subrip" | b"srt" | b"ass" | b"ssa") {
                    Some(TrackKind::Subtitle)
                } else if AUDIO_DECODERS
                    .to_bytes()
                    .split(|b| *b == b',')
                    .any(|c| c == codec)
                {
                    Some(TrackKind::Audio)
                } else {
                    None
                };
            }
            (Field::Id, Value::Integer(id)) => self.track.id = id,
            (Field::Language, Value::Text(tag)) => self.track.language = track_language(tag),
            (Field::External, Value::Flag(flag)) => self.track.external = flag,
            (Field::Selected, Value::Flag(flag)) => self.track.selected = flag,
            _ => {}
        }
    }
}

const FIELDS: [Field; 6] = [
    Field::Type,
    Field::Codec,
    Field::Id,
    Field::Language,
    Field::External,
    Field::Selected,
];

// One bit per reply. Slot zero is reserved for the count. All other slots
// describe one scalar in row order, independent of libmpv's delivery order.
const SLOTS: u64 = u64::BITS as u64;
const _: () =
    assert!(FIRST_BATCH_SIZE <= BATCH_SIZE && BATCH_SIZE * FIELDS.len() < u64::BITS as usize);

#[derive(Default)]
enum State {
    #[default]
    Dirty,
    Reading {
        next: usize,
        count: Option<usize>,
    },
    Ready,
    Unavailable,
}

#[derive(Default)]
pub(super) struct TrackCache {
    state: State,
    base: u64,
    outstanding: u64,
    batch: Vec<Row>,
    audio: Vec<MediaTrack>,
    subtitles: Vec<MediaTrack>,
}

impl TrackCache {
    pub(super) fn invalidate(&mut self) {
        // Drop the video's metadata immediately. Retain only the bit mask of
        // reserved replies so repeated invalidations cannot pile up requests.
        self.state = State::Dirty;
        self.batch.clear();
        self.audio.clear();
        self.subtitles.clear();
    }

    pub(super) fn menu(
        &mut self,
        kind: TrackKind,
        submit: impl FnMut(u64, Request) -> bool,
    ) -> TrackList<'_> {
        if self.outstanding == 0
            && matches!(self.state, State::Dirty | State::Reading { .. })
            && !self.start_batch(submit)
        {
            self.invalidate();
            self.state = State::Unavailable;
        }
        if matches!(self.state, State::Unavailable) {
            return TrackList::Unavailable;
        }
        let tracks = match kind {
            TrackKind::Audio => &self.audio,
            TrackKind::Subtitle => &self.subtitles,
        };
        TrackList::Available {
            tracks,
            complete: matches!(self.state, State::Ready),
        }
    }

    fn start_batch(&mut self, mut submit: impl FnMut(u64, Request) -> bool) -> bool {
        // IDs start above command and observer IDs. Never reuse a range on
        // replacement, even if both videos have identical track indices.
        // The upper half of reply IDs is reserved for primary video checks.
        let Some(base) = self
            .base
            .checked_add(SLOTS)
            .filter(|&base| base < super::VIDEO_QUERY_BASE)
        else {
            return false;
        };
        self.base = base;
        let (next, size) = match self.state {
            State::Dirty => {
                if !submit(base, Request::Count) {
                    return false;
                }
                self.outstanding = 1;
                self.state = State::Reading {
                    next: 0,
                    count: None,
                };
                // Fetch the usual video, audio and subtitle rows alongside the
                // count. Ignore rows beyond the reported length.
                (0, FIRST_BATCH_SIZE)
            }
            State::Reading {
                next,
                count: Some(count),
            } => (next, (count - next).min(BATCH_SIZE)),
            _ => return false,
        };
        self.batch.resize_with(size, Row::default);
        for row in 0..size {
            for (column, field) in FIELDS.into_iter().enumerate() {
                let slot = 1 + row * FIELDS.len() + column;
                if !submit(base + slot as u64, Request::Track(next + row, field)) {
                    return false;
                }
                self.outstanding |= 1 << slot;
            }
        }
        true
    }

    pub(super) fn reply(&mut self, id: u64, value: Value<'_>) {
        let Some(slot) = id.checked_sub(self.base).filter(|&slot| slot < SLOTS) else {
            return;
        };
        let bit = 1 << slot;
        if self.outstanding & bit == 0 {
            return;
        }
        self.outstanding &= !bit;
        let State::Reading {
            next,
            ref mut count,
        } = self.state
        else {
            // A replacement, end of playback or submission error discarded this batch.
            return;
        };
        if slot == 0 {
            if let Value::Integer(n) = value
                && n >= 0
            {
                *count = Some(n.min(MAX_TRACKS_SCANNED) as usize);
            } else {
                self.batch.clear();
                self.state = State::Unavailable;
                return;
            }
        } else {
            let field = slot as usize - 1;
            self.batch[field / FIELDS.len()].set(FIELDS[field % FIELDS.len()], value);
        }
        if self.outstanding == 0
            && let Some(count) = *count
        {
            self.finish_batch(next, count);
        }
    }

    fn finish_batch(&mut self, next: usize, count: usize) {
        let size = self.batch.len().min(count - next);
        for row in self.batch.drain(..).take(size) {
            if row.track.id <= 0 || row.kind != row.codec {
                continue;
            }
            match row.kind {
                Some(TrackKind::Audio) => self.audio.push(row.track),
                Some(TrackKind::Subtitle) => self.subtitles.push(row.track),
                None => {}
            }
        }
        let next = next + size;
        self.state = if next == count {
            State::Ready
        } else {
            State::Reading {
                next,
                count: Some(count),
            }
        };
    }
}

fn track_language(value: &[u8]) -> Option<String> {
    if value.is_empty()
        || value.len() > 15
        || !value
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    {
        return None;
    }
    std::str::from_utf8(value).ok().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(cache: &mut TrackCache) -> Vec<(u64, Request)> {
        let mut requests = Vec::new();
        cache.menu(TrackKind::Audio, |id, request| {
            requests.push((id, request));
            true
        });
        requests
    }

    fn answer(cache: &mut TrackCache, requests: &[(u64, Request)], count: i64) {
        // Deliver the count last and the rows in reverse order.
        for &(id, request) in requests.iter().rev() {
            let value = match request {
                Request::Count => Value::Integer(count),
                Request::Track(_, Field::Type) => Value::Text(b"audio"),
                Request::Track(_, Field::Codec) => Value::Text(b"aac"),
                Request::Track(index, Field::Id) => Value::Integer(index as i64 + 1),
                Request::Track(0, Field::Selected) => Value::Flag(true),
                _ => Value::Unavailable,
            };
            cache.reply(id, value);
        }
    }

    #[test]
    fn batches_are_bounded_ordered_and_only_advanced_by_an_open_menu() {
        let mut cache = TrackCache::default();
        let mut last = 0;
        for _ in 0..=MAX_TRACKS_SCANNED {
            let requests = open(&mut cache);
            if requests.is_empty() {
                break;
            }
            assert!(requests.len() <= 48);
            assert!(open(&mut cache).is_empty());
            for &(id, _) in &requests {
                assert!(id > last);
                last = id;
            }
            answer(&mut cache, &requests, i64::MAX);
            assert_eq!(cache.outstanding, 0);
        }
        assert!(matches!(cache.state, State::Ready));
        assert_eq!(cache.audio.len(), 64);
        for (index, track) in cache.audio.iter().enumerate() {
            assert_eq!(track.id, index as i64 + 1);
            assert_eq!(track.selected, index == 0);
            assert!(track.language.is_none() && !track.external);
        }
        assert!(matches!(
            cache.menu(TrackKind::Subtitle, |_, _| panic!("cache miss")),
            TrackList::Available {
                tracks: [],
                complete: true
            }
        ));
    }

    #[test]
    fn replacement_and_termination_discard_partial_and_late_results() {
        let mut cache = TrackCache::default();
        let first = open(&mut cache);
        answer(&mut cache, &first, 64);
        assert_eq!(cache.audio.len(), 3);
        let old = open(&mut cache);
        answer(&mut cache, &old[..4], 64);
        for _ in 0..3 {
            cache.invalidate();
            assert!(cache.audio.is_empty() && cache.batch.is_empty());
            assert!(open(&mut cache).is_empty());
        }
        answer(&mut cache, &old, 64);
        assert_eq!(cache.outstanding, 0);
        assert!(cache.audio.is_empty());
        let new = open(&mut cache);
        answer(&mut cache, &first, 64);
        answer(&mut cache, &new, 1);
        assert_eq!(cache.audio.len(), 1);
        cache.invalidate();
        assert!(cache.audio.is_empty() && cache.subtitles.is_empty());
        assert!(matches!(cache.state, State::Dirty));
    }

    #[test]
    fn missing_and_mismatched_metadata_never_admit_unsupported_tracks() {
        let mut cache = TrackCache::default();
        for (id, request) in open(&mut cache) {
            let value = match request {
                Request::Count => Value::Integer(3),
                Request::Track(_, Field::Type) => Value::Text(b"sub"),
                Request::Track(0, Field::Codec) => Value::Text(b"aac"),
                Request::Track(_, Field::Codec) => Value::Text(b"subrip"),
                Request::Track(1, Field::Id) => Value::Unavailable,
                Request::Track(_, Field::Id) => Value::Integer(3),
                Request::Track(_, Field::Language) => Value::Text(b"en-GB"),
                Request::Track(_, Field::External) => Value::Flag(true),
                Request::Track(_, Field::Selected) => Value::Unavailable,
            };
            cache.reply(id, value);
        }
        assert!(cache.audio.is_empty());
        assert_eq!(cache.subtitles.len(), 1);
        let track = &cache.subtitles[0];
        assert_eq!(track.language.as_deref(), Some("en-GB"));
        assert!(track.external && !track.selected);
    }

    #[test]
    fn failed_submission_or_count_stops_until_retry() {
        let mut cache = TrackCache::default();
        let mut accepted = Vec::new();
        let list = cache.menu(TrackKind::Audio, |id, request| {
            if accepted.len() == 2 {
                return false;
            }
            accepted.push((id, request));
            true
        });
        assert!(matches!(list, TrackList::Unavailable));
        answer(&mut cache, &accepted, 3);
        assert_eq!(cache.outstanding, 0);
        assert!(open(&mut cache).is_empty());
        cache.invalidate();
        for (id, _) in open(&mut cache) {
            cache.reply(id, Value::Unavailable);
        }
        assert!(matches!(cache.state, State::Unavailable));
        assert!(open(&mut cache).is_empty());
    }

    #[test]
    fn track_languages_allow_only_short_ascii_tags() {
        assert_eq!(track_language(b"pt-BR").as_deref(), Some("pt-BR"));
        for invalid in [b"".as_slice(), b"en\n", b"en_US", b"0123456789012345"] {
            assert_eq!(track_language(invalid), None);
        }
    }
}
