<!-- Gap ledger for this repo: the source of truth for its open gaps. -->
# orbital-lolo — open gaps

Every open gap this repo owns lives here. This file is the source of truth; the monorepo's `docs/Almadar_Gaps.md` only rolls it up.

- **One entry per gap:** `- **<code>** — <what is wrong and where>. <owning package> [mechanical|architectural] — <evidence, prevention rung>`.
- **Codes:** new gaps use this repo's prefix `G-ORBITAL-LOLO-`. Take the "Next code" below, then bump it in the same edit. Codes are never reused or renamed.
- **Close by deleting.** Remove the entry in the same commit as the fix.

- **G-ORBITAL-LOLO-013** [mechanical] — An orbital that extends another and overrides the `listens` of two of its traits that listen to each other (`traits { Menu { listens {…} } Game { listens {…} } }`, each naming the other) validates 0/0 but the page is dead: no boot event reaches any trait, nothing is logged in the browser or the server. Overriding either one alone works. Seen 2026-12-24 on the 3D board of Canyon Colony (`game/strategy/organisms/space-base-depth-3d.lolo` over `space-base-flat`); found by bisecting, the cause is not looked into (the extended trait is renamed `<Orbital>Game`, so a source name bound before the rename is the first suspect). Worked around with one orbital-level `listens` route instead of the second override. Owner: orbital-lolo (extension lowering), or orbital-core if the lowered routes are right. Prevention rung: (2) every lowered listen source must name a mounted trait; a lowering case with two crossed overrides.
  Pillar: none. Severity: medium.
  Root cause: one-off.
  Evidence: observed.
  Validate-preventable: yes (`orb validate` rule).

- **G-ORBITAL-LOLO-014** [mechanical] — A lambda parameter named `item` loses its type: `(array/filter @land (fn item (< (default @item.groundX 0) 1)))` over a declared `[C3Actor]` is refused with ORB_X_OPERATOR_ARG_UNDETERMINED on `item.groundX` and ORB_X_OPERATOR_ARG_TYPE_MISMATCH on the enclosing typed `let`; the same line with the parameter renamed validates 0/0. Seen 2026-12-24 on `game/adventure/atoms/coral-charter-3d-scene.lolo`; the message never names the parameter, so the cause reads as a missing annotation. The likely cause (a reserved binding root called `item` shadowing the parameter) is not looked into. Prevention rung: (1), a parameter that shadows a reserved root is either typed as the parameter or refused by name.
  Pillar: none. Severity: medium.
  Root cause: one-off.
  Evidence: observed.
  Validate-preventable: yes (type system).

- **G-ORBITAL-LOLO-015** [mechanical] — In an orbital that extends another, a wire from a newly declared trait into an inherited one can be lost without a word when it is written in the inherited trait's own override (`traits { Stat { listens { StatChip.RASM_PLACE -> RASM_PLACE } } }`): the file validates 0/0 and the text never paints. Dropping that `listens` override and stating the wire at orbital level (`listens { StatChip.RASM_PLACE -> Stat.RASM_PLACE }`) works; moving only the wire and keeping the override does not (arcade hall stayed empty), so the replaced list itself is at fault. Cause found 2026-12-24 by reading the served program: inside `traits { X { listens { … } } }` a source that belongs to the inherited page frame and is written by its short name (`Surface.RASM_BOOT`, `Theme.RASM_THEME`, `Trend.RASM_TREND`) resolves to nothing and the wire is dropped without a finding, because the frame's traits reach the extending orbital as `<UpstreamOrbital>Surface`. The upstream file itself writes the short name, so copying its list is the natural mistake. Written in full (`GraveyardWatchBoardOrbitalSurface.RASM_BOOT -> RASM_BOOT`) the wire is there. 206 such wires were lost on 31 of the 34 depth and 3D boards under `game/`: no boot event for the game trait (empty title, "Level 1" for every level name), no theme for a text (nothing painted), no keyboard. All were rewritten; other extending orbitals in the tree are not swept. Probably the cause of G-ORBITAL-LOLO-013 as well (its lost boot event is the same wire). Prevention rung: (2) a `listens` source in a trait override that names no trait of the composed orbital is refused, with the full name in the hint, as `ORB_O_TRAITS_UNKNOWN_TRAIT` already does for the `traits {}` key.
  Pillar: none. Severity: medium.
  Root cause: one-off.
  Evidence: observed.
  Validate-preventable: yes (`orb validate` rule).

