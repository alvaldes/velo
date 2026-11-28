# The directory's lists: all of them, where they belong, filtered by what they show

Radio view hardening after the region-index report: a place loads **every**
station the directory has for it (no 200 cut), the home country's entry moves
inside `Browse all countries` as its first row (`near you`), and `/` filters
the list it stands in when that list is an index of countries or tags.

## Specs

**S1 — A place loads every station the directory has for it.**
Verbatim: "eso de cargar solo 200 esta mal debe cargar todo el contenido no
hacer esos cortes y dejar estaciones afuera." A station place (`Country`,
`Tag`, `Search`) pages the directory until it has nothing more, appending each
page to the list while it arrives, and stops only on an empty page, on a page
that repeats the previous one (a directory that ignored `offset`), or after a
bounded number of requests. `Order::Random` loads one page: an offset over a
fresh shuffle repeats rows. The rows `loadable_stations` drops — a URL that is
not absolute http(s) — stay dropped; that is a playability filter, not a cut.
The one status line still says when a page failed; the pages already listed
stay listed, and the place keeps what it loaded.

**S2 — The home country is the first row of the countries list, and its place
holds the regions above the stations.**
Verbatim: "esto desde dentro de radio (4. Mexico › regions 220 regions) debe de
ir dentro de (2. Browse all countries) como el primer elemento y que diga near
you." Chosen shape, verbatim: "Near you abre el país: regiones arriba y
estaciones debajo". So: the top keeps `cliamp radio`, `Browse all countries`,
`Browse genres & tags`, `my stations` and the favourites — no
near-you row and no region rows of its own (T6d's placement, revised twice:
L24 put them at the top, L36 gave them a section row, this puts them where the
countries are). Inside `Radio › countries` the first row is
`<country> (near you)` with its region count as the fact; opening it is the
country place, `<country>`, which lists a `regions` header, the region rows,
a `stations` header and the country's stations. Entering a region is the same
place with `state` set and lists only that region's stations. A country that
is not the home country lists stations alone. With no home country, `Radio ›
countries` has no first row and nothing else changes.

**S3 — `/` filters the list it stands in when the list is an index.**
Verbatim: "la busqueda "/" dentro de countries debe buscar paises no
estaciones. es la logica, si la vista es de paises y la lista es de paises
pues debe buscar eso no algo que no esta en la lista." Chosen, verbatim:
"`/` filtra cuando la lista es de países/regiones/tags". In `Place::Countries`
and `Place::Tags`, `/` opens the filter over that list, exactly as `F` does;
in a place whose list carries stations (`Country`, `Tag`, `Search`,
`NoCountry`, cliamp places) `/` keeps asking the directory for a station name
(S9, issue #15).

## Tasks

| ID | Specs | What | Commit |
| --- | --- | --- | --- |
| T1 | S1 | page the directory until it is empty; append pages into the list; cache the answer whole | uncommitted |
| T2 | S2 | near-you row inside countries; regions block inside the country place; remove `Place::Regions` | uncommitted |
| T3 | S3 | `/` filters the focused index | uncommitted |

## Log

**L1** — the author's request, verbatim: "- eso de cargar solo 200 esta mal
debe cargar todo el contenido no hacer esos cortes y dejar estaciones afuera.
- esto desde dentro de radio (4. Mexico › regions 220 regions) debe de ir
dentro de (2. Browse all countries) como el primer elemento y que diga near
you. - la busqueda "/" dentro de countries debe buscar paises no estaciones.
es la logica, si la vista es de paises y la lista es de paises pues debe
buscar eso no algo que no esta en la lista."

**L2** — **T1 closed.** The cut was `loadable_stations`'s `.take(STATION_CAP)`, a 200-row ceiling on the *list*, and the client's one request. Both are gone: `loadable_stations` now only drops the rows that cannot open, and `RadioData::spawn_stations` walks the directory page by page.

- **The walk**: `client::PAGE_LIMIT` (500, was `DEFAULT_LIMIT` 200) rows a request; `offset` advances by **what the directory sent**, never by what survived the filter, so a page of unplayable rows is walked and not re-asked. It ends on an empty page, on a page whose first station repeats the previous page's (a mirror that ignored `offset` would otherwise loop for ever — the guard compares the raw page's first row, before the filter), on `MAX_PAGES` (400), or after one page when the order is `Random`, where an offset over a fresh shuffle repeats rows.
- **The list grows while the pages land**: `Outcome::StationsPage` per page into the new `RadioView::append_catalog`, `Outcome::StationsDone` ends the wait, `Outcome::StationsFailed` stops the walk with one status line and keeps the rows already listed. The cache (`self.pages`) is written whole on done — and as far as it got on a failed page — so leaving and returning never shows a short list.
- **Cost, said plainly**: a country with 7 252 stations is ~15 requests at 500 a page. That is the price of "cargar todo", and the waiting fact plus the growing list are what make it visible.

