//! The radio view (T6a, S9): one list of sections over the station
//! directory, navigated with the keys the rest of the interface already
//! uses.
//!
//! The view is a pure state machine: it holds the loaded indexes (countries,
//! tags), the user's own country, the preference store, the one catalog slot
//! for the place or tag currently loaded, and the cursor and filter of the
//! focused list. It never touches the network — the caller loads what a
//! section asks for (a country's stations, a tag's stations) and hands it
//! back through [`RadioView::set_catalog`] — and it never plays on its own:
//! `enter` on a station answers [`RadioOutcome::Play`] and `a` answers
//! [`RadioOutcome::Queue`], and the shell — which owns the queue and the
//! player — carries them out (T6c). One key more: `i` on a station the codec
//! filter rejected answers [`RadioOutcome::ReportIssue`], and the shell turns
//! that into a prefilled bug report the browser opens (S3, issue #19);
//! nothing here posts anything.
//!
//! The sections, in order and only when they have content: browse all
//! countries, the pinned places (`★ Germany`), the stations that belong to
//! no country, and browse genres & tags — the user's own country is the
//! first row of the countries list (S2), not a section of the top — and
//! below them, behind a dotted rule that closes the list above and
//! under their own collapsible block, the favourites (`★ Name [codec] ·
//! CC`) (S5, revised in #22, radio-folds S2). Each *place* below the sections lists its own stations
//! (`Name [128k] · CC`) and nothing else: the top is
//! a section list and never shows station rows, and a place's answer renders
//! only in that exact place (S9), with stations the codec filter rejects
//! marked so the user can tell before pressing enter.
//!
//! Station identity is never raw string equality: marking goes through
//! [`RadioStore`]'s toggles, which decide on [`station_key`] alone.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, List, ListItem, ListState, Paragraph};

use crate::radio::cliamp::{Channel, Listeners, Song};
use crate::radio::client::{Country, Order, State, Station, Tag};
use crate::radio::directory::{is_playable_codec, is_playable_station, refusal, refusal_for};
use crate::radio::store::{Favorite, Pinned, RadioStore, Toggled, station_key};

use super::blocks::{self, Folds};
use super::plural;
use super::rowtext::{listeners, listening, live, note, starred, station_label, tail};
use super::theme::Theme;
use super::{ListRow, PlayState, RowMark, centered, digits, draw_empty, list_row};

/// What one key press asked the shell to do with the radio view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RadioOutcome {
    /// The key moved radio state; the shell only redraws.
    Handled,
    /// The view closed itself (`R`, or `esc` from the top level).
    Close,
    /// `tab` left the radio for the queue.
    ToQueue,
    /// `enter` on a playable station (T6c): the shell queues the station
    /// and starts it, the way `enter` on a queue row plays from that row.
    /// A station the codec filter rejects is never handed over (S8).
    Play {
        /// The stream URL the directory listed (`url_resolved`).
        url: String,
        /// The station's own, user-facing name.
        name: String,
        /// Whether the station is one the user configured in `radio.toml` —
        /// a hand-added `[[station]]` or a favourite. Only a configured
        /// station's URL is resolved before playing, so a wrapper that lists
        /// songs opens as a finite list of them (cliamp S1, S2); a directory
        /// station always plays live, untouched (S6).
        configured: bool,
    },
    /// `a` on a playable station (T6c): the shell appends the station to
    /// the queue without starting it, and the view stays open.
    Queue {
        /// The stream URL the directory listed (`url_resolved`).
        url: String,
        /// The station's own, user-facing name.
        name: String,
    },
    /// `i` on a catalog station the codec filter rejected (S3, issue #19):
    /// the facts a prefilled bug report carries, gathered from the station
    /// and the directory's [`refusal`]. The view builds only the facts; the
    /// shell — which knows the version and the platform — builds the URL and
    /// hands it to the browser. Nothing is ever posted; the human reads the
    /// draft and submits it.
    ReportIssue {
        /// The issue's title, naming the station.
        title: String,
        /// The issue's body: the station's name, codec and `url_resolved`,
        /// and the reason the directory refused it.
        body: String,
    },
    /// `enter` on a cliamp song (issue #48, S3): the channel's songs, in
    /// the service's order, handed to the shell to queue as file entries —
    /// the URL is the path, the cache resolver fetches it — with the player
    /// starting at the selected one. Never a live station (S3): the
    /// transport shows a position, not `● live`.
    PlaySongs {
        /// The channel's songs, in the service's order.
        songs: Vec<Song>,
        /// The selected song's index within `songs`.
        from: usize,
    },
    /// `a` on a cliamp song (issue #48, S3): that one song handed to the
    /// shell to queue as a file entry, without starting anything and
    /// without leaving the view.
    QueueSong {
        /// The song's URL — its identity, and the path the resolver caches.
        url: String,
        /// The song's title, for the queue row's display name.
        title: String,
    },
    /// `f` on a cliamp song (the author's storage split): the song is a
    /// track, and its mark belongs in the saved store's `library.toml` —
    /// a file the shell owns and writes, never the view. The shell
    /// toggles the mark and hands the star back through
    /// [`RadioView::set_favourite_songs`].
    MarkSong {
        /// The song as the row carries it: its URL is the mark's path, and
        /// its metadata is what the entry keeps so the song stays nameable
        /// from the file alone.
        song: Song,
    },
    /// The line a cliamp `f` leaves for the status bar (the author's
    /// flow): the mark itself already lives in the view's store and saves
    /// with the rest; the line only confirms it — what was marked, that it
    /// came off, or why a channel without a live stream cannot be marked.
    Status {
        /// The line, ready to stand on the shell's status bar.
        line: String,
    },
    /// Not a radio key: the rest of the keymap may have it.
    Pass,
}

/// Where in the radio the view stands. Every level below [`Place::Top`] was
/// reached by `enter` and is left by `esc`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The section list.
    Top,
    /// The country index (`Browse all countries`, or `N`). Its first row
    /// is the user's own country, `<country> (near you)`, when one is
    /// known (S2); opening it is the country place, whose regions stand
    /// above the stations.
    Countries,
    /// The tag index (`Browse genres & tags`).
    Tags,
    /// The stations that belong to no country: the ones the user added by
    /// hand, and favourites saved without a `countrycode`. The user's own
    /// data, so it is never a directory request.
    NoCountry,
    /// The stations of one country, or of one of its regions.
    Country {
        /// ISO 3166-1 code.
        code: String,
        /// Display name.
        name: String,
        /// Region within the country; empty for the country itself.
        state: String,
    },
    /// The stations of one tag.
    Tag {
        /// The tag's name.
        name: String,
    },
    /// The stations whose name matches, asked of the directory by the
    /// search box (`/`): any country, in the order the view loads places
    /// in (S9, issue #15). It is a station place like a country or a tag —
    /// its answer renders only here — but `enter` never walks into it from
    /// a row: the search box opens it, and `esc` returns to wherever that
    /// was.
    Search {
        /// The name the directory is asked for.
        name: String,
    },
    /// The cliamp section (issue #48, S1): the channels of the cliamp
    /// radio service, shown first at the top when the config shows the
    /// section at all. Its channels list from the service, never the
    /// directory.
    Cliamp,
    /// One cliamp channel's songs (issue #48, S2): a finite playlist of
    /// files, in the service's order — never a live station (S3).
    CliampChannel {
        /// The channel's id, as `/stations` names it.
        id: String,
        /// The channel's display name.
        name: String,
    },
}

/// What one visible row is. Station rows carry enough to mark and toggle
/// them through the store; place rows carry where `enter` goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// `Browse all countries`.
    BrowseCountries,
    /// `Browse genres & tags`.
    BrowseTags,
    /// `my stations`: the place holding the user's own stations that
    /// belong to no country (S4). It opens [`Place::NoCountry`].
    BrowseNoCountry,
    /// `Use my location`: the country question, shown while the store has
    /// no answer. `y` on the row stores the detected country, `n` stores
    /// the decline; no modal of its own (T6b, S5).
    AskCountry {
        /// The ISO 3166-1 code the locale yields, stored on `y`.
        code: String,
    },
    /// The user's own country.
    NearYou {
        /// ISO 3166-1 code.
        code: String,
    },
    /// A pinned country or region.
    Pinned {
        /// ISO 3166-1 code.
        code: String,
        /// Display name.
        name: String,
        /// Region within the country; empty for the country itself.
        state: String,
    },
    /// One country of the index.
    Country {
        /// ISO 3166-1 code.
        code: String,
        /// Display name.
        name: String,
    },
    /// One region of the user's own country, from `/states/<home>/`
    /// (T6d, S5). It opens the region's stations like a country does and
    /// pins through [`Pinned`] with the region in `state`.
    Region {
        /// ISO 3166-1 code of the country the region is in.
        code: String,
        /// The country's display name.
        name: String,
        /// The region's name.
        state: String,
    },
    /// One tag of the index.
    Tag {
        /// The tag's name.
        name: String,
    },
    /// One station of the loaded catalog. `playable` is the codec filter's
    /// answer: a station it rejects is marked on screen and never queues.
    CatalogStation {
        /// The station as the directory listed it.
        station: Station,
        /// Whether the codec filter would let it play.
        playable: bool,
    },
    /// One hand-added station.
    AddedStation {
        /// The name the user gave it.
        name: String,
        /// The stream URL; the identity is [`station_key`] of this.
        url: String,
    },
    /// One favourited station, as the store keeps it.
    FavoriteStation {
        /// The stored favourite.
        favorite: Favorite,
    },
    /// `cliamp radio`: the section row at the top (issue #48, S1). It
    /// opens [`Place::Cliamp`].
    BrowseCliamp,
    /// One channel of the cliamp section (issue #48, S2): the channel's
    /// name as the label and its song count as the row's dim fact. The
    /// listeners belong to the live row now (issue #68).
    CliampChannel {
        /// The channel as `/stations` listed it.
        channel: Channel,
    },
    /// The first row of one cliamp channel's place (issue #68): the
    /// channel's live stream, unnumbered above its songs, labelled
    /// `Name — live` and carrying the `●` listener count as its fact.
    /// `enter` plays the stream through the shell's station path —
    /// `● live`, the ICY title, the HLS refusal — never the first song
    /// (S3), and the playing marker lands on it like on any station row.
    CliampLive {
        /// The channel as `/stations` listed it; its `stream` is what
        /// `enter` plays.
        channel: Channel,
    },
    /// One song of a cliamp channel (issue #48, S2, S3): a finite remote
    /// track, played and queued as a file whose identity is its URL.
    CliampSong {
        /// The song as `/<id>/tracks` listed it.
        song: Song,
    },
    /// The dotted rule that closes the list of sections above the
    /// favourites (S5, revised in #22). Display only: no number, and the
    /// cursor never rests on it.
    Rule,

    /// A collapsible block row (radio-folds, S1): a title that opens and
    /// closes the rows under it, read `▸ <title>` while folded and
    /// `▾ <title>` while expanded. It is a control — the cursor rests on
    /// it, `enter` and `space` toggle the fold, `f`, `a` and `i` do
    /// nothing — yet it takes no number (like the cliamp live row): it
    /// labels the rows it heads, it is not one.
    Block {
        /// The block's title.
        title: String,
        /// Whether the block sits folded: its rows are emitted only while
        /// it is not.
        folded: bool,
        /// The key this session remembers the fold under: per block and
        /// per place, never written to disk (S2).
        key: String,
    },
}

