<!--
Sync Impact Report
- Version: 1.0.0 → 2.0.0 (MAJOR: Principle I foundation redefined)
- Modified: I. "Wayland-Native & wlroots-First" → "Wayland-Native & Smithay-First";
  Headless verification (no longer wlroots WLR_BACKENDS=headless); Upstream Pinning
  (Smithay instead of wlroots); Linear Mainline History wording.
- Removed: Spec-to-Commit Traceability rule (spec documents are kept local, not committed).
- Rationale: Innate is written in Rust; Smithay is the maintained, proven Rust compositor
  foundation (niri, cosmic-comp), whereas Rust bindings to wlroots are unmaintained.
- Migration impact: specs/001-amiga-screen-workspaces plan/research updated; no code exists yet.
-->
# Innate Constitution

Innate is a modern Wayland compositor, window manager, and desktop environment built on
**Smithay**. It combines the "screen"-style workspace / full-screen window display and the
window-control-button philosophy of the classic AmigaOS / Amiga Workbench desktop, the
keyboard-driven efficiency and predictability of tiling window managers such as sway or
Hyprland, the modern elegance of KWin or Hyprland, and the cohesive ergonomics of a complete
desktop environment — without sacrificing speed, modularity, or user control.

## Core Principles

### I. Wayland-Native & Smithay-First

- **Zero Legacy Baggage:** Innate MUST be built natively for Wayland. X11 compatibility via
  XWayland MAY be supported only as an isolated, optional runtime layer and MUST NOT act as an
  architectural constraint; Innate MUST build and run with XWayland disabled.
- **Leverage Upstream Primitives:** Innate MUST be written in Rust on the `Smithay` compositor
  library and MUST use its backend (DRM/KMS, GBM, libinput, session), renderer, and
  Wayland-frontend abstractions directly rather than reimplementing low-level display or input
  plumbing. Missing protocols MUST be implemented on top of Smithay's `wayland-server`
  primitives and, where generally useful, offered upstream. Any deviation requires a written
  justification in the relevant spec.
- **Strict Protocol Compliance:** Standard `wayland-protocols` and `wlr-protocols` MUST be
  implemented according to their specifications so that external bars, launchers, screen
  recorders, and notification daemons interoperate without Innate-specific patches.

Rationale: Building on maintained upstream primitives and standard protocols minimizes
maintenance burden and maximizes ecosystem compatibility.

### II. Modular by Design, Cohesive by Default

- **Clear Separation of Concerns:** The core compositor is responsible only for window
  management, input routing, rendering, and IPC. Desktop components (panels, launchers, lock
  screens, notification centers) MUST communicate with the core over documented protocols or
  IPC, never through private internal coupling.
- **Library-First:** Every feature MUST start as a standalone library. Libraries MUST be
  self-contained, independently testable, and documented, and MUST have a clear functional
  purpose; organizational-only libraries are prohibited.
- **Out-of-the-Box Completeness:** Every desktop module MUST be replaceable or disableable, and
  Innate MUST ship a unified, visually consistent default shell that works on first boot with
  no manual configuration.

Rationale: Strict boundaries keep the core small and robust while users still get a complete,
coherent desktop by default.

### III. Deterministic & Declarative Configuration

- **Single Source of Truth:** All compositor state, keybindings, window rules, and output
  layouts MUST be driven by human-readable, version-controllable configuration files.
- **Hot-Reload Without Disruption:** Configuration reload MUST apply changes without
  disconnecting clients, resetting workspaces, or producing visible flicker.
- **Explicit Over Implicit:** System behavior MUST be predictable. Heuristics that override
  user-defined rules or focus policies are prohibited.

Rationale: Users must be able to reason about, reproduce, and version their desktop exactly.

### IV. Keyboard-First, Pointer-Friendly

- **Modal & Ergonomic Navigation:** Every window operation, workspace transition, and shell
  action MUST be bindable to and reachable from the keyboard without requiring the pointer.
- **First-Class Pointer & Touch Support:** Floating windows, drag-and-drop, multi-touch
  trackpad gestures, and pointer-driven resizing MUST be fully supported and MUST respond
  within the same frame-latency budget as keyboard actions.

Rationale: Power users need complete keyboard control; everyone else needs pointer and touch
interaction to feel natural.

### V. Performance, Stability & Low Latency

- **Frame-Perfect Rendering:** Innate MUST use zero-copy direct scanout where the hardware and
  scene permit, minimize frame latency, and present tear-free across mixed-refresh-rate and
  fractional-DPI outputs.
- **Crash Isolation:** No external shell widget, plugin, or IPC script MAY be able to crash the
  core compositor or terminate the user's Wayland session.
- **Lean Resource Footprint:** Idle CPU usage MUST remain near zero and memory overhead MUST be
  bounded; regressions in either MUST be treated as bugs.

