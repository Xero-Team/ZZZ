# Reference: ZZZ Code Smell Catalog

Normative material for `hunting-code-smells`. Read the sections this review needs;
the table below maps a touched area to its section.
Keep the report in Simplified Chinese; keep code, commands, and this catalog in
English.

## Contents

Read `How to use this catalog`, `Severity model`, and `1. ZZZ hard rules` first;
every review needs them. Then read only the sections the change touches.

| If the change touches | Read |
|---|---|
| `unsafe`, FFI, raw pointers, concurrency, task lifetime | `2. Memory safety and UB contract (P0/P1)` |
| Rust API shape, ownership, iterators, error handling | `3. Rust idiom smells (P1)` |
| module or function structure, naming, dependencies | `4. Clean Code structure smells (P1/P2)` |
| GPUI entities, contexts, subscriptions, view layout | `5. GPUI and architecture smells (P1/P2)` |
| user-facing strings, locale catalogs, docs | `6. i18n and docs smells (P1/P2)` |
| a claimed speedup or allocation win | `7. Quality optimization leads (P2)` |
| choosing scanners or running gate commands | `8. Mechanical checks` |
| writing the report | `9. Review report template` and `11. Verification evidence` |
| deciding whether to publish a finding | `10. Reviewer anti-patterns` |
| a Google or Microsoft baseline rule | `3. Rust idiom smells (P1)`, then `docs/src/development/coding-standards.md` |

`Sources` is provenance only; read it when a rule's origin is questioned.

## How to use this catalog

- Work top-down by severity. Do not spend time on P2 polish while a P0 exists.
- Every finding needs a `file:line`, the rule ID or a one-line smell name, and
  the smallest safe fix. No `file:line`, no finding.
- Detection commands are leads, not proof. Read the surrounding code before
  reporting.
- When a rule overlaps an existing skill, defer: upstream absorption to
  `absorbing-upstream`, philosophy removal to `enforcing-philosophy-absence`,
  skill authoring to `creating-skills`.

## Severity model

| Severity | Meaning | Examples |
|----------|---------|----------|
| P0 | Correctness, safety, philosophy, or an explicit project rule is violated. Blocks merge. | `unwrap()`, `let _ =` on fallible, dropped task, philosophy surface, `mod.rs`, i18n key mismatch |
| P1 | Idiom or structural regression with clear, contained fix. | unnecessary clone, stringly typed, function does two things, feature envy |
| P2 | Polish or opportunity, safe to defer. | naming precision, magic number, comment cleanup, unused dep |

Rule IDs in sections 3-4 keep their Clean Code letters (`G5`, `N1`, `F1`, …)
and rust-skills prefixes (`own-`, `anti-`, `perf-`, …) so they can be traced to
the sources. Section 2 uses `MEM-` IDs anchored to a named clause in the
Reference or the FLS, so each finding cites the language contract and not an
opinion. A `google-` ID marks an item from the Google Rust Style Guide that no
lint enforces and that ZZZ kept; the same section records the items it dropped.

Severity is only one axis. Whether the reviewed change introduced a finding is
the other, and it decides whether the finding blocks this change. A P1 that
predates the diff belongs under 「历史遗留」 in the template, not under a
blocking heading; the two classes are orthogonal, so P1 does not mean the same
thing in each.

## 1. ZZZ hard rules (P0)

These come from `.rules`, `AGENTS.md`, `clippy.toml`, and
`[workspace.lints]`. They override every idiom preference.

