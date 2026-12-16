//! Bounded menu scans and one selected track per authorized external file.
#![forbid(unsafe_code)]

use super::AUDIO_DECODERS;

const MAX_TRACKS_SCANNED: i64 = 64;
// Five scalar properties per track. Leave room in the 64-event UI pass for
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
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    #[default]
    Unknown,
    Off,
    Track(i64),
}

impl Selection {
    // mpv returns the active ID or the literal "no" for aid/sid. An
    // unavailable or malformed property must never turn on the Off check.
    fn from_mpv(value: Value<'_>) -> Self {
        match value {
            Value::Text(b"no") => Self::Off,
            Value::Text(bytes) if bytes.len() <= 19 => std::str::from_utf8(bytes)
                .ok()
                .and_then(|s| s.parse().ok())
                .filter(|id| *id > 0)
                .map_or(Self::Unknown, Self::Track),
            _ => Self::Unknown,
        }
    }
}

pub(crate) enum TrackList<'a> {
    Unavailable,
    Available {
        tracks: &'a [MediaTrack],
        selection: Selection,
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
}

#[derive(Clone, Copy)]
pub(super) enum Request {
    Count,
    Selection(TrackKind),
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
            _ => {}
        }
    }
}

const FIELDS: [Field; 5] = [
    Field::Type,
    Field::Codec,
    Field::Id,
    Field::Language,
    Field::External,
];

// The add command selects the first matching stream. Snapshot exactly that
// stream before allowing another add, selection or replacement. Normal scans
// can still list other streams from the same container within the first 64.
pub(super) struct AddedTrack {
    pub(super) kind: TrackKind,
    row: Row,
    remaining: u8,
}

impl AddedTrack {
    // Menu batches start at 64. Only one add can be in flight and it owns
    // these IDs until every accepted request has replied, even after EOF.
    const BASE: u64 = 16;

    pub(super) fn owns(id: u64) -> bool {
        (Self::BASE..Self::BASE + FIELDS.len() as u64).contains(&id)
    }

    pub(super) fn start(kind: TrackKind, mut submit: impl FnMut(u64, Field) -> bool) -> Self {
        let mut remaining = 0;
        for (slot, field) in FIELDS.into_iter().enumerate() {
            if submit(Self::BASE + slot as u64, field) {
                remaining |= 1 << slot;
            }
        }
        Self {
            kind,
            row: Row::default(),
            remaining,
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.remaining == 0
    }

    pub(super) fn reply(&mut self, id: u64, value: Value<'_>) {
        if !Self::owns(id) {
            return;
        }
        let slot = id - Self::BASE;
        if self.remaining & (1 << slot) != 0 {
            self.remaining &= !(1 << slot);
            self.row.set(FIELDS[slot as usize], value);
        }
    }
}

#[derive(Default)]
struct Menu {
    rows: Vec<MediaTrack>,
    saved: usize,
    selection: Selection,
}

impl Menu {
    fn invalidate(&mut self) {
        self.rows.truncate(self.saved);
        self.selection = Selection::Unknown;
    }

    fn insert(&mut self, track: MediaTrack) {
        if !self.rows[..self.saved]
            .iter()
            .any(|saved| saved.id == track.id)
        {
            self.rows.push(track);
        }
    }
}

// The first three slots hold count, aid and sid. The rest describe rows.
const HEADER: usize = 3;
const SLOTS: u64 = u64::BITS as u64;
const _: () = assert!(
    FIELDS.len() <= u8::BITS as usize
        && AddedTrack::BASE + FIELDS.len() as u64 <= SLOTS
        && FIRST_BATCH_SIZE <= BATCH_SIZE
        && HEADER + BATCH_SIZE * FIELDS.len() <= u64::BITS as usize
);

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
    audio: Menu,
    subtitles: Menu,
}

impl TrackCache {
    pub(super) fn reset(&mut self) {
        self.audio.saved = 0;
        self.subtitles.saved = 0;
        self.invalidate();
    }

    pub(super) fn remember(&mut self, added: AddedTrack) {
        if !added.complete() {
            return;
        }
        let row = added.row;
        if !row.track.external
            || row.kind != Some(added.kind)
            || row.codec != row.kind
            || row.track.id <= 0
        {
            return;
        }
        let menu = match added.kind {
            TrackKind::Audio => &mut self.audio,
            TrackKind::Subtitle => &mut self.subtitles,
        };
        menu.invalidate();
        if menu.saved < super::MAX_EXTERNAL_TRACKS_PER_KIND {
            menu.insert(row.track);
            menu.saved = menu.rows.len();
        }
    }

