<!-- Gap ledger for this repo: the source of truth for its open gaps. -->
# orbital-lolo — open gaps

Every open gap this repo owns lives here. This file is the source of truth; the monorepo's `docs/Almadar_Gaps.md` only rolls it up.

- **One entry per gap:** `- **<code>** — <what is wrong and where>. <owning package> [mechanical|architectural] — <evidence, prevention rung>`.
- **Codes:** new gaps use this repo's prefix `G-ORBITAL-LOLO-`. Take the "Next code" below, then bump it in the same edit. Codes are never reused or renamed.
- **Close by deleting.** Remove the entry in the same commit as the fix.

Next code: `G-ORBITAL-LOLO-013`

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


