//! Country detection tests (spec S5, revised in the author's report): the
//! station's country comes from the timezone the machine would use — mapped
//! through the OS's own `zone.tab` — and from the locale when the zone names
//! no country: `LC_ALL`, then `LC_MESSAGES`, then `LANG`. Never from geo-IP,
//! and nothing is mutated to get it. The environment, the zone and the table
//! all arrive as arguments.
//!
//! All fixtures are string literals in this file: no network, no files
//! outside the repo, no new dependencies, no real environment reads.

use velo::radio::country::{country_of_zone, detect, detect_with, from_locale, zone_name};

/// A `zone.tab` in the shape the tz database ships: country, coordinates,
/// zone, comment, tab separated, comments with `#`. The zones are real; the
/// coordinates are the file's, copied for the three lines the tests use.
const ZONE_TAB: &str = "\
# tzdb timezone descriptions
MX\t+1924-09909\tAmerica/Mexico_City\tCentral Mexico
ES\t+4024-00341\tEurope/Madrid\tSpain (mainland)
US\t+404251-0740023\tAmerica/New_York\tEastern (most areas)
";

/// An environment where the locale says the United States — the author's
/// machine, `LANG=en_US.UTF-8`, standing in Mexico.
fn env_en_us() -> impl Fn(&str) -> Option<String> {
    env_of(&[("LANG", "en_US.UTF-8")])
}

/// An environment map for `detect`: the closure the production caller would
/// build from `std::env::var`, pinned to these literals.
fn env_of<'a>(entries: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |key| {
        entries
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.to_string())
    }
}

/// An environment where the named variables are simply absent.
fn env_without() -> impl Fn(&str) -> Option<String> {
    |_| None
}

#[test]
fn territory_with_codeset() {
    assert_eq!(from_locale("es_AR.UTF-8"), Some("AR".to_string()));
}

#[test]
fn territory_alone() {
    assert_eq!(from_locale("en_US"), Some("US".to_string()));
}

#[test]
fn territory_with_codeset_and_modifier() {
    assert_eq!(from_locale("de_DE.utf8@euro"), Some("DE".to_string()));
}

#[test]
fn lower_case_territory_is_normalised() {
    assert_eq!(from_locale("pt_br"), Some("BR".to_string()));
}

#[test]
fn locale_with_modifier_but_no_codeset() {
    assert_eq!(from_locale("es_AR@latin"), Some("AR".to_string()));
}

#[test]
fn surrounding_whitespace_is_trimmed_first() {
    assert_eq!(from_locale(" es_AR.UTF-8 "), Some("AR".to_string()));
}

#[test]
fn c_locale_has_no_country() {
    assert_eq!(from_locale("C"), None);
}

#[test]
fn posix_locale_has_no_country() {
    assert_eq!(from_locale("POSIX"), None);
}

#[test]
fn empty_locale_has_no_country() {
    assert_eq!(from_locale(""), None);
}

#[test]
fn language_without_territory_has_no_country() {
    assert_eq!(from_locale("en"), None);
}

#[test]
fn trailing_separator_with_no_territory_has_no_country() {
    assert_eq!(from_locale("en_"), None);
}

#[test]
fn three_letter_territory_has_no_country() {
    assert_eq!(from_locale("en_USA"), None);
}

#[test]
fn territory_with_a_digit_has_no_country() {
    assert_eq!(from_locale("en_1A"), None);
    assert_eq!(from_locale("en_150"), None);
}

#[test]
fn detect_walks_lc_all_then_lc_messages_then_lang() {
    // LC_ALL wins over both others.
    let env = env_of(&[
        ("LC_ALL", "es_AR.UTF-8"),
        ("LC_MESSAGES", "de_DE"),
        ("LANG", "en_US"),
    ]);
    assert_eq!(detect(env), Some("AR".to_string()));
}

#[test]
fn detect_lc_messages_wins_over_lang() {
    let env = env_of(&[("LC_MESSAGES", "de_DE"), ("LANG", "en_US")]);
    assert_eq!(detect(env), Some("DE".to_string()));
}

#[test]
fn detect_lang_alone_still_answers() {
    let env = env_of(&[("LANG", "fr_FR")]);
    assert_eq!(detect(env), Some("FR".to_string()));
}

#[test]
fn detect_falls_through_when_a_higher_variable_has_no_country() {
    // An LC_ALL without a usable territory must not stop the walk.
    let env = env_of(&[("LC_ALL", "C"), ("LC_MESSAGES", "de_DE"), ("LANG", "en_US")]);
    assert_eq!(detect(env), Some("DE".to_string()));
}

#[test]
fn detect_ignores_unset_variables() {
    let env = env_of(&[("LC_MESSAGES", "de_DE"), ("LANG", "en_US")]);
    assert_eq!(detect(env), Some("DE".to_string()));
}

#[test]
fn detect_with_no_country_anywhere_is_none() {
    assert_eq!(detect(env_without()), None);
    let env = env_of(&[("LC_ALL", "POSIX"), ("LANG", "en")]);
    assert_eq!(detect(env), None);
}

