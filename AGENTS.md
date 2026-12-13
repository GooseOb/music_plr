# goosemusic

YouTube-search music player with local playback and OS media controls, built with
iced 0.14 (`iced::application(boot, update, view)`).

Stack: rodio + symphonia (audio), yt-dlp (stream/download), souvlaki (MPRIS/SMTC/
Now Playing), ureq 3 (HTTP), tokio (runtime), rfd (file dialogs), tracing (logs),
and one SDK per provider: innertube-rs, rsoundcloud, bandcamp, opensubsonic,
musicbrainz_rs (see the doc map).

## Commands

```sh
cargo build && cargo run
# rustfmt.toml uses unstable import options; plain `cargo fmt` silently ignores them
scripts/verify.sh          # cargo +nightly fmt && cargo clippy && cargo test && docs and layer checks
scripts/install-hooks.sh   # once per clone: the same checks run on every commit
```

External tools at runtime: `yt-dlp` (stream/download; the app can install and
update a verified copy itself), D-Bus session bus on Linux for MPRIS
(Windows/macOS use native media controls).

## Git

**Do not commit unless explicitly asked.** Leave changes in the working tree and
report what changed; the user decides when and how it lands. This covers
`git commit` and anything that implicitly commits (`git merge`, `git rebase`,
`git stash`, `git checkout` over local edits). Never `push`, amend, or rewrite
history unprompted. When a commit _is_ requested: one logical change per commit,
imperative subject under ~72 chars, body explaining **why** when the diff doesn't
show it. Run `scripts/verify.sh` before handing work back, committed or not.

Versions are bumped with `./bump_version.sh patch|minor|major|vX.Y.Z`, which
updates `Cargo.toml`/`Cargo.lock` and cuts the `CHANGELOG.md` release section from
`[Unreleased]` (left empty) plus its compare-link reference.

## Invariants

- **No comments in code**, unless the logic is really non-obvious. Comments
  describe _current_ state, never what changed.
- **No backward compatibility for unreleased code.** Compatibility shims (serde
  defaults/aliases, migration branches, legacy structs) exist only for data or
  APIs that shipped in a release. A shape introduced in unreleased working-tree
  changes is changed directly.
- **Single source of truth**: `MusicPlayer` (`presentation/model/state.rs`) holds
  all state; `view()` is pure over `&MusicPlayer` — no `Rc<RefCell<Backend>>`, no
  sync methods. It is not `Clone` (channels). The live session (panes, split tree,
  queue, volume, repeat, library expansion, now-playing snapshot) is
  `MusicPlayer.session` (`presentation/model/session.rs`), so `flush_session`
  only persists it.
- **Async**: `mpsc` channels for cross-thread results, `Task`/`Subscription` for
  the tick and raw events, shared state through `&mut self`. Background work never
  touches `MusicPlayer`; it returns a `BackendResult` that is pushed in the moment
  it arrives. Nothing is delivered by polling.
- **Persistence** goes through the `JsonStore` trait
  (`application/ports.rs`): implementors declare `FILE` (and `LOCATION`) and may
  override `after_load()` for derived in-memory state. The infrastructure-side
  `JsonFileStore` extension supplies the platform path and the file I/O.
- **User-facing errors**: `notify()` / `notify_error()`, pluralized counts through
  `notify_tracks(verb, n, suffix)`.
- **UI text** comes only from `Strings` (`presentation/i18n/`) — never a literal, never
  `ProviderId::name` (see the doc map).
- **UI construction** uses iterators (`once`/`chain`, `dir.row`/`dir.column`),
  never a `Vec` of elements (see the doc map).
- **Runnable actions** are added to `presentation/model/command.rs` (label fn,
  keywords, key hint), never to the view; the palette and the keyboard handlers
  both read it.

## iced API notes

- `bg_*()` / `button_style_*` → `impl Fn(&AppTheme) -> container::Style` (in
  `presentation/ui/styles.rs`); slider styling via `AppTheme`'s `slider::Catalog`.
  `Vertical::Top` (not `::Start`); `rule::horizontal(height)` for dividers.
- Icons: `include_bytes!` + `icon(data,color,size)` →
  `svg::Svg::new(svg::Handle::from_memory(data))`. `Text` uses `.center()`/
  `.align_x()`/`.align_y()`; `Button::on_press_maybe(Option<Message>)` for disabled.
- `event::listen_with()` takes an `fn` pointer; `Subscription::batch` (not
  `::chain`). `Stack` for overlays; `MouseArea::on_move` for hover; `scrollable`
  `.on_scroll()`; `operation::scroll_to`/`scroll_by`.
- Never right-align a `Text` that has `width(Length::Fill)`: iced draws a
  right-to-left paragraph at the box's right edge _plus_ its own width, so the
  glyphs land outside the widget. Wrap it in `direction::leading`/`trailing`
  instead.

## Where things live

| Area | Start at |
|---|---|
| state, panes, view dispatch | `presentation/model/state.rs`, `presentation/model/pane.rs`, `presentation/model/view_data.rs` |
| messages and background results | `presentation/model/message/`, `presentation/update/dispatch.rs`, `presentation/update/results.rs` |
| feature handlers | `presentation/features/*`; shared dispatch core in `presentation/update/*` |
| view | `presentation/features/` (`view.rs`/`view/` per feature), shared widgets in `presentation/ui/widgets/`, dialogs dispatched from `presentation/ui/overlay.rs` |
| stores and on-disk JSON | `infrastructure/data/*` |
| provider backends | `infrastructure/providers/backends/*` |
| playback | `infrastructure/audio/*` |
| lyrics, translation | `infrastructure/lyrics/*`, `infrastructure/translate.rs` |
| strings, locales, direction | `presentation/i18n/`, `presentation/ui/direction.rs` |
| theme, layout constants | `presentation/theme/*` |
| layers, ports, adapters | `domain/*`, `application/*`, `infrastructure/*`, `presentation/*`; layer rules enforced by `scripts/check-layers.sh` |

## Doc map

Read the matching file before changing that area; it holds the invariants and
traps that aren't visible from the code.

- `docs/ai/architecture.md` — module map, state model, data flow, media controls,
  runtime dependencies and self-update.
- `docs/ai/layers.md` — layers and their contents, model contexts, ports, feature
  slices, known knots, and the import rules enforced by the layer check.
- `docs/ai/ui.md` — panes and lists, drag/drop, menus, scroll geometry, palette,
  Home, Edit Track, layout, RTL.
- `docs/ai/providers.md` — dispatch and capabilities, every backend, artist pages,
  custom providers, provider on/off.
- `docs/ai/data.md` — `JsonStore`, on-disk paths, `Track`, local/server/S3
  playlists and their write paths.
- `docs/ai/audio.md` — stream+cache, decoding fallbacks, normalization, progress.
- `docs/ai/lyrics.md` — providers, cache, custom entries, AI translation.
- `docs/ai/i18n.md` — `Strings`, adding a locale, plurals, provider sentences.

## Maintenance

`AGENTS.md` stays a map, not a manual: if `rg` answers it in one call, it belongs
in `docs/ai/`, not here. Budgets are enforced by `scripts/check-docs.sh`
(`AGENTS.md` ≤ 8 KB, each `docs/ai/*.md` ≤ 24 KB), which the pre-commit hook runs
on every commit — add detail to the matching `docs/ai` file instead of growing
this one.

`scripts/check-docs.sh` also fails when a backticked identifier no longer exists
in `src/` (allowlist: `scripts/docs-identifiers.allow`), and when the doc map and
`docs/ai/` disagree. Keep prose about rules and invariants rather than symbol
names, constants or line numbers, which churn.
