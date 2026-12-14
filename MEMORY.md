# Verity: project memory

**Read this first in every new chat.** It says where the project stands and what
is next. Then follow `CLAUDE.md` (or `AGENTS.md` for Codex). Details live in
`docs/notes/STATUS.md` (what works, with evidence) and `docs/notes/decisions.md`
(every departure from the spec, with the reason).

**Keep it current:** at the end of every session, update "Last session",
"Done" and "Next" below, then commit it with the work.

Last updated: 2026-12-14

## What Verity is

A Windows performance tool for games and everyday use: it measures, finds the
cause, changes things reversibly, and proves the change helped. Rust service
(LocalSystem) + `verity` CLI + Tauri desktop app, talking over a named pipe.
Spec: `docs/01-vision.md` to `docs/11-roadmap.md`. Who it is for: `PRODUCT.md`.

## Owner's standing preferences

- **GUI first.** From 2026-11-16, features are built into the desktop app
  (`apps/verity-ui`) and verified there; the CLI stays as a second face.
- **UI work uses the full UI skill set** (impeccable, interface-design,
  apple-design, the better-* passes, variant, state-machine, break). Never just one.
- **Plain language.** The owner is not a developer by trade; explain outcomes
  simply and avoid jargon.
- Figma is on the Starter plan: the MCP call limit runs out after a few calls.
- Test only on the owner's laptop until M9. No games with kernel anti-cheat.
- **One branch per feature** (2026-12-14): start each feature on a new branch
  from the latest `origin/main` and merge it through its own PR. Don't reuse
  `m4-m5-session-story` or commit to main.

## Done

- **M0, skeleton** (complete 2026-11-14): service install/start/stop/uninstall,
  secured named pipe, system info. Verified elevated.
- **M1, telemetry** (complete 2026-11-16): PresentMon 2.6.0 capture, FPS, 1% and
  0.1% lows, stutter (hitch) detection, GPU attribution, SQLite sessions, CSV
  export. Real-game check: Forza Horizon 5, 68.0 FPS average / 40.1 1% low,
  matching the owner's in-game counter.
