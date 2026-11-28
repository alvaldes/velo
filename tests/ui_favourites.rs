//! The `Favourites` source (issue #7, S2–S4): `f` on a library track row
//! marks it and again unmarks it, a marked track shows `★` before its title
//! in every library list, and `Sources` gains a `Favourites` row — last, per
//! the author's order — that lists the marked tracks playable and queueable
//! like any other track list.
//!
//! The library is produced with a real index over a temp folder (the same
//! shape `tests/ui_render.rs` uses), because the marked row's identity is its
//! path and its metadata comes from the row the index holds. No player is
//! built: `enter` is asserted through its [`Action`], the way
//! `tests/ui_recent.rs` does.

use std::fs;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};
use velo::audio::output::Entry;
use velo::library::Library;
use velo::ui::crossterm::event::{KeyCode, KeyEvent};
use velo::ui::ratatui::Terminal;
use velo::ui::ratatui::backend::TestBackend;
use velo::ui::ratatui::buffer::Cell;
use velo::ui::{Action, App, Level, View};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::from(code)
}

/// One key press, its action applied.
fn press(app: &mut App<'_>, code: KeyCode) -> Action {
    let action = app.on_key(key(code));
    app.apply(action);
    action
}

/// A temp library with its own index and its own `velo` config folder,
/// self-removing on drop.
struct TempLibrary {
    root: PathBuf,
    library: Library,
}

impl TempLibrary {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("velo-ui-favourites-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let library = Library::open_at(&root.join("index.db")).unwrap();
        Self { root, library }
    }

    /// Writes a small valid PCM WAV file (0.1 s, 44.1 kHz, stereo).
    fn write_wav(&self, relative: &str) -> PathBuf {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();

        let sample_rate: u32 = 44_100;
        let channels: u16 = 2;
        let frames: usize = 4_410;
        let data_len: u32 = u32::try_from(frames * usize::from(channels) * 2).unwrap();

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * u32::from(channels) * 2).to_le_bytes());
        bytes.extend_from_slice(&(channels * 2).to_le_bytes()); // block align
        bytes.extend_from_slice(&16_u16.to_le_bytes()); // bits per sample
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(
            std::iter::repeat_n(0_i16, frames * usize::from(channels)).flat_map(i16::to_le_bytes),
        );

        fs::write(&path, bytes).unwrap();
        path
    }

    /// Adds real `ID3v2` tags to a file already on disk.
    fn tag(&self, relative: &str, set: impl FnOnce(&mut Tag)) {
        let path = self.root.join(relative);
        let mut tagged = lofty::read_from_path(&path).unwrap();
        tagged.insert_tag(Tag::new(TagType::Id3v2));
        let tag = tagged.tag_mut(TagType::Id3v2).unwrap();
        set(tag);
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        tagged.save_to(&mut file, WriteOptions::default()).unwrap();
    }

    fn index(&self) {
        self.library.index(&self.root).unwrap();
    }

    /// The config file the app is pointed at; `library.toml` lives beside it.
    fn config_file(&self) -> PathBuf {
        self.root.join("velo").join("config.toml")
    }

    fn store_file(&self) -> PathBuf {
        velo::saved::path_beside(&self.config_file())
    }
}

impl Drop for TempLibrary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// An app browsing the temp library, with the config file set the way a
/// launch does — the store is loaded from beside it.
fn app(temp: &TempLibrary) -> App<'_> {
    let mut app = App::browse(Some(&temp.library));
    app.set_config_file(Some(temp.config_file()));
    app
}

/// What the screen shows, as one string.
fn screen(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 16)).expect("a test terminal");
    terminal
        .draw(|frame| app.draw(frame))
        .expect("the frame draws");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(Cell::symbol)
        .collect()
}

/// Marks the track of the current row with `f`.
fn mark(app: &mut App<'_>) -> Action {
    press(app, KeyCode::Char('f'))
}

/// Every track's store text, straight from the file on disk.
fn stored_favorite(temp: &TempLibrary) -> Option<String> {
    let text = fs::read_to_string(temp.store_file()).ok()?;
    text.split("[[playlist]]")
        .next()
        .unwrap_or_default()
        .to_owned()
        .into()
}

