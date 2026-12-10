# Working in this repository

Rules for anyone changing this code, human or AI assistant. CI enforces most
of them; the rest are review rules.

## The specification

- `design/PacketWeather-v*/` is the newest design zip unpacked byte for byte.
  It is read-only: `cargo xtask check-spec-untouched` fails on any edit.
  Implementation notes go in `docs/08-runtime-layout.md` and
  `docs/09-deployment.md`, never in the design docs.
- When the design and the code disagree, the code is wrong unless
  `docs/08` records the decision and its reason.
- Licensing is settled. Do not add licence checks, approval gates or rights
  holds anywhere in the code or the configuration.
- The station runs unattended. Do not add steps that need a human at run
  time.

## Before you push

```sh
cargo xtask ci            # fmt --check, clippy -D warnings, tests, guardrails
```

`cargo xtask check --fast` runs only the guardrails (seconds); the lefthook
pre-commit hook runs it for you (`lefthook install`).

## Lint policy

The workspace lint table in `Cargo.toml` is the policy: rustc warnings and
`clippy::all` are errors, `clippy::pedantic` is on and CI runs with
`-D warnings`. Every crate inherits it (`check-workspace-lints`).

- Silence a lint only with `#[expect(lint, reason = "…")]` on the smallest
  item that needs it. The reason names the concrete invariant ("frame index
  is below 18,000"), not a category ("intentional"). `#[allow]` without a
  reason fails the build.
- The untrusted-input crates (`station-parsers`, `station-acquisition`,
  `station-flv`) deny `unwrap`, `expect` and `panic` outside tests.

## Guardrails (`cargo xtask check`)

| Check | What it rejects |
|---|---|
| check-workspace-lints | a member that does not inherit `[workspace.lints]` |
| check-file-sizes | a Rust file over 600 lines; files in `xtask/known-oversize.txt` may shrink, never grow |
| check-duplication | a public type name or a function body repeated across crates (baseline: `xtask/known-duplication.txt`) |
| check-network-boundary | a network crate in anything but the broker and the transmitter |
| check-panic-lints | an untrusted-input crate without the panic-class denies |
| check-ai-tells | TODO/FIXME/"for now"/placeholder comments, stub macros, tautological asserts |
| check-secret-debug | a struct holding a secret that derives `Debug` |
| check-spec-untouched | any difference between `design/` and the newest design zip |
| check-design | the design package's own `verify-design.py`, and `stationctl check` |
| check-supply-chain | `cargo deny check advisories bans sources` |

Both baselines exist to be burned down. Run `cargo xtask baseline` only to
accept a deliberate change, and say why in the commit message.

## What review looks for

These are the habits the guardrails cannot fully catch:

- **No speculative code.** No unused options, traits with one implementor
  "for later", or configuration nothing reads.
- **No restating comments.** A comment says why, or what invariant holds;
  never what the next line does.
- **No silent fallbacks.** Unknown stays unknown (02 "Evidence"); an error
  is returned or logged with its cause, never turned into a default.
- **Tests test behaviour.** A test that cannot fail, or that re-implements
  the code under test, is deleted.
- **Small diffs.** One concern per change. Don't reformat or rename beyond
  what the change needs.
- **Secrets.** The stream key is read from a file and never appears in argv,
  the environment, logs or `Debug` output.

## Commits

AI-assisted commits carry an `Assisted-by:` or `Co-Authored-By:` trailer
naming the tool.