| ID | Rule | Detect | Fix |
|----|------|--------|-----|
| Z-PANIC | No `unwrap()` / `expect()` outside tests and true invariants | `rg -n '\.unwrap\(\)|\.expect\(' <path> --glob '*.rs'` | `?`, `ok_or`/`context`, or `expect("invariant: …")` only when the invariant is real |
| Z-DISCARD | No `let _ =` on fallible operations | `rg -n 'let _ = ' <path> --glob '*.rs'` | `?`, `.log_err()`, `.detach_and_log_err(cx)`, or explicit `match` |
| Z-MODRS | No `mod.rs` | `git ls-files '**/mod.rs'` | move to `src/<module>.rs` and update the parent `mod` declaration |
| Z-TASK | Dropped `cx.spawn` / `cx.background_spawn` is cancelled | `rg -n 'cx\.(spawn|background_spawn)' <path>` | await, `detach()`, or store the `Task` in a field |
| Z-CX | In `Entity::update` use the inner `cx`; never re-enter the same entity | read each `update` closure | use the closure's `cx`; restructure to avoid nested self-update |
| Z-PROC | Use `smol::process::Command`, not `std::process::Command` | `cargo xtask clippy` (disallowed-methods) or `rg -n 'std::process::Command'` | `smol::process::Command` |
| Z-TIMER | GPUI tests use executor timers | `rg -n 'smol::Timer::after' <path>` | `cx.background_executor().timer(dur).await` |
| Z-SERDE-IO | Parse from slice, not reader | `rg -n 'serde_json(_lenient)?::from_reader' <path>` | read into `Vec`/`String`, then `from_slice` |
| Z-I18N-MISS | User-facing text is localized | `rg -n 'Label::new\("|\.child\("[A-Z]|SharedString::from\("[A-Z]' <path>` (leads) | `i18n::tr(cx, "key", "fallback")` |
| Z-I18N-KEYS | Key sets match in both catalogs | see section 8 locale parity | add the missing key to `en.json` and `zh-CN.json` |
| Z-I18N-FB | In-code `fallback` equals `en.json` value | `rg -n 'tr\(cx, "[^"]+", "[^"]*"' <path>` | make fallback identical to the `en.json` entry |
| Z-PHIL | No rejected commercial/network surface returns | `cargo xtask check philosophy` (also run as the `cargo xtask clippy` preflight); `script/check-philosophy` | delete the surface; never gate it behind a setting |
| Z-COMMENT | Comments explain why only | `rg -n '^\s*//' <path>` | delete restating/organizational comments |
| Z-NAMES | Full-word variable names | naming pass | rename abbreviations |
| Z-GLOB | No glob imports and no new prelude modules. Allowed: `use super::*` in a test module, a non-leaf module forwarding its own submodules, the existing `gpui::prelude` / `ui::prelude` | `rg -n '^\s*(pub )?use [a-z_0-9:]+::\*;' <path> --glob '*.rs'` | import the names; the 168 glob imports and two prelude modules that predate the rule stay |
| Z-EXPECT | A suppression reads `#[expect(lint, reason = "…")]`, not `#[allow]`, so a suppression that stops matching fails the build | `rg -n '#\[allow\(' <path> --glob '*.rs'` | `#[expect(…, reason = "…")]`; `#[allow]` stays correct in generated code and in macros that expand into other crates |
| Z-PUBAPI | An enum or all-public-field struct that another workspace crate matches or constructs is `#[non_exhaustive]`, and any type another crate can name implements `Debug` | `rg -n '^pub (enum\|struct)' <crate-boundary type>`; check `Debug` | add the attribute and the impl; a type holding a secret gets a hand-written `Debug` plus a test that the secret does not render |
| Z-CONST | A literal whose meaning is not evident from its line becomes a named `const` whose doc comment records why that value, what breaks if it changes, and which external system depends on it | read the line; no reliable detector | hoist to `const NAME: …` with the why comment; a literal the line already explains is fine |
| Z-FILES | Prefer existing files; no speculative new files | `git diff --stat` | fold into the existing logical component |

### Philosophy gate detail

`cargo xtask check philosophy` asserts that removed surfaces stay removed: product
defaults, source tree, locale catalogs, legal, and docs. If a change
reintroduces telemetry, accounts, billing, trials, hosted AI/collab,
auto-update, or a default remote endpoint, it is P0. The fix is deletion, not
configuration. Hand the removal to `enforcing-philosophy-absence` if it is
larger than the reviewed change.

## 2. Memory safety and UB contract (P0/P1)

Source of truth: the Rust Reference UB list, the FLS legality rules, and the
UCG/MiniRust aliasing models. Section 1 rules are project-local; these are the
language-level contract, so they outrank every idiom and structural preference
below.

Read this section when the change touches `unsafe`, FFI, raw pointers,
`MaybeUninit`, `transmute`, `repr`, manually managed allocation, or a
hand-written interior-mutability type. When none of those are in scope, say so
in one line and move on — do not invent memory-safety findings.

### 2.1 Where trust is localized

Every formal system in `Sources` concentrates its trust in one place: lambda-Rust
in the lifetime logic, RustHornBelt in the prophecy/unsafe interface, Verus in
`external_body` and `assume`, Creusot in `#[trusted]`. The review lesson is not
the prover; it is that a soundness argument is only as strong as its trusted
base. ZZZ has no mechanized spec, so its trust base is:

1. new or widened `unsafe` blocks, `unsafe impl`, and `unsafe fn` signatures;
2. the FFI boundary (`crates/gpui_macos`, `crates/gpui_windows`, `crates/sqlez`,
   `crates/database_core`, `crates/media`, `crates/video`, `crates/util`);
3. hand-written buffers and interior-mutability types anywhere;
4. `vendor/` code, only when the change edits it.

Review in that order. A P0 memory-safety finding outside those four areas is
rare enough that you should double-check it before reporting.

### 2.2 Rule table