- **M2 Doctor, built** (2026-12-08, built here at the owner's request): 15
  rules (graphics path, power, background CPU, drives, startup, Game Mode,
  GPU/CPU-bound and frame cap), each with numbers as evidence and a fix where
  the catalog has one. `verity doctor`, the app's Checkup on Home and "What
  held this session back" on each session, with "Fix it" buttons. Verified on
  the laptop: Balanced power mode, Game Mode off, missing GPU preferences,
  integrated-GPU session, VALORANT CPU-bound. Admin checks
  (`tools\m2-admin.ps1`) not run yet.
- **Phase 2 actions** (2026-12-08): `dx.global_settings`, `memory.standby_purge`
  (gate fixed), `services.session_pause`, strict passive detection,
  `sched.game_priority_ifeo`, and a "During game sessions" section on Changes.
  `power.session_scheme` waits for the Lab. Admin checks (`tools\phase2-admin.ps1`)
  not run yet.
- **M10 Process Rules v1** (2026-12-08): rules by exe name (CPU sets or preset,
  priority up to Above normal, efficiency, memory priority), journaled
  `rule.apply`, service rule engine, Processes screen with live list and core
  map. Rules on games are paused until the Lab. Admin checks
  (`tools\m10-admin.ps1`) not run yet.
- **M11 Network, built** (meter 2026-12-08, controls 2026-12-11): `net.live`
  meter; a level per app on the Network screen (Critical, High, Normal, Low
  with upload limit, Blocked) through Windows QoS policies and firewall rules;
  "Hold back Windows Update downloads" during sessions; "Do not use NLA" asked
  before the first priority tag (owner approved, may need a restart); router
  latency test. Admin checks (`tools\m11-admin.ps1`) and the manual roadmap
  checks not run yet.
- **M3 Actions and journal, complete** (2026-11-26, built here because the
  co-developer's M3 never reached GitHub; owner's call). Seven actions (power
  mode, efficiency mode, efficiency cores, GPU preference, max refresh, Game
  Mode, startup items), journal written before every change, crash recovery
  at service start, exclusion list, restore point before the first lasting
  change, `verity actions` / `verity journal` CLI, and a Changes screen in the
  app with "Undo everything" (also in the tray). Session Mode now really
  applies and undoes its changes. Admin tests: `tools/m3-admin.ps1`.
- **Desktop app v0** (merged to `main` via PR #1, 2026-11-16): Checkup, Sessions,
  Record, one-prompt service setup. Design "Workshop Inspection Report",
  contract in `.impeccable/surfaces/apps-verity-ui.md`.
- **M4 Session Mode and M5 Frame Story, built** (2026-11-17, branch
  `m4-m5-session-story`, not merged, not pushed): game library (finds the 3
  Steam games on the laptop), automatic recording of each game session, panic
  hotkey Ctrl+Alt+Shift+V and tray, Games screen; Frame Story matches each
  stutter to driver work, disk, memory, background CPU/GPU, CPU limits,
  charger, Defender, Windows Update and program starts, with lift and
  significance; shareable HTML report. 5 admin end-to-end tests pass
  (`tools/m4m5-admin.ps1`): planted cause found 20 of 20, decoy not reported,
  panic in 1.8 ms, overhead 0.29% of a 1% budget. Details in
  `docs/notes/STATUS.md`; departures from the spec in `docs/notes/decisions.md`.
- **M13 Malware Scan, all features built** (2026-12-01): Security screen in
  the app (which antivirus protects the PC, open Windows Security), Defender
  quick/full scan and definition update through the service, "Scan a file or
  folder" run in the app (path never reaches the service), "Scans during
  play" note from Frame Story. The laptop runs **Bitdefender, so Defender is
  off** and real scans cannot be tested here; scans are unit-tested only.
- **Performance programme, Phase 1 done** (2026-12-01; owner approved a
  three-phase plan: 1 every launcher, 2 finish approved catalog actions,
  3 new deep levers needing approval). Library now also finds Riot, Ubisoft,
  EA, Battle.net, Rockstar, Amazon via Windows' installed-apps list (VALORANT
  verified; others unit-tested). Safety fix: process lists open no process,
  and `actions.apply` refuses games and anti-cheat, so Verity holds no handle
  to any game. See `docs/notes/decisions.md`.
- **Games found without a launcher** (2026-12-01): repacks and standalone
  installs are recognised by their game files (engine and game-SDK files),
  not by name or publisher. The library rescans every 10 minutes while idle,
  when the app opens and after each session; uninstalled games drop off once
  their exe is gone, even if they have sessions.
- **App redesign, art-first** (2026-12-01): the "Workshop Inspection Report"
  look was rejected by the owner. New direction modelled on Medal's desktop
  app (structure and finish only, not its brand): dark theme, Inter, icon
  rail, status strip, game cover art from Steam's local cache, rebuilt Home,
  Games and Sessions, last session's frame-time graph on Home. Contract in
  `.impeccable/surfaces/apps-verity-ui.md`.
- **Background footprint** (2026-12-01): closing the window now destroys it
  and only the tray stays: 37 MB and 0.05% of one core, down from 472 MB and
  0.78% with the window open. Service game check runs every 5 s; audio
  sessions are listed only during a session; the page stops polling while
  minimised. Measurements in `docs/notes/decisions.md`.
- **M6 finished in code** (2026-12-11): first-run flow with Session Mode
  consent (Session Mode is now off until accepted), ts-rs generated types
  (`cargo test` writes `apps/verity-ui/src/generated`), faster long-session
  timeline. Real-app checks pending (tray, panic, fresh first run).
- **M7 The Lab built** (2026-12-11): `verity-lab` statistics with simulation
  tests, stored experiments, `lab.*` service methods, the Lab screen, Doctor
  stops suggesting what the Lab rejected. Admin checks pending
  (`tools\m7-admin.ps1`); what is not built is in `docs/notes/decisions.md`.
- **Brand and Settings** (2026-12-11): new logo, the split V, white on a
  black tile (`design/logo/`, app icons regenerated). The accent is red
  (`--spot` #dc2626, `--spot-text` #ff7a7a for text). A Settings screen holds
  Session Mode, recording detail, never-touch programs, start with Windows
  (current user's Run key, `--tray`) and export or import of
  `verity-settings.json`. Owner asked about cloud accounts and sync: advised
  no for now (SYSTEM service pulling remote config, settings are
  machine-specific); a settings file now, optional OneDrive-folder sync later.
- **M8 Depth, built in part** (2026-12-12): Doctor D030–D034, strict passive
  from loaded anti-cheat modules, `sched.game_priority` in Session Mode (only
  for a cleared game), a handle-audit test, Frame Story pooling over 20
  sessions and "verified fixed" for causes and Doctor findings. Waiting on
  the owner, then built the same day with approval: `power.session_scheme`,
  `gpu.hags_toggle` and the long-form Lab across restarts. Admin checks:
  `tools\m8-admin.ps1`.
- **M9 Release, built** (2026-12-12): NSIS installer (`tools\release.ps1`)
  with `verity setup install/remove` hooks (uninstall undoes everything,
  deletes a leftover session plan, removes the Run entry and service),
  licence notices, code-signing hook (`VERITY_SIGN_THUMBPRINT`), user guide
  (`docs/user-guide.md`), safety checklist automation (IPC fuzz, blacklist
  and network scans, drift tests). Gate checks pending: `tools\m9-admin.ps1`,
  fresh-VM install test, power-loss test, a signing certificate.
- **Scope broadened** to everyday PC use (`docs/01-vision.md` pillar 6).
- Project report PDF for the co-developer: `docs/report/` (kept local, not in git).

## Next (in order)

00. **Owner, on GitHub:** merge PR #5 (M6 to M9 into main). Then open the PR
    for `feat/auto-update` (opt-in update check). Publish a first signed
    release with `latest.json` so the updater has something to find.
0. **Owner, for the release:** a code-signing certificate (then set
   `VERITY_SIGN_THUMBPRINT` and run `tools\release.ps1`); run
   `tools\m9-admin.ps1` elevated after the scripts below; install on a fresh
   Windows 11 and Windows 10 22H2 VM, play, uninstall; the power-loss test.
1. **Owner, elevated** (one administrator terminal, in this order):
   `tools\m2-admin.ps1` (reinstalls the service from this build and runs the
   Doctor checks), `tools\phase2-admin.ps1`, `tools\m10-admin.ps1`, then
   `tools\m11-admin.ps1` (the `net` probe must print `LAYOUT OK`), then
   `tools\m7-admin.ps1` (about 12 minutes; framegen windows open and close),
   then `tools\m8-admin.ps1` (handle audit, about 1 minute). Also still
   open: M12's manual check (free space, restore one file) and D003 (set the
   display to 60 Hz, run `verity doctor`, set it back).
2. **M11 manual checks** (list in `docs/notes/STATUS.md`): upload limit
   accuracy, DSCP on the wire, block and unblock a real app. Then Phase 3
   (GPU driver profiles, hardware advisor, the Lab), which needs owner
   sign-off per new action. Doctor rules D030–D034 come after.
3. **Owner's manual checks for M4/M5:** sleep the laptop during a session;
   play a real game 15 minutes with Session Mode on (audio, voice chat, capture
   software normal); open that session's Frame Story and judge its top cause.
4. **Finish the app's design review** for the new art-first design: take
   fresh screenshots of every screen into `.impeccable/review/`, run the
   finish reviewer, then write `DESIGN.md` with the impeccable documenter.
5. **Record the "not fully offline" decision** (owner, 2026-11-16) in
   `docs/01-vision.md` and `PRODUCT.md` (it still says "Fully offline").
   `docs/09-safety.md` and `decisions.md` now list the gateway ping and the
   opt-in update check (2026-12-14).
6. **FreeLLMAPI fallback for Claude Code.** Waiting on the owner to install the
   FreeLLMAPI router and add free provider keys.
7. **Verity chat assistant** in the app, powered by FreeLLMAPI (owner request).
8. **Desktop smoothness** (`record --desktop`): `dwm.exe` has long idle gaps, so
   it needs its own metric before it can ship.

## Open questions for the owner

- Repo is public; license is Apache 2.0 (from GitHub's checkbox). Confirm both.
- Business model and distribution are undecided (see the report, section 11).

## How to run things

- Checks: `.\tools\check.ps1` (add `-Admin` in an elevated terminal for service tests).
- App: `cd apps\verity-ui; npm run tauri dev` (the service must be installed and running).
- UI preview in a browser with sample data: `npm --prefix apps/verity-ui run dev`, open `http://localhost:1420`.
- PresentMon is not in git: see `tools/presentmon/README.md`.

## Last session (2026-12-14)

Moved to a branch-per-feature workflow. All of M4 to M13 had gone through
one branch, `m4-m5-session-story`. Opened PR #5 to merge its last 33 commits
(M6 finish, M7, M8, M9) into main. The auto-updater moved to
`feat/auto-update` (pushed, no PR yet): `tauri-plugin-updater`, off by
default, check and install in Settings, a status-bar chip when an update is
ready. The owner approved it as a second exception to the offline rule in
`docs/09-safety.md` §3. fmt, clippy, tests, tsc and the UI tests pass. Not
tried in the running app yet.