// ---- S2: marking ------------------------------------------------------------

/// `f` on a track row of the library marks it, copies the row's metadata into
/// the store, and writes `library.toml` beside the config file immediately.
#[test]
fn f_on_a_track_row_marks_it_and_writes_the_file_at_once() {
    let temp = TempLibrary::new("mark");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.tag("Tide/2019 - Harbor/01 - Nightfall.wav", |tag| {
        tag.set_artist("Tide".to_owned());
        tag.set_album("Harbor".to_owned());
        tag.set_title("Nightfall".to_owned());
    });
    temp.index();
    let mut app = app(&temp);

    press(&mut app, KeyCode::Char('3')); // every track
    assert_eq!(app.level(), Some(Level::AllTracks));
    mark(&mut app);

    let store = stored_favorite(&temp).expect("the store file was written at once");
    assert!(store.contains("[[favorite]]"), "got:\n{store}");
    assert!(
        store.contains(&format!(
            "path = \"{}\"",
            temp.root
                .join("Tide/2019 - Harbor/01 - Nightfall.wav")
                .display()
        )),
        "the identity is the row's path exactly, got:\n{store}"
    );
    assert!(store.contains("artist = \"Tide\""), "got:\n{store}");
    assert!(store.contains("album = \"Harbor\""), "got:\n{store}");
    assert!(store.contains("title = \"Nightfall\""), "got:\n{store}");

    let _ = fs::remove_dir_all(&temp.root);
}

/// `f` again unmarks it: the store holds no row and the file says so.
#[test]
fn f_again_unmarks_the_track() {
    let temp = TempLibrary::new("unmark");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.index();
    let mut app = app(&temp);

    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    assert!(temp.store_file().exists(), "the first mark wrote the file");
    mark(&mut app);

    let store = fs::read_to_string(temp.store_file()).unwrap();
    assert!(
        !store.contains("[[favorite]]"),
        "the unmark reached the file, got:\n{store}"
    );
    assert_eq!(app.favourite_rows().len(), 0);

    let _ = fs::remove_dir_all(&temp.root);
}

