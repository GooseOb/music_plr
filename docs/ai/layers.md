# Architecture: layers, ports and feature slices

This page is the architecture contract for the layered structure. Read
[architecture.md](architecture.md) for how the code flows. The import rules are
enforced by `scripts/check-layers.sh` on every commit.

The shape is **hexagonal (ports and adapters) around a domain core, with an
iced Elm/MVU presentation on top**. "Domain-driven" here means modelling the
domain where it earns its keep - not adopting every tactical DDD pattern. The
domain has real invariants (queue, listening stats, track identity, playlist
writes); the application layer is deliberately thin; the update loop orchestrates
use cases because in an iced app it *is* the application service.

## Layers

Dependency direction is one-way:

```
domain  ->  util
application  ->  domain, util
infrastructure  ->  application, domain, util
presentation  ->  infrastructure, application, domain, util
```

`presentation` is the composition root and the only layer that may use every
layer below it; the inner layers never import upward.

- **domain** (`src/domain/`) - entities, value objects, aggregates and domain
  services. No iced, no threads, no channels, no filesystem, no network, no
  settings store. It depends on `std`, serde, chrono (pure date math), other
  domain modules and the pure helpers in `util`. Business rules live as methods
  and functions here, not in update handlers.
- **application** (`src/application/`) - ports and the vocabulary shared by the
  layers that talk to them: `ports.rs` (`JsonStore`, `StoreLocation`), settings
  values (`ThemeKind`, translation defaults), locale identity (`Language`) and
  small limits. It never imports infrastructure or presentation.
- **infrastructure** (`src/infrastructure/`) - adapters for the outside world:
  provider backends and their runtime registry, audio, JSON stores and their
  file I/O, HTTP, media controls, dependency installation, translation. It
  implements the application ports and never imports presentation.
- **presentation** (`src/presentation/`) - the outermost layer: iced windows,
  widgets, panes, view data, themes, locale strings, the message vocabulary and
  the Elm update loop. It is the composition root, and
  `presentation/model/state.rs` owns the concrete adapters and wires them
  together.
- **util** (`src/util/`) - pure helpers usable by every layer (collection
  indexing and shuffling, fuzzy matching, text formatting). A helper that reads
  files, spawns a process or opens a socket belongs in infrastructure.

Root state stays a single struct: it is the composition root that owns the
infrastructure instances and the per-context aggregates. It is not an aggregate
spanning the whole app; it is where contexts are composed.

## Presentation feature slices

Inside `presentation`, the iced side is split between a shared core and feature
slices:

- `presentation/features/<name>/` - one module per feature, owning its update
  handlers, its views (`view.rs`, or a `view/` directory when one surface has
  several parts) and its tests. `features/mod.rs` is the index. A feature is
  named after what it does (`playback`, `playlists`, `settings`, `search`), not
  after a technical bucket.
- `presentation/update/` - the dispatch core shared by every feature:
  `dispatch.rs` (`update()` and the message match), `results.rs` (backend
  results), `subscriptions.rs` (tick and raw event subscriptions), `tick.rs`
  (the 1Hz heartbeat) and the shared vocabulary re-exported for the features.
- `presentation/ui/` - the shared widget vocabulary and the root view
  composition: `widgets/` (track list, track page, cards, buttons, inputs,
  feedback, rows, custom iced widgets), `ids.rs` (widget ids and scroll keys),
  `scroll.rs`, `styles.rs`, `direction.rs` and `overlay.rs` (dialog dispatch and
  shared overlay chrome).
- `presentation/model/`, `presentation/i18n/`, `presentation/theme/` - state
  types, locale strings and theme.

Handlers are `impl MusicPlayer` blocks, so features compose through methods on
the root state rather than through module paths. A cross-feature call uses a
crate-visible method, never a feature's private module internals.

## Model contexts

These are the modelling contexts, not deployment boundaries. A context becomes
a module when it has behaviour worth isolating.

| Context | Owns | Home |
|---|---|---|
| Catalog | `ProviderId`, `ProviderTrack`, `ProviderMap`, `ProviderCaps`, search and artist value types, card identity | `domain::catalog`; runtime availability and the offered lists in `infrastructure::providers` |
| Library | `Track`, `TrackAlbum`, genres, saved items, `Card`, `LibraryStore` | `domain::library`, `infrastructure::data::library` |
| Playback | `PlayQueue`, repeat, volume, progress, now-playing rules | `domain::playback`; handlers in `presentation::features::playback` |
| Playlists | playlist entries, write planning, rename debounce, trash | `domain::playlists`, `infrastructure::data::playlists`; handlers in `presentation::features::playlists`; the optimistic undo record stays in presentation because it references panes |
| Lyrics | entries, matching and merge rules, provider clients | `infrastructure::lyrics`; actions in `presentation::features::lyrics` |
| Listening | play records, the history aggregate, listen accounting and statistics rules | `domain::listening`, `infrastructure::data::listening_history`; the statistics page itself in `presentation::features::stats` |
| Session | panes, split tree, navigation, virtual pane ids | `presentation::model::pane`, `presentation::model::session`; handlers in `presentation::features::session` |
| Settings | configuration, custom providers, dependency/update state | `infrastructure::data::config`, `infrastructure::support::deps`, `presentation::features::settings` |