| ID | Contract | Detect | Fix |
|----|----------|--------|-----|
| MEM-ALIAS | A live `&T` referent is not mutated (except inside `UnsafeCell`); a live `&mut T` referent is not read or written through any other pointer and no other reference points to it; `Box<T>` counts as `&'static mut T`. Violating this is UB. Reference `behavior-considered-undefined.md` `r[undefined.alias]`; FLS `ownership-and-deconstruction.rst` aliasing rules | `rg -n 'as \*mut\|as \*const\|: \*mut \|: \*const '`; two pointers derived from one place; a stored `&mut` reused after a second borrow | one owner at a time; `UnsafeCell` for interior mutation; shorten each raw pointer's live range |
| MEM-PROV | Pointer arithmetic stays inside the same live allocation; a `usize` round trip does not restore provenance. Reference `r[undefined.place-projection]`, `memory-model.md` (bytes carry optional provenance) | `rg -n 'as usize\b\|wrapping_offset\|\.offset\('` | keep `*const T`/`*mut T` and use in-bounds `add`/`offset`; use `expose_provenance` / `with_exposed_provenance` only when an integer is genuinely required |
| MEM-VALID | Producing an invalid value is UB: `bool` is `0`/`1`, `char` is a non-surrogate scalar, an enum discriminant is valid, a `fn` pointer is non-null, scalars and pointers are initialized. Reference `r[undefined.validity]` | `rg -n 'mem::zeroed\|mem::uninitialized\|transmute'` | `MaybeUninit` plus explicit initialization; never `zeroed()` for a type whose all-zero pattern is invalid |
| MEM-INIT | Reading uninitialized memory is UB. `assume_init` only after full initialization; `Vec::set_len` only after every element is written; no `ptr::read` of an uninitialized place. FLS `ownership-and-deconstruction.rst` ("all memory starts as uninitialized"; a variable shall be initialized before it is accessed) | `rg -n 'assume_init\|set_len\(\|ptr::read'` | `write` then `assume_init_read` in that order, or a safe container |
| MEM-ALIGN | A place based on a misaligned pointer is UB when loaded or stored, and alignment comes from the dereferenced pointer type, not the field type. Reference `r[undefined.misaligned]` | `rg -n 'read_unaligned\|write_unaligned\|repr\(packed\)'` | `read_unaligned`/`write_unaligned`, or drop `repr(packed)` |
| MEM-CELL | `UnsafeCell<T>` is the only legal way to mutate through `&`; multiple `&mut UnsafeCell<T>` aliases are still UB. Reference `interior-mutability.md`; FLS (referent of an immutable reference is mutable only when the type has interior mutability) | `rg -n 'repr\(transparent\)'` near a `*mut` field; `&`→`*mut` casts | use `UnsafeCell`, or a GPUI entity / atomic |
| MEM-LAYOUT | `repr(Rust)` layout is unspecified (field order, padding), so `transmute` between `repr(Rust)` types and an FFI struct without `repr(C)` are unsound by contract. Reference `r[layout.repr.rust.unspecified]`, `r[layout.repr.c]` | `rg -n 'transmute\|repr\(C\)'` | `repr(C)` at the boundary, or a field-by-field conversion |
| MEM-UNSOUND | A safe API must not let safe client code reach any of the rows above; `unsafe` code that a safe caller can misuse is unsound. Reference `r[undefined.soundness]` | an `unsafe fn` that does not need `unsafe` at the call site; an invariant that exists only in a doc comment | mark it `unsafe`, narrow to `pub(crate)`, or add the runtime check |
| MEM-DOC | Every `unsafe` block and `unsafe fn` names the invariant it relies on, plus why the safe equivalent is not viable. `.rules` mandates this for new and changed code, so a bare `unsafe` there is P0; a pre-existing site is P1: report it, do not mass-edit | `rg -n 'unsafe \{\|unsafe fn'` cross-checked against `rg -n '// SAFETY:'` | add the `// SAFETY:` comment stating the invariant, not the code's behavior |

### 2.3 Aliasing models are not normative

Stacked Borrows and Tree Borrows (`unsafe-code-guidelines/wip/stacked-borrows.md`,
`wip/tree-borrows.md`) say so in their own headers: not normative, not endorsed
by the UCG WG, describing what Miri implements, with MiniRust as the
authoritative text. So never cite either model as "the rule". Cite the
Reference's `r[undefined.alias]` outline, and treat Miri as the executable
oracle:

- Miri needs a nightly toolchain; `rust-toolchain.toml` pins `1.100.0`, so the
  entry point is `cargo xtask miri -p <crate>`, which addresses `cargo +nightly
  miri` itself. The curated list in `tooling/xtask/src/tasks/miri.rs` is a CI
  gate, so a crate on that list is covered; one that is not is a manual lead.
- Do not report "Miri is clean" unless you ran it, and say which crate and
  toolchain.

### 2.4 What not to do

- Do not turn a soundness finding into a lint suppression or a widened
  `unsafe` scope; both hide the invariant instead of stating it.
- Do not propose a `debug_assert!` as the fix for a UB path. Debug assertions
  vanish in release; state the precondition or enforce it.
- Do not rewrite an FFI shim you cannot build or test on its target platform.
  Report `file:line` and the clause it breaks.

## 3. Rust idiom smells (P1)

Derived from the rust-skills rule set. Apply only where the project rule does
not already decide.

### Baseline-language items already gated

Do not hand-report what the gate already fails on. `cargo xtask clippy` passes
`--deny warnings`, so clippy's default `style` group is binding, and these
Google items are already covered: `&Box<T>` / `&Vec<T>` / `&String` parameters
(`borrowed_box`, `ptr_arg`), `len()` without `is_empty()`
(`len_without_is_empty`), `new()` without `Default` (`new_without_default`), a
hand-written impl that `#[derive]` expresses (`derivable_impls`), and a custom
`from_str` where `FromStr` belongs (`should_implement_trait`). A hit there is a
gate failure, not a review comment.

One row of Google's flexible-reference table is not gated: `clippy::ref_option`
(`&Option<T>` → `Option<&T>`) is pedantic and unenabled, with 46 pre-existing
sites recorded in `Cargo.toml`. Report it only in a signature the diff changes.

### Ownership and borrowing (`own-`, `anti-`)

- `own-borrow-over-clone`: `.clone()` used to dodge the borrow checker, clone
  in a loop, or clone just to read. Detect:
  `rg -n '\.clone\(\)' <path>` then check liveness. Fix: borrow, or restructure.
- `own-slice-over-vec` / `anti-string-for-str`: `&String`, `&Vec<T>` in
  signatures. Fix: `&str`, `&[T]`, or generic `impl AsRef<str>`.
- `anti-vec-for-slice`: pass `Vec<T>` where `&[T]` works.
- Excessive `Arc`/`Mutex`/`Rc<RefCell<_>>` where ownership or a GPUI entity
  would do (`anti-over-abstraction`).

