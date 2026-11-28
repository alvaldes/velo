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

**S4 — One block mechanism, two screens.**
Verbatim (the author's question and answer): the favourites screen's block and
the radio's block "no es lo mismo" — same gestures, two implementations — and
the chosen way is "B: A mas filas tipadas en favoritos". So: one shared module
owns what a block *is* — the fold memory keyed by block (and by place where a
place owns the block), the `▾`/`▸` label, and the count as its fact in the
places' own wording — and each screen keeps its own typed row enum, both
rendering through it. The favourites screen stops carrying a layout-and-cursor
shim: its rows become typed (a block row and a track row), the cursor walks
them like the radio's walks its own, and folding changes what is shown, never
what a row plays or queues. Same keys (`enter`, `space`), same wording, same
numbering rule (visible rows only) on both screens.

## Tasks

| ID | Specs | What | Commit |
| --- | --- | --- | --- |
| T1 | S1 | the sources order and the tests that pin it | uncommitted |
| T2 | S2 | the saved screens' headers name the parent | uncommitted |
| T3 | S3 | favourites split into two collapsible blocks | uncommitted |
| T4 | S4 | one shared block mechanism; typed rows in the favourites screen | uncommitted |

## Log

**L1** — the author's reports, verbatim: "mejor en este orden: 1. Radio 2.
YouTube 3. Local library 4. Recently played 5. Playlists 6. Favourites";
"en 4,5 y 6 de source debe decir en el header que es Recently... o lo que sea
que es el padre no solo: ▸─ Files [0 tracks]"; "dentro de este Fav hay que
separar por colapsable lo que es library de radio para no mezclar favoritos".

**L2** — **T1, T2 and T3 closed.** What the first screen lists, what the screens behind its saved rows say, and how the favourites are split.

- **The order** (S1) is the author's, and it reads as a rule rather than a list: what goes looking outside the machine first (Radio, YouTube), then the machine's own (Local library), then what you played and what you saved, the saved store closing the screen — playlists before favourites.
- **The headers** (S2): `Recently played`, `Playlists` and `Favourites` are not `View` variants — they are `Position`s inside the library view — so `draw_header` fell into its `Files` arm and titled all three as the command line's list. They now answer their own name and count (`Favourites  [3 favourites]`); `Files` stays where it is true.
- **The favourites screen** (S3) has no row kinds of its own, so the split reuses what the screen already had: a layout built from the store's rows — `▾ library` and `▾ radio`, the second holding the marks whose path is an `http(s)` URL — with the cursor over the *visible* layout while every action still uses the store's own index. That is the invariant worth keeping: folding changes what you see, never what a row plays or queues.
- **Interpretations**: the blocks' counts render as `[n]` in the fact slot (the spec's own sample), not the radio's `<n> <noun>` wording; a block with no rows is not drawn, so a store with one kind shows one block; `space` folds only on a block row and keeps pausing everywhere else.

**L3** — **T4 opens (S4).** The two blocks were built twice: the radio's is a `RowKind` with a fold map keyed per place, the favourites screen's is a local enum plus a layout-and-cursor shim and two fixed booleans. Same gestures, different machinery, and two quiet differences already: the count reads `[2]` there and `2 regions` here, and the radio remembers a fold per place while the favourites remember two flags. The author asked why, and chose the full fix: a shared block module plus typed rows in the favourites screen.