- **G-ORBITAL-LOLO-016** [mechanical] — In an orbital that extends another, a config override of an inherited trait's `MessageKey` knob loses its type: `traits { Game { config { needsKey: "ac_lives" } } }`, with `ac_lives` in the extending file's own catalogs, is refused with ORB_EMIT_PAYLOAD_FIELD_TYPE_MISMATCH ("field 'key' has value of type 'string', declared as 'MessageKey'"), and the same key is then reported ORB_I18N_KEY_UNUSED in every locale. Seen 2026-12-24 on `survival-depth(-3d).lolo` (`needsKey`) and `city-courier-depth-3d.lolo` (`echoKey`); both removed the override. Reproduce: extend an organism and override any `MessageKey` knob of an inherited trait with a new key. Workaround: declare a trait of your own that sends the text. Owner: orbital-lolo (the override literal is not typed by the knob it overrides). Related: G-CROSS-640 (the brand lost when a trait forwards an orbital-scope knob). Prevention rung: (1) type system.
  Pillar: none. Severity: medium.
  Root cause: one-off.
  Evidence: observed.
  Validate-preventable: yes (type system).

Next code: `G-ORBITAL-LOLO-018`

- **G-ORBITAL-LOLO-017** [mechanical] — A record member typed by an entity does not carry the entity: `struct_payload_properties` (`lower/emit_listen.rs:1253`) takes no entity table and writes `entity: None`, so the member is read as a `Reference`, and with `emits { E { wrap : { item : Item } } }` another entity's row (`emit E { wrap: { item: @payload.other } }`) is accepted, while the same value in a top-level `item : Item` is refused. Owner: orbital-lolo. Found by reading (2026-12-24); no program run. Fix: state whether a nested member is the row or its id, then stamp it from the one derivation `named_entity_fields`. Reproduction: that program, from `.lolo`. Prevention rung: (1) the `.lolo` type system.
  Pillar: none. Severity: medium.
  Root cause: one-off.
  Evidence: finding.
  Validate-preventable: yes (type system).