### Error handling (`err-`, `anti-`)

- `anti-unwrap-abuse`, `anti-panic-expected`: panic on recoverable input.
- `anti-empty-catch`: errors swallowed with `if let Err(_)`, `.ok()`,
  `let _ =`, or an empty `match` arm.
- Error type is a `String` or `anyhow::Error` in a public library API where a
  typed error (`thiserror`) belongs. Apps may use `anyhow`.
- `.map(|_| ())` or `.unwrap_or_default()` hiding a failure that the caller
  needs.

### Type safety (`type-`, `anti-`)

- `anti-stringly-typed` / `type-no-stringly`: strings or `&str` standing in for
  an enum, command, or identifier.
- Boolean parameters selecting behavior (`F3`, `G15`, `type-enum-states`). Fix:
  split the function or take an enum describing the intent.
- Primitive obsession / sentinel values (`-1`, `usize::MAX`) instead of
  `Option`, `NonZero`, or a newtype (`type-newtype-ids`,
  `type-newtype-validated`).
- `Deref` used to fake inheritance instead of `type-deref-coercion` guidance.

### API and abstraction (`api-`, `anti-`)

- `F1` too many arguments (4+). Fix: parameter struct or builder.
- `F2` output arguments. Fix: return values, or a method on the mutated type.
- `anti-over-abstraction`: trait/generic/introduction added for a single
  caller, or a trait with one implementor that is not a test seam.
- `anti-type-erasure`: `Box<dyn Trait>` where `impl Trait` or a generic is
  enough; `trait-dyn-vs-generic`.

### Async, concurrency, performance (`async-`, `conc-`, `perf-`, `mem-`)

- `anti-lock-across-await`: a `Mutex`/`RwLock` guard held across `.await`.
- Blocking work (`std::fs`, `std::process`) inside an async body.
- `anti-collect-intermediate`: `.collect::<Vec<_>>()` immediately iterated.
- `anti-format-hot-path`: `format!`/`to_string()` in a hot loop.
- `anti-index-over-iter`: `for i in 0..v.len() { v[i] }` instead of iteration.
- `perf-*`: default hasher in a hot map, repeated allocation, missing
  `with_capacity` on a known-size `Vec`.

### Unsafe (`unsafe-`)

The contract for `unsafe` lives in section 2; these three rust-skills IDs are
the style half of it.

- Missing `// SAFETY:` comment (`unsafe-safety-comment`, and `MEM-DOC`).
- Over-broad `unsafe` scope (`unsafe-minimize-scope`).
- `unsafe` without a Miri-visible test (`unsafe-miri-ci`). Report, do not
  rewrite.

### Google baseline, review-only (`google-`)

Rules from the Google Rust Style Guide that no lint enforces. The adoption
ledger is `docs/src/development/coding-standards.md`; a finding that contradicts
it is wrong whatever the guide says.

- `google-must-use`: a function whose return value is the only useful effect (a
  pure lookup, a lazily evaluated computation), or whose return value carries an
  error the caller cannot ignore, needs `#[must_use]`. A type that is an error
  or a deferred computation carries it in turn. Detect: read the signature, then
  find a caller that drops the value. Fix: the attribute, not a doc sentence.
- `google-options-default`: a struct whose fields are all public and whose job
  is carrying options implements `Default`, so `Struct { a: 0, ..Default::default() }`
  works. A `From` impl that is a primary constructor is paired with an
  inherent `new` / `new_from_foo` / `from_foo`.
- `google-ext-trait`: an extension trait exists only to add methods to a foreign
  type, which is why it carries the `Ext` suffix and is owned by the owner of
  that type. A trait defined to organize code, or to hold a single impl, is
  `anti-over-abstraction` instead.
- `google-tuple-struct`: a tuple struct with two or more fields whose indexes
  the reader has to look up. Fix: named fields. A single-field newtype stays a
  tuple struct.
- `google-catch-unwind`: new code that depends on `panic::catch_unwind` for a
  property it needs. The existing sites isolate an entry point (the threaded
  dispatcher, an archive member, the remote server, a visual test run), which is
  Google's defense-in-depth exception; correctness that only holds because a
  panic was caught is the finding.
- `google-no-main-hook`: code that runs before `main()` through `ctor`. `ctor`
  is a workspace dependency with one test-only use in `tab_switcher`; a new
  library-level registration hook is the finding.

### Baseline items ZZZ did not adopt (do not report)

Read `docs/src/development/coding-standards.md` before reporting any of these.
Each is a recorded decision, not an oversight.

- Google's `[chrome]` rules: no `async` / `.await`, no `std::thread`,
  `chromium::import!()`, one crate per abstraction. ZZZ is async throughout on
  the GPUI dispatcher and sizes crates by compile cost.
- "Avoid `Rc` and `Arc`" as an absolute. `Arc` is how a GPUI entity handle, a
  `SharedString`, and a shared service are passed. What stays reportable is
  `Rc<RefCell<T>>` standing in for an `Entity`, and a clone where a borrow works.
- "Reporting errors": `panic!` for a violated invariant. ZZZ production paths
  use `?` / `.log_err()`, and `unwrap` / `expect` remain a P0 finding (Z-PANIC)
  rather than the sanctioned report mechanism.
- Iterator-returning APIs and `impl Into<T>` parameters "in library code". Every
  workspace crate is `publish = false`, and the guide's own application-code
  note prefers `Vec<T>` returns and concrete parameters, so a `Vec` return,
  a `&str` parameter, or an `impl Into<SharedString>` GPUI builder is not a
  finding here.