    pub(super) fn invalidate(&mut self) {
        // Keep authorized selections across menu refreshes. Drain old replies
        // before another scan so invalidations cannot pile up requests.
        self.state = State::Dirty;
        self.batch.clear();
        self.audio.invalidate();
        self.subtitles.invalidate();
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
        let menu = match kind {
            TrackKind::Audio => &self.audio,
            TrackKind::Subtitle => &self.subtitles,
        };
        TrackList::Available {
            tracks: &menu.rows,
            selection: menu.selection,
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
                let header = [
                    Request::Count,
                    Request::Selection(TrackKind::Audio),
                    Request::Selection(TrackKind::Subtitle),
                ];
                for (slot, request) in header.into_iter().enumerate() {
                    if !submit(base + slot as u64, request) {
                        return false;
                    }
                    self.outstanding |= 1 << slot;
                }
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
                let slot = HEADER + row * FIELDS.len() + column;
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
        } else if slot == 1 {
            self.audio.selection = Selection::from_mpv(value);
        } else if slot == 2 {
            self.subtitles.selection = Selection::from_mpv(value);
        } else {
            let field = slot as usize - HEADER;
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
                Some(TrackKind::Audio) => self.audio.insert(row.track),
                Some(TrackKind::Subtitle) => self.subtitles.insert(row.track),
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
                Request::Selection(TrackKind::Audio) => Value::Text(b"1"),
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
        assert_eq!(cache.audio.rows.len(), 64);
        assert_eq!(cache.audio.selection, Selection::Track(1));
        for (index, track) in cache.audio.rows.iter().enumerate() {
            assert_eq!(track.id, index as i64 + 1);
            assert!(track.language.is_none() && !track.external);
        }
        assert!(matches!(
            cache.menu(TrackKind::Subtitle, |_, _| panic!("cache miss")),
            TrackList::Available {
                tracks: [],
                complete: true,
                ..
            }
        ));
    }

    #[test]
    fn external_choices_survive_full_scans_without_duplicates_or_crossing_files() {
        let mut cache = TrackCache::default();
        for track_id in [2, 3, 4, 100, 101] {
            let mut fields = Vec::new();
            let mut added = AddedTrack::start(TrackKind::Audio, |id, field| {
                fields.push((id, field));
                true
            });
            assert_eq!(fields.len(), 5);
            for (id, field) in fields.into_iter().rev() {
                let value = match field {
                    Field::Type => Value::Text(b"audio"),
                    Field::Codec => Value::Text(b"aac"),
                    Field::Id => Value::Integer(track_id),
                    Field::External => Value::Flag(true),
                    Field::Language => Value::Unavailable,
                };
                added.reply(id, value);
            }
            cache.remember(added);
        }
        for _ in 0..2 {
            cache.invalidate();
            for _ in 0..=MAX_TRACKS_SCANNED {
                let requests = open(&mut cache);
                if requests.is_empty() {
                    break;
                }
                answer(&mut cache, &requests, 200);
            }
            assert!(matches!(cache.state, State::Ready));
            // IDs 2, 3 and 4 also appeared in the scan. Only ID 100 is extra.
            assert_eq!(cache.audio.rows.len(), 65);
            let external: Vec<_> = cache
                .audio
                .rows
                .iter()
                .filter(|t| t.external)
                .map(|t| t.id)
                .collect();
            assert_eq!(external, [2, 3, 4, 100]);
        }
        cache.reset();
        assert!(cache.audio.rows.is_empty());
        assert_eq!(cache.audio.selection, Selection::Unknown);
    }

    #[test]
    fn subtitle_off_requires_an_explicit_native_no() {
        let mut cache = TrackCache::default();
        for (value, expected) in [
            (Value::Text(b"83"), Selection::Track(83)),
            (Value::Text(b"no"), Selection::Off),
            (Value::Unavailable, Selection::Unknown),
            (Value::Text(b"0"), Selection::Unknown),
        ] {
            cache.invalidate();
            let mut requests = open(&mut cache);
            let Some(index) = requests.iter().position(|(_, request)| {
                matches!(request, Request::Selection(TrackKind::Subtitle))
            }) else {
                panic!("missing sid request");
            };
            let (id, _) = requests.remove(index);
            cache.reply(id, value);
            answer(&mut cache, &requests, 84);
            assert!(cache.subtitles.rows.is_empty());
            assert_eq!(cache.subtitles.selection, expected);
        }
    }

    #[test]
    fn replacement_and_termination_discard_partial_and_late_results() {
        let mut cache = TrackCache::default();
        let first = open(&mut cache);
        answer(&mut cache, &first, 64);
        assert_eq!(cache.audio.rows.len(), 3);
        let old = open(&mut cache);
        answer(&mut cache, &old[..4], 64);
        for _ in 0..3 {
            cache.invalidate();
            assert!(cache.audio.rows.is_empty() && cache.batch.is_empty());
            assert!(open(&mut cache).is_empty());
        }
        answer(&mut cache, &old, 64);
        assert_eq!(cache.outstanding, 0);
        assert!(cache.audio.rows.is_empty());
        let new = open(&mut cache);
        answer(&mut cache, &first, 64);
        answer(&mut cache, &new, 1);
        assert_eq!(cache.audio.rows.len(), 1);
        cache.invalidate();
        assert!(cache.audio.rows.is_empty() && cache.subtitles.rows.is_empty());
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
                Request::Selection(_) => Value::Unavailable,
            };
            cache.reply(id, value);
        }
        assert!(cache.audio.rows.is_empty());
        assert_eq!(cache.subtitles.rows.len(), 1);
        let track = &cache.subtitles.rows[0];
        assert_eq!(track.language.as_deref(), Some("en-GB"));
        assert!(track.external);
        assert_eq!(cache.subtitles.selection, Selection::Unknown);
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
