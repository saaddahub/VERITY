# Status

## M0 — Skeleton: complete (2026-11-14)

Verified on the dev laptop (Windows 11 25H2 build 26200, i5-11400H, RTX 3050 + Intel UHD).

**Works**
- `tools/check.ps1` passes build, test, clippy, fmt
- `verity service install|start|stop|uninstall` from an elevated terminal
  (`apps/verity-cli/tests/service_lifecycle.rs`, run elevated: 1 passed)
- `verity system info` through IPC, as admin and as a standard user
  (`runas /trustlevel:0x20000`)
- Service logs to `%ProgramData%\Verity\logs`, rotated daily, 7 files kept
- IPC over a real named pipe with the production DACL
  (`crates/verity-ipc/tests/pipe_roundtrip.rs`)
- Probe: `cargo run -p verity-probes --bin sysinfo`

**Stubbed**
- `verity-telemetry`, `-doctor`, `-actions`, `-session`, `-story`, `-lab`, `-store`
- `apps/verity-ui` does not exist until M6

**Known issues / open questions**
- Verified 2026-11-16: the service (session 0) sees 0 displays on the dev
  laptop, so the CLI and app read displays from the user session, as designed.
- The hybrid-CPU path (performance/efficiency split) is unit-tested only; the dev
  laptop's CPU is not hybrid.
- "Pipe rejects remote clients" rests on `PIPE_REJECT_REMOTE_CLIENTS` being set;
  there is no test from a second machine.
- Log rotation observed 2026-11-16: `service.2026-11-16.log` was created beside
  `service.2026-11-14.log`. Deleting files past the 7-file limit is not yet observed.
- `%ProgramData%\Verity` is left behind after uninstall (by design until M9 asks).

## M1 — Telemetry v1: complete (2026-11-16)

Verified on the dev laptop by `apps/verity-cli/tests/record_e2e.rs` (elevated).

**Works**
- `verity record --exe framegen.exe` stores a session with frames, counter
  samples and a summary
- 60 FPS cap reads 60.00 FPS average
- 20 planted 50 ms hitches: 20 found, 0 false, each inside its long frame
- GPU attribution: summary names "Intel(R) UHD Graphics", the adapter framegen
  rendered on
- Overhead reported in the summary: 0.14% of all cores on the 36 s run, budget 0.30%
- PresentMon killed mid-capture: restarted, one `capture_gap` event stored,
  no hitch reported around it
- `verity sessions list | show | export --csv`; the CSV round-trips bit for bit
- `tools/framegen`, `tools/stressors`, probes `sysinfo` and `counters`

**Open**
- Manual criterion passed 2026-11-16: Forza Horizon 5, session 7, 8.5 min
  (the game was closed before the 10 minutes; the capture ended with it, no gaps).
  Verity: 68.0 FPS average, 1% low 40.1, 76 hitch groups, worst 212 ms, rendered on
  the RTX 3050, overhead 0.16%. The owner's in-game counter showed about 68 average
  with lows around 40.
- Overhead on short captures runs close to the budget (0.24% on a 14 s run):
  start-up cost is spread over little time.
- Only `--mode light` exists; standard and deep need kernel tracing (M5).

**Moved to M2**
- Bottleneck classification, and the counters and hardware reads the Doctor
  rules consume (see `decisions.md`)

**Known shortcuts** (each marked `shortcut:` in code)
- `process_start_filetime` stored as 0
- primary swap chain chosen over the whole capture
- GPU Engine counter instances fixed when the capture starts
- database calls run inline on the async runtime

## M2 — Doctor v1: built, admin checks pending (2026-12-08)

Crate `verity-doctor` (rules D001–D003, D010–D013, D020, D024–D026, D040,
D050–D052), service method `doctor.run`, `verity doctor [--session] [--json]`,
the app's Checkup on Home and "What held this session back" on each session.