- Import style: "type names imported and used unqualified" and "qualify
  top-level calls with a module name". ZZZ keeps its existing mixed practice;
  only the glob-import rule (Z-GLOB) binds.
- Chromium's flat-file crate layout and one-file crates. The surviving rule is
  `.rules`: an existing file unless it is a new logical component (Z-FILES).

## 4. Clean Code structure smells (P1/P2)

Adapted from `clean-code-skills` to Rust. Use the letter IDs in reports.

### Functions

- `F3` / `G15` flag and selector arguments.
- `G30` function does more than one thing. Detect by sectioning the body.
- `G34` statements at mixed abstraction levels in one function.
- `G10` variables declared far from first use; private fn far from caller.
- `G28` complex boolean inline. Fix: extract `fn should_…` or a named `let`.
- `G29` negative conditionals (`if !thing.should_not_…`).
- `G33` boundary expressions (`level + 1`) repeated. Fix: named local.
- `google-explicit-types`: a bare `.into()`, `.parse()`, or a long iterator
  chain whose result type the reader cannot infer. Fix: annotate the binding;
  a turbofish only when the compiler forces one.
- `google-combinator-chain`: a combinator chain constructed in the header of a
  `for` loop. Fix: bind the chain to a named variable that says what it
  selects. A plain `for` loop also beats `for_each` (`needless_for_each` is
  already denied, so this half needs no report).

### Duplication, dead code, clutter

- `G5` duplication: copy-pasted blocks, repeated match/if-else ladders, similar
  algorithms. This is the highest-value structural smell.
- `G9` / `F4` dead code: unreachable arms, uncalled private fns. Rust's
  dead_code lint catches some; check `#[allow(dead_code)]` sites.
- `G12` clutter: unused variables, no-op `impl`, information-free comments.
- `C5` commented-out code. Delete it.
- `C3` / `C2` redundant or obsolete comments.
- `G25` magic numbers and magic strings. Fix: named constant.
- `G16` obscured intent: dense expressions without explanatory locals (`G19`).
- `G11` inconsistency: the same concept named or handled differently in
  nearby code.
- `G14` feature envy: a free fn reaching through another type's accessors.
- `G36` transitive navigation (Law of Demeter): `a.get_b().get_c().do_thing()`.
- `G13` / `G17` misplaced responsibility: code placed for convenience, not
  where a reader expects it.
- `google-rustfmt-skip`: `#[rustfmt::skip]` outside manual alignment or
  generated code. Formatting skipped for a personal style choice is the finding;
  `C5` and `C3` cover the commented-out and stale-comment neighbours.
- `google-format-concat`: `a + b + c` for more than two strings, or
  `str::replace` for substitution into a literal. Fix: `format!` / `write!`.

### Names

- `N1` poor names; `N2` names at the wrong abstraction level; `N4` ambiguous
  names; `N5` name length vs. scope; `N6` encodings/Hungarian notation;
  `N7` names hiding side effects.
- Rust naming conventions (`C-CONV`): `as_` (free, borrowed), `to_` (may
  allocate), `into_` (consuming); `new`/`with_*` constructors; predicates use
  `is_`/`has_`; traits use verbs.
- `google-accessors`: an accessor family reads `foo()` / `foo_mut()` /
  `set_foo(value)` / `with_foo(f)` / `with_mut_foo(f)` / `take_foo()` /
  `replace_foo(value)`. The closure form is the right one when the field sits
  behind interior mutability, because returning the guard would leak the
  implementation into the signature. Report a new family that mixes `get_foo()`
  with `set_foo()`, not the pre-existing `get_*` methods.
- `google-lifetime-names`: a type lifetime gets a descriptive name; `'a` is for
  a method's input/output relation or a local `for<'a>` bound, and two such
  local lifetimes is the limit. A generic parameter stays short but takes its
  letter from the main bound; `T`/`U` only when nearly unbound.

### Tests (T1-T9), Rust-flavored

- `T1`/`T5` missing boundary tests (empty, zero, max, off-by-one, error path).
- `T4`/`G4` skipped or ignored tests and lint suppressions used to hide a
  failure.
- `T9` slow tests. `#[ignore]` as a permanent state is a smell.
- Prefer `test-arrange-act-assert`, `test-descriptive-names`,
  `test-should-panic`, `test-cfg-test-module` from rust-skills.
- GPUI tests: use executor timers and `run_until_parked`.
- `google-assert-context`: an assertion whose format string only restates the
  condition, or which has none where the failure would not explain itself. Fix:
  say why it should hold and log the value that broke it.

## 5. GPUI and architecture smells (P1/P2)

From `docs/src/development/ownership-and-data-flow.md` and `.rules`.

- `Rc<RefCell<_>>` shared state instead of app-owned `Entity<T>`.
- Polling another entity's state inside `render` instead of `cx.observe` /
  `cx.subscribe`.
- `cx.notify()` missing after a state change that affects rendering, or
  fired unconditionally on every update.
- A `Subscription` from `observe`/`subscribe` dropped immediately, silently
  stopping the callback. Keep it in a `_subscriptions` field or `.detach()`.
- Mutual strong `Entity` handles between two entities. Fix: `WeakEntity`.
- Using the outer `cx` inside an `update` closure, or nesting a self-update.
- A long-lived handle to an entity that should not keep it alive.
- New `Entity` type created only to hold a temporary; prefer local state or a
  `RenderOnce` component.