impl RowKind {
    /// Whether the cursor may rest on the row and its number counts: the
    /// dotted rule is display only — there is nothing to act on, so the
    /// navigation never lands on it. A collapsible block row is a control
    /// (S1): the cursor may rest on it, and its keys act on the fold.
    #[must_use]
    fn selectable(&self) -> bool {
        !matches!(self, RowKind::Rule)
    }

    /// Whether the row takes a number in the list: every selectable row
    /// except the cliamp live row (issue #68) and a collapsible block row
    /// (S1). Both stand above the rows they label, so those keep counting
    /// from one — and folding such a block leaves no gap behind (S1).
    #[must_use]
    fn numbered(&self) -> bool {
        self.selectable() && !matches!(self, RowKind::CliampLive { .. } | RowKind::Block { .. })
    }
}

/// One visible row: what it says, the dim fact against the right edge and
/// what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The row's visible label — what the filter matches against.
    pub label: String,
    /// The dim note against the right edge, when there is one.
    pub fact: String,
    /// What the row is.
    pub kind: RowKind,
}

/// The order overlay's rows, in display order: the label and the
/// [`Order`] it applies.
const ORDER_ROWS: [(&str, Order); 5] = [
    ("Most Voted", Order::Votes),
    ("Most Listened", Order::ClickCount),
    ("Trending", Order::ClickTrend),
    ("By Name", Order::Name),
    ("Random", Order::Random),
];

/// The radio view. Build it with [`RadioView::new`] over the loaded indexes
/// and the preference store, or [`RadioView::empty`] when nothing is loaded
/// yet; the sections appear only when they have content.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the view: whether the filter\n    is being typed, whether the wired view wants its browse rows before\n    their indexes load, whether the store changed since the last save ask,\n    and whether ctrl-r asked for a refresh; bundling them would obscure each"
)]
#[derive(Debug)]
pub struct RadioView {
    /// The station preferences: favourites, pins, hand-added stations and
    /// the opt-in country. The view owns it and marks through it, so the
    /// caller reads the changes back with [`RadioView::store`] and saves.
    store: RadioStore,
    /// The country index, as `/countries` answered.
    countries: Vec<Country>,
    /// The user's own country's regions, as `/states/<home>/` answered
    /// (T6d, now S2).
    states: Vec<State>,
    /// Whether the state index has answered, loaded or empty (S2): the
    /// near-you row of the countries list says the region count when the
    /// index answered and nothing before, even though an empty answer is
    /// still an answer.
    states_answered: bool,
    /// The tag index, as `/tags` answered.
    tags: Vec<Tag>,
    /// The user's own ISO 3166-1 code, when `country::detect` and the
    /// store's `country` agree that there is one (S5). The caller resolves
    /// that once and hands the answer in.
    own_country: Option<String>,
    /// The stations of the place [`Self::catalog_place`] names — the one
    /// catalog slot. Replaced whole by [`RadioView::set_catalog`], never
    /// merged, and dropped by every move to another place.
    catalog: Vec<Station>,
    /// The place [`Self::catalog`] is the answer to, when one is held
    /// (S9): its rows render only in exactly that place — code, name and
    /// region together — never at the top, in a sibling place or in the
    /// parent.
    catalog_place: Option<Place>,
    /// The place whose directory request is in flight, when one is: the
    /// waiting fact (S10). The wiring sets it when a request starts and
    /// clears it when the answer or the error lands, so an empty place
    /// can say it is loading instead of that there is nothing here.
    pending: Option<Place>,
    /// Where the view stands.
    place: Place,
    /// The places `enter` went through, most recent first: what `esc`
    /// returns to.
    stack: Vec<Place>,
    /// The selected row of the visible list.
    cursor: usize,
    /// The filter text typed after `F`, or after `/` in the two index
    /// places (S3).
    filter: String,
    /// Whether printable keys type into the filter (between `F` — or `/` in
    /// the two index places, S3 — and `enter`).
    typing: bool,
    /// The name typed into the search box after `/` in a station place (S3
    /// keeps `/` in the two index places on the filter): what `enter` hands
    /// the directory (S9, issue #15). Never the filter — a search is one
    /// request for a name, not a narrowing of the list already loaded.
    query: String,
    /// Whether printable keys type into the search box (between `/` in a
    /// station place and `enter`).
    naming: bool,
    /// The order a place's stations are loaded in.
    order: Order,
    /// The order overlay's cursor while it is open; `None` when it is not.
    order_card: Option<usize>,
    /// Whether the two browse rows show before their indexes load: the
    /// wired view wants them from the start (T6b); the bare constructors
    /// keep the sections appearing only with content.
    browse_rows: bool,
    /// The country the locale yields, while the store has no answer: the
    /// `Use my location` row stands on it (S5, T6b).
    country_ask: Option<String>,
    /// Whether the store changed since the last save ask: the wiring reads
    /// this and persists the file.
    dirty: bool,
    /// Whether `ctrl-r` asked the caller for a fresh directory, not yet
    /// taken.
    refresh_wanted: bool,
    /// How many rows of the list the last render showed (issue #38): the
    /// page `pgdn`/`pgup` and `ctrl+d`/`ctrl+u` move the cursor over. The
    /// render sets it — a view never drawn keeps a default page, so the
    /// keys never jump into the dark either way.
    page: std::cell::Cell<usize>,
    /// The station the shell says the transport stands on — or, since issue
    /// #59, the song — and the state its rows draw (issue #53): `▶` while it
    /// plays, `■` once a station's stream stopped — a live stream cannot
    /// pause. The shell owns the fact — the queue and the player are its —
    /// and hands it in through [`RadioView::set_playing`] on every tick and
    /// after every radio key; the view knows nothing about players and only
    /// renders what it was told. The identity is the URL as the queue
    /// carries it: a station's stream URL, a song's URL (its file path).
    /// `None` — a local file, or nothing at all — marks no row.
    playing: Option<(String, PlayState)>,
    /// Whether the cliamp section shows at the top (issue #48, S1): the
    /// `[radio] cliamp` switch, shown unless the config hides it. The
    /// shell decides once, from the config, and hands it in.
    cliamp_enabled: bool,
    /// The channels of the cliamp section, as `/stations` answered (S2).
    /// Like the two indexes: replaced whole, reused on every visit.
    cliamp_channels: Vec<Channel>,
    /// The listeners of those channels, as `/statistics` answered (S2).
    /// Empty when it has not answered or failed — the channels then list
    /// without their `●` counts (S4).
    cliamp_listeners: Vec<Listeners>,
    /// The songs of the channel place [`Self::cliamp_songs_place`] names —
    /// the one cliamp song slot, the catalog slot's sibling (S2). Replaced
    /// whole, dropped by every move to another place, rendered only in
    /// exactly its place.
    cliamp_songs: Vec<Song>,
    /// The place [`Self::cliamp_songs`] is the answer to, when one is held.
    cliamp_songs_place: Option<Place>,
    /// The song paths the shell says the saved store marks (`library.toml`,
    /// the author's storage split): a cliamp song row whose URL is here
    /// draws its `★`. The shell owns the file and hands the list in at the
    /// view's birth and after every song toggle; the view never reads the
    /// store and never guesses the star.
    favourite_songs: Vec<String>,
    /// The fold of every collapsible block seen this session, keyed per
    /// block and per place (radio-folds, S2): folding Mexico's regions says
    /// nothing about another country's. A key the memory does not hold
    /// answers the block's own default; the memory itself is the view's,
    /// never the store's — folding is never written to disk.
    folds: Folds,
}

impl RadioView {
    /// A radio view over the given indexes, store and own country. The
    /// indexes may be empty — the sections simply do not appear.
    #[must_use]
    pub fn new(
        store: RadioStore,
        countries: Vec<Country>,
        tags: Vec<Tag>,
        own_country: Option<String>,
    ) -> Self {
        Self {
            store,
            countries,
            states: Vec::new(),
            states_answered: false,
            tags,
            own_country,
            catalog: Vec::new(),
            catalog_place: None,
            pending: None,
            place: Place::Top,
            stack: Vec::new(),
            cursor: 0,
            filter: String::new(),
            typing: false,
            query: String::new(),
            naming: false,
            order: Order::default(),
            order_card: None,
            browse_rows: false,
            country_ask: None,
            dirty: false,
            refresh_wanted: false,
            page: std::cell::Cell::new(10),
            playing: None,
            cliamp_enabled: true,
            cliamp_channels: Vec::new(),
            cliamp_listeners: Vec::new(),
            cliamp_songs: Vec::new(),
            cliamp_songs_place: None,
            favourite_songs: Vec::new(),
            folds: Folds::default(),
        }
    }

    /// A radio view with nothing loaded: no sections, an empty index, no
    /// "near you" row. The shell opens this on `R` until the directory and
    /// the store are wired in.
    #[must_use]
    pub fn empty() -> Self {
        Self::new(RadioStore::default(), Vec::new(), Vec::new(), None)
    }