**Verified**
- Every rule has fire / near-miss / missing-data unit tests (19 doctor tests,
  plus the service's context tests); the JSON shape is pinned by
  `report_json_matches_the_documented_schema` (`docs/04-doctor.md`, "JSON")
- On the dev laptop through `tools/probes` (`doctor` probe, unelevated, same
  code as the service, on a copy of the database):
  - D012 fires (Balanced while plugged in); D040 fires (Game Mode off,
    `AutoGameModeEnabled=0` confirmed in the registry); D002 fires (3 library
    games, Intel UHD + RTX 3050 Laptop)
  - D003 correctly silent (144 of 144 Hz); D026 correctly silent (6 items)
  - Session 16 (framegen on the Intel UHD): D001 fires with both adapter names
  - VALORANT sessions: D051 fires, about 97% of windows CPU-bound

**Open**
- `tools\m2-admin.ps1` (elevated) reinstalls the service and runs
  `apps/verity-cli/tests/doctor_e2e.rs`: D050 (`--gpu-load 8`), D051
  (`--cost-ms 19`), D052 (`--fps 60`) and D020 (`stress cpu` beside a
  session). Not run yet: needs an elevated terminal.
- D003 with the display set to 60 Hz: manual, owner.
- Until the service is reinstalled from this build, the app falls back to the
  old checks on Home.
- Sessions recorded before 2026-12-08 have no `cpu_share` events, so D020
  only judges new Session Mode sessions.

## M3 — Actions and journal: complete (2026-11-26)

Built here (see `docs/notes/decisions.md`). Crates: `verity-actions` (catalog,
journal protocol, exclusion list, session runner), `verity-core::actions`
(OS traits and journal types), `verity-sys::actions` / `undocumented` /
`restore`, `verity-store::journal`, `verity-ipc::agent`.

**Acceptance, all verified on the dev laptop**
- Each of the 7 actions: a real integration test applies, verifies, reverts
  and compares with the snapshot, then repeats with drift and gets
  `superseded` (`cargo test -p verity-actions --test real -- --ignored
  --test-threads=1`: 10 passed). `sched.background_cpusets` is "not
  applicable" on this non-hybrid CPU, as designed; `display.max_refresh` was
  run 60 -> 144 Hz and back.
- Unit tests against fakes for apply, revert, revert-after-drift, dry-run and
  failed apply for every action (18 tests).
- `verity actions plan` prints the exact change and makes none (CLI and
  `plan_changes_nothing`).
- Crash between `pending` and `applied`: recovered from the database file
  (`crash_recovery_from_the_database_file`). Crash after `applied`:
  `taskkill /f` on the service, restart, power mode and efficiency mode put
  back and a notice shown (`killed_service_after_apply_is_recovered_at_start`).
- Exclusion list: a process playing sound, the foreground process and every
  session-0 process are never eligible (fakes and `exclusions_on_real_processes`).
- A standard-user CLI is refused `actions.apply power.session_overlay`
  (error -32005); the power mode stayed Balanced.
- Restore point: asked before the first persistent change; Windows had
  already made one that day, so Verity stopped and asked; with `--yes` Game
  Mode was turned on, and `verity actions revert` turned it back off.

**Desktop app**
- Changes screen: what is in effect, "Undo everything", Game Mode, refresh
  rate, startup programs and per-game GPU choice, and a plain history grouped
  by game session. Verified in the real app: Game Mode turned on from the
  screen and put back from its history row (registry checked both times).
- Tray menu: "Undo all Verity changes", works with the window closed.
- The app reports the foreground app and apps playing sound every 5 s.
- Games screen no longer says Verity changes nothing.

**Not done**
- `verity journal list --session` filter, and `journal.changed` notifications.
- Machine-wide startup items (HKLM).
- The power mode is not re-applied when the charger is plugged in mid-session.

## M4 — Session Mode: built, not complete (2026-11-17)

Branch `m4-m5-session-story`. Verified on the dev laptop by
`apps/verity-cli/tests/session_e2e.rs` (elevated, `tools/m4m5-admin.ps1`): 5 passed.

**Works**
- Library scan: Steam (verified: Forza Horizon 5, RV There Yet? via its
  `Ride-Win64-Shipping.exe`, BOMBANANA! Demo; the Steamworks redistributables
  app and an incomplete demo are skipped), Epic, GOG, Xbox (unit-tested only),
  manual add. Probe: `cargo run -p verity-probes --bin games` (50 ms).
- Library scan, added 2026-12-01: Riot, Ubisoft Connect, EA app, Battle.net,
  Rockstar, Amazon Games from Windows' installed-apps list (machine and every
  user hive). Verified: VALORANT found as `VALORANT-Win64-Shipping.exe`, scan
  28 ms; the stale League of Legends entry (folder gone) is skipped. The
  other five launchers are unit-tested only (not installed here).
- No handle to any game: process lists read start times from a handle-free
  snapshot (unit test checks it against `GetProcessTimes`); `actions.apply`
  refuses games and anti-cheat (unit-tested). The elevated `actions_e2e`
  suite has not been rerun since (needs admin).
- Game detection from Microsoft-Windows-Kernel-Process (full path, creation
  time); Idle → Arming → Active → Idle, tested with framegen as a game
- A process that exits within 10 s never becomes a session (tested, 7 s run)
- Panic (`session.panic`, Ctrl+Alt+Shift+V in the app, tray menu): answered in
  1.8 ms, session ended, Session Mode off (tested)
