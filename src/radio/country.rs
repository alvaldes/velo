//! The station's country, read from where the machine says it is: the
//! timezone it would use, then the locale.
//!
//! "Near you" needs an ISO 3166-1 code, and two things on a machine carry
//! one. The timezone is the location: `America/Mexico_City` is Mexico. The
//! locale is a language preference that usually remembers a territory:
//! `es_AR.UTF-8` is Argentina, `de_DE.utf8@euro` is Germany.
//!
//! The timezone wins when it names a country, because a language preference
//! is not an address: a Mac set to `en_US.UTF-8` in Mexico City said "The
//! United States Of America (near you)" until the author reported it (S5,
//! revised). The zone→country mapping is never a table this crate keeps: the
//! tz database ships `zone.tab` with the OS, one tab-separated line per zone,
//! and [`system`] reads that file. No dependency, nothing to maintain, and a
//! zone the table does not name — `Etc/UTC` in a container — invents no
//! country and falls through to the locale.
//!
//! Everything up to [`system`] is pure: the environment, the zone and the
//! table all arrive as arguments, and no environment is mutated. The caller
//! decides whether to ask and what to store, and validates the answer against
//! the directory's `/countries` list — this module does not know that list.

/// The ISO 3166-1 code from a locale string in the POSIX shape
/// `language[_territory][.codeset][@modifier]`, or `None` when there is no
/// usable territory.
///
/// The territory must be exactly two ASCII letters; it is upper-cased on the
/// way out (`pt_br` → `BR`). `C` and `POSIX` are not locales with a country,
/// and neither are `en`, `en_`, `en_USA`, `en_1A` or the empty string.
#[must_use]
pub fn from_locale(locale: &str) -> Option<String> {
    // `@modifier` and `.codeset` both come after the territory, so cutting
    // them off first leaves `language_territory`; trimming first keeps a
    // trailing newline from an environment value harmless.
    let head = locale.trim().split(['.', '@']).next()?;
    let territory = head.split_once('_')?.1;
    if territory.len() == 2 && territory.bytes().all(|b| b.is_ascii_alphabetic()) {
        Some(territory.to_ascii_uppercase())
    } else {
        None
    }
}

/// The zone an IANA name, a `TZ` value or a path to a zoneinfo file names, in
/// the shape `Area/Place` — or `None` when it names no zone at all.
///
/// `TZ` accepts three shapes this reads: the bare name
/// (`America/Mexico_City`), the POSIX form with a leading colon
/// (`:America/Mexico_City`), and a path to the file the name stands for
/// (`/etc/localtime` resolves to `/…/zoneinfo/America/Mexico_City`, and only
/// what follows `zoneinfo/` is the name). A label without a place (`UTC`,
/// `GMT`) and a POSIX rule (`MST7MDT`) are not zones: the table would not
/// name them, and guessing a country from them would be worse than none.
#[must_use]
pub fn zone_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let raw = trimmed.strip_prefix(':').unwrap_or(trimmed);
    let name = raw.split_once("zoneinfo/").map_or(raw, |(_, tail)| tail);
    let ascii = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-' | b'+'));
    if name.is_empty() || !name.contains('/') || name.starts_with('/') || !ascii {
        return None;
    }
    Some(name.to_owned())
}

/// The ISO 3166-1 code a `zone.tab`-shaped table files `zone` under, or
/// `None` when the table does not name it.
///
/// The shape is the tz database's own: one line per zone, tab separated as
/// country, coordinates, zone, comment, with `#` starting a comment line.
/// `zone1970.tab` files a zone shared by several countries under all of them
/// (`CH,DE,LI\tEurope/Zurich`); the first is the zone's own country and is
/// the one taken. A line whose country field is not two ASCII letters is no
/// answer — the file is the OS's, and a country code is not something to
/// guess from a column that changed shape.
#[must_use]
pub fn country_of_zone(table: &str, zone: &str) -> Option<String> {
    table
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let code = fields.next()?;
            let _coordinates = fields.next()?;
            let name = fields.next()?;
            (name == zone).then(|| code.split(',').next().unwrap_or(code))
        })
        .find(|code| code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase)
}

/// The country from the environment, walking `LC_ALL`, `LC_MESSAGES` and
/// `LANG` in that order. The first variable that yields a country wins; one
/// that is unset or has no usable territory falls through to the next. When
/// nothing yields a country there is no "near you" row.
///
/// The environment arrives as a closure so this stays pure and testable; the
/// production caller passes `|key| std::env::var(key).ok()`.
#[must_use]
pub fn detect(env: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|key| {
            let locale = env(key)?;
            from_locale(&locale)
        })
}

/// The country the machine is in: the `zone.tab` answer for the zone the
/// process would use, and the locale when that zone names no country.
///
/// This is the one function with a filesystem: it reads `TZ` or the
/// `/etc/localtime` link and the OS's zone table, and passes them to
/// [`detect_with`], so the decision itself stays pure and is what the tests
/// pin.
#[must_use]
pub fn system() -> Option<String> {
    detect_with(
        |key| std::env::var(key).ok(),
        local_zone().as_deref(),
        zone_table().as_deref(),
    )
}

/// The country two sources answer, together: the zone through the table
/// first, the locale second. A zone the table does not name — or no zone, or
/// no table — is not an error: it simply leaves the locale to answer.
#[must_use]
pub fn detect_with(
    env: impl Fn(&str) -> Option<String>,
    zone: Option<&str>,
    table: Option<&str>,
) -> Option<String> {
    zone.and_then(|zone| table.and_then(|table| country_of_zone(table, zone)))
        .or_else(|| detect(env))
}

/// The zone the process would use: `TZ` when it names one, otherwise what
/// `/etc/localtime` points at. `/etc/localtime` is a symlink into the tz
/// database on the systems this runs on, so the link's target is the zone's
/// name; a file that is not a link answers nothing rather than a guess.
fn local_zone() -> Option<String> {
    std::env::var("TZ")
        .ok()
        .and_then(|raw| zone_name(&raw))
        .or_else(|| {
            std::fs::read_link("/etc/localtime")
                .ok()
                .and_then(|path| zone_name(&path.to_string_lossy()))
        })
}

/// The OS's own zone table, whole. `zone1970.tab` is the current name and
/// `zone.tab` the deprecated-but-still-shipped one — macOS carries only the
/// latter — so the first that reads wins.
fn zone_table() -> Option<String> {
    [
        "/usr/share/zoneinfo/zone1970.tab",
        "/usr/share/zoneinfo/zone.tab",
    ]
    .into_iter()
    .find_map(|path| std::fs::read_to_string(path).ok())
}