    /// Sets the catalog to the stations of `place`, in the order the
    /// caller loaded them. The answer belongs to the place that asked
    /// (S9): its rows render only while the view stands in exactly that
    /// place, never at the top, in a sibling or in the parent. Entering
    /// another place drops it ([`RadioView::open_place`]).
    pub fn set_catalog(&mut self, place: Place, stations: Vec<Station>) {
        self.catalog = stations;
        self.catalog_place = Some(place);
        self.clamp();
    }

    /// Appends one more page of `place`'s stations (S1). Only the place the
    /// pages were asked for grows: the first page of a place opens its slot,
    /// and a page for another place never lands in it (S9).
    pub fn append_catalog(&mut self, place: Place, stations: Vec<Station>) {
        if self.catalog_place.as_ref() != Some(&place) {
            self.set_catalog(place, stations);
            return;
        }
        self.catalog.extend(stations);
        self.clamp();
    }

    /// The place the catalog slot's answer belongs to, when one is held.
    #[must_use]
    pub fn catalog_place(&self) -> Option<&Place> {
        self.catalog_place.as_ref()
    }

    /// Marks a directory request as in flight for `place`, or clears the
    /// waiting fact with `None` when the answer or the error lands (S10).
    pub fn set_loading(&mut self, place: Option<Place>) {
        self.pending = place;
    }

    /// The place whose directory request is in flight, when one is (S10).
    #[must_use]
    pub fn pending_place(&self) -> Option<&Place> {
        self.pending.as_ref()
    }

    /// Says which entry the transport stands on, and in which state (S15,
    /// issue #32, issue #53, issue #59): the shell owns that fact and
    /// refreshes it on every tick and after every radio key. `None` — a
    /// local file standing there, or nothing at all — marks no row. The
    /// view never guesses: it marks exactly the entry it was told, wherever
    /// its row appears — `▶` while it plays, `■` once a station stopped.
    pub fn set_playing(&mut self, playing: Option<(String, PlayState)>) {
        self.playing = playing;
    }

    /// Sets whether the cliamp section shows at the top (issue #48, S1):
    /// the `[radio] cliamp` switch decides; shown unless it says `false`.
    /// No clamp: the section is the top's first row, so hiding it shifts
    /// every row up one and the cursor keeps the same kind of row under
    /// it — the fixture that starts on the favourites' rule keeps it.
    pub fn set_cliamp_enabled(&mut self, cliamp: bool) {
        self.cliamp_enabled = cliamp;
    }

    /// Replaces the cliamp channels, as `/stations` answered (S2). An
    /// empty answer is still an answer: the section stays and lists
    /// nothing (S4).
    pub fn set_cliamp_channels(&mut self, channels: Vec<Channel>) {
        self.cliamp_channels = channels;
        self.clamp();
    }

    /// The song paths the saved store marks, handed in by the shell (the
    /// author's storage split): a cliamp song is a track, its mark lives in
    /// `library.toml`, and the file is the shell's to write — the view only
    /// draws the star it is told, the way it draws the playing marker.
    pub fn set_favourite_songs(&mut self, paths: Vec<String>) {
        self.favourite_songs = paths;
        self.clamp();
    }

    /// Replaces the cliamp listeners, as `/statistics` answered (S2). An
    /// empty answer still answers: the channels list without their `●`
    /// counts (S4).
    pub fn set_cliamp_listeners(&mut self, listeners: Vec<Listeners>) {
        self.cliamp_listeners = listeners;
        self.clamp();
    }

    /// Sets the cliamp songs of `place`, in the service's order (S2). The
    /// answer belongs to the place that asked: its rows render only while
    /// the view stands in exactly that place, never in a sibling channel.
    pub fn set_cliamp_songs(&mut self, place: Place, songs: Vec<Song>) {
        self.cliamp_songs = songs;
        self.cliamp_songs_place = Some(place);
        self.clamp();
    }

    /// The place the cliamp songs slot's answer belongs to, when one is
    /// held.
    #[must_use]
    pub fn cliamp_songs_place(&self) -> Option<&Place> {
        self.cliamp_songs_place.as_ref()
    }

    /// Replaces the country index, as `/countries` answered (T6b). An
    /// empty answer is still an answer: the section stays, its count says
    /// zero.
    pub fn set_countries(&mut self, countries: Vec<Country>) {
        self.countries = countries;
        self.clamp();
    }

    /// Replaces the tag index, as `/tags` answered (T6b).
    pub fn set_tags(&mut self, tags: Vec<Tag>) {
        self.tags = tags;
        self.clamp();
    }

    /// Replaces the home country's state index, as `/states/<home>/`
    /// answered (T6d). The rows render inside the country place, above its
    /// stations; an empty answer is still an answer.
    pub fn set_states(&mut self, states: Vec<State>) {
        self.states = states;
        self.states_answered = true;
        self.clamp();
    }

    /// Shows the two browse rows before their indexes load, so the
    /// sections can be entered and the loading can start lazily (T6b).
    pub fn show_browse_rows(&mut self) {
        self.browse_rows = true;
    }

    /// Sets the country the locale yields while the store has no answer
    /// (S5, T6b). `Some` shows the one `Use my location` row, answered
    /// with `y`/`n` right on it; `None` — the locale yields no country —
    /// shows no row and nothing else is gated on it.
    pub fn ask_country(&mut self, detected: Option<String>) {
        self.country_ask = detected;
    }

    /// Whether the store changed since the last save ask, taking the ask:
    /// the wiring saves the file when this answers true (T6b).
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Where the view stands.
    #[must_use]
    pub fn place(&self) -> &Place {
        &self.place
    }

    /// The order a place's stations are loaded in, as the order overlay set
    /// it last.
    #[must_use]
    pub const fn order(&self) -> Order {
        self.order
    }

    /// The preference store the view marks through.
    #[must_use]
    pub const fn store(&self) -> &RadioStore {
        &self.store
    }

    /// The selected row of the visible list, counted from zero.
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Whether the order overlay is open.
    #[must_use]
    pub const fn order_open(&self) -> bool {
        self.order_card.is_some()
    }

    /// The order overlay's focused row, counted from zero.
    #[must_use]
    pub fn order_cursor(&self) -> usize {
        self.order_card.unwrap_or(0)
    }

    /// Whether a filter is being typed or is applied to the focused list.
    #[must_use]
    pub const fn filtering(&self) -> bool {
        self.typing || !self.filter.is_empty()
    }

    /// Whether printable keys are typing into the filter right now.
    #[must_use]
    pub const fn typing(&self) -> bool {
        self.typing
    }

    /// The text in the search box, as it stands.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Whether printable keys are typing into the search box right now.
    #[must_use]
    pub const fn naming(&self) -> bool {
        self.naming
    }

    /// Whether `ctrl-r` asked for a fresh directory, taking the ask: a
    /// second call answers `false` until `ctrl-r` is pressed again.
    pub fn take_refresh_request(&mut self) -> bool {
        std::mem::take(&mut self.refresh_wanted)
    }

    /// The visible rows of the focused list, filter applied, in order.
    #[must_use]
    pub fn visible_rows(&self) -> Vec<Row> {
        let needle = self.filter.to_lowercase();
        self.rows()
            .into_iter()
            .filter(|row| needle.is_empty() || fuzzy(&needle, &row.label.to_lowercase()))
            .collect()
    }

    /// The labels of the visible rows, in order.
    #[must_use]
    pub fn labels(&self) -> Vec<String> {
        self.visible_rows()
            .into_iter()
            .map(|row| row.label)
            .collect()
    }

    /// The row the cursor stands on, if the list has one: the dotted rule
    /// answers `None` — there is nothing to act on — while a block row
    /// answers itself, its keys acting on the fold (S1).
    #[must_use]
    pub fn selection(&self) -> Option<Row> {
        let row = self.visible_rows().into_iter().nth(self.cursor)?;
        row.kind.selectable().then_some(row)
    }

    /// Why the station under the cursor cannot play, when it is a catalog
    /// station the codec filter rejected: the directory's own refusal
    /// ([`crate::radio::directory::refusal`]) — the same reason `✗` marked
    /// the row with (S1, issue #19). Every other row kind answers `None`:
    /// favourites and hand-added stations skip the filter by design, so
    /// their playing is never a refusal, a playable station has none to
    /// give, and a block row raises or lowers, it never refuses.
    #[must_use]
    pub fn selected_refusal(&self) -> Option<String> {
        let row = self.selection()?;
        match row.kind {
            RowKind::CatalogStation {
                station,
                playable: false,
            } => refusal(&station),
            RowKind::FavoriteStation { favorite } => favorite_refusal(&favorite),
            RowKind::AddedStation { url, .. } => added_refusal(&url),
            _ => None,
        }
    }