- `taskkill /f` on the service mid-session, restart: no kernel trace left
  running, state idle (tested)
- Suspend and logoff end the session before acknowledging (code path; not run)
- Relaunch within 15 s continues the session; focus lost for 60 s pauses the
  throttling hooks; second game recorded and ignored (unit-tested)
- Profiles (default and per game), `verity session|games|profile`, Games screen,
  session start/end notices, "Is X a game?" question

**Done with M3 (2026-11-26)**
- Session actions are real: power mode, efficiency mode for background apps
  (and efficiency cores on hybrid CPUs), applied when the game becomes active
  and put back at exit, pause and panic. Verified by `actions_e2e`
  `session_treats_background_apps_and_puts_them_back`: a background app got
  efficiency mode at session start, one started mid-session too, the game was
  untouched, all put back at exit. `taskkill /f` on the service: everything
  put back at restart.

**Not done**
- Library spot-check of five games: only three are installed; no Epic games
- Manual: suspend/resume mid-session, and 15 minutes of a real game with audio,
  voice chat and capture software

## M5 — Frame Story: built, not complete (2026-11-17)

**Works**
- Private system-logger trace `VerityKernel` during Standard captures
  (DPC, ISR, hard faults, disk I/O, threads, image loads); stopped at service
  start after a crash (tested). Probe: `cargo run -p verity-probes --bin etw`
  (elevated).
- DPC/ISR attributed to driver files from the kernel module rundown
  (unit-tested on probed payloads)
- Event-log watchers: Defender scans, Windows Update; Task Scheduler reported
  as unavailable because its log is off on this machine
- 4 Hz sampler: background CPU (`Process V2`), other apps on the GPU, CPU
  performance limit, charger changes
- Planted cause (20 stressor starts, each planting a hitch): `stress.exe`
  program start labelled likely, 20 of 20 hitches, lift 4.7; its CPU use also
  likely, 8 of 20 (4 Hz sampling misses short bursts) (tested)
- Decoy on a 7 s period with unrelated hitches: not reported (tested)
- Hitches with no cause classified from the frame: framegen's planted spins
  read as "inside the game, CPU side" (tested)
- Standard overhead 0.29% of all cores, budget 1% (tested)
- `verity story show|export --html`, Frame Story panel and event lanes in the
  app; the report contains file names only, no user name or folder (tested)

**Not done**
- Doctor rules D030–D034: they need M2's rule framework (co-developer)
- Cross-session pooling and "verified fixed": M8 in the roadmap
- Deep mode (`CSWITCH`, ready-thread contention)
- Manual: a real session's top cause looks plausible on its timeline

**Known shortcuts** (each marked `shortcut:` in code)
- Steam launch config not read; largest eligible exe is the main exe
- no session actions until M3

## M6 — UI: built, real-app checks pending (2026-12-11)

**Works**
- Every screen runs against the service; the Lab is in too (M7).
- First run: loop, scan, Session Mode consent (recorded with the time),
  "play something". Checked in the browser preview with the keyboard only.
- TypeScript types for Rust structs are generated (ts-rs); drift fails
  `tools\check.ps1`.
- 1366×768: Home, Sessions, Lab and first run fit. Text contrast: every
  token pair passes WCAG AA (lowest 4.6:1, `--ink-3` on raised panels).
- Timeline on a 3-hour session: see `docs/notes/decisions.md` (M6).

**Pending (owner)**
- In the real app: first run on a fresh data folder; closing the window
  leaves the tray running; panic from the tray and the hotkey.

## M9 — Release: built, gate checks pending (2026-12-12)

**Works**
- NSIS installer (`tools\release.ps1`; `target\release\bundle\nsis\Verity_0.1.0_x64-setup.exe`,
  5.7 MiB, built here): per-machine install to `C:\Program Files\Verity`,
  bundles the CLI, the service, PresentMon (hash checked before the build),
  the user guide and `THIRD-PARTY-NOTICES.txt` (`tools\notices.ps1`).
- Installer hooks call `verity setup install` (registers and starts the
  service from the install folder) and `verity setup remove [--purge]`
  (undo everything through the journal, then switch away from and delete a
  leftover "Verity game session" plan, remove the Run entry and the
  service). An upgrade (`/UPDATE`) only stops the service.
- Code-signing hook: `VERITY_SIGN_THUMBPRINT` signs both binaries, the app
  and the installer with SHA-256 and a timestamp; unsigned builds warn.
- User guide: `docs/user-guide.md` (shipped in the install folder).
- Safety checklist automation: see `docs/09-safety.md` section 8.

