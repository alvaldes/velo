# device-default — the system default as a row, and the fallback when a device fails

`d` lists the machine's outputs, but never the one the machine itself is set
to: a session can only follow the default by having no choice at all. The
picker now offers that default as its own first row, and a chosen device that
cannot be opened falls back to it instead of refusing.

This supersedes nothing in `odd/tasks/audio-device.md`: S1–S6 there still
hold, and this logbook changes two of them by adding a row and a fallback.

## Specs

**S1 — the picker offers the system default as its first row.**
The row is the output the machine is configured to play on: `Default output
(Speakers)`, naming the device it points at, or `Default output` on a machine
that has no default. It carries the live dot when the session follows the
default — nothing chosen, or the default chosen — and `enter` on it makes the
session follow the machine's default from then on. The machine's own outputs
follow it, one row each, exactly as `audio-device.md`'s S1 says.

**S2 — choosing the system default forgets the configured name.**
`[audio] device` is removed from the config file through the surgical
`remove_value` the other keys' `set_value` writes with, and only when the key
was there. The next launch then opens whatever the machine is set to, so a
default that changed between launches is followed instead of overridden. A
blank value keeps meaning no device.

**S3 — a chosen device that cannot be opened falls back to the system default.**
The user's own sentence: "en caso de que al seleccionar una que tenga algun
problema caiga en el fallback de la default del sistema." A device that is
present but refuses the open — no supported config, a refused stream — is
retried once on the system default, announced once through the player's
notices: `audio device "X" could not be opened — using the default output:
<reason>`. The absent case keeps its own sentence from `audio-device.md`'s S3
(`audio device "X" is not present — using the default output`). When there is
no default, or the failing device *is* the default, the error stands as
today: one retry, never a loop.

**S4 — the music never dies to a failed switch.**
The fallback is tried before the old stream is touched; when it fails too,
`audio-device.md`'s S4 holds unchanged: the current output keeps playing and
the status line names the error.

**S5 — nothing else changes.**
The keys, the config write shape, the position-keeping rebuild, bit-perfect's
own fallback, the launch paths and the notice vocabulary stay as they are.

## Tasks

| ID | Spec | Route | Task | Commit |
|:--|:--|:--|:--|:--|
| T1 | S1, S2 | parent | picker rows with the default first, the mark, `enter` routing, `adopt_device(Option<&str>)` writing/forgetting the key — `src/ui/mod.rs`; tests in `tests/audio_device.rs` | this delivery |
| T2 | S3, S4 | parent | `OpenStream` + one open path with the retry on the system default, `fallback_target` and the notice — `src/audio/output.rs`; unit tests there | this delivery |
| T3 | S5 | parent | README `[audio] device` row and `docs/index.html`'s "Pick the output" sentence | this delivery |

## Log

**L1** — user, verbatim: "en las opciones para seleccionar el dispositivo de
salida debe haber una que sea el del dispositivo, o sea el que tiene
configurado el dispositivo para que se sincronice con eso y en caso de que al
seleccionar una que tenga algun problema caiga en el fallback de la default
del sistema."

**L2** — "el del dispositivo" is read as the system default output: the one
the machine (the OS's audio host) is configured to play on, which cpal answers
as `default_output_device()` and `DeviceList::default` already carries. The
existing session rule — `audio_device = None` means "the default" — is what
the new row selects, so the row is a name for a choice the session already
had, not a new kind of target.

**L3** — the fallback lives in the open, not in the interface: `open_output`
became `open_output_stream`, which builds the ring, the tap and the stream, so
a refused stream is caught in one place for both the launch and the switch.
`fallback_target(requested, &list)` is the pure decision — the default unless
the failing device is the default or there is none — and is the testable half;
sound actually moving to the fallback is the author's ears', as `audio-device.md`
L7 already records for the switch itself.

**L4** — the default row's label names the device it points at because the
question the picker answers is "which hole sounds?". The dot stays on the
default row while the session follows the default, even with a player running:
the choice is to follow the machine, and the machine may point elsewhere
tomorrow.

**L5** — the status line says `output: Default output (Speakers)` — the row's
own label — so a switch to the default reads as where the sound is, not as an
empty name. Choosing the row already in use still rebuilds nothing and writes
nothing (`audio-device.md` L6).

**L6** — a switch that falls back adopts where the sound went, not the name
that failed: `adopted_target(requested, opened)` answers the requested device
only when the player's own `device_name()` equals it, else the system default,
and only that case rewrites the row's label. Without this the config would
keep remembering a device that never played and the status line would name it
while the sound came out of the default. A launch keeps the configured name in
the file instead (no switch adopted anything there), so a device that comes
back is picked up again.

**L7** — the delivery is four reviewable slices, each its own commit: the open
path with its unit tests (`src/audio/output.rs`), the picker with the
integration tests (`src/ui/mod.rs`, `tests/audio_device.rs`), the user docs
(`README.md`, `docs/index.html`), and this logbook. Nothing lands on `main`
until the branch is merged; the release then follows `CLAUDE.md`.

**L8** — checks: `cargo test --test audio_device` 31 passed, 0 failed;
`cargo test --lib audio::output` 15 passed, 0 failed; `scripts/check.sh`
(`fmt --check`, clippy `-D warnings`, the whole suite) exit 0, 1397 tests
passed, 0 failed. Pending on the author's ears: that choosing the default row,
and the fallback after a failed device, sound on the machine's own default.