    /// Applies one key press. Keys the view does not own answer
    /// [`RadioOutcome::Pass`] and still reach the rest of the keymap, so
    /// the volume and `q` keep working over the radio — and `space` too,
    /// unless it stands on a block row, where it folds or unfolds (S1).
    #[must_use]
    pub fn key(&mut self, event: KeyEvent) -> RadioOutcome {
        if self.order_card.is_some() {
            self.order_key(event.code);
            return RadioOutcome::Handled;
        }
        if self.naming {
            self.naming_key(event.code);
            return RadioOutcome::Handled;
        }
        if self.typing {
            self.typing_key(event.code);
            return RadioOutcome::Handled;
        }
        match event.code {
            KeyCode::Char('R') => RadioOutcome::Close,
            KeyCode::Esc | KeyCode::Backspace => {
                if !self.filter.is_empty() {
                    self.filter.clear();
                    self.clamp();
                    RadioOutcome::Handled
                } else if self.back() {
                    RadioOutcome::Handled
                } else {
                    RadioOutcome::Close
                }
            }
            KeyCode::Tab => RadioOutcome::ToQueue,
            KeyCode::Char('j') | KeyCode::Down => {
                self.select_next();
                RadioOutcome::Handled
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.select_prev();
                RadioOutcome::Handled
            }
            KeyCode::Char('g') | KeyCode::Home => {
                self.select_first();
                RadioOutcome::Handled
            }
            KeyCode::Char('G') | KeyCode::End => {
                self.select_last();
                RadioOutcome::Handled
            }
            KeyCode::Enter => self.enter(),
            KeyCode::Char(' ') => self.toggle_block_or_pass(),
            KeyCode::Char('a') => self.append_station(),
            // The paging keys (issue #38): `pgdn`/`pgup` and
            // `ctrl+d`/`ctrl+u` a page of the rendered rows at a time;
            // `home`/`end` share `g`/`G`'s arms above.
            KeyCode::PageDown => {
                self.page_step(true);
                RadioOutcome::Handled
            }
            KeyCode::PageUp => {
                self.page_step(false);
                RadioOutcome::Handled
            }
            KeyCode::Char('d') if event.modifiers.contains(KeyModifiers::CONTROL) => {
                self.page_step(true);
                RadioOutcome::Handled
            }
            KeyCode::Char('u') if event.modifiers.contains(KeyModifiers::CONTROL) => {
                self.page_step(false);
                RadioOutcome::Handled
            }
            // The index lists are lists of places, not of stations (S3):
            // `/` there opens the filter over that list, exactly what `F`
            // does; every other place keeps `/` on the directory's station
            // search (S9, issue #15).
            KeyCode::Char('/') if matches!(self.place, Place::Countries | Place::Tags) => {
                self.typing = true;
                RadioOutcome::Handled
            }
            KeyCode::Char('/') => {
                self.open_search();
                RadioOutcome::Handled
            }
            KeyCode::Char('F') => {
                self.typing = true;
                RadioOutcome::Handled
            }
            KeyCode::Char('f') => self.toggle_mark(),
            KeyCode::Char('i') => self.report_issue(),
            KeyCode::Char('N') => {
                self.open_countries();
                RadioOutcome::Handled
            }
            KeyCode::Char('y' | 'n') if self.on_ask_row() => {
                self.answer_country(event.code == KeyCode::Char('y'));
                RadioOutcome::Handled
            }
            KeyCode::Char('o') => {
                self.open_order();
                RadioOutcome::Handled
            }
            KeyCode::Char('r') if event.modifiers.contains(KeyModifiers::CONTROL) => {
                self.refresh_wanted = true;
                RadioOutcome::Handled
            }
            _ => RadioOutcome::Pass,
        }
    }