**Pending**
- Owner, elevated: `tools\m9-admin.ps1` (silent install, kill tests against
  the installed service with a network watch, silent uninstall and a trace
  check). Then the roadmap acceptance on a fresh Windows 11 and a fresh
  Windows 10 22H2 VM, the power-loss test and the firewall-log check.
- A code-signing certificate from the owner.

## M8 — Depth: built, admin checks pending (2026-12-12)

**Works (tests pass)**
- Doctor D030–D034 with fire, near-miss and missing-data tests.
- Strict passive from a loaded anti-cheat module; the service's check is
  shared by `sched.game_priority_ifeo` and Session Mode.
- `sched.game_priority`: round trip Normal to Above normal and back; a
  priority set by someone else is left alone; Session Mode never touches a
  game the service did not clear.
- Frame Story pooling over 20 sessions (game and PC) and "verified fixed";
  Doctor recurrence ("4 of your last 5") and "verified fixed".
- App: pooled line under each cause, "Verified fixed" groups on Frame Story
  and on "What held this session back", checked in the browser preview.

**Pending (owner, elevated)**
- `tools\m8-admin.ps1`: the handle audit (strict passive game never opened)
  and the IFEO priority round trip.

**Added later the same day (owner approved)**: `power.session_scheme` (a
full-speed copy of the active plan during sessions), `gpu.hags_toggle` and
the long-form Lab protocol across restarts (three runs per boot, Verity asks
for each restart and never restarts the PC). Verified here: the session plan
round trip on the real PC (`real.rs` `session_scheme`, unelevated); the HAGS
probe reads the RTX 3050 as supported and on. A real long-form run is not
done.

**Not built**: optional native frame capture and live monitor.

## M7 — The Lab: built, admin checks pending (2026-12-11)

**Works (tests pass)**
- Statistics: exact sign-flip p-values and t-intervals against hand counts
  (n = 3..8), Holm, planning from noise, seeded order.
- Simulations: false positives at or under 5% (6, 8, 12 blocks); power at
  least 80% at 3T (6 and 8 blocks).
- Experiments are stored with every run; `lab.get` works out the next step
  from the stored runs, so an experiment resumes after a restart. Invalid
  runs leave their slot open and are repeated.
- "Keep for this game" writes the action into the game's profile with
  `proven_by`; a rigorous non-improving verdict stops Doctor suggesting it.
- Lab screen checked in the browser preview: new experiment form, list,
  next step with progress, result card with paired plot.

**Pending (owner, elevated)**
- `tools\m7-admin.ps1`: the framegen A/A experiment (with a service restart
  halfway) and the 10%-cheaper experiment.
- Manual: pull the charger mid-run and see the run repeated; one real
  rigorous experiment on a real game end to end.

**Not built**: see `docs/notes/decisions.md` (2026-12-11, M7).

## M11 — Network Control: controls built, admin checks pending (2026-12-11)

`net.live` meter (2026-12-08) plus the controls: a level per app on the
Network screen (Critical, High, Normal, Low with an upload limit, Blocked),
"Hold back Windows Update downloads" during game sessions (Changes screen,
"During game sessions"), the "Do not use NLA" question before the first
priority tag, and a two-step router latency test. Reasons and departures:
`docs/notes/decisions.md`, 2026-12-11.

**Verified**
- Action unit tests with fakes: apply, undo only Verity's policy, a user's
  policy left alone, an edited policy marked superseded, parameter limits,
  block path taken from the running program and never the client, Windows'
  programs and Verity refused, DO and NLA values restored
- Without admin on build 26300: reading QoS policies and firewall rules,
  handle-free image path of a running program, latency summary maths
- The Network screen in the browser preview with sample data

**Open**
- Elevated: `tools\m11-admin.ps1` (reinstalls the service, runs the
  `net` probe and the QoS/firewall round trip)
- Manual, from the roadmap: upload limit at 1 Mbit/s holds within 10%;
  a packet capture shows the DSCP value (after "Do not use NLA" and a restart
  if needed); a blocked app cannot connect and unblocking restores it; DO
  limit applied at session start and put back at the end; the network test
  contacts only the gateway (firewall log); the owner sets a real app to Low
  and to Blocked and undoes both
- No IPv6-only gateway test; no session-scope QoS policies

## M10 — Process Rules: v1 built, admin checks pending (2026-12-08)

CPU topology and presets, rules stored in the database, the journaled
`rule.apply` action (CPU sets, priority up to Above normal, efficiency mode,
memory priority), the service rule engine (applies on process start and to
running matches; puts back when a rule is turned off or deleted), IPC
`topology.get`, `processes.live`, `rules.list/get/set/enable/delete`, and the
Processes screen. Scope limits are in `docs/notes/decisions.md`.