Not every context is a full aggregate. Catalog and Settings are mostly value
objects and configuration; Playback, Playlists, Library and Listening have real
invariants and are modelled as aggregates. The application layer stays thin on
purpose: it holds ports and shared values, not use cases. Use-case orchestration
lives in the presentation update loop, and a context's rules move into the
domain when an extraction removes them from a handler without changing
behaviour.

## Ports

Traits in the application layer, implemented by infrastructure and wired up at
the composition root. Dispatch is static: the root state holds the concrete
`AudioPlayer` directly and probe calls go to a plain function, so there is no
generic parameter, no vtable and no per-call indirection. A trait exists only
where a caller is generic over it: `JsonStore` is used through the blanket
file-store impl.

- `JsonStore` (`application/ports.rs`) - a store's identity: file name, base
  directory and an `after_load` hook. The platform path and the file I/O are the
  infrastructure-side `JsonFileStore` extension in `infrastructure/data/mod.rs`:
  `path` defaults from the identity and only a store with an unusual path
  overrides it, and under `cfg(test)` the file store neither reads nor writes
  user directories.
- `AudioPlayer` (`infrastructure/audio`) is held concretely by the root state
  and exposes its own API. `PlayerState` and `ClientEvent` are infrastructure
  values (audio and provider vocabulary); presentation is outermost and may
  import them, so adapters do not have to pollute the domain to cross the
  boundary. `probe_duration` (`infrastructure/audio/probe.rs`) is a plain
  function, not a port.
- provider lookup, search, browse, resolve, download and playlist writes are
  implemented by `infrastructure::providers`, whose backends are the
  anti-corruption layer between provider APIs and domain types.
- lyrics fetch and AI translation are implemented by `infrastructure::lyrics`
  and `infrastructure::translate`.
- OS media controls and self-update are implemented by `infrastructure::support`
  and `presentation::features::updates` so they stay outside the domain.

Background work uses channels and the push-bridge; a port call from the
presentation layer may return a `Task` or post a `BackendResult`, but the domain
never sees either.

## Known knots

1. **Provider runtime facts are process-global.**
   `infrastructure/providers/registry.rs` keeps the disabled set, the offered
   lists, the custom-server registry and tool availability in process statics,
   because threading them through every `ProviderId` call site would touch most
   of the UI. The domain only defines static provider facts
   (`base_capabilities`, brand names, `builtin_all`); the registry layers
   runtime availability on top. Under `cfg(test)` the disabled set and the
   offered-list cache are per-thread, so parallel tests cannot see each other's
   toggles.
2. **Session persistence lives with the root state.** `SessionState`
   (`presentation/model/session.rs`) implements `JsonStore` and uses the
   infrastructure file helpers, because the session is presentation state that
   is persisted. It is the one store outside `infrastructure/data`.
3. **Message vocabulary.** `Message` and `BackendResult`
   (`presentation/model/message/`) carry pane, view and store types, so they
   stay in presentation with the update loop that consumes them. Splitting the
   pure backend payloads out is possible only after those types move.

## Rules

- Code obeys the layer rules. `scripts/check-layers.sh` enforces them for
  `domain`, `application`, `infrastructure`, `presentation` and `util` with no
  allowlist and no count ratchet.
- No imports from a module into a layer that depends on it. If a domain type
  needs an outside fact, add a port; do not reach for a store or a global.
- Feature slices compose through `MusicPlayer`; a slice does not reach into
  another slice's private modules.
- On-disk JSON stays byte-compatible: moving a type must not change its serde
  shape.
- The public crate root exports `APP_NAME`, `ProviderId`, `Track`, `PlayQueue`,
  `data_path`, `BackendResult`, `Message`, `MusicPlayer` and `TEXT_SIZE_MD`, so
  integration users do not follow internal moves.
- The matching `docs/ai` page is updated in the same change as the code it
  describes; this page tracks structure only.

## Guardrails

- `scripts/check-layers.sh` joins multiline `use` blocks before matching, so
  grouped imports cannot evade a rule. It uses portable word boundaries (BSD
  grep has no GNU `\b`), bans IO/runtime/widget crates and `std` IO,
  clock/environment access and mutable synchronisation from the pure layers,
  and treats the crate-root re-exports as presentation names, so
  `crate::Message` cannot slip into an inner layer. It fails on any import
  across a forbidden boundary; there is no allowlist. It is a textual
  guardrail, not a sandbox: review still catches deliberate aliasing.
- Tests are code and obey the same layer rules: a `util` test uses a local type
  instead of importing a domain one.
- `scripts/check-docs.sh` checks that backticked source paths resolve, so a
  file moved without updating its docs fails verification. Genuine non-path
  tokens go in `scripts/docs-paths.allow`.
- `util` contains only pure helpers. A helper that reads files, spawns a
  process or opens a socket belongs in infrastructure.