    /// The keys the open order overlay owns: it answers everything, the way
    /// the settings card does.
    fn order_key(&mut self, code: KeyCode) {
        let Some(cursor) = self.order_card.as_mut() else {
            return;
        };
        let last = ORDER_ROWS.len() - 1;
        match code {
            KeyCode::Char('j') | KeyCode::Down => *cursor = (*cursor + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => *cursor = cursor.saturating_sub(1),
            KeyCode::Char('g') => *cursor = 0,
            KeyCode::Char('G') => *cursor = last,
            KeyCode::Enter => {
                self.order = ORDER_ROWS[*cursor].1;
                self.order_card = None;
            }
            KeyCode::Esc => self.order_card = None,
            _ => {}
        }
    }

    /// Opens the search box: `/` in a station place asks the directory for
    /// a name (S9, issue #15) — in the two index places `/` opens the
    /// filter instead (S3). Standing in a search prefills the box with the
    /// name that produced it, so refining one edits it instead of retyping
    /// it.
    fn open_search(&mut self) {
        self.query.clear();
        if let Place::Search { name } = &self.place {
            self.query.clone_from(name);
        }
        self.naming = true;
    }

    /// The keys the search box owns: characters and `backspace` edit it,
    /// `enter` asks the directory for the name written — an empty box asks
    /// nothing and simply closes — and `esc` cancels without asking.
    fn naming_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(character) => self.query.push(character),
            KeyCode::Backspace => {
                self.query.pop();
            }
            KeyCode::Enter => {
                let name = self.query.trim().to_owned();
                self.naming = false;
                self.query.clear();
                if !name.is_empty() {
                    self.open_place(Place::Search { name });
                }
            }
            KeyCode::Esc => {
                self.naming = false;
                self.query.clear();
            }
            _ => {}
        }
    }

    /// The keys the typing filter owns: characters and `backspace` edit,
    /// `enter` keeps the filter, `esc` clears it, and `j`/`k` still move.
    fn typing_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(character) => {
                self.filter.push(character);
                self.clamp();
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.clamp();
            }
            KeyCode::Enter => self.typing = false,
            KeyCode::Esc => {
                self.typing = false;
                self.filter.clear();
                self.clamp();
            }
            _ => {}
        }
    }

    /// Moves the cursor down to the next row a person can act on, skipping
    /// the rule; from the last one it wraps to the first (issue #36).
    pub fn select_next(&mut self) {
        self.step_cursor(true);
    }

    /// Moves the cursor up to the previous row a person can act on,
    /// skipping the rule; from the first one it wraps to the last
    /// (issue #36).
    pub fn select_prev(&mut self) {
        self.step_cursor(false);
    }

    /// One step of the wrapped navigation (issue #36): the nearest row a
    /// person can act on, searching from the cursor's neighbour in the
    /// step's direction and wrapping past the ends, so the rule is never
    /// landed on — while the block rows are controls the navigation rests
    /// on like any row (S1). With no row to act on at all the cursor
    /// stays put.
    fn step_cursor(&mut self, forward: bool) {
        let rows = self.visible_rows();
        if rows.is_empty() {
            return;
        }
        let len = rows.len();
        let cursor = self.cursor.min(len - 1);
        for offset in 1..=len {
            let index = if forward {
                (cursor + offset) % len
            } else {
                (cursor + len - offset) % len
            };
            if rows[index].kind.selectable() {
                self.cursor = index;
                return;
            }
        }
    }

    /// Moves the cursor to the first row a person can act on.
    pub fn select_first(&mut self) {
        let rows = self.visible_rows();
        self.cursor = (0..rows.len())
            .find(|&index| rows[index].kind.selectable())
            .unwrap_or(0);
    }

    /// Moves the cursor to the last row a person can act on.
    pub fn select_last(&mut self) {
        let rows = self.visible_rows();
        self.cursor = (0..rows.len())
            .rev()
            .find(|&index| rows[index].kind.selectable())
            .unwrap_or(rows.len().saturating_sub(1));
    }

    /// Moves the cursor a page of rows down or up (issue #38) — the rows
    /// the last render showed — stopping at the ends, and never landing on
    /// the rule.
    fn page_step(&mut self, down: bool) {
        let rows = self.visible_rows();
        if rows.is_empty() {
            return;
        }
        let last = rows.len() - 1;
        self.cursor = if down {
            (self.cursor.min(last) + self.page.get().max(1)).min(last)
        } else {
            self.cursor.min(last).saturating_sub(self.page.get().max(1))
        };
        self.clamp();
    }

    /// Keeps the cursor inside the visible list after its length changed,
    /// and off the rule: it snaps to the nearest row a person can act on.
    fn clamp(&mut self) {
        let rows = self.visible_rows();
        if rows.is_empty() {
            self.cursor = 0;
            return;
        }
        self.cursor = self.cursor.min(rows.len() - 1);
        if !rows[self.cursor].kind.selectable() {
            let forward = (self.cursor..rows.len()).find(|&index| rows[index].kind.selectable());
            let back = (0..self.cursor)
                .rev()
                .find(|&index| rows[index].kind.selectable());
            self.cursor = forward.or(back).unwrap_or(self.cursor);
        }
    }

    /// `space` on the selected row: a collapsible block row folds or
    /// unfolds, the way `enter` does (S1); every other row passes the key
    /// through untouched, so the rest of the keymap keeps it (the volume
    /// still turns when the cursor stands on a station).
    fn toggle_block_or_pass(&mut self) -> RadioOutcome {
        let Some(row) = self.selection() else {
            return RadioOutcome::Pass;
        };
        match row.kind {
            RowKind::Block { key, folded, .. } => {
                self.toggle_fold(key, folded);
                RadioOutcome::Handled
            }
            _ => RadioOutcome::Pass,
        }
    }

    /// Whether the block of `key` sits folded, answering the block's own
    /// default when this session never touched it (S2). The shared memory
    /// (S4) owns the fold: the view only reads it through here.
    fn folded(&self, key: &str, folded_by_default: bool) -> bool {
        self.folds.folded(key, folded_by_default)
    }

    /// Flips the fold of the block `key` names opposite its current state,
    /// and clamps the cursor to a selectable row of what is left (S3). The
    /// fold is the session's only: it lands in the view's shared memory,
    /// never in the store, and never on disk.
    fn toggle_fold(&mut self, key: String, folded: bool) {
        self.folds.toggle(key, folded);
        self.clamp();
    }

    /// Opens the highlighted section or row: a browse row opens its index, a
    /// block row folds or unfolds (S1), a place row enters the place, and a
    /// station row hands the station to the shell to queue and play
    /// ([`RadioOutcome::Play`], T6c) — a station the codec filter rejects is
    /// never handed over (S8). Nothing here plays; the shell does.
    #[must_use]
    pub fn enter(&mut self) -> RadioOutcome {
        let Some(row) = self.selection() else {
            return RadioOutcome::Handled;
        };
        // `enter` answers the country question the way `y` does (issue #47):
        // it is the only place the question is asked, and a row a person can
        // select is a row `enter` should act on. Declining stays on `n`, and
        // the row's fact names both letters.
        if matches!(&row.kind, RowKind::AskCountry { .. }) {
            self.answer_country(true);
            return RadioOutcome::Handled;
        }
        if let RowKind::Block { key, folded, .. } = &row.kind {
            // A block row is a control (S1): `enter` toggles the fold —
            // entering its rows is the way through it, not a step of the
            // place stack — and the cursor clamps to what is left (S3).
            self.toggle_fold(key.clone(), *folded);
            return RadioOutcome::Handled;
        }
        if let RowKind::CliampSong { song } = &row.kind {
            // A cliamp song is a finite remote track, never a station
            // (issue #48, S3): the channel's songs — which the place
            // holds in the service's order — are handed to the shell as
            // file entries, and the player starts at the selected one.
            let from = self
                .cliamp_songs
                .iter()
                .position(|candidate| candidate.url == song.url)
                .unwrap_or(0);
            return RadioOutcome::PlaySongs {
                songs: self.cliamp_songs.clone(),
                from,
            };
        }
        if let RowKind::CliampLive { channel } = &row.kind {
            // The live row plays the channel itself (issue #68): its own
            // stream, handed to the shell through the station path — the
            // same `● live` open, the ICY title, the HLS refusal — never
            // expanded, never the first song (S3). `configured` is false:
            // the stream is the service's own MP3, not a wrapper to probe.
            return RadioOutcome::Play {
                url: channel.stream.clone(),
                name: channel.name.clone(),
                configured: false,
            };
        }
        if let Some((url, name)) = station_of_row(&row.kind) {
            // A station the user put into `radio.toml` themselves — a
            // hand-added `[[station]]` or a favourite — may be a channel
            // whose URL is a wrapper of songs; the shell resolves it once
            // before queueing (cliamp S1). A directory station always plays
            // live (S6).
            let configured = matches!(
                row.kind,
                RowKind::AddedStation { .. } | RowKind::FavoriteStation { .. }
            );
            return RadioOutcome::Play {
                url,
                name,
                configured,
            };
        }
        let next = match row.kind {
            RowKind::BrowseCliamp => Some(Place::Cliamp),
            RowKind::CliampChannel { channel, .. } => Some(Place::CliampChannel {
                id: channel.id,
                name: channel.name,
            }),
            RowKind::BrowseCountries => Some(Place::Countries),
            RowKind::BrowseTags => Some(Place::Tags),
            RowKind::BrowseNoCountry => Some(Place::NoCountry),
            RowKind::NearYou { code } | RowKind::Country { code, .. } => {
                Some(self.country_place(&code, ""))
            }
            RowKind::Region { code, name, state } => Some(Place::Country { code, name, state }),
            RowKind::Pinned {
                code,
                name: _,
                state,
            } => Some(self.country_place(&code, &state)),
            RowKind::Tag { name } => Some(Place::Tag { name }),
            RowKind::CatalogStation { .. }
            | RowKind::AddedStation { .. }
            | RowKind::FavoriteStation { .. }
            | RowKind::CliampSong { .. }
            | RowKind::CliampLive { .. }
            | RowKind::AskCountry { .. }
            | RowKind::Rule
            | RowKind::Block { .. } => None,
        };
        if let Some(place) = next {
            self.open_place(place);
        }
        RadioOutcome::Handled
    }

    /// `a` on the selected row: a playable station hands itself to the
    /// shell to queue without starting and without leaving the view
    /// ([`RadioOutcome::Queue`], T6c); any other row is consumed and
    /// queues nothing.
    fn append_station(&mut self) -> RadioOutcome {
        let Some(row) = self.selection() else {
            return RadioOutcome::Handled;
        };
        // A cliamp song queues as one file entry, never a station (issue
        // #48, S3); every other station the row names queues as itself.
        if let RowKind::CliampSong { song } = row.kind {
            return RadioOutcome::QueueSong {
                url: song.url,
                title: song.title,
            };
        }
        station_of_row(&row.kind).map_or(RadioOutcome::Handled, |(url, name)| RadioOutcome::Queue {
            url,
            name,
        })
    }

    /// `i` on the selected row: only a catalog station the codec filter
    /// rejected answers with [`RadioOutcome::ReportIssue`] — the report's
    /// facts, from the station and the directory's [`refusal`] (S3, issue
    /// #19). Every other row — a playable station, a favourite, a hand-added
    /// station, a place, the rule, a block row — passes the key through
    /// untouched, so the rest of the keymap keeps it and a future global
    /// binding stays free.
    fn report_issue(&self) -> RadioOutcome {
        let Some(row) = self.selection() else {
            return RadioOutcome::Pass;
        };
        // The `✗` marker was built from these same refusals: if one says no,
        // there is no report to file.
        let (name, codec, url, reason) = match row.kind {
            RowKind::CatalogStation {
                station,
                playable: false,
            } => {
                let Some(reason) = refusal(&station) else {
                    return RadioOutcome::Pass;
                };
                (station.name, station.codec, station.url_resolved, reason)
            }
            RowKind::FavoriteStation { favorite } => {
                let Some(reason) = favorite_refusal(&favorite) else {
                    return RadioOutcome::Pass;
                };
                (favorite.name, favorite.codec, favorite.url, reason)
            }
            RowKind::AddedStation { name, url } => {
                let Some(reason) = added_refusal(&url) else {
                    return RadioOutcome::Pass;
                };
                (name, String::from("unknown"), url, reason)
            }
            _ => return RadioOutcome::Pass,
        };
        RadioOutcome::ReportIssue {
            title: format!("Radio station \"{name}\" does not play"),
            body: format!("Station: {name}\nCodec: {codec}\nURL: {url}\nReason: {reason}"),
        }
    }

    /// The place of one country, named from the index when it is there.
    fn country_place(&self, code: &str, state: &str) -> Place {
        let name = self
            .countries
            .iter()
            .find(|country| country.iso_3166_1 == code)
            .map_or_else(|| code.to_owned(), |country| country.name.clone());
        Place::Country {
            code: code.to_owned(),
            name,
            state: state.to_owned(),
        }
    }

    /// Moves to `place` the way `enter` does: the current place goes on
    /// the stack, the cursor and filter reset, and whatever the previous
    /// place had loaded is dropped — a stale list can never be drawn
    /// inside a new place (S9). A move to the place already standing does
    /// nothing, so the stack never doubles.
    pub fn open_place(&mut self, place: Place) {
        if self.place == place {
            return;
        }
        self.stack.push(self.place.clone());
        self.place = place;
        self.cursor = 0;
        self.filter.clear();
        self.typing = false;
        self.query.clear();
        self.naming = false;
        self.catalog = Vec::new();
        self.catalog_place = None;
        self.cliamp_songs = Vec::new();
        self.cliamp_songs_place = None;
        // A place can open on a block row now (S1): the country place's
        // first row is its `regions` block — a control the cursor may rest
        // on, one `enter` from its rows. The clamp still puts the cursor
        // on the first selectable row, the way `back` already does with
        // the place it returns to.
        self.clamp();
    }

    /// Goes back one level, restoring where `enter` came from. At the top
    /// there is nothing to go back to: the answer is `false` and the shell
    /// closes the radio.
    pub fn back(&mut self) -> bool {
        match self.stack.pop() {
            Some(place) => {
                self.place = place;
                self.cursor = 0;
                self.filter.clear();
                self.typing = false;
                self.query.clear();
                self.naming = false;
                self.clamp();
                true
            }
            None => false,
        }
    }

    /// Opens the country index from anywhere.
    pub fn open_countries(&mut self) {
        self.open_place(Place::Countries);
    }

    /// Opens the order overlay, cursor on the current order.
    pub fn open_order(&mut self) {
        let cursor = ORDER_ROWS
            .iter()
            .position(|(_, order)| *order == self.order)
            .unwrap_or(0);
        self.order_card = Some(cursor);
    }

    /// Answers the country question on the selected `Use my location` row:
    /// `y` stores the locale's country, `n` stores the decline. Either
    /// answer marks the store for saving; the answer then shows as the
    /// near-you row inside the countries list, or goes away (T6b, S5).
    fn answer_country(&mut self, yes: bool) {
        let Some(code) = self.country_ask.take() else {
            return;
        };
        if yes {
            self.own_country = Some(code.clone());
            self.store.country = Some(code);
        } else {
            self.store.country = Some(String::from("none"));
        }
        self.dirty = true;
    }

    /// Whether the cursor stands on the `Use my location` row.
    fn on_ask_row(&self) -> bool {
        self.selection()
            .is_some_and(|row| matches!(row.kind, RowKind::AskCountry { .. }))
    }

    /// The status line a cliamp `f` asks the shell to stand (the author's
    /// flow): the toggle already happened in the view's store, so the line
    /// only confirms it — the starred name when the mark went on, the way
    /// the marked row itself reads, and the bare name when it came off.
    fn cliamp_mark_line(name: &str, toggled: Toggled) -> String {
        match toggled {
            Toggled::On => format!("velo: ★ {name}"),
            Toggled::Off => format!("velo: {name} — unmarked"),
            // `toggle_favorite` never answers `Already` for a favourite
            // (only adding, which a favourite has no path to), so this arm
            // exists for the match's sake alone.
            Toggled::Already => format!("velo: {name}"),
        }
    }

    /// `f` on the selected row: a station toggles its favourite, a place
    /// toggles its pin, a cliamp channel or its live row marks the
    /// channel's stream — it plays through the station path, so its mark
    /// is a station's, the same one from either row (the author's flow),
    /// and the favourites block cannot disagree with either. Either mark
    /// answers [`RadioOutcome::Status`], a line the shell stands; a
    /// channel the service gave no stream for has nothing to mark, writes
    /// nothing and says so on that same line. A cliamp song is handed to
    /// the shell ([`RadioOutcome::MarkSong`]: a song is a track, and its
    /// mark lives in `library.toml`, the shell's file), and a browse row,
    /// a tag or a block row does nothing: a block row's keys belong to
    /// the fold (S1). Every store toggle decides on
    /// the station key, never on the URL as written, and every change
    /// marks the store for saving (T6b).
    pub fn toggle_mark(&mut self) -> RadioOutcome {
        let Some(row) = self.selection() else {
            return RadioOutcome::Handled;
        };
        match row.kind {
            RowKind::CatalogStation { station, .. } => {
                let toggled = self.store.toggle_favorite(Favorite {
                    name: station.name,
                    url: station.url_resolved,
                    countrycode: station.countrycode,
                    codec: station.codec,
                });
                self.dirty |= toggled.needs_save();
            }
            RowKind::AddedStation { name, url } => {
                let toggled = self.store.toggle_favorite(Favorite {
                    name,
                    url,
                    countrycode: String::new(),
                    codec: String::new(),
                });
                self.dirty |= toggled.needs_save();
            }
            RowKind::FavoriteStation { favorite } => {
                let toggled = self.store.toggle_favorite(favorite);
                self.dirty |= toggled.needs_save();
            }
            RowKind::CliampLive { channel } => {
                // The live row is the channel itself (issue #68): its own
                // stream is the identity, marked exactly the way a
                // directory station is, into the same `radio.toml` — the
                // very mark a channel row makes, so the two rows can never
                // disagree.
                let name = channel.name.clone();
                let toggled = self.store.toggle_favorite(Favorite {
                    name: channel.name,
                    url: channel.stream,
                    countrycode: String::new(),
                    codec: String::new(),
                });
                self.dirty |= toggled.needs_save();
                return RadioOutcome::Status {
                    line: Self::cliamp_mark_line(&name, toggled),
                };
            }
            RowKind::CliampChannel { channel } => {
                // The channel row marks the live stream the channel plays
                // (the author's flow): the same station key the live row
                // marks, so `f` from either row agrees with the other and
                // with the favourites block. A channel the service gave no
                // stream for has nothing to mark: no store write, one
                // honest line instead.
                if channel.stream.is_empty() {
                    return RadioOutcome::Status {
                        line: format!("velo: {} has no live stream to mark", channel.name),
                    };
                }
                let name = channel.name.clone();
                let toggled = self.store.toggle_favorite(Favorite {
                    name: channel.name,
                    url: channel.stream,
                    countrycode: String::new(),
                    codec: String::new(),
                });
                self.dirty |= toggled.needs_save();
                return RadioOutcome::Status {
                    line: Self::cliamp_mark_line(&name, toggled),
                };
            }
            RowKind::CliampSong { song } => {
                // A cliamp song is a track (the author's storage split):
                // its mark belongs in the saved store, whose file is the
                // shell's to write. The shell toggles and hands the star
                // back through `set_favourite_songs`.
                return RadioOutcome::MarkSong { song };
            }
            RowKind::NearYou { code } | RowKind::Country { code, .. } => {
                let name = self.country_name(&code);
                let toggled = self.store.toggle_pin(Pinned {
                    code,
                    name,
                    state: String::new(),
                });
                self.dirty |= toggled.needs_save();
            }
            RowKind::Pinned { code, name, state } | RowKind::Region { code, name, state } => {
                let toggled = self.store.toggle_pin(Pinned { code, name, state });
                self.dirty |= toggled.needs_save();
            }
            RowKind::BrowseCliamp
            | RowKind::BrowseCountries
            | RowKind::BrowseTags
            | RowKind::BrowseNoCountry
            | RowKind::Tag { .. }
            | RowKind::AskCountry { .. }
            | RowKind::Rule
            | RowKind::Block { .. } => {}
        }
        RadioOutcome::Handled
    }

    /// The index entry of one ISO code, when `/countries` has answered.
    fn country(&self, code: &str) -> Option<&Country> {
        self.countries
            .iter()
            .find(|country| country.iso_3166_1 == code)
    }

    /// The display name of one ISO code, from the index when it is there.
    fn country_name(&self, code: &str) -> String {
        self.country(code)
            .map_or_else(|| code.to_owned(), |country| country.name.clone())
    }

    /// Every row of the focused list, unfiltered.
    fn rows(&self) -> Vec<Row> {
        match &self.place {
            Place::Top => self.top_rows(),
            Place::Countries => {
                // The home country leads the index (S2): one row naming it
                // `near you` and, once the state index answered, how many
                // regions it holds. The index rows follow unchanged.
                let mut rows = Vec::new();
                if let Some(code) = self.own_country.clone() {
                    rows.push(Row {
                        label: format!("{} (near you)", self.country_name(&code)),
                        fact: if self.states_answered {
                            plural(self.states.len(), "region", "regions")
                        } else {
                            String::new()
                        },
                        kind: RowKind::NearYou { code },
                    });
                }
                rows.extend(self.countries.iter().map(|country| Row {
                    label: country.name.clone(),
                    fact: plural(
                        usize::try_from(country.stationcount).unwrap_or(usize::MAX),
                        "station",
                        "stations",
                    ),
                    kind: RowKind::Country {
                        code: country.iso_3166_1.clone(),
                        name: country.name.clone(),
                    },
                }));
                rows
            }
            Place::Tags => self
                .tags
                .iter()
                .map(|tag| Row {
                    label: tag.name.clone(),
                    fact: plural(
                        usize::try_from(tag.stationcount).unwrap_or(usize::MAX),
                        "station",
                        "stations",
                    ),
                    kind: RowKind::Tag {
                        name: tag.name.clone(),
                    },
                })
                .collect(),
            Place::Country { code, state, .. } => {
                // The stations render only in the place they belong to
                // (S9): before the answer lands, or after a stale answer
                // for another place arrived, the place lists nothing.
                let catalog = if self.catalog_place.as_ref() == Some(&self.place) {
                    self.catalog_rows()
                } else {
                    Vec::new()
                };
                // The home country's own place opens with its regions
                // (S2): a `regions` block, then a `stations` block, each
                // collapsible and remembered for the session per place
                // (S1). `regions` folds by default: the first station is
                // one row away, not two hundred and twenty regions. A
                // country that is not the home country, or one asking for
                // one region, lists its stations alone. The blocks stand
                // even while the stations are still being loaded: the rows
                // arrive under the second one.
                if state.is_empty()
                    && self.own_country.as_deref() == Some(code.as_str())
                    && !self.states.is_empty()
                {
                    let regions_key = format!("country|{code}|regions");
                    let stations_key = format!("country|{code}|stations");
                    let regions_folded = self.folded(&regions_key, true);
                    let stations_folded = self.folded(&stations_key, false);
                    let mut rows = vec![block_row(
                        String::from("regions"),
                        regions_key,
                        regions_folded,
                        self.states.len(),
                        "region",
                        "regions",
                    )];
                    if !regions_folded {
                        rows.extend(self.region_rows(code));
                    }
                    rows.push(block_row(
                        String::from("stations"),
                        stations_key,
                        stations_folded,
                        catalog.len(),
                        "station",
                        "stations",
                    ));
                    if !stations_folded {
                        rows.extend(catalog);
                    }
                    rows
                } else {
                    catalog
                }
            }
            Place::Tag { .. } | Place::Search { .. } => {
                // The answer renders only in the place it belongs to
                // (S9): before it lands, or after a stale answer for
                // another place arrived, the place lists nothing.
                if self.catalog_place.as_ref() == Some(&self.place) {
                    self.catalog_rows()
                } else {
                    Vec::new()
                }
            }
            Place::Cliamp => self.cliamp_channel_rows(),
            Place::CliampChannel { id, .. } => self.cliamp_channel_place_rows(id),
            Place::NoCountry => self.no_country_rows(),
        }
    }

    /// The home country's regions (T6d, now rendered by S2): each row opens
    /// its region's stations and pins through [`Pinned`] with the region in
    /// `state`, the way a country does. They render only inside the home
    /// country's own [`Place::Country`], under the `regions` block that
    /// unfolds it, so the label is the region's own name; the
    /// country is the place's and never re-read from the current home, so
    /// an index that landed before the home changed still opens the regions
    /// it actually lists.
    fn region_rows(&self, code: &str) -> Vec<Row> {
        self.states
            .iter()
            .map(|state| Row {
                label: state.name.clone(),
                fact: plural(
                    usize::try_from(state.stationcount).unwrap_or(usize::MAX),
                    "station",
                    "stations",
                ),
                kind: RowKind::Region {
                    code: code.to_owned(),
                    name: state.country.clone(),
                    state: state.name.clone(),
                },
            })
            .collect()
    }

    /// The channels of the cliamp section (issue #48, S2): the channel's
    /// name as the label and its song count as the dim fact. The listeners
    /// moved to the channel's live row (issue #68); a failed or unloaded
    /// `/statistics` takes nothing else away (S4). A channel the store
    /// holds a mark for lists starred — [`starred`], `★ Name`, the shape
    /// the live row and the favourites block wear — read straight from
    /// the one station store, so a mark made on any row shows here on the
    /// next redraw. A channel the service gave no stream for has nothing
    /// to match the store against, so it never stars.
    fn cliamp_channel_rows(&self) -> Vec<Row> {
        self.cliamp_channels
            .iter()
            .map(|channel| {
                // The channel's own row says what is in it and who is on it.
                // The live row inside the channel repeats the count because
                // that is where a person presses enter (issue #68); the list is
                // where they scan the fifteen of them and pick.
                let mut fact = plural(
                    usize::try_from(channel.tracks).unwrap_or(usize::MAX),
                    "track",
                    "tracks",
                );
                if let Some(count) = self
                    .cliamp_listeners
                    .iter()
                    .find(|row| row.id == channel.id)
                    .map(|row| row.active)
                {
                    use std::fmt::Write as _;
                    let _ = write!(fact, " · {}", listeners(count));
                }
                Row {
                    label: if !channel.stream.is_empty() && self.store.is_favorite(&channel.stream)
                    {
                        starred(&channel.name)
                    } else {
                        channel.name.clone()
                    },
                    fact,
                    kind: RowKind::CliampChannel {
                        channel: channel.clone(),
                    },
                }
            })
            .collect()
    }

    /// The rows of one cliamp channel's place (issue #68): the live row
    /// first — the channel's own stream, labelled `Name — live`, or
    /// `★ Name — live` when the stream stands in the store (the author's
    /// flow: the mark a channel row made is visible here at once) — with
    /// the `●` listener count as its fact when `/statistics` answered (S4:
    /// a failed answer leaves the count out, never the row) — then the
    /// songs, which render only in the channel that asked for them, the
    /// way a place's stations do (S9, issue #48). A channel the service
    /// gave no stream for has no live row: its songs are all it plays.
    fn cliamp_channel_place_rows(&self, id: &str) -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(channel) = self.cliamp_channels.iter().find(|channel| channel.id == id)
            && !channel.stream.is_empty()
        {
            let listeners = self
                .cliamp_listeners
                .iter()
                .find(|row| row.id == channel.id)
                .map(|row| row.active);
            rows.push(Row {
                label: live(&channel.name, self.store.is_favorite(&channel.stream)),
                fact: listeners.map_or_else(String::new, listening),
                kind: RowKind::CliampLive {
                    channel: channel.clone(),
                },
            });
        }
        if self.cliamp_songs_place.as_ref() == Some(&self.place) {
            rows.extend(self.cliamp_song_rows());
        }
        rows
    }

    /// The songs of one cliamp channel (issue #48, S2): the title as the
    /// label, `artist · album` as the dim note, each part only when the
    /// service knows it. A song the saved store marks reads `★ Title` (the
    /// author's storage split): the star comes from [`starred`], the one
    /// way a row says it is a favourite — never hand-formatted.
    fn cliamp_song_rows(&self) -> Vec<Row> {
        self.cliamp_songs
            .iter()
            .map(|song| Row {
                label: if self.favourite_songs.contains(&song.url) {
                    starred(&song.title)
                } else {
                    song.title.clone()
                },
                fact: note(&[&song.artist, &song.album]),
                kind: RowKind::CliampSong { song: song.clone() },
            })
            .collect()
    }

    /// The stations that belong to no country (S4): every hand-added
    /// station first, then the favourites saved without a `countrycode`.
    /// The same [`RowKind`]s as everywhere else, so playing, queueing and
    /// marking keep working unchanged.
    fn no_country_rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = self
            .store
            .station
            .iter()
            .map(|added| Row {
                label: station_label(false, added_refusal(&added.url).is_some(), &added.name, ""),
                fact: String::new(),
                kind: RowKind::AddedStation {
                    name: added.name.clone(),
                    url: added.url.clone(),
                },
            })
            .collect();
        rows.extend(
            self.store
                .favorite
                .iter()
                .filter(|favorite| favorite.countrycode.is_empty())
                .map(|favorite| Row {
                    label: favorite_label(favorite),
                    fact: String::new(),
                    kind: RowKind::FavoriteStation {
                        favorite: favorite.clone(),
                    },
                }),
        );
        rows
    }

    /// The top level: the section rows and the station lists that show
    /// directly, in the order the layout fixed.
    fn top_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        // The user's own stations first (S4): the hand-added `[[station]]`
        // tables and the favourites saved without a `countrycode` — the
        // author's order, `my stations` above everything the services offer,
        // because it is the one list nobody else wrote. One `enter` away and
        // never a directory request.
        let without_country = self.store.station.len()
            + self
                .store
                .favorite
                .iter()
                .filter(|favorite| favorite.countrycode.is_empty())
                .count();
        if without_country > 0 {
            rows.push(Row {
                label: "My stations".to_owned(),
                fact: plural(without_country, "station", "stations"),
                kind: RowKind::BrowseNoCountry,
            });
        }
        // The cliamp section (issue #48, S1): `1. cliamp radio`, first,
        // above the directory's sections, shown unless the config hides
        // it. Like the browse rows, it shows before its content loads —
        // the section exists to be entered and loaded (T6b).
        if self.cliamp_enabled {
            rows.push(self.cliamp_section_row());
        }
        // The browse rows belong to the sections, not to their content:
        // the wired view shows them before the indexes load, so entering
        // one can start the load (T6b).
        if self.browse_rows || !self.countries.is_empty() {
            let fact = if self.countries.is_empty() {
                String::new()
            } else {
                plural(self.countries.len(), "country", "countries")
            };
            rows.push(Row {
                label: "Browse all countries".to_owned(),
                fact,
                kind: RowKind::BrowseCountries,
            });
        }
        // The country question takes the near-you row's place while it is
        // unanswered: one row, answered with `y`/`n` right on it (T6b, S5).
        // Once answered, the near-you row and its regions live inside
        // `Browse all countries` (S2), never at the top.
        if self.store.country.is_none()
            && let Some(code) = self.country_ask.clone()
        {
            rows.push(Row {
                label: "Use my location".to_owned(),
                fact: String::from("y / n"),
                kind: RowKind::AskCountry { code },
            });
        }
        // The pinned block (S2): the pins stand under one collapsible block
        // row instead of loose rows, and the block exists only while the
        // store holds a pin. It starts expanded and is remembered for the
        // session like any block (S1).
        if !self.store.pinned.is_empty() {
            let folded = self.folded(PINNED_BLOCK, false);
            rows.push(block_row(
                "pinned".to_owned(),
                String::from(PINNED_BLOCK),
                folded,
                self.store.pinned.len(),
                "pin",
                "pins",
            ));
            if !folded {
                for pinned in &self.store.pinned {
                    let label = if pinned.state.is_empty() {
                        starred(&pinned.name)
                    } else {
                        format!("{} · {}", starred(&pinned.name), pinned.state)
                    };
                    rows.push(Row {
                        label,
                        fact: String::new(),
                        kind: RowKind::Pinned {
                            code: pinned.code.clone(),
                            name: pinned.name.clone(),
                            state: pinned.state.clone(),
                        },
                    });
                }
            }
        }
        if self.browse_rows || !self.tags.is_empty() {
            let fact = if self.tags.is_empty() {
                String::new()
            } else {
                plural(self.tags.len(), "tag", "tags")
            };
            rows.push(Row {
                label: "Browse genres & tags".to_owned(),
                fact,
                kind: RowKind::BrowseTags,
            });
        }
        // The favourites (S5, revised in #22): below the sections, behind
        // a dotted rule that closes the list above and under their own
        // collapsible block row (radio-folds, S2).
        // No favourite, no rule and no block — an empty section is not
        // drawn, and theirs is no exception.
        rows.extend(self.favourite_rows());
        // No station rows here (S9): the top is a section list. A place's
        // stations render only inside that place.
        rows
    }

    /// The section row the top leads with (issue #48, S1): the label and,
    /// once the channels are loaded, their count as the fact.
    fn cliamp_section_row(&self) -> Row {
        let fact = if self.cliamp_channels.is_empty() {
            String::new()
        } else {
            plural(self.cliamp_channels.len(), "channel", "channels")
        };
        Row {
            label: "cliamp radio".to_owned(),
            fact,
            kind: RowKind::BrowseCliamp,
        }
    }

    /// The favourites' closing block (S5, revised in #22, radio-folds S2):
    /// the dotted rule, their collapsible block row, and the favourite
    /// rows. Empty when there is no
    /// favourite, so an empty section is never drawn.
    fn favourite_rows(&self) -> Vec<Row> {
        if self.store.favorite.is_empty() {
            return Vec::new();
        }
        // The favourites (S2): one collapsible block behind the rule that
        // closes the list above. No favourite, no rule and no block — an
        // empty section is not drawn, and theirs is no exception.
        let folded = self.folded(FAVOURITES_BLOCK, false);
        let mut rows = vec![Row {
            label: String::new(),
            fact: String::new(),
            kind: RowKind::Rule,
        }];
        rows.push(block_row(
            "favourites".to_owned(),
            String::from(FAVOURITES_BLOCK),
            folded,
            self.store.favorite.len(),
            "favourite",
            "favourites",
        ));
        if !folded {
            for favorite in &self.store.favorite {
                rows.push(Row {
                    label: favorite_label(favorite),
                    fact: String::new(),
                    kind: RowKind::FavoriteStation {
                        favorite: favorite.clone(),
                    },
                });
            }
        }
        rows
    }

    /// The loaded catalog: every station, favourites starred, stations the
    /// directory rejects as unplayable marked with `✗`.
    fn catalog_rows(&self) -> Vec<Row> {
        self.catalog
            .iter()
            .map(|station| {
                let playable = is_playable_station(station);
                let favorite = self.store.is_favorite(&station.url_resolved);
                // The store keeps no bitrate for a favourite but does for a
                // catalog station, so the bracket is the one thing the two
                // lists say differently (issue #71).
                let bitrate = (station.bitrate > 0).then(|| format!("{}k", station.bitrate));
                Row {
                    label: station_label(
                        favorite,
                        !playable,
                        &station.name,
                        &tail(bitrate.as_deref(), &station.countrycode),
                    ),
                    fact: String::new(),
                    kind: RowKind::CatalogStation {
                        station: station.clone(),
                        playable,
                    },
                }
            })
            .collect()
    }

    /// What the header line says where the view stands and how many rows it
    /// lists. One exception: a cliamp channel's songs are the answer of one
    /// request (`/<id>/tracks`), and until that answer is held for the
    /// standing place the header must not claim zero — `0 songs` is the
    /// service's word for a channel it says is empty, never the answer's
    /// absence (author report). It names what happened instead; the reason
    /// a load failed is the status line's, where every wiring failure
    /// already lands.
    fn header(&self) -> (String, String) {
        let (label, one, many) = match &self.place {
            Place::Top => ("Radio".to_owned(), "section", "sections"),
            Place::Countries => ("Radio › countries".to_owned(), "country", "countries"),
            Place::Tags => ("Radio › tags".to_owned(), "tag", "tags"),
            Place::Country { name, state, .. } => {
                if state.is_empty() {
                    (format!("Radio › {name}"), "station", "stations")
                } else {
                    (format!("Radio › {name} › {state}"), "station", "stations")
                }
            }
            Place::Tag { name } => (format!("Radio › {name}"), "station", "stations"),
            Place::Search { name } => (format!("Radio › search “{name}”"), "station", "stations"),
            Place::Cliamp => ("Radio › cliamp".to_owned(), "channel", "channels"),
            Place::CliampChannel { name, .. } => (format!("Radio › {name}"), "song", "songs"),
            Place::NoCountry => ("Radio › my stations".to_owned(), "station", "stations"),
        };
        // The count names what the place lists. At the top the sections are
        // the rows a person enters; the favourites below the rule are their
        // own block and are not sections, so they do not count as one (the
        // author's report: `Radio [8 sections]` said 8 over 4 sections and 4
        // favourites).
        let counted = self
            .visible_rows()
            .iter()
            .filter(|row| row.kind.numbered())
            .filter(|row| {
                !matches!(self.place, Place::Top)
                    || !matches!(row.kind, RowKind::FavoriteStation { .. })
            })
            .count();
        let count = if matches!(self.place, Place::CliampChannel { .. })
            && self.cliamp_songs_place.as_ref() != Some(&self.place)
        {
            String::from("no songs loaded")
        } else {
            plural(counted, one, many)
        };
        (label, count)
    }

    /// Whether the place on screen is the one a request is in flight for:
    /// an empty place then says it is loading, not that there is nothing
    /// here (S10). Every place that itself asked — the two indexes
    /// (issue #51) and the places that ask for stations — waits in its own
    /// list; the top and the no-country place never ask, so they never say
    /// it, and the wiring never marks them as waiting.
    fn waiting_here(&self) -> bool {
        self.pending.as_ref() == Some(&self.place)
    }

    /// Whether the row carries the playing stream, given the playing fact's
    /// station key. A row that names one playing URL — a station, a song,
    /// a live row, and now a channel's row in the section — matches the key
    /// through [`station_row_key`], and the `cliamp radio` section row
    /// carries the stream of every channel it lists: the marker follows
    /// the tree outward as well as inward (author report).
    fn marks_playing_stream(&self, kind: &RowKind, key: &str) -> bool {
        station_row_key(kind).is_some_and(|known| known == key)
            || (matches!(kind, RowKind::BrowseCliamp)
                && self
                    .cliamp_channels
                    .iter()
                    .any(|channel| station_key(&channel.stream) == key))
    }

    /// Draws the view into `area`: the header line, the list with the
    /// standard list styling, and the order overlay centred over it while it
    /// is open. Nothing outside `area` is touched.
    pub fn render(&self, frame: &mut ratatui::Frame, area: Rect, theme: &Theme) {
        frame.render_widget(Block::new().style(Style::new().bg(theme.background)), area);
        let [header_area, list_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        // The page the paging keys move over (issue #38): the rows this
        // render shows of the list.
        self.page.set(usize::from(list_area.height.max(1)));

        let (label, count) = self.header();
        let filter_text = if self.naming {
            format!("  /{}", self.query)
        } else if self.filtering() {
            format!("  /{}", self.filter)
        } else {
            String::new()
        };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("▸─ ", Style::new().fg(theme.border)),
                Span::styled(label, Style::new().fg(theme.text).bold()),
                Span::styled(
                    format!("{filter_text}  [{count}]"),
                    Style::new().fg(theme.dim),
                ),
            ])),
            header_area,
        );

        let visible = self.visible_rows();
        if visible.is_empty() {
            let message = if self.filtering() {
                "no station matches"
            } else if self.waiting_here() {
                "⟳ loading…"
            } else {
                "no stations here"
            };
            draw_empty(frame, list_area, message, theme.dim);
        } else {
            // The rule takes no number, and neither do the rows that label
            // what stands under them: the cliamp live row (issue #68) and,
            // since the collapsible blocks (S1), the block rows — the rows
            // beneath keep counting from one, and folding leaves no gap.
            let numbered = visible.iter().filter(|row| row.kind.numbered()).count();
            // The playing marker matches on the station key (S15, #32): the
            // same station reached through a favourite, the store or the
            // catalogue can be spelled differently — host case, a default
            // port, a trailing slash — and the key, never the string as
            // written, decides. A channel's song is matched by the same key
            // of its URL (issue #59). The mark is the state the shell
            // handed in (issue #53): `▶` while it plays, `■` once a station
            // stopped — a song that is not playing marks nothing, a finite
            // track not being a stream that was left standing.
            let playing = self
                .playing
                .as_ref()
                .map(|(url, state)| (station_key(url), *state));
            let mut number = 0usize;
            let rows: Vec<ListItem<'static>> = visible
                .iter()
                .map(|row| {
                    if let RowKind::Rule = &row.kind {
                        return ListItem::new(Line::styled(
                            "·".repeat(usize::from(list_area.width)),
                            Style::new().fg(theme.dim),
                        ));
                    }
                    let number = if row.kind.numbered() {
                        number += 1;
                        Some(number)
                    } else {
                        None
                    };
                    let mark = match &playing {
                        Some((key, state))
                            if self.marks_playing_stream(&row.kind, key.as_str()) =>
                        {
                            match state {
                                PlayState::Playing => RowMark::Playing,
                                _ if matches!(row.kind, RowKind::CliampSong { .. }) => {
                                    RowMark::None
                                }
                                _ => RowMark::Stopped,
                            }
                        }
                        _ => RowMark::None,
                    };
                    ListItem::new(list_row(
                        ListRow {
                            mark,
                            number,
                            digits: digits(numbered),
                            name: row.label.clone(),
                            note: String::new(),
                            fact: row.fact.clone(),
                        },
                        list_area.width,
                        theme,
                    ))
                })
                .collect();
            let list = List::new(rows)
                .style(Style::new().bg(theme.background))
                .highlight_style(Style::new().bg(theme.accent).fg(theme.ink));
            let mut state = ListState::default().with_selected(Some(self.cursor));
            frame.render_stateful_widget(list, list_area, &mut state);
        }

        if self.order_card.is_some() {
            self.draw_order_card(frame, area, theme);
        }
    }

    /// The order overlay: a small rounded card, centred like the settings
    /// card, with the five orders and the focused one in the accent.
    fn draw_order_card(&self, frame: &mut ratatui::Frame, area: Rect, theme: &Theme) {
        let width = u16::try_from(
            ORDER_ROWS
                .iter()
                .map(|(label, _)| label.chars().count())
                .max()
                .unwrap_or(0)
                + 4,
        )
        .unwrap_or(area.width);
        let height = u16::try_from(ORDER_ROWS.len() + 2).unwrap_or(area.height);
        let box_area = centered(area, width, height);
        let cursor = self.order_card.unwrap_or(0);
        let lines = ORDER_ROWS
            .iter()
            .enumerate()
            .map(|(index, (label, _))| {
                let style = if index == cursor {
                    Style::new().fg(theme.accent)
                } else {
                    Style::new().fg(theme.text)
                };
                Line::styled((*label).to_owned(), style)
            })
            .collect::<Vec<_>>();
        frame.render_widget(Clear, box_area);
        frame.render_widget(
            Paragraph::new(lines).block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::new().fg(theme.accent))
                    .title(Span::styled(
                        " order ",
                        Style::new().fg(theme.accent).bold(),
                    ))
                    .padding(ratatui::widgets::Padding::horizontal(1))
                    .style(Style::new().bg(theme.background)),
            ),
            box_area,
        );
    }
}

