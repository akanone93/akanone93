# Hand-over prompt for the next session (2026-12-06)

Paste this into a new local Claude Code session started in `D:\personal\go\claude\plux3_cld`:

---

Continue the Apply Register device walk on branch `claude/adoring-ptolemy-gbb6w8` of `plux3/` (repo
https://github.com/akanone93/akanone93). First do AGENTS.md §2 (re-read AGENTS.md, docs/WORKLOG.md — the newest
note is this hand-over — `git status`). Then read `docs/plans/apply-register/device-walk/README.md` (how the stack,
`ar-api`, the driver Chrome, the phone and the Dev app run, and every helper script) and the build log
`docs/plans/handoff-studio-fixes/all-in-one-build.md` rows 350–375 plus its "Device walk on a phone" section.

Rules from the maintainer: device side first; every fix with a test seen failing first; never weaken tests; never
`--no-verify`; never commit `apply-register.plux`, the kit, `driver/credentials.json`, `driver/chrome-profile/` or
`deploy/compose/.secrets/*`; ask before changing security controls, signing/DPoP, `proto/`, `schema/` or the spec;
security first, then device performance (a financial platform); decide small things yourself, park big decisions
with options and a recommendation; log every defect as a build-log row; commits and pushes to this branch are
allowed (Conventional Commits, header ≤72). Use up to 7 sub-agents, each in its own git worktree beside `plux3/`
(`git worktree add ../wt-<name> -b agent/<name> HEAD`), with the WSL helpers `driver/wsl/wt-ftest.sh`,
`wt-fcheck.sh`, `wt-gotest.sh`, `wt-commit.sh` (targeted tests only: WSL has 7.8 GB).

State now:
1. Merged and pushed: rows 351, 353, 356–359, 361 (app scope), 363, 365, 367, 369, 371; ADR-0117 accepted.
2. Agent branches in progress (local worktrees `../wt-*`; merge with `git cherry-pick` when committed, run their
   tests, then rebuild the Dev app): `agent/cache2` (cache recovers after a failed load), `agent/roots2` (row 361 for
   plugin/page/component scopes), `agent/static` (row 360: static sources read `config.value`, approved),
   `agent/org` (row 352: Studio names the phone's organisation, approved), `agent/params` (row 373: Studio's
   Device tab sends page params). If a worktree has uncommitted work and no agent is running, finish it there.
3. Not started: row 375 (PXL VM throws a Dart null-check error on `ex-peek`/`hm-listing`; worktree `../wt-vm`
   exists, branch `agent/vm`); row 374 (gateway refuses 4 sources' destinations locally, PLX-6061 — check the §6
   upstreams and the egress rules).
4. Waiting on the maintainer: row 364 (`env` values in bundles: the spec says env vars are non-secret, App. E.2 and
   DAT-003; recommended: per-environment values in the bundle like data-source base URLs, plus the compiler's
   secret scan on them; optionally only the target environment's values via the manifest) and row 370
   (`device.locale` = the app's effective locale needs a one-line E.2/ADR-0066 clarification). Row 368 (who may
   download assets) is decided and parked. Row 372 decided: keep refusing assurance-gated pages in the Dev app.
5. Walk: all 147 routed pages captured once (`driver/walk/default/`, local only: some captures hold personal content, never commit them; most screenshots came out black because the phone was in use, so redo the walk on an idle phone with Do Not Disturb, waiting for each page's title before capture); after
   the merges above, rebuild the Dev app (an APK build may already be in `apps/plux_dev/build/app/outputs/flutter-apk/`),
   rejoin the phone, re-walk (`node walk.mjs all`), the 23 param pages once row 373 lands, then the locales
   (de-DE, ar, am-ET), dark/light and offline; tick the checklist and report progress in percent.
6. Finish with the WORKLOG hand-off and the AGENTS.md §9 report.