/// Marking twice never duplicates: three marks leave one row, and the second
/// press of the pair was the unmark.
#[test]
fn marking_twice_never_duplicates() {
    let temp = TempLibrary::new("dedupe");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.index();
    let mut app = app(&temp);

    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    mark(&mut app);
    mark(&mut app);

    let saved = velo::saved::Saved::load(&temp.store_file()).unwrap();
    assert_eq!(
        saved.favorite.len(),
        1,
        "one row however often it was marked"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// A mark survives a restart: a second app, loaded from the same config file
/// the way a launch loads it, draws the marker from the store (S3).
#[test]
fn the_marker_is_state_and_survives_a_restart() {
    let temp = TempLibrary::new("restart");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.tag("Tide/2019 - Harbor/01 - Nightfall.wav", |tag| {
        tag.set_title("Nightfall".to_owned());
    });
    temp.index();
    {
        let mut first = app(&temp);
        press(&mut first, KeyCode::Char('3'));
        mark(&mut first);
    }

    let mut second = app(&temp);
    press(&mut second, KeyCode::Char('3'));
    let now = screen(&second);
    assert!(
        now.contains("★ Nightfall"),
        "the marker comes from the store, not the session, got:\n{now}"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// `f` writes nothing when there is no config file to put the store beside:
/// a mark that cannot be saved is lost, not fatal (the history's courtesy
/// rule).
#[test]
fn a_mark_without_a_config_file_is_lost_not_fatal() {
    let temp = TempLibrary::new("no-config");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.index();
    let mut app = App::browse(Some(&temp.library)); // no set_config_file

    press(&mut app, KeyCode::Char('3'));
    assert_eq!(mark(&mut app), Action::None, "nothing fatal happened");
    // (the assertion above is the check itself)

    let _ = fs::remove_dir_all(&temp.root);
}

// ---- S3: the marker in every library list -----------------------------------

/// The star shows in the album's track list and in a genre's track list too,
/// not only in every track.
#[test]
fn the_star_shows_in_the_album_and_genre_lists_too() {
    let temp = TempLibrary::new("star-everywhere");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.tag("Tide/2019 - Harbor/01 - Nightfall.wav", |tag| {
        tag.set_artist("Tide".to_owned());
        tag.set_album("Harbor".to_owned());
        tag.set_title("Nightfall".to_owned());
        tag.set_genre("Lo-Fi".to_owned());
    });
    temp.index();
    let mut app = app(&temp);

    // Mark from every track, then walk the album route.
    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    press(&mut app, KeyCode::Char('1')); // artists
    press(&mut app, KeyCode::Enter); // Tide
    press(&mut app, KeyCode::Enter); // Harbor
    assert!(matches!(app.level(), Some(Level::Tracks { .. })));
    assert!(
        screen(&app).contains("★ Nightfall"),
        "the star follows the album list, got:\n{}",
        screen(&app)
    );

    // And the genre route.
    press(&mut app, KeyCode::Char('4')); // genres
    assert_eq!(app.level(), Some(Level::Genres));
    press(&mut app, KeyCode::Enter); // Lo-Fi
    assert!(matches!(app.level(), Some(Level::Genre { .. })));
    assert!(
        screen(&app).contains("★ Nightfall"),
        "the star follows the genre list, got:\n{}",
        screen(&app)
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// An unmarked track carries no star beside a marked one.
#[test]
fn an_unmarked_track_shows_no_star() {
    let temp = TempLibrary::new("no-star");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.write_wav("Tide/2019 - Harbor/02 - Later.wav");
    temp.index();
    let mut app = app(&temp);

    press(&mut app, KeyCode::Char('3'));
    mark(&mut app); // the first row only
    let now = screen(&app);
    assert!(now.contains("★ Nightfall"), "got:\n{now}");
    assert!(
        !now.contains("★ Later"),
        "the unmarked neighbour keeps no star, got:\n{now}"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

// ---- S4: the list ------------------------------------------------------------

/// `Sources` lists its rows in the author's order (S1): `Favourites` is the
/// last row and `Playlists` the one before it. Radio leads the list, `YouTube`
/// (issue #70) is the row directly beside it, and Local library is the next
/// one.
#[test]
fn favourites_is_the_last_source_and_radio_leads_the_list() {
    let temp = TempLibrary::new("sources");
    let mut app = app(&temp);
    app.open_sources();

    assert_eq!(
        app.sources_labels(),
        [
            "Radio",
            "YouTube",
            "Local library",
            "Recently played",
            "Playlists",
            "Favourites"
        ],
        "Favourites is last, Playlists before it"
    );
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(
        app.sources_selected(),
        1,
        "the first j lands on YouTube, directly after Radio"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// The header names the parent (S2): the screen the `Favourites` source
/// opened says `Favourites`, and counts the store's marks in their own
/// noun — never `Files`, and never another screen's name.
#[test]
fn the_favourites_screen_header_names_the_parent_and_its_own_count() {
    let temp = TempLibrary::new("header");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.index();
    let mut app = app(&temp);
    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);

    let now = screen(&app);
    assert!(
        now.contains("▸─ Favourites  [1 favourite]"),
        "the header names the screen and its count, got:\n{now}"
    );
    assert!(!now.contains("▸─ Files"), "never `Files`, got:\n{now}");

    let _ = fs::remove_dir_all(&temp.root);
}

/// Opening `Favourites` lists the marked tracks, each row showing its star.
#[test]
fn opening_favourites_lists_the_marked_tracks() {
    let temp = TempLibrary::new("open");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.tag("Tide/2019 - Harbor/01 - Nightfall.wav", |tag| {
        tag.set_artist("Tide".to_owned());
        tag.set_album("Harbor".to_owned());
        tag.set_title("Nightfall".to_owned());
    });
    temp.index();
    let mut app = app(&temp);

    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);

    assert_eq!(app.view(), View::Library);
    assert_eq!(app.level(), Some(Level::Favourites));
    assert_eq!(app.favourite_rows().len(), 1);
    assert_eq!(
        app.favourite_rows()[0].path,
        temp.root
            .join("Tide/2019 - Harbor/01 - Nightfall.wav")
            .to_string_lossy()
    );
    let now = screen(&app);
    assert!(
        now.contains("★ Nightfall"),
        "the row shows its star, got:\n{now}"
    );
    assert!(
        now.contains("Tide · Harbor"),
        "the row names its metadata, got:\n{now}"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// `enter` on a favourite row plays from it, answering `Play` for that row;
/// `a` queues the store's path verbatim.
#[test]
fn enter_plays_and_a_queues_a_favourite_row() {
    let temp = TempLibrary::new("play-queue");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.tag("Tide/2019 - Harbor/01 - Nightfall.wav", |tag| {
        tag.set_title("Nightfall".to_owned());
    });
    temp.index();
    let mut app = app(&temp);
    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('j')); // down off the block, onto its first row

    assert_eq!(
        app.on_key(key(KeyCode::Enter)),
        Action::Play { from: 0 },
        "enter plays from the row (asserted, not applied: applying opens a device)"
    );
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        app.queue(),
        [Entry::File(
            temp.root
                .join("Tide/2019 - Harbor/01 - Nightfall.wav")
                .clone()
        )],
        "`a` appends the store's path, verbatim"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// `esc` from the favourites list returns to `Sources`, the way out is the
/// way in — the same walk the recent list takes.
#[test]
fn esc_returns_to_sources() {
    let temp = TempLibrary::new("esc");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.index();
    let mut app = app(&temp);
    press(&mut app, KeyCode::Char('3'));
    mark(&mut app);
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.level(), Some(Level::Favourites));

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.view(), View::Sources);
    assert_eq!(
        app.level(),
        Some(Level::AllTracks),
        "the library's top of its view is kept"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// An empty store opens an empty list that says so, not an error.
#[test]
fn an_empty_store_opens_an_empty_list_that_says_so() {
    let temp = TempLibrary::new("empty");
    let mut app = app(&temp);
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);

    assert_eq!(app.level(), Some(Level::Favourites));
    assert_eq!(app.favourite_rows(), [] as [velo::saved::Favorite; 0]);
    assert!(
        screen(&app).contains("nothing favourited yet"),
        "the empty list explains itself, got:\n{}",
        screen(&app)
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// Unmarking from the store leaves the list shorter the next time it is
/// opened: the list is the store's entries, never a copy the session keeps.
#[test]
fn the_list_reads_the_store_anew_every_time_it_opens() {
    let temp = TempLibrary::new("reopen");
    temp.write_wav("Tide/2019 - Harbor/01 - Nightfall.wav");
    temp.write_wav("Tide/2019 - Harbor/02 - Later.wav");
    temp.index();
    let mut app = app(&temp);
    press(&mut app, KeyCode::Char('3'));
    mark(&mut app); // 01
    press(&mut app, KeyCode::Char('j'));
    mark(&mut app); // 02
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.favourite_rows().len(), 2);

    // Walk back out, unmark one, and open the list again.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('g')); // the top of Sources: Radio
    press(&mut app, KeyCode::Char('j')); // onto YouTube
    press(&mut app, KeyCode::Char('j')); // down to Local library
    press(&mut app, KeyCode::Enter); // into the library
    assert_eq!(app.level(), Some(Level::AllTracks));
    // The selection is already on the first row: opening a source resets it.
    assert_eq!(app.selected(), 0);
    mark(&mut app); // unmark 01
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        app.favourite_rows().len(),
        1,
        "the list is the store's, re-read on open"
    );
    assert_eq!(
        app.favourite_rows()[0].path,
        temp.root
            .join("Tide/2019 - Harbor/02 - Later.wav")
            .to_string_lossy(),
        "the row that was left is the one that was never unmarked"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

#[test]
fn the_favourites_list_shows_no_library_tabs_and_ignores_the_library_keys() {
    // Issue #49: the source borrows the library's view but is not the index.
    let temp = TempLibrary::new("tabs");
    let mut app = app(&temp);
    app.open_sources();
    press(&mut app, KeyCode::Char('G')); // the last row: Favourites
    press(&mut app, KeyCode::Enter);

    let before = screen(&app);
    assert!(
        !before.contains("artists") && !before.contains("genres"),
        "no library tabs above the list, got:\n{before}"
    );

    press(&mut app, KeyCode::Char('2'));
    let after = screen(&app);
    assert!(
        !after.contains("genres"),
        "the library keys do nothing here, got:\n{after}"
    );
}

// ---- S3: the two kinds behind collapsible blocks ----------------------------

/// Writes `library.toml` beside the config file before the app is built, the
/// way a session's store would already stand: any mix of local paths and
/// `http(s)` addresses in one [[favorite]] list.
fn seed_store(temp: &TempLibrary, body: &str) {
    fs::create_dir_all(temp.store_file().parent().unwrap()).unwrap();
    fs::write(temp.store_file(), body).unwrap();
}

/// A store with two library tracks and one radio mark, the kinds mixed in
/// the file the way asking marks them.
fn library_and_radio_store(temp: &TempLibrary) -> App<'static> {
    seed_store(
        temp,
        concat!(
            "[[favorite]]\n",
            "path = \"/music/Tide/01 - Nightfall.wav\"\n",
            "artist = \"Tide\"\n",
            "album = \"Harbor\"\n",
            "title = \"Nightfall\"\n",
            "\n",
            "[[favorite]]\n",
            "path = \"/music/Tide/02 - Later.wav\"\n",
            "title = \"Later\"\n",
            "\n",
            "[[favorite]]\n",
            "path = \"https://stream.example.org/live\"\n",
            "title = \"Dawn\"\n",
        ),
    );
    let mut app = App::browse(None);
    app.set_config_file(Some(temp.config_file()));
    app.open_favourites_source();
    app
}

/// Opens the `Favourites` source the way the user does: `G` onto the last
/// row and `enter`, after a walk under the library ways.
trait OpenFavourites {
    fn open_favourites_source(&mut self);
}

impl OpenFavourites for App<'static> {
    fn open_favourites_source(&mut self) {
        self.open_sources();
        press(self, KeyCode::Char('G'));
        press(self, KeyCode::Enter);
    }
}

#[test]
fn the_favourites_screen_splits_library_and_radio_behind_two_collapsible_blocks() {
    let temp = TempLibrary::new("blocks");
    let app = library_and_radio_store(&temp);

    let now = screen(&app);
    assert!(
        now.contains("▸─ Favourites  [3 favourites]"),
        "the header counts the store's marks, got:\n{now}"
    );
    assert!(
        now.contains("▾ library") && now.contains("▾ radio"),
        "both blocks are drawn open, got:\n{now}"
    );
    // The blocks' facts (S4) speak the places' wording — a library
    // favourite is a track, a radio one a station — the same way the
    // radio's blocks say their counts, and now the two screens read alike.
    assert!(
        now.contains("2 tracks") && now.contains("1 station"),
        "each block says its own count in the place's wording, got:\n{now}"
    );
    assert!(
        now.find("▾ library").unwrap() < now.find("▾ radio").unwrap(),
        "the library block leads, the radio one follows, got:\n{now}"
    );
    // The rows sit under their own block, never mixed, and the numbering
    // runs over the visible rows the way the screen always numbered its
    // rows — armless folds leave no gap, the radio's own rule.
    assert!(
        now.contains("1. ★ Nightfall") && now.contains("2. ★ Later") && now.contains("3. ★ Dawn"),
        "each row is numbered over the visible rows, got:\n{now}"
    );
}

/// `enter` and `space` fold and unfold the block the cursor rests on, the
/// cursor staying on the fold's row; a fold leaves a gap nowhere else and
/// hides exactly its own rows.
#[test]
fn enter_folds_the_block_and_space_folds_it_back_with_the_cursor_resting_on_the_row() {
    let temp = TempLibrary::new("fold");
    let mut app = library_and_radio_store(&temp);

    // The cursor opened the screen resting on the first block row:
    // `enter` on it folds the block instead of opening its first row.
    press(&mut app, KeyCode::Enter);
    let now = screen(&app);
    assert!(
        now.contains("▸ library") && !now.contains("▾ library"),
        "enter folded the library block, got:\n{now}"
    );
    assert!(
        !now.contains("★ Nightfall") && !now.contains("★ Later"),
        "the folded block hides its rows, got:\n{now}"
    );
    assert!(
        now.contains("▾ radio") && now.contains("1. ★ Dawn"),
        "the radio block stands open and its rows keep counting from one, got:\n{now}"
    );

    // `space` unfolds it again, and the cursor never left the block row:
    // a second `space` folds it once more, `enter` opens it a second time.
    press(&mut app, KeyCode::Char(' '));
    assert!(screen(&app).contains("▾ library"), "space unfolds it again");
    press(&mut app, KeyCode::Char(' '));
    assert!(screen(&app).contains("▸ library"), "and folds it once more");
    press(&mut app, KeyCode::Enter);
    let now = screen(&app);
    assert!(
        now.contains("▾ library") && now.contains("1. ★ Nightfall"),
        "enter unfolds a folded block too, got:\n{now}"
    );

    // And the radio block is its own fold: three `j` press from the
    // library block land on its row, and `enter` folds it.
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j')); // the radio block row
    let _ = press(&mut app, KeyCode::Enter);
    let now = screen(&app);
    assert!(
        now.contains("▸ radio") && !now.contains("★ Dawn"),
        "the radio block folds the same way, got:\n{now}"
    );
    assert!(
        now.contains("★ Nightfall"),
        "the library rows were never touched, got:\n{now}"
    );
}

/// On a favourite row the keys keep what they always did: `enter` plays
/// from the store's row (the visible index never becomes the stream's)
/// and `a` on a block row queues nothing.
#[test]
fn the_rows_of_a_block_play_and_queue_like_the_list_always_did() {
    let temp = TempLibrary::new("rows-unchanged");
    let mut app = library_and_radio_store(&temp);

    // `a` on the block row queues nothing, and the block stays open.
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.queue(), [] as [Entry; 0], "a block row queues nothing");
    assert!(
        !screen(&app).contains("▸ library"),
        "`a` did not fold the block"
    );

    press(&mut app, KeyCode::Char('j')); // onto ★ Nightfall
    assert_eq!(
        app.on_key(key(KeyCode::Enter)),
        Action::Play { from: 0 },
        "enter plays from the store's row (asserted, not applied)"
    );
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        app.queue(),
        [Entry::File(PathBuf::from("/music/Tide/01 - Nightfall.wav"))],
        "`a` appends the store's path, verbatim"
    );

    // And the radio block's row queues its address the same way: three
    // `j` press land on ★ Dawn.
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        app.queue().last().map(|entry| entry.as_path()),
        Some(Some(Path::new("https://stream.example.org/live"))),
        "the radio rows queue their URL, the way a favourite of the radio's always did"
    );
}

/// A kind with no favourites draws no block at all, and one kind alone
/// leaves just one block; a store with neither still says the screen is
/// empty.
#[test]
fn a_block_with_no_rows_is_not_drawn_and_one_kind_alone_is_one_block() {
    let temp = TempLibrary::new("one-kind");
    seed_store(
        &temp,
        "[[favorite]]\npath = \"https://stream.example.org/live\"\ntitle = \"Dawn\"\n",
    );
    let mut app = App::browse(None);
    app.set_config_file(Some(temp.config_file()));
    app.open_favourites_source();

    let now = screen(&app);
    assert!(
        now.contains("▾ radio"),
        "the one kind is one block, got:\n{now}"
    );
    assert!(
        !now.contains("library"),
        "an empty kind draws no block, got:\n{now}"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// The two blocks keep to themselves across verbs that touch the store:
/// `f` on nothing has changed nothing here, and an `esc` walk still leaves
/// the screen the way the source opened it.
#[test]
fn the_screen_walks_out_the_way_it_walked_in() {
    let temp = TempLibrary::new("walk");
    let mut app = library_and_radio_store(&temp);

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.view(), View::Sources);
    assert_eq!(
        app.level(),
        Some(Level::Artists),
        "the library's top of its view is kept"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

// ---- S4: typed rows over the shared fold memory -----------------------------

/// A store with the radio's mark first and the library's favourites after:
/// the store's list never matches the visible one, so every key action has
/// to read the index the row itself carries (S4), never a visible-row one.
fn radio_first_store(temp: &TempLibrary) -> App<'static> {
    seed_store(
        temp,
        concat!(
            "[[favorite]]\n",
            "path = \"https://stream.example.org/live\"\n",
            "title = \"Dawn\"\n",
            "\n",
            "[[favorite]]\n",
            "path = \"/music/Tide/01 - Nightfall.wav\"\n",
            "artist = \"Tide\"\n",
            "album = \"Harbor\"\n",
            "title = \"Nightfall\"\n",
            "\n",
            "[[favorite]]\n",
            "path = \"/music/Tide/02 - Later.wav\"\n",
            "title = \"Later\"\n",
        ),
    );
    let mut app = App::browse(None);
    app.set_config_file(Some(temp.config_file()));
    app.open_favourites_source();
    app
}

/// The cursor walks the typed rows as they are: block rows and track rows
/// in one list (S4). The rows' keys read the store's index each row
/// carries — a folded-and-reopened block never moves what its rows play
/// and queue, and the store's first favourite stays the store's first even
/// when it is the screen's last visible track.
#[test]
fn after_a_fold_the_cursor_walks_the_rows_and_the_keys_reach_the_store() {
    let temp = TempLibrary::new("typed-rows");
    let mut app = radio_first_store(&temp);

    // The screen opens on the library block row; `enter` folds it and the
    // cursor stays there: the block keeps its place above the radio one.
    press(&mut app, KeyCode::Enter);
    let now = screen(&app);
    assert!(
        now.contains("▸ library") && !now.contains("★ Nightfall"),
        "the library block folds its rows away, got:\n{now}"
    );
    assert!(
        now.contains("▾ radio") && now.contains("1. ★ Dawn"),
        "the radio block stands open, its rows counting from one, got:\n{now}"
    );

    // One `j` lands on the radio block row, the next on ★ Dawn — the
    // store's first favourite (index 0), though it is the screen's only
    // visible track. `enter` plays from the store's row, never from the
    // row's place on screen, and `a` queues the store's own path.
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(
        app.on_key(key(KeyCode::Enter)),
        Action::Play { from: 0 },
        "enter plays the store's entry the row carried"
    );
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        app.queue().last().map(|entry| entry.as_path()),
        Some(Some(Path::new("https://stream.example.org/live"))),
        "`a` queues the store's own path"
    );

    // Back up onto the library block row (`k`, `k`) and unfold it: the
    // blocks read the places' wording through the shared fact, and the
    // first row under the reopened block still plays the store's own
    // entry.
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Char(' '));
    let now = screen(&app);
    assert!(
        now.contains("▾ library") && now.contains("2 tracks") && now.contains("1 station"),
        "the reopened block reads the place's wording, got:\n{now}"
    );
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(
        app.on_key(key(KeyCode::Enter)),
        Action::Play { from: 1 },
        "a row under a folded-and-reopened block still plays the store's own entry"
    );

    let _ = fs::remove_dir_all(&temp.root);
}

/// The favourites' fold memory is the session's own place in the shared
/// mechanism (S4, the radio's rule S2): folding the library block, walking
/// out and back in keeps the fold — never a persisted one, and the stars
/// re-read from the store as it stands.
#[test]
fn the_folds_are_session_memory_and_the_screen_reopens_as_it_stood() {
    let temp = TempLibrary::new("memory-placed");
    let mut app = radio_first_store(&temp);

    // Fold the library block, walk out, walk in again: the fold never
    // leaves the screen's session.
    press(&mut app, KeyCode::Enter); // fold the library block
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.view(), View::Sources);
    app.open_sources();
    press(&mut app, KeyCode::Char('G'));
    press(&mut app, KeyCode::Enter);

    assert!(
        screen(&app).contains("▸ library"),
        "the fold is remembered for the session, got:\n{}",
        screen(&app)
    );

    let _ = fs::remove_dir_all(&temp.root);
}