/// The stream URL and name of a row when it is a station the codec filter
/// lets play (T6c). A station the filter rejects never queues (S8): it is
/// marked on screen instead. Hand-added stations and favourites were put
/// there deliberately, so no filter stands between them and the queue.
fn station_of_row(kind: &RowKind) -> Option<(String, String)> {
    match kind {
        RowKind::CatalogStation {
            station,
            playable: true,
        } => Some((station.url_resolved.clone(), station.name.clone())),
        RowKind::AddedStation { name, url } => Some((url.clone(), name.clone())),
        RowKind::FavoriteStation { favorite } => {
            Some((favorite.url.clone(), favorite.name.clone()))
        }
        _ => None,
    }
}

/// The station key of the URL a row names, when the row is something that
/// plays: a catalog station, a hand-added one, a favourite — or, since
/// issue #59, a cliamp song, whose identity is its URL. The playing marker
/// matches on this key (S15, issue #32), never on the string as written —
/// the same identity rule the store's toggles go through.
fn station_row_key(kind: &RowKind) -> Option<String> {
    match kind {
        RowKind::CatalogStation { station, .. } => Some(station_key(&station.url_resolved)),
        RowKind::AddedStation { url, .. } => Some(station_key(url)),
        RowKind::FavoriteStation { favorite } => Some(station_key(&favorite.url)),
        RowKind::CliampSong { song } => Some(station_key(&song.url)),
        // The live row marks on the stream's key (issue #68): the shell
        // queues the stream as the station it is, so the playing fact —
        // the URL the transport stands on — matches it like any station's.
        // The channel's own row in the section carries the same stream
        // (author report): it names the channel, and the channel is what
        // plays, so the marker follows the tree inward through it too.
        RowKind::CliampLive { channel } | RowKind::CliampChannel { channel } => {
            Some(station_key(&channel.stream))
        }
        _ => None,
    }
}