Tests: `every_page_of_a_place_lands_and_only_unplayable_rows_are_dropped` (1 200 stations, the walk asks past the last row to learn it is done), `a_page_of_unplayable_rows_costs_nothing_and_never_repeats`, `a_place_that_comes_back_shows_every_page_without_asking_again`, `a_failed_page_keeps_the_rows_already_listed`, plus the paged fixture (`Canned::paged`, `failing_search_after`). Three older tests pinned the ceiling and the one-request shape; they were re-pinned to the page size and the page count, never weakened.

**L3** — **T2 closed.** The home country left the top for the countries list, and the regions moved into the country place.

- `top_rows` is a section list again: `My stations`, cliamp, `Browse all countries`, the `Use my location` question, the pins, `Browse genres & tags`, then the favourites.
- `Place::Countries` opens with `<country> (near you)` (`RowKind::NearYou`, fact = the region count once the states index answered). `Place::Regions` and `RowKind::BrowseRegions` are deleted; the regions render inside `Place::Country` for the home country only: `regions` header, the region rows, `stations` header, the stations. Any other country lists stations alone.
- **Two decisions taken while implementing**: `states_answered` is a flag on the view, because "the index answered with nothing" is not the same fact as "it was never fetched" (the row says `0 regions` only when the empty index really answered); and `open_place` now calls `clamp()`, so entering the country place lands the cursor on its first region instead of on the `regions` header — `back` already did this, `open_place` did not, and the header made it visible. The favourites-only list that opens on the rule is untouched: it is built, not opened.

Tests: the three region tests walk in through `Browse all countries` → `Norway (near you)` → the region; `the_top_never_lists_the_regions_after_the_states_index_lands`, `a_country_that_is_not_the_home_country_lists_stations_only`, `the_country_place_opens_on_its_first_region_not_on_the_regions_header`.

**L4** — **T3 closed.** `/` now filters when the list is an index.

- One guarded arm in the key map: `Place::Countries | Place::Tags` set `typing = true`, exactly what `F` does, so the same filter, the same `  /text` header and the same `esc`/`enter` handling follow. Every other place keeps the search box: `Country`, `Tag`, `Search`, `NoCountry` and the cliamp places still ask the directory for a station name (S9, issue #15), and the `Place::Search` prefill is untouched.
- The README key table named `/` as "search stations by name"; it now says both truths.

Tests: `slash_in_the_country_index_filters_and_asks_nothing`, `enter_on_a_filtered_country_row_still_opens_that_country`, `slash_in_the_tag_index_filters_and_asks_nothing`, and — the preserved path — `slash_in_a_country_place_still_searches_stations_by_name`.

`./scripts/check.sh` green (fmt, clippy `-D warnings`, full suite: **1 367 tests, 0 failed**).

**L5** — **author report: the no-country section keeps its place but changes its name and its rank.** Verbatim: "dejarlo como esta pero quizas cambiarle el nombre a my stations en el numero 4. en vez del 3." So the row is `my stations` — the block belongs to the person, not to the directory's filing — and it sits last of the sections, below `Browse genres & tags`, which takes the third row. The place's header follows (`Radio › my stations`); what it holds does not change: the hand-added `[[station]]` tables and the favourites saved without a `countrycode`, still the only surface the hand-added ones have, and still never a directory request.

The other half of the report is a decision, not a change: the countries index stays as it is — no grouping by letter, no folds there.

**L6** — **author report: the order of the sections, verbatim**: "mejor en este orden: 1. My Stations 2. Cliamp Radio 3. Browse all countries 4. Browse genres & tags". The row moves from last to first and is spelled `My stations`, like the other section rows (`Browse all countries`). It is the one list nobody else wrote, so it stands above what the services offer; cliamp, the countries index and the tag index follow in the order the author named them, the `Use my location` question stays under the countries row, the pins stay above the tags, and the favourites keep the bottom behind their rule.