**Verified**
- `topology.get` on the laptop: 6 cores, 12 threads, one efficiency class, one
  L3 (unit test against this machine); fake topologies give the hybrid, X3D,
  equal-dies and SMT presets
- High and Realtime cannot be written in a rule (schema test); the OS layer
  refuses them too
- Real test `rule_apply` (unelevated, a child process): all four settings
  applied, revert matches the snapshot value by value; drift on the CPU sets
  is kept and marked `superseded` while the other three go back
- The Processes screen in the browser preview: rules, presets, live list,
  editor, narrow width

**Open**
- `tools\m10-admin.ps1` (elevated) reinstalls the service and runs
  `rules_e2e`: the rule applies when the app starts, shows in
  `processes.live`, reverts when off, drift is kept; kill the service while a
  rule is applied and check crash recovery. Not run yet: needs an elevated
  terminal. Uses a copy of ping.exe because rules on games wait for the Lab.
- Not built: Restraint, "Prove it" (M7), I/O priority, affinity, path
  matching, `when` other than always, rules for standard users
- Manual: the owner builds a rule for a real app on the Processes screen and
  undoes it

## M12 — Storage: built, not complete (2026-11-24)

Verified on the dev laptop in the real app and by probes (`tools/probes`
`storage`, `diskhealth`, `optimize`).

**Works**
- Storage screen: drive space and drive health on the inspection sheet;
  junk cleanup with one button (Windows Disk Cleanup handlers and browser
  caches, sizes measured on open); Recycle Bin, installers and old downloads to the Recycle Bin; folder browser with sizes; largest
  files; file types; duplicates confirmed by content (SHA-256)
- Scan in the app under the user's account: C: (1.3 to 1.6 million entries) in
  14 to 40 s release, 62 s debug build; the remainder shown as "Not visible to
  your account"
- Deleting: a test file went to the Recycle Bin and is restorable; Windows,
  another profile, Downloads itself and `pagefile.sys` refused with reasons
  (real app); protected-location rules unit-tested
- `storage.health` (service): Micron 2400 SSD, Healthy, 0% worn (reported as
  0), 60 °C; `storage.optimize`: ReTrim on C: from the app's button
- Unit tests: tree totals, hard links, placeholders, junctions, unreadable
  folders, removal, duplicates by content, suggestions, protected locations,
  UI helpers (sizes, nested selections, marks)

**Not done**
- Restore from the Recycle Bin byte for byte: not checked by a test
- Duplicates on the real drive: only unit-tested (reading every candidate file
  takes long)
- Optimize refused during Session Mode: code path only, not run
- Grep test that no file name reaches the database or logs: by inspection only
  (the service never receives a path; the app does not log)
- Manual: the owner frees space with the suggestions and restores one file

**Known shortcuts** (each marked `shortcut:` in code)
- none in M12; the session list paging limit from the review fixes stands

## M13 — Malware Scan: all features built, not complete (2026-12-01)

Checked on the dev laptop by unit tests, the probe (`tools/probes` `defender`)
and the browser preview. The service with these methods is not installed yet
(needs an elevated reinstall).

**Works**
- Security screen: verdict ("Protected by Bitdefender Antivirus"), every
  antivirus Security Center knows with on/off and definitions, "Open Windows
  Security"; when another antivirus is on, no Defender scans are offered and
  "Periodic scanning" is explained in one line
- `security.status`: products from `IWSCProductList` (read on this laptop:
  Bitdefender on, Defender off) plus Defender's own status
  (`MSFT_MpComputerStatus`); "never" and "unknown" ages handled
- `scan.start { type: quick | full }` (no path accepted), refused during
  Session Mode and while a scan runs; `scan.status` with elapsed time, result
  and threats in Defender's words; `signatures.update`
- "Scan a file or folder": picked in the app, scanned in the app (the path
  never reaches the service), refused during a game session; results in the
  same scan panel
- "Scans during play": game sessions of the last 30 days in which Frame Story
  saw a Defender scan, with where to move the maintenance hour
- Unit tests: status parsing, new-detection matching, scan state, recent scan
  sessions query, UI wording

**Not done**
- Every acceptance item that needs Defender active (quick scan result, EICAR,
  definition update, `Get-MpPreference` before and after): Bitdefender is
  active on the only test PC
- `security.status` from the SYSTEM service: read as the user only so far
- A real custom scan, and whether it needs admin rights (see decisions.md)
- Manual: the owner opens Windows Security from Verity

**Known shortcuts**
- none marked in code
