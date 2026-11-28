# The update notice in the footer

A finished update check already knew a newer version existed, but said it once,
as a status line any later message overwrote. The news now lives in the footer,
where the loading and the index facts live, and stays while it is true.

## Specs

**S1 — A newer version is the footer's news, not a passing message.**
Verbatim: "si hay actualizacion nueva esto debe de decirlo abajo donde sale el
loading y eso debe decir algo como "new update available velo v1.5 por ejemplo
con la version nueva que hay"." The footer's status row carries, right-aligned,
`new update available velo <version>` — the newer version the check found, with
the leading `v` (`velo v1.5.0`) — for as long as the check's answer stands. The
transient status keeps the left of the row and its own behaviour: the notice
never eats a message and a message never hides the notice. With no status to
show the row still carries the notice, and it is the only thing on it.

**S2 — One news, one place.**
The one-shot status line the finished check wrote (`velo v1.5.0 is available —
you have v1.4.0`) is retired: the notice says it, and two surfaces saying it on
the same row is noise. What the check records stays exactly as it was —
`[update] last_check`, the `update_latest` the settings card's `version` row
reads (`1.4.0 — 1.5.0 available`), and silence on a failed check. A narrow
terminal keeps the status' room and drops the notice rather than truncating a
message; the settings card still names the newer version.

## Tasks

| ID | Specs | What | Commit |
| --- | --- | --- | --- |
| T1 | S1, S2 | the notice in the footer, and the retired status line | uncommitted |

## Log

**L1** — the author's report, verbatim: "si hay actualizacion nueva esto debe de
decirlo abajo donde sale el loading y eso debe decir algo como "new update
available velo v1.5 por ejemplo con la version nueva que hay"."

**L2** — **T1 closed.** The notice stands in the footer; the one-shot status line is retired.

- **What it looks like**: `new update available velo v9.9.9` right-aligned on the status row, in the accent and bold, for as long as a newer version holds. The transient status keeps the left (`velo: opening …`, `indexed: …`), so the two share the row instead of one overwriting the other, and with no status the row is the notice alone.
- **The width rule**: the status keeps its room. When the line cannot hold both, the notice is dropped — never truncated, never over a message — and the settings card's `version` row still says `1.4.0 — 1.5.0 available`.
- **What was retired**: `update_tick` no longer writes `velo … is available — you have …` as a status line (S2). The check's other duties are untouched: `[update] last_check` recorded on the loop thread, the answer kept for the card, silence on failure and on a tag that is not newer.
- **Tests**: the three in `tests/ui_state.rs` that pinned the status line were re-pinned to the answer itself (`update_latest`, the version row, `last_check`), and four new ones render the footer — the notice alone, beside a message, absent when nothing is newer, and dropped at 34 columns with the message kept.
- **Note on the run**: the delegated worker failed without a report and left no changes; the parent implemented it inline. Nothing of the worker's was half-applied.

`./scripts/check.sh` green (fmt, clippy `-D warnings`, full suite: **1 388 tests, 0 failed**).

**L3** — **two list fixes rode along, and the preview seam is gone.** The author's report on the screenshots: `Radio [8 sections]` counted the favourites as sections, and a marked radio song with no country code rendered `Artist · -`.

- **The count**: the top's header now counts the rows a person enters. The favourites below the rule are their own block, not sections, and do not count; the test renders a top of four sections and one favourite and demands `[4 sections]`.
- **The placeholder**: `-` is the service's own word for a field it does not know, so `saved_favorite` keeps it out of `library.toml` the way it keeps out an empty string, and the row reads `Artist`. The near-miss is worth recording: the first attempt patched the identical `known` closure in `history_tick` instead, changing what `history.toml` keeps — caught by the failing test, reverted, and the fix landed only where it belongs. Two closures that read alike are a trap, not a coincidence.
- **The preview**: `VELO_FAKE_UPDATE=1.5.0` stood a made-up newer version in the footer so the author could see the notice before a release existed. It was a marked `TEMP(preview)` branch in `draw_footer` and it is removed in this delivery — nothing of the preview ships.

`./scripts/check.sh` green (fmt, clippy `-D warnings`, full suite: **1 390 tests, 0 failed**).
