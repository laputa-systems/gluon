# Roadmap

This is the single plan for this repository: all current and future work, and the handoff for resuming it. Campaigns are sections below, and their items interleave in **Sequence**. "Resume the roadmap" means continue from **Status**.

## Status

- **Repair work stopped (owner direction, 2026-12-27):** draft PR 184 holds all of it. See the [handoff](#handoff-2026-12-27-the-fleet-repair-work-stopped-owner-direction).
- Active slice: [GLU-41](../TODO.md#glu-41--p3--run-muon-as-an-independent-meson-oracle), Muon as an independent Linux diagnostic oracle. The original GLU-31 and GLU-32 false passes are already fixed on main (`13de763`, `46ef6e9`, `07ed5f5`); the optional stricter marker prototype is not a prerequisite. Start with a small shared fixture set on pinned Ninja, and prove missing/mismatched results fail closed. Muon remains informational, and macOS qualification is deferred.
- Last revision: `059276b27a7d2381e42dc9b99703ee02e63066f5`; integration branch green status is not recorded.
- Parked branch: `fix/glu-31-32-differential-controls`, optional stricter diagnostic markers; exact corpus not yet qualified.
- [GLU-41 Linux review](https://github.com/laputa-systems/gluon/blob/3391af6ea31072189a61ac1734179618b2018b76/docs/testing.md): the XSH runner passed check and lint with zero findings. Meson and Muon shared the pinned Ninja, matched the C output, custom target, no-op and header rebuild, and reported the reference disagreement and injected mismatch. This is reference-only, not Gluon parity.
- Next: on an approved Linux host with the pinned `nightly-2026-11-09` toolchain, rerun all three frontends with an attested same-revision Gluon executable. The published Linux binary is twelve commits behind; checked CI runs had no downloadable artifact. Do not substitute it, require Muon for CI, or schedule macOS for this Linux proof.
- Resume prompt: "resume the roadmap"; "resume the campaign" means the same.

### Handoff, 2026-12-27: the fleet repair work stopped (owner direction)

The owner stopped the agent-run repair work, and nothing is running. **Gluon supports only what the fleet needs, and no GNOME at all** (owner rule, 2026-12-27).

One draft holds everything that waits: PR 184, `fix/joined-fixes`, `932c2e3dd3baaf04325c794c0d05ff233632352f`. It joins PRs 173, 174, 176, 178, 180, 181 and 183 with `main` at `f3df70f`, so merge 184 and not the seven; they close with it. It also removes the `gnome` module and the others that no fleet package imports; those others go in a commit of their own (`932c2e3`), which can be dropped.

- **Merging it publishes a release**, because a green `main` releases by itself.
- **Read:** once, by another agent, which ran nothing.
- **Tested:** all checks are green, Mac included. On Linux the whole workspace passes (388 tests), and 22 builds of fleet packages match Meson with Ninja.
- **Not tested:** builds of fleet packages on a Mac.
- **Conflicts:** PR 169 in three source files and PR 171 in `TODO.md`. Those two and PR 172 belong to other work. Whichever goes second needs a new head.
- **After the merge:** build files with a misspelled setting, or that use a removed module, stop with a message. They passed before.

Open choice for the owner: merge and release PR 184, or not now.

## Sequence

No slices are scheduled.

## Later

The [defect ledger](../TODO.md) holds the details and acceptance criteria.

- GLU-19: Add shared-library symbol-extractor edges.
- GLU-20: Apply or reject unsupported install options.
- GLU-21: Create shared-library aliases in the build directory.
- GLU-22: Rewrite dependent load paths during install.
- GLU-23: Handle library targets in pkgconfig requirements.
- GLU-24: Match uninstalled pkgconfig include directories.
- GLU-26: Search and link-check library candidates.
- GLU-31: Check no-op logs in the differential harness.
- GLU-32: Reject unexpected failures in positive differential fixtures.
- GLU-33: Repair the pinned musl build environment.
- GLU-35: Include custom targets in Meson introspection.
- GLU-37: Decide whether to retire the unused deps log recompaction API.
- GLU-38: Measure verified end-to-end build journeys after DSLP-11.
- GLU-39: Add attribution for build performance regressions.
- GLU-41: Run Muon as an independent Meson oracle.
- GLU-44: Run registered tests through meson test.
- GLU-52: Keep configured option values when a default changes.
- GLU-54: Order edges by what a dyndep file written in the same build adds.