/// `★ Name [MP3] · NO`, leaving out what the store does not know. The store
/// keeps no bitrate, so a favourite shows its codec where a catalog station
/// shows `128k`.
/// The refusal for a favourite: the directory announced its codec, so both
/// rules apply exactly as they do for a catalog station.
fn favorite_refusal(favorite: &Favorite) -> Option<String> {
    refusal_for(
        &favorite.codec,
        is_playable_codec(&favorite.codec),
        &favorite.url,
    )
}

/// A hand-added station carries no codec claim, so only the URL rule can refuse
/// it: an `.m3u8` is an HLS manifest whatever the station says about itself.
fn added_refusal(url: &str) -> Option<String> {
    refusal_for("", true, url)
}

/// `★ Name [MP3] · NO`, with the cross when the station cannot play and
/// leaving out what the store does not know. A favourite keeps its codec where
/// a catalog station shows its bitrate (issue #71).
fn favorite_label(favorite: &Favorite) -> String {
    station_label(
        true,
        favorite_refusal(favorite).is_some(),
        &favorite.name,
        &tail(Some(&favorite.codec), &favorite.countrycode),
    )
}

/// The collapsible block row of one block (S1): the icon first — `▸` while
/// the block is folded, `▾` while it is expanded — then a space, then the
/// title. Its fact is the block's own row count in the block's own wording,
/// through the shared block module (S4) the favourites screen reads too:
/// a folded block must say what it hides (`220 regions`, `3 favourites`,
/// `2 pinned`).
fn block_row(title: String, key: String, folded: bool, count: usize, one: &str, many: &str) -> Row {
    Row {
        label: blocks::label(folded, &title),
        fact: blocks::fact(count, one, many),
        kind: RowKind::Block { title, folded, key },
    }
}

/// The top's favourites block, as the fold memory names it (S2).
const FAVOURITES_BLOCK: &str = "top|favourites";

/// The top's pinned block, as the fold memory names it (S2).
const PINNED_BLOCK: &str = "top|pinned";

/// Fuzzy-ish matching: every character of the needle appears in the
/// haystack, in order — `ger` finds `★ Germany`, `nv` finds `Nova`.
fn fuzzy(needle: &str, haystack: &str) -> bool {
    let mut characters = haystack.chars();
    needle
        .chars()
        .all(|wanted| characters.any(|seen| seen == wanted))
}