## 6. i18n and docs smells (P1/P2)

- Hardcoded user-facing English in UI construction (`Label`, `.child("…")`,
  `SharedString::from` on visible copy).
- Key added to only one of `en.json` / `zh-CN.json`.
- Key sets diverged between the two catalogs.
- In-code fallback drifted from the `en.json` value (invisible at runtime,
  so it rots).
- Localizing brand names, shell commands, HTTP headers, or internal/log
  identifiers (do not localize these).
- `google-doc-comment-kind`: `///` / `//!` for an item or module, `//` for an
  implementation note. A `///` that repeats the signature is `C3`; a `TODO` a
  user of the API would not care about stays `//`.
- `google-doc-panic`: a function that panics on malformed input without a
  `# Panics` section. `MEM-DOC` already requires the `// SAFETY:` invariant on
  an `unsafe fn`; this is the safe-function counterpart.
- Docs changes: `docs/AGENTS.md` is authoritative. Run `script/prettier` (the
  same script `cargo xtask check docs` runs) and do not hotlink `zed.dev`
  images.

## 7. Quality optimization leads (P2)

From `docs/src/development/bloat.md`. Leads, not rules.

- Unused dependencies: `cargo shear` and `cargo machete`; trust a hit only
  when both agree or you confirm with `cargo tree`.
- Binary size / duplication: `cargo bloat --release -p zzz --bin zzz`;
  `CARGO_PROFILE_RELEASE_LTO=fat cargo llvm-lines --release --sort copies -p zzz --bin zzz`.
- Generic amplification: a generic helper with many monomorphized copies; test
  whether it can be non-generic or take a trait object.
- Async cost: an `async fn` that never awaits can be plain code.
- Keep dependency removals and refactors in separate changes.

## 8. Mechanical checks

Run from the repository root.

```sh
# hard gate + workspace lints + philosophy preflight (scoped form: -p <crate>)
cargo xtask clippy
cargo xtask clippy -p <crate>

cargo fmt --all -- --check

# compiler-free repository gates; `check all` runs the whole set
cargo xtask check

# or run the individual gates that matter for the touched area
cargo xtask check todos
cargo xtask check keys
cargo xtask check scroll-handlers
cargo xtask check licenses
cargo xtask check module-layout
cargo xtask check test-markers
cargo xtask check locale-catalog
cargo xtask check locale-keys
cargo xtask check locale-fallbacks
cargo xtask check locale-placeholders
cargo xtask check dco
cargo xtask check philosophy
cargo xtask check upstream-ledger
cargo xtask check workflows
cargo xtask check docs

# local-only, needs extra tools on PATH
cargo xtask check links
```

Locale parity (jq is a lead; use the Python fallback if jq is absent):

```sh
comm -3 \
  <(jq -r '.entries | keys[]' assets/locales/en.json   | sort) \
  <(jq -r '.entries | keys[]' assets/locales/zh-CN.json | sort)

python3 - <<'PY'
import json
en = json.load(open("assets/locales/en.json"))["entries"]
zh = json.load(open("assets/locales/zh-CN.json"))["entries"]
print("only en:", sorted(set(en) - set(zh)))
print("only zh:", sorted(set(zh) - set(en)))
PY
```

Fast P0 detectors:

```sh
rg -n '\.unwrap\(\)|\.expect\(' crates/<crate>/src --glob '*.rs'
rg -n 'let _ = ' crates/<crate>/src --glob '*.rs'
rg -n 'cx\.(spawn|background_spawn)' crates/<crate>/src --glob '*.rs'
rg -n 'smol::Timer::after|std::process::Command|from_reader' crates/<crate>/src --glob '*.rs'
git ls-files '**/mod.rs'
```

Baseline leads (sections 3-4 review-only bullets; read the code before
reporting):

```sh
# Z-GLOB: glob imports; `use super::*;` in a test module is permitted, and the
# two prelude modules predate the rule
rg -n '^\s*(pub )?use [a-z_0-9:]+::\*;' crates/<crate>/src --glob '*.rs' |
  rg -v 'use super::\*'
# Z-EXPECT: `#[allow]` where `#[expect]` belongs
rg -n '#\[allow\(' crates/<crate>/src --glob '*.rs'
# google-catch-unwind / google-no-main-hook
rg -n 'catch_unwind|#\[ctor' crates/<crate>/src --glob '*.rs'
# google-rustfmt-skip, google-explicit-types
rg -n 'rustfmt::skip' crates/<crate>/src --glob '*.rs'
rg -n '\.into\(\)|\.parse\(\)' crates/<crate>/src --glob '*.rs'
# google-must-use: sites already carrying the attribute, for comparison
rg -n '#\[must_use\]' crates/<crate>/src --glob '*.rs' | wc -l
```

Unsafe surface inventory (section 2 leads):

```sh
# where the trust base is, by crate, heaviest first
rg -c 'unsafe ' crates --glob '*.rs' | sort -t: -k2 -rn

# the constructs that carry the contract
rg -n 'unsafe \{|unsafe fn|unsafe impl' crates/<crate>/src --glob '*.rs'
rg -n 'transmute|mem::zeroed|mem::uninitialized|assume_init|set_len\(|from_raw_parts' crates/<crate>/src --glob '*.rs'
rg -n 'as \*(mut|const)|\*mut |\*const ' crates/<crate>/src --glob '*.rs'