#[test]
fn detect_trims_values_like_the_locale_parser() {
    // The same value with and without trailing whitespace decides alike,
    // and a value that only whitespace yields nothing for the next
    // variable to win.
    let trimmed = env_of(&[("LC_ALL", "es_AR.UTF-8")]);
    let padded = env_of(&[("LC_ALL", "es_AR.UTF-8 ")]);
    assert_eq!(detect(trimmed), detect(padded));
    let blank = env_of(&[("LC_ALL", "  "), ("LANG", "en_US")]);
    assert_eq!(detect(blank), Some("US".to_string()));
}

#[test]
fn detect_never_touches_a_real_environment() {
    // The contract: the closure is the only window onto the environment.
    // Passing one that answers nothing must produce `None` even though the
    // ambient environment may carry LC_ALL/LC_MESSAGES/LANG.
    assert_eq!(detect(|_| None), None);
}

#[test]
fn a_zone_that_names_a_country_wins_over_the_locale() {
    // The author's report: `LANG=en_US.UTF-8` on a machine whose zone is
    // Mexico City said "The United States Of America (near you)".
    let detected = detect_with(env_en_us(), Some("America/Mexico_City"), Some(ZONE_TAB));
    assert_eq!(detected, Some("MX".to_string()));
}

#[test]
fn the_zone_wins_even_when_the_locale_names_another_country() {
    let env = env_of(&[("LC_ALL", "de_DE.UTF-8")]);
    let detected = detect_with(env, Some("America/Mexico_City"), Some(ZONE_TAB));
    assert_eq!(detected, Some("MX".to_string()));
}

#[test]
fn a_zone_the_table_does_not_name_falls_back_to_the_locale() {
    // `Etc/UTC` is a zone, not a place: it must never invent a country.
    let detected = detect_with(env_en_us(), Some("Etc/UTC"), Some(ZONE_TAB));
    assert_eq!(detected, Some("US".to_string()));
}

#[test]
fn no_zone_falls_back_to_the_locale() {
    assert_eq!(
        detect_with(env_en_us(), None, Some(ZONE_TAB)),
        Some("US".to_string())
    );
}

#[test]
fn no_table_falls_back_to_the_locale() {
    assert_eq!(
        detect_with(env_en_us(), Some("America/Mexico_City"), None),
        Some("US".to_string())
    );
}

#[test]
fn no_zone_and_no_locale_country_is_none() {
    assert_eq!(detect_with(env_without(), None, Some(ZONE_TAB)), None);
}

#[test]
fn a_country_field_that_is_not_two_letters_is_no_country() {
    let table = "MEX\t+1924-09909\tAmerica/Mexico_City\tCentral Mexico\n";
    let detected = detect_with(env_en_us(), Some("America/Mexico_City"), Some(table));
    assert_eq!(detected, Some("US".to_string()));
}

#[test]
fn country_of_zone_reads_the_tab_separated_table() {
    assert_eq!(
        country_of_zone(ZONE_TAB, "America/Mexico_City"),
        Some("MX".to_string())
    );
    assert_eq!(
        country_of_zone(ZONE_TAB, "Europe/Madrid"),
        Some("ES".to_string())
    );
}

#[test]
fn country_of_zone_ignores_comments_and_unknown_zones() {
    assert_eq!(country_of_zone(ZONE_TAB, "America/Nowhere"), None);
    assert_eq!(country_of_zone("", "America/Mexico_City"), None);
    // A comment carries the same words and must never match.
    let commented = "# MX\t+1924-09909\tAmerica/Mexico_City\tCentral Mexico\n";
    assert_eq!(country_of_zone(commented, "America/Mexico_City"), None);
}

#[test]
fn a_line_without_its_fields_is_no_country() {
    let short = "MX\tAmerica/Mexico_City\n";
    assert_eq!(country_of_zone(short, "America/Mexico_City"), None);
}

#[test]
fn zone_name_reads_the_shapes_tz_takes() {
    // `TZ` may carry a POSIX colon, a bare zone, or a path to the file.
    assert_eq!(
        zone_name("America/Mexico_City"),
        Some("America/Mexico_City".to_string())
    );
    assert_eq!(
        zone_name(":America/Mexico_City"),
        Some("America/Mexico_City".to_string())
    );
    assert_eq!(
        zone_name("/var/db/timezone/zoneinfo/America/Mexico_City"),
        Some("America/Mexico_City".to_string())
    );
    assert_eq!(
        zone_name(" /usr/share/zoneinfo/Europe/Madrid\n"),
        Some("Europe/Madrid".to_string())
    );
}

#[test]
fn zone_name_rejects_what_is_not_a_zone() {
    // No territory, no zone: `UTC` and `GMT` are labels, not places, and a
    // POSIX rule (`MST7MDT`) is not a name either.
    assert_eq!(zone_name("UTC"), None);
    assert_eq!(zone_name(""), None);
    assert_eq!(zone_name("MST7MDT"), None);
    assert_eq!(zone_name("/etc/localtime"), None);
}

#[test]
fn a_zone_shared_by_several_countries_takes_the_first() {
    // `zone1970.tab` files such a zone under every country it serves; the
    // first is the zone's own, and that is the one the row can be built from.
    let table = "CH,DE,LI\t+4723+00832\tEurope/Zurich\tSwitzerland (most parts)\n";
    assert_eq!(
        country_of_zone(table, "Europe/Zurich"),
        Some("CH".to_string())
    );
}
