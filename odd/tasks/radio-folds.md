# Collapsible blocks

The radio's blocks fold: a header is a control with an icon, `enter` toggles it,
and a folded block says how much it hides. The home country's `regions` starts
folded, so its first station is one row away instead of two hundred and twenty.

## Specs

**S1 — A block header is a selectable control with its state in front.**
Verbatim: "puedes hacer que en near to you tenga regiones y estaciones pero que
sean colapsables para no tener que bajar 220 regiones para llegar a la primera
estacion" and "esto de colapsavble debe de tener un icono adelante que
identifique si el elemento esta expandido o calapsado". The header row reads
`▸ <title>` while folded and `▾ <title>` while expanded, and carries the block's
own row count as its fact — a folded block must say what it hides: `220
regions`, `7252 stations`, `3 favourites`, `2 pinned`, in the same `plural`
wording the place headers use. `enter` and `space` on the header toggle the
block; `f`, `a` and `i` on it do nothing. A folded block emits no rows at all,
and the rows it hides take no number. The header itself takes no number, like
the cliamp live row: it labels rows, it is not one.

**S2 — Which blocks fold, and how they start.**
Verbatim (the chosen scope): the country place, the favourites and the pins.
So: the home country's own place folds `regions` and `stations`; the top folds
`favourites` (behind the dotted rule it already has) and a new `pinned` block,
which exists only while the store holds a pin. `regions` starts folded and
`stations` expanded; `favourites` and `pinned` start expanded. The toggle is
remembered for the session — per block and per place, so folding Mexico's
regions says nothing about another country's — and is never written to disk.

**S3 — Nothing else about the list changes.**
The dotted rule stays display only: the cursor never rests on it and `enter`,
`f`, `a` and `i` on it do nothing. The cursor clamps to a selectable row after a
toggle, and every place keeps its numbering over the rows that are visible —
folding a block renumbers what is left without gaps. `esc` still goes back one
level; folding is not a move and never touches the stack.

## Tasks

| ID | Specs | What | Commit |
| --- | --- | --- | --- |
| T1 | S1, S3 | the block row: icon, count, toggle, cursor and numbering rules | uncommitted |
| T2 | S2 | country place, favourites and the new `pinned` block; the session memory | uncommitted |

## Log

**L1** — the author's request, verbatim: "puedes hacer que en near to you tenga
regiones y estaciones pero que sean colapsables para no tener que bajar 220
regiones para llegar a la primera estacion. Y revisa este estilo de colapsable
si se peude usar en otro lugar como por ejemplo en las secciones de favoritos.
Analiza donde mas se puede usar esto. Nota: esto de colapsavble debe de tener un
icono adelante que identifique si el elemento esta expandido o calapsado."
Answers to the three questions asked: scope "País propio + favoritos + pines";
defaults "`regions` plegado, `stations` expandido"; key "`enter`/`space` sobre el
header (con ícono)".

**L2** — **T1 and T2 closed.** A block row is the control; the icon is its state.

- **What a block row is**: `▸ <title>` folded, `▾ <title>` expanded, with the block's own row count as the fact through the same `plural` the places use (`220 regions`, `7252 stations`, `3 favourites`, `2 pins`) — a folded block must say what it hides. It is selectable, takes no number (like the cliamp live row), `enter` and `space` toggle it, `f`/`a`/`i` do nothing, and a folded block emits none of its rows so the visible list renumbers without gaps.
- **The blocks**: the home country's place folds `regions` (folded by default) and `stations` (expanded); the top folds `favourites` behind the dotted rule and holds the pins in a new `pinned` block that exists while there is a pin. The fold memory is the session's, keyed per block and per place (`top|favourites`, `top|pinned`, `country|<code>|regions`, `country|<code>|stations`), never written to disk.
- **The `Rule` kept every rule it had**: the cursor never rests on it and no key acts there. Only the block row changed side, from "never reached" to "a row like any other".
- **The bug the tests caught**: the first pass wired the `pinned` block to the favourites key, so toggling one folded the other. `the_favourites_block_folds` pins them apart — each block toggles alone — and it failed exactly there before the key was fixed. Worth keeping in mind: block identity is a string, and two of them read alike.

Tests: `a_block_row_folds_and_unfolds_with_enter_and_space`, the block facts, the no-gap numbering, the fold memory per place, `the_favourites_block_folds`, `the_pinned_block_holds_the_pins_and_folds`, and the two re-pinned header tests (`j_k_g_and_g_never_rest_on_the_rule`, `enter_f_and_a_on_the_rule_change_nothing_and_a_block_row_toggles`).

`./scripts/check.sh` green (fmt, clippy `-D warnings`, full suite: **1 374 tests, 0 failed**).