# MEM-DOC: unsafe sites without a stated invariant
rg -n '// SAFETY:' crates/<crate>/src --glob '*.rs' | wc -l
```

Tests for a behavior-affecting change:

```sh
cargo test -p <crate>
# optional, manual, needs nightly in addition to the pinned 1.100.0
cargo xtask miri -p <crate>
```

## 9. Review report template

Write the report in Simplified Chinese. Keep code identifiers in English.

```markdown
## 代码异味审查报告

**范围**: <diff / crate / 文件列表>
**轮次**: 第 <N> 轮（上限 3）
**检查命令**: <实际运行的命令与结果>
**修复证据**: <无 bug 修复时写「N/A」；否则写红 → 绿 → 回退红的命令与真实输出，以及 Cause 标签>

### P0 — 阻断合并

1. `crates/x/src/y.rs:123` — <异味名称 / 规则 ID>
   - 问题: <一句话说明>
   - 修复: <最小安全修复>

### P1 — 建议本次修复

1. ...

### P2 — 可延后 / 机会项

1. ...

### 已修复

- `file:line` — <改了什么>

### 未修复（仅报告）

#### 本次引入

- `file:line` — <为什么超出本次范围>

#### 历史遗留（pre-existing）

- `file:line` — <为什么不是本次引入，以及为什么不阻塞本次合并>

### 未发现问题

<零发现时必须有此节，并明确写出「未发现问题」。不要留空，也不要省略>

### 剩余最高风险

- <一个>
```

`**轮次**` 与「历史遗留」两栏不是装饰。轮次超过 3 之后不再报告新发现；
历史遗留与本次引入是两个维度，P1 的历史遗留不应与 P1 的本次引入并列在
同一栏里。零发现时给出明确结论，比让读者从空段落推断更省时间。

## 10. Reviewer anti-patterns

- Drive-by refactoring or reformatting outside the reviewed area.
- Reporting without `file:line`, or padding with speculative findings.
- "Fixing" a lint by adding `#[allow(...)]` or deleting the test (`G4`).
- Inventing an abstraction for a single caller (`anti-over-abstraction`).
- Doing a large redesign the user did not ask for; report and propose instead.
- Editing `.rules` inline instead of proposing additions.
- Reintroducing a philosophy surface behind a setting.
- Treating a Clean Code heuristic as a hard rule when the project already
  decided otherwise. Project rules win.
- Accepting a bug fix as done because the new test passes. That is a claim, not
  a proof, unless the test was red before the fix.

## 11. Verification evidence

A fix is evidence-backed only when the cause, the red run, and the post-revert
red run are each observed. This section is the taxonomy for that record.

### Cause labels

| Label | Means | Allowed in the report |
|-------|-------|-----------------------|
| `Proven` | The failing value, real log line, or reproduction was read or run | State the artifact you inspected |
| `Inferred` | Consistent with evidence, not directly confirmed | Say what would confirm it |
| `Unknown` | Cannot be established from what is available | Name the one artifact that would settle it |

A plausible mechanism is not a mechanism. When two candidates remain, rule them
out one at a time by reading code, not by reasoning about which is likelier.

### Substitute tests, when a true red is impossible

| Type | Use when | Honesty requirement |
|------|----------|---------------------|
| Extract, then test | The logic can move to a module with injected dependencies | Preferred. Do the extraction if it is small. |
| Structural test | The call site is unreachable but the invariant is visible in source | Say in the header that it is structural and should be replaced once the path is reachable |
| Model test | Two components cannot be instantiated together | Mirror the real code field for field, cite the `file:line` it models, and note that it is a model |
| Characterization test | Documenting current behavior you are not fixing | Name it as such; it will invert when the bug is fixed |

None of these may be reported as a regression test. A model test in particular
still needs the revert step, because that is where fake tests hide.

### Reverting the fix

Re-run the same command and the same assertion with only the fix undone. If the
test stays green, widen or narrow the test until it goes red, or report the bug
as still unproven. Do not delete the failing assertion to make the revert look
clean, and do not commit the reverted state.

### What the report must quote

- The red command and the actual failure line, not a summary of it.
- The green result for the same command.
- The post-revert failure, again as an actual line.
- The remaining uncertainty, including any test run you could not perform.

## Sources

- ZZZ: `.rules`, `AGENTS.md`, `docs/AGENTS.md`,
  `docs/src/development/bloat.md`,
  `docs/src/development/ownership-and-data-flow.md`, `docs/src/mission.md`,
  `clippy.toml`, `Cargo.toml` `[workspace.lints]`,
  `tooling/xtask/src/tasks/check.rs`, `script/check-philosophy`,
  `cargo xtask check philosophy` (the `script/clippy` shim forwards to
  `cargo xtask clippy`).
- `clean-code-skills` (Robert C. Martin, *Clean Code*, ch. 17 smell
  taxonomy) — https://github.com/hatlesswizard/clean-code-skills.
- `rust-skills` (265 Rust rules) — https://github.com/leonardomso/rust-skills.
- `rust-course` (Rust 语言圣经, naming and idiomatic conventions) —
  https://github.com/sunface/rust-course.
- Google Rust Style Guide — https://google.github.io/styleguide/rustguide.html,
  checked 2026-11-28. Sections 3 and 4 use it as a review checklist only, and
  `docs/src/development/coding-standards.md` records what ZZZ adopted, altered,
  and rejected from it. The page carries no publication date, so re-read it
  before quoting a rule from it.

