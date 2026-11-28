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
`Stations without a country`, `Browse genres & tags` and the favourites — no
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
| T1 | S1 | page the directory until it is empty; append pages into the list; cache only the complete answer | |
| T2 | S2 | near-you row inside countries; regions block inside the country place; remove `Place::Regions` | |
| T3 | S3 | `/` filters the focused index | |

## Log

**L1** — the author's request, verbatim: "- eso de cargar solo 200 esta mal
debe cargar todo el contenido no hacer esos cortes y dejar estaciones afuera.
- esto desde dentro de radio (4. Mexico › regions 220 regions) debe de ir
dentro de (2. Browse all countries) como el primer elemento y que diga near
you. - la busqueda "/" dentro de countries debe buscar paises no estaciones.
es la logica, si la vista es de paises y la lista es de paises pues debe
buscar eso no algo que no esta en la lista."