- **G-ORBITAL-LOLO-012** [mechanical] — The `.lolo` printer writes `-0` as `0`, so a round trip changes the IR (`before=-0.0 after=0`). Seen 12-22 on `behaviors/lolo/game/platformer/atoms/cloud-orchard-clips.lolo` (`{ angle: -0, at: 1 }`), failing `unlower_round_trip::corpus_print_of_parse_is_a_fixed_point_over_every_file`, `corpus_io_behaviors_sample` and `corpus_unlower_of_lower_is_equivalent_over_every_file` (those three also fail on other files with another session's open edits). Owner: orbital-lolo (number printing). Reproduce: round-trip a config value `-0`. Prevention rung: (1) a printer unit case for negative zero.
  Pillar: none. Severity: medium.
  Root cause: one-off.
  Evidence: finding.
  Validate-preventable: no.

- **G-ORBITAL-LOLO-011** [architectural] — A composed orbital (`orbital X = Atom.orbitals.Y { ... }`) cannot carry `page ...` (the parser rejects it) and a `pages { }` override on it is dropped in lowering (`src/lower/orbital_ref.rs` carries `pages_remap` only as a remap of the atom's own pages, never adds one). A composing atom therefore cannot mount a std trait inside the composed orbital, and must either mount it on another orbital's page (trait-wars-castle.lolo mounts BuildTree and GameCalendar on the castle page) or declare a plain orbital with a copy of the std entity shape (trait-wars-campaign.lolo's TwCampFlow copies std-objective-flow's FlowState, a type copy). Owner: orbital-lolo (parser and `lower/orbital_ref.rs`; read-only decision, the crate is under the kernel and shell freeze on main, so the change belongs on the erlang branch). Reproduce: add a `page` to a composed orbital in a Trait Wars atom, or a `pages { }` override, and lower. Prevention rung: (1) the `.lolo` type system (the language should state the page or refuse the override with an author-time error instead of dropping it). Pillar: none. Severity: medium. Root cause: one-off.
  Evidence: observed.
  Validate-preventable: no.

- **G-ORBITAL-LOLO-010** [mechanical] — A record type that declares the same field twice is accepted silently: `riya-level-plain.lolo` had `size : number` on two consecutive lines of its `RiyaPlainFx` type after an agent edit (2026-12-20, erlang), and `orb-erlang validate` answered exit 0 with no finding. A duplicate name in a type is always a mistake and can hide a conflicting second declaration (`size : number` vs `size : string`). orbital-lolo (lowering of `type` / entity field lists). Reproduce: add a second `size : number` line to that type and validate. Prevention rung: (1) the `.lolo` type system (lowering refuses a duplicate field name in a record, entity or payload type).
  Pillar: none. Severity: medium. Root cause: one-off.
  Evidence: observed.
  Validate-preventable: yes (type system).
  2026-12-23 severity re-judged by one rubric, low to medium: Duplicate record fields accepted silently; missing check.

- **G-ORBITAL-LOLO-009** [mechanical] — Unlowering drops a field's nullability: `unlower_round_trip::corpus_io_behaviors_sample` and `corpus_unlower_of_lower_is_equivalent_over_every_file` fail on main (2026-12-15) on `packages/almadar-behaviors/behaviors/lolo/trait-wars/atoms/trait-wars-play.lolo`: `IR differs at /orbitals/0/auxiliaryEntities/0/fields/2/nullable: before=true after=false` (.lolo → IR → .lolo → IR loses the field's `?`). Seen while testing the `[hot]` tag, which does not touch entity fields; the file was last changed 2026-12-14. Reproduce: `cargo test -p orbital-lolo --test it corpus_io_behaviors_sample`. Prevention: the round-trip test itself (rung 3, already catching it).
  Pillar: none. Severity: medium. Root cause: one-off.
  Evidence: finding.
  Validate-preventable: no.

- **G-ORBITAL-LOLO-008** [mechanical] — `reference::language_data_export::language_reference_json_is_current` fails at HEAD 2026-12-02: `constructs.json is stale` (the exported language reference no longer matches what the lowerer declares; a peer's language change went in without `LANGUAGE_REFERENCE_WRITE=1`). Found at the P-060 checkpoint (426/427 lib tests pass; P-060's source-map change does not touch constructs). orbital-lolo. Reproduce: `cargo test -p orbital-lolo --lib language_reference_json`; fix by reviewing the diff and regenerating with `LANGUAGE_REFERENCE_WRITE=1`. Prevention rung: (3) the verifiers (the crate suite at the release check). Pillar: none. Severity: medium. Root cause: OK23.
  2026-12-23 severity re-judged by one rubric, low to medium: Stale language reference export fails a crate test; developer tooling.


- **G-ORBITAL-LOLO-006** [mechanical] — A named string-union alias is refused as a field type inside an `emits` payload: with `type ProcessVerdictKind = "expected" | "unwanted"`, `FLAG_VERDICT -> external { verdict : ProcessVerdictKind! }` fails `ORB_T_TYPE_KIND_MISMATCH: expected Entity, got Alias`, while the same alias is accepted in a `listens` input payload, an entity field and a record alias, and the inlined union `"expected" | "unwanted"` is accepted in the emit. Seen 2026-11-11 in `almadar-std/ops/atoms/std-process-watch.lolo` (trait `ProcessFlags`), which inlines the union as a workaround. Seen again 2026-11-16 with an alias of `SExpr`: `type GuestClientProgram = SExpr` refused on `GUEST_CLIENT -> external { program : GuestClientProgram! }` in `almadar-std/dev/atoms/std-guest-session.lolo`, which writes `SExpr!` there as the workaround. orbital-lolo. Reproduce: put the alias back on that field and validate. Prevention rung: (1) the `.lolo` type system (one resolution of a named type in every payload position).
  Pillar: none. Severity: medium. Root cause: OK1.
  2026-12-23 severity re-judged by one rubric, low to medium: Authors' alias refused in emit payload; inlining union works around.


- **G-ORBITAL-LOLO-003** [mechanical] — Five orbital-lolo tests fail on main (2026-11-06), seen only with `--no-fail-fast` (an earlier failing target stops the run first): `multi_entity` `map_of_entity_rows_validates_compiles_and_types_its_reads` and `a_read_of_a_field_the_entity_lacks_is_refused_through_the_map` (`ORB_X_OPERATOR_NULL_OPERAND` now refuses `object/get` over a map read that can be missing, which the fixtures do on purpose); `tuple_type` `tuple_record_paths_are_inferred_without_accepting_missing_fields` ("unknown tuple member still rejected"); `unlower_round_trip` `corpus_io_behaviors_sample` and `corpus_unlower_of_lower_is_equivalent_over_every_file` (4 almadar-behaviors experience organisms: "reference orbital with imports not shared by every orbital"). Owner per test: the null-operand rule or the fixtures, the tuple inference, the unlower printer. Repro: `cargo test -p orbital-lolo --test <target> --no-fail-fast`. Prevention rung: (3) the verifiers (run every crate's suite to the end at a checkpoint). Folds G-ORBITAL-LOLO-004 (duplicate, 2026-11-07): [mechanical] — `cargo test -p orbital-lolo --test it tuple_type tuple_record_paths_are_inferred_without_accepting_missing_fields` fails at tuple_type.rs:179 ("unknown tuple member still rejected"), reported 2026-11-07 by the iOS/Android parity session; likely from that day's union/record-model commits. Rung: (3) the crate suite. Pillar: none. Severity: medium. Root cause: OK7.