### Memory-safety sources (section 2)

The memory-safety rules are anchored to the clauses named in section 2.2, not
to a reviewer's memory. Normative first, then supporting work. Checked
2026-11-13 by shallow clone; cite the URLs, not a local checkout.

### Normative for Rust as it ships

- **The Rust Reference** — https://github.com/rust-lang/reference,
  rendered at https://doc.rust-lang.org/reference/.
  `src/behavior-considered-undefined.md` is the UB list and the soundness
  definition used by MEM-ALIAS/…/MEM-UNSOUND; `src/memory-model.md` covers
  bytes, initialization, and provenance; `src/interior-mutability.md` is the
  `UnsafeCell` contract; `src/type-layout.md` has `r[layout.repr.*]`. Each
  clause has a stable `r[...]` anchor — quote the anchor in the report.
- **FLS (Ferrocene Language Specification)** —
  https://github.com/rust-lang/fls, rendered at
  https://rust-lang.github.io/fls/. `src/ownership-and-deconstruction.rst`
  gives the legality rules (one owner per value, referent initialized, no
  mutation while a reference is active, no overlapping reference while a
  `&mut` is active, aliasing `&mut`s from an unsafe context is UB);
  `src/unsafety.rst` enumerates the unsafe operations (raw-pointer
  dereference, reading or writing an external or mutable `static`, `union`
  field access other than assignment, calling an `unsafe fn`, `asm!`);
  `src/undefined-behavior.rst` indexes the UB sections. Ferrocene's
  qualification material (IEC 61508 / ISO 26262, the pre-qualified `core`
  API list) lives at https://public-docs.ferrocene.dev/.

### Aliasing models (explicitly non-normative)

- **Unsafe Code Guidelines** — https://github.com/rust-lang/unsafe-code-guidelines.
  `wip/stacked-borrows.md` and `wip/tree-borrows.md` both say in their own
  headers that they are non-normative, describe what Miri implements, and
  point at MiniRust as authoritative; `wip/memory-interface.md` is a stub
  redirecting to MiniRust. Use these to explain a finding, never as the rule.
- **MiniRust** — https://github.com/minirust/minirust (referenced by the UCG
  docs). Authoritative literate specification of the memory model and of Tree
  Borrows; reach for it when a finding turns on provenance or per-byte
  permissions.

### Mechanized soundness of safe Rust

- **lambda-Rust / RustBelt** — https://gitlab.mpi-sws.org/iris/lambda-rust.
  `theories/lang` formalizes the core language with the theorem that programs
  with data races get stuck; `theories/lifetime` and `theories/typing` hold
  the lifetime logic and the semantic types. `Missing.md` lists what the model
  deliberately does not cover (ZST corner cases, structural `Cell` slicing),
  which is a useful reminder that "proved sound" has a boundary.
- **RustHornBelt** — https://github.com/dewert99/rust-horn-belt. Extends the
  same base to functional correctness for code containing `unsafe`;
  `theories/lang`, `theories/typing`, `theories/prophecy`, plus
  `walkthrough.md` as the guided tour. Relevant because the local check is
  "does the unsafe abstraction have a contract", which is this paper's subject.
- **Oxide: The Essence of Rust** — https://arxiv.org/abs/1903.00982
  (Weiss, Gierczak, Patterson, Ahmed; v4 2021). First syntactic
  progress/preservation proof for borrow checking, with lifetimes modelled as
  an approximation of the provenances of references. The review consequence:
  a lifetime annotation approximates provenance and is not by itself a
  licence to fabricate a reference.

### Verification toolchains and their trusted bases

- **Aeneas** — https://github.com/AeneasVerif/aeneas;
  `documentation/aeneas-overview.md` explains the ownership-driven
  translation (references become plain values plus backward continuations, no
  heap model) and the `Result` monad for panics and overflow. **Charon** —
  https://github.com/AeneasVerif/charon — extracts LLBC from MIR.
  **mechanized-llbc** — https://github.com/AeneasVerif/mechanized-llbc — is
  the Rocq formalization of LLBC after Ho, Fromherz, Protzenko, *Sound
  Borrow-Checking for Rust via Symbolic Semantics* (2024), with
  `limitations-LLBC-sharp` for edge cases the model excludes. Use these for
  the argument shape: if the crate's borrow structure cannot be expressed,
  the tool reports it rather than proving it.
- **Verus** — https://github.com/verus-lang/verus, guide at
  https://verus-lang.github.io/verus/guide/. `source/docs/guide/src/memory-safety.md`
  states the key asymmetry — Verus has no safe/unsafe distinction, so it
  verifies memory safety through specifications rather than through unsafe
  encapsulation; `tcb.md`, `tcb`/`external_body`/`assume` and
  `interacting-with-unverified-code.md` mark the remaining trust holes.
- **VerusBelt** — https://github.com/verus-lang/verus-belt — the Rocq
  development validating Verus's proof-oriented extensions to the type
  system (`src/`, `doc/`, `VERUS-IMPL.md`).
- **Creusot** — https://github.com/creusot-rs/creusot. `ARCHITECTURE.md` for
  the pipeline; `guide/src/limitations.md` for what its contracts do not
  cover (capacity-overflow panics on `Vec` growth, architecture-specific type
  sizes, the `vec!` reimplementation); `guide/src/trusted.md` for `#[trusted]`.
  The transferable rule: a trust marker is a review target, not a proof.
