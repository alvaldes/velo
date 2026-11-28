# The sources screen and the screens behind its saved rows

Three reports about the first screen and what it opens: the order of the
sources, the header naming the parent instead of `Files`, and the favourites
screen splitting its two kinds behind collapsible blocks.

## Specs

**S1 — The sources screen, in the author's order.**
Verbatim: "mejor en este orden: 1. Radio 2. YouTube 3. Local library 4. Recently
played 5. Playlists 6. Favourites". `Source::ALL` already carries it: Radio,
YouTube, Local library, Recently played, Playlists, Favourites. `enter` on each
row still opens what it opens today.

**S2 — Inside the saved screens, the header names the parent.**
Verbatim: "en 4,5 y 6 de source debe decir en el header que es Recently... o lo
que sea que es el padre no solo: `▸─ Files  [0 tracks]`". The header of
`Recently played`, `Playlists` and `Favourites` reads `▸─ <parent>  [<n>
<count>]` — `Recently played  [12 entries]`, `Playlists  [4 playlists]`,
`Favourites  [9 favourites]` — never `Files`, and never another screen's name.
`Files` stays what it is where it is true: the command line's own list.

**S3 — The favourites screen separates its two kinds behind collapsible
blocks.** Verbatim: "dentro de este Fav hay que separar por colapsable lo que es
library de radio para no mezclar favoritos". The screen holds two blocks, the
local favourites (`library`) and the remote ones (`radio`: the marks whose path
is an `http(s)` URL), each a collapsible row with its own count and the same
`▾`/`▸` language the radio's blocks use, `enter`/`space` toggling it and the
screen's own `esc`/keys otherwise unchanged. A block with no rows is not drawn;
with one kind only there is one block; with neither, the screen says it is empty
as today. Row numbering over the visible rows keeps its current rule.

## Tasks

| ID | Specs | What | Commit |
| --- | --- | --- | --- |
| T1 | S1 | the sources order and the tests that pin it | uncommitted |
| T2 | S2 | the saved screens' headers name the parent | uncommitted |
| T3 | S3 | favourites split into two collapsible blocks | uncommitted |

## Log

**L1** — the author's reports, verbatim: "mejor en este orden: 1. Radio 2.
YouTube 3. Local library 4. Recently played 5. Playlists 6. Favourites";
"en 4,5 y 6 de source debe decir en el header que es Recently... o lo que sea
que es el padre no solo: ▸─ Files [0 tracks]"; "dentro de este Fav hay que
separar por colapsable lo que es library de radio para no mezclar favoritos".