Rationale: A compositor sits on the critical path of every frame and every input event; its
cost and its failures are felt by every application.

## Development Standards

1. **Specification Before Implementation:** Any new IPC endpoint, configuration schema change,
   or shell behavior MUST begin as a written specification (`spec`) that is reviewed and
   approved before related code is merged.
2. **Backward-Compatible Evolution:** Breaking changes to user configuration or IPC contracts
   MUST include a deprecation cycle, migration tooling, and a semantic-version bump.
3. **Accessibility & Inclusivity:** High-contrast theming, screen-reader compatibility, and
   customizable input repeat/delay settings are core requirements and MUST be considered in
   every relevant spec, not deferred.

## Development Workflow & Quality Gates

### Disciplined Version Control & Traceability

- **Protected Mainline:** Direct commits to `main` are prohibited. All changes — code,
  configuration schemas, or specs — MUST enter through reviewed pull/merge requests that pass
  automated CI builds and protocol tests.
- **Atomic, Conventional Commits:** Every mainline commit and PR title MUST represent a single,
  logical, compiling unit of work formatted as a Conventional Commit (`feat:`, `fix:`, `spec:`,
  `refactor:`, `chore:`, `build:`, `ci:`, `docs:`, `test:`) to enable automated changelogs and
  semantic versioning.
<!-- - **Spec-to-Commit Traceability:** Feature commits and PRs MUST reference the corresponding
  approved specification ID or issue ticket; unlinked feature code MUST NOT be merged. -->
- **Linear Mainline History:** PRs MUST be integrated via Squash & Merge or Rebase & Merge so
  `main` stays linear and `git bisect`-friendly for compositor regressions or Smithay API
  breakages.
- **No Force-Pushing Shared Branches:** Contributors MAY rebase private feature branches before
  opening a PR but MUST NOT force-push branches under active multi-person review or
  collaboration.
- **Maintainer-Managed Integration:** Contributors are not required to perform complex local
  rebases; maintainers MAY assist with or resolve merge conflicts during integration.
- **Upstream Pinning:** Any upgrade of the Smithay or wayland-protocols dependency (pinned
  version or git revision in `Cargo.lock`)
  MUST occur in a dedicated, isolated commit with passing integration tests.

### Mandatory Test-Driven Development (Red–Green–Refactor) (NON-NEGOTIABLE)

- **Strict Execution Sequence:** All development MUST follow the gated cycle: Tests written →
  User approved → Tests fail (Red) → Minimal implementation (Green) → Refactor. Skipping or
  reordering any step is prohibited.
- **User Approval Gate Before Implementation:** Automated tests defining the expected behavior
  MUST be written and explicitly approved by the user/maintainer before any production code is
  authored. AI coding agents and contributors MUST halt after writing tests until approval is
  granted.
- **Verified Failure (Red):** Approved tests MUST be executed against the existing codebase and
  confirmed to fail for the expected reason before implementation begins.
- **Minimal Implementation to Pass (Green):** Production code MUST be written strictly to
  satisfy the approved failing tests and existing regression checks, with no speculative
  abstractions or untested code paths.
- **Mandatory Refactoring Phase (Refactor):** Once tests pass, code MUST be cleaned up for
  clarity, memory safety, and architectural alignment while keeping the full suite green before
  a PR is opened or merged.
- **Headless Compositor & Protocol Verification:** Compositor features, layout algorithms, and
  IPC endpoints MUST be verified in CI using a headless test backend (virtual outputs rendered
  offscreen with Smithay's software renderer) and real Wayland test clients with virtual input —
  never solely through manual GUI testing.
- **Verifiable Audit Trail:** PRs (including those produced by AI coding agents) MUST preserve
  evidence of test approval and the Red-to-Green progression in PR logs or commit history,
  while every commit merged to `main` MUST build and pass cleanly.

## Governance

- This constitution supersedes all other project practices and guidelines. Where another
  document conflicts with it, the constitution prevails.
- **Amendment Procedure:** Amendments MUST be proposed as a `docs:` or `spec:` pull request
  modifying `.specify/memory/constitution.md`, MUST state the rationale and any migration impact
  on existing specs, plans, or code, and MUST be approved by a maintainer before merge.
- **Versioning Policy:** The constitution follows semantic versioning:
  - MAJOR — backward-incompatible removal or redefinition of a principle or governance rule.
  - MINOR — a new principle or section, or materially expanded guidance.
  - PATCH — clarifications, wording, or typo fixes with no semantic change.
- **Compliance Review:** Every spec, plan, and PR review MUST verify compliance with these
  principles. Any deviation MUST be explicitly justified in the plan's complexity/violation
  tracking and approved by a maintainer; unjustified violations block merge.

**Version**: 2.0.0 | **Ratified**: 2026-12-23 | **Last Amended**: 2026-12-23
