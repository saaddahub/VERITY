# Decisions

Changes from the spec and why. Newest first.

## 2026-12-15 — Pauses and background time leave the numbers

Found testing the installed app: a VALORANT session reported "the worst frame
took 209183 ms". The game drew nothing for 3.5 minutes (minimised or in the
background), and that one "frame" counted as a stutter, set the slowest-frame
figure and drew a plateau and a long diagonal on the chart.

- `03-telemetry.md` already said background periods and capture gaps leave
  every metric; Frame Story did that, the summary did not. Now
  `metrics::counted_frames` drops frames that touch a gap or a background
  period, for the summary and the recount alike.
- Background periods exist only when the desktop app reported focus. The
  session above has none, so a second rule: a frame over 5 s
  (`Thresholds::pause_ms`) is a pause, not a stutter. It is left out of FPS,
  lows and stutters and reported as `paused_s` ("paused 3.5 min, left out" on
  the session). A freeze under 5 s in front of the player still counts.
- Stored sessions are recounted once at service start (settings key
  `stats_rules` = 2), oldest first, refreshing each story cache for pooling.
- The chart takes time from QPC instead of summing frame times, and breaks the
  line at a pause or gap.

## 2026-12-14 — Update check, opt-in

The owner approved an exception to the offline rule (`09-safety.md` §3): the
app can check GitHub Releases for a newer signed release through
`tauri-plugin-updater`. It is off by default; it runs only when the user clicks
Check now in Settings or turns on the check at start. The service never goes
online. The downloaded installer is verified against the minisign public key in
`tauri.conf.json` before it runs. `release_checks.rs` does not see the plugin's
HTTP code, so the firewall-log check in the safety checklist covers it.

## 2026-12-12 — M8 finished and M9 Release: what was built

- **`power.session_scheme`** (owner: "anything that lets the user have extra
  power"): during a session Verity copies the active plan to a fixed GUID,
  "Verity game session", with minimum processor state 100%, EPP 0, boost
  aggressive and minimum cores 100%, AC only, and switches to it; the revert
  switches back and deletes the copy. It is not core unparking: no parking
  registry values are written and the plan is Windows' own copy. Not
  applicable when the active plan is already at those values (this PC's
  "Turbo" plan).
- **`gpu.hags_toggle`** writes `HwSchMode` (2 on, 1 off; absent means the
  driver default) and needs a restart. Capability comes from
  `D3DKMTQueryAdapterInfo(KMTQAITYPE_WDDM_2_7_CAPS)`. `actions.apply`
  refuses it: it runs only inside a long-form Lab test, or when the user
  keeps one that improved things.
- **Long-form Lab**: 6+ blocks, 3 runs per boot, each arm of a block one
  boot; the rigorous analysis on the per-boot means. Verity applies or
  undoes the change after the boot's last run and asks the user to restart;
  a run counts only on a later boot (boot time from `GetTickCount64`) and,
  for GPU scheduling, only when the driver reports the wanted state. Because
  the change is persistent it gets the first-change restore point (or the
  user's go-ahead without one) and needs an elevated client. Owner approved
  restarts that the user confirms each time; Verity never restarts the PC.
- **Installer**: Tauri's NSIS bundle, per-machine, with hooks that call
  `verity setup`, so install and uninstall logic is Rust, not NSIS script.
  The uninstaller keeps `%ProgramData%\Verity` unless the user ticks
  "Delete the application data", so a reinstall still has the journal.
  Upgrades skip the undo. Tauri downloads NSIS at build time; nothing is
  downloaded at install or run time.
- **Licence notices** list every crate in the Windows dependency graph
  (build and test tools included, so the list is a superset) and the npm
  production packages, plus PresentMon's licence in full.
- **Network check**: the checklist asks for a firewall log; the admin script
  samples every Verity process's TCP and UDP endpoints instead, which needs
  no firewall change. The firewall-log check stays manual.
- **Safety gap closed**: the long-form Lab could have let a standard-user
  app make a machine-wide change; `lab.start` and `lab.keep` now refuse it.

## 2026-12-12 — M8 Depth: what was built and where it differs from the spec

- **Doctor D030–D034** (driver latency spikes, Defender scans, Windows
  Update, heavy background disk use, overlays). The kernel collector now
  records the game's loaded modules once each (`module` events) and real
  disk burst sizes (`disk_burst`, MB per window). D033 says "at least",
  because only disk bursts are measured; network use per process is not.
  The overlay list (11 names) is marked (verify).
- **Strict passive also triggers on loaded modules**: a game that loaded a
  known anti-cheat module in any recorded session is strict passive, on top
  of folder markers, running services and the user's flag.
- **`sched.game_priority` is applied only by Session Mode**, never through
  `actions.apply` (it opens the game). Before applying, the service checks
  that the game is in the library, has at least one Standard recording (so
  its modules are known) and is not strict passive. The priority is read
  from the system process snapshot, which opens no process; only the change
  itself opens the game, with `PROCESS_SET_INFORMATION`. A priority someone
  else set is left alone; undo goes back to Normal.
- **Handle audit**: `apps/verity-cli/tests/handle_audit_e2e.rs` (elevated,
  `tools\m8-admin.ps1`) watches every `OpenProcess` call with the
  Microsoft-Windows-Kernel-Audit-API-Calls ETW provider while a strict
  passive framegen session runs with `sched.game_priority` on, and fails if
  the service or its children opened the game. It first opens the game
  itself and requires the trace to see that, so a broken trace cannot pass.
  The event id (5) and payload layout are (verify) until it runs.
- **Pooling** (Frame Story step 6): each session's per-pair counts are kept
  in `session_cache` (migration 006) when its story is computed (at session
  end, or when opened). The pool is the game's last 20 sessions and the
  PC's last 20 sessions, tested as K of N against the mean chance rate,
  with Holm across pooled pairs. Either pool calling a cause likely
  promotes "possible" to "likely". Sessions recorded before M8 join only
  once their story is opened (shortcut in `story.rs`).
- **"Verified fixed" without knowing a remedy was applied.** Verity cannot
  see whether a guide was followed, so Frame Story marks a cause fixed when
  it coincided with stutter in an earlier session and in none of the 3 or
  more sessions since, with stutters per minute while it did and since.
  Doctor does the same per session finding (same rule, same title) over
  the game's last 10 sessions, and adds "sessions with this finding: 4 of
  your last 5" to findings that recur. Doctor's session findings are kept
  at session end, so the history fills without opening each session.
- **Not built, waiting on the owner**: the long-form Lab protocol (it
  needs reboots, and its only reboot action, `gpu.hags_toggle`, is "ask
  the human") and `power.session_scheme` (its minimum-processor-state
  tuning sits next to the blacklisted core unparking). Optional items
  (native ETW frame capture, live monitor window) were not started.

## 2026-12-11 — M6 UI: first run, generated types, long sessions

- **Session Mode is off until the user agrees.** It used to default to on.
  The first-run flow (`#welcome`: the loop, a real games and Doctor scan, the
  consent screen listing each default-on session action with its undo, then
  "play something") records the answer as `session_mode.consent`
  ("accepted <utc>" or "declined <utc>") and `first_run.done`. Settings links
  back to the consent screen. The admin tests turn Session Mode on themselves,
  so they are unaffected.
- **TypeScript types generated with ts-rs**, as a test-only dependency (no
  cost in the shipped binaries): `cargo test` writes
  `apps/verity-ui/src/generated/` for the types that are Rust structs (lab
  results, profiles, the action catalog). `api.ts` imports them, and
  `tools/check.ps1` fails if the files differ from what is committed. The
  first run already caught a drift: `Profile.strict_passive` was missing in
  the app. Most service replies are built with `json!` rather than structs,
  so their types stay hand-written; moving them to structs is future work.
  u64 fields that hold small values are typed `number` (`#[ts(type)]`);
  the Lab seed can exceed 2^53 and loses precision in the app (display only).
- **3-hour timeline**: measured in the browser with 1.55 million frames
  (3 h at 144 FPS): 48 MB of JSON parses in 90 ms and one min/max pass per
  pixel column takes 22 ms. The chart redid that pass on every animation
  frame and resize; it now runs once per width, so redraws cost the column
  count. Frames still load whole rather than in chunks (one load per open).

## 2026-12-11 — M7 The Lab: what was built and where it differs from the spec

Built: `verity-lab` (statistics, plan, verdicts), stored experiments and runs,
the service's `lab.*` methods, the Lab screen, Doctor filtering, and the
framegen end-to-end tests (`tools/m7-admin.ps1`).

- **Simulation results** (`cargo test -p verity-lab`, 2,000 experiments, 3% run
  noise): with no true effect, improves or hurts stays at or under 5% for 6, 8
  and 12 blocks; with a 3T effect, improves is found at least 80% of the time
  for 6 and 8 blocks, and hurts for a 3T loss.
- **Session Mode stands aside during an experiment.** It would record the game
  and apply its own profile on top of the arm under test. The Lab turns it off
  at the first run, remembers that (`lab.restore_session_mode`) and turns it
  back on when no experiment is still running. The change itself goes through
  Session Mode's journal-backed actions (`Msg::Lab`), so it is snapshotted
  before it is made and put back by the usual crash recovery.
- **Testable actions** are the session actions (`SESSION_ORDER`), not a new
  `lab_testable` flag: they are the ones that can be switched per run and put
  back. Manual changes (the user flips something when told) cover the rest.
- **Benchmark protocol**: Verity does not detect a benchmark's start and end.
  The user presses Start when told; the run is the same fixed-length capture
  as a guided run. The grade stays "Strong" because the content is repeatable.
- **Run validity checks built**: no frames, charger plugged or pulled, game
  not in front (needs the desktop app's reports), a Verity security scan
  running, a capture gap, measured time off by more than 5%. **Not built**:
  Windows Update install detection, throttled-time share against the block
  partner, and the "capped" share (Verity has no throttle or bottleneck series
  per run yet). The result card does not claim these were checked.
- **Practice run**: timed, not recorded. A sitting is the service's lifetime,
  so a restart asks for a practice run again.
- **Quick mode** reuses the rigorous analysis for the table and applies the
  quick rule to the verdict only. Calibration (A/A) stores the coefficient of
  variation per metric for its (game, scene); a rigorous experiment for the
  same scene plans its block count from it.
- **Holm** is implemented (`stats::holm`) but no queue of experiments exists
  yet, so it is not applied anywhere. The observational protocol and the CLI
  (`verity lab ...`) are not built: the app is the focus (owner, 2026-11-16).
- **Doctor**: a rigorous "hurts" or "no measurable effect" for an action on a
  game removes that action from Doctor's Lab suggestions for that game's
  sessions, with a line saying why.
- **Dependency**: `rand_chacha` for the seeded block order (the stack names it).

## 2026-12-11 — M11 Network Control: the controls

- **Five catalog actions, all run by the service, all need an elevated
  client:** `net.app_dscp`, `net.app_upload_limit`, `net.app_block`,
  `net.do_background_limit` (session) and `net.qos_nla`. The owner approved
  `net.qos_nla` on 2026-12-11 on the condition that the app asks first and
  says a restart may be needed; it is marked `needs_reboot`.
- **One Verity QoS policy per app, `Verity-<exe>`.** Low is one policy with
  both the throttle and DSCP 8, because two policies matching the same app
  compete and only one would apply. A second level for the same app is
  refused until the first is undone; the Network screen undoes then applies.
- **Low's default is 500 KB/s, not "25% of measured upload".** Measuring the
  upload capacity would mean sending traffic to the internet, which
  `09-safety.md` §3 does not allow. The user can type another limit
  (8 to 125000 KB/s).
- **Persistent store only (`localhost`).** The spec allows session policies in
  `ActiveStore`; nothing asks for them yet, so they are not built. The store is
  passed as the `PolicyStore` WMI operation option, exactly as
  `New-NetQosPolicy` does (its CDXML on this PC: `cim:CreateInstance` with
  `cim:OperationOption:PolicyStore`). `MSFT_NetQosPolicySettingData` has no
  methods on build 26300; the property is `ThrottleRateAction`, bits per second.
- **Block rules use the path of the running program, found without opening
  it** (`NtQuerySystemInformation(SystemProcessIdInformation)`, in
  `verity-sys::undocumented`, verified for this process on build 26300). The
  path is never taken from the client. Windows' own programs (under
  `%SystemRoot%`) and Verity are refused. Two rules, `Verity: <exe> (in)` and
  `(out)`; undo removes only those names.
- **HKLM writes go through an allowlist** (`MACHINE_KEYS` in `verity-core`):
  the Delivery Optimization policy key and `Tcpip\QoS`. Any other key is
  refused in `verity-sys`.
- **Delivery Optimization limit is `DOPercentageMaxBackgroundBandwidth` = 10.**
  **(verify)** that DO reads a changed value without restarting its service.
- **Network test: 40 ICMP echoes to the IPv4 default gateway, 250 ms apart,
  per phase** (quiet, then under the user's own load). The gateway comes from
  `GetBestRoute`, which only reads the routing table. The address is not
  returned, stored or logged. Round trips are whole milliseconds
  (`IcmpSendEcho`); IPv6-only networks are not covered yet (`shortcut:` in
  `netctl.rs`). Below a 20 ms rise the screen says "no measurable effect".
- **Not verified here (shell not elevated):** creating and deleting a policy
  and rules (`netctl` ignored test), DSCP on the wire, the throttle holding
  within 10%, the DO value taking effect. `tools/m11-admin.ps1` runs what can be
  automated; the rest is in `STATUS.md`.

## 2026-12-08 — M11 Network Control: the meter first, the controls wait

- **`net.live` is built; the controls are not.** The first slice is the
  per-app meter and the Network screen. Upload limits, DSCP tags, firewall
  blocks and the Delivery Optimization limit (`net.app_upload_limit`,
  `net.app_dscp`, `net.app_block`, `net.do_background_limit`) and the gateway
  latency test come next.
- **`net.qos_nla` waits for the owner.** DSCP outside a domain needs
  `"Do not use NLA" = "1"` under `HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\QoS`,
  which may need a reboot **(verify)**. `CLAUDE.md` says to ask before
  anything that needs a reboot, so it is not built until the owner decides.
- **The trace runs only while someone watches.** The service starts the
  `VerityNet` kernel-network session on the first `net.live` call and stops it
  30 s after the last one; the screen stops asking while the window is hidden.
  Nothing runs in the background otherwise (lightweight-background rule). A
  session left behind by a crash is stopped by name when the service starts.
- **Only names and byte counts.** Events give a pid and a size; the service
  keeps per-pid totals in memory, turns them into exe names for the reply and
  stores nothing. No addresses, ports or host names are read or kept.
- **Payload layout still (verify).** Microsoft-Windows-Kernel-Network
  (`7dd42a49-5329-4832-8dfd-43d979153a88`, keywords `0x30`), event ids 10/26/42/58
  for send and 11/27/43/59 for receive, payload starting with PID (u32) then
  size (u32). Unit tests cover the decoder; `cargo run -p verity-probes --bin net`
  from an elevated terminal sends 8 MiB over loopback and prints `LAYOUT OK`
  when the counted bytes are within 5%. Not run yet: this shell is not
  elevated (`StartTraceW` returns 5).

## 2026-12-08 — M10 Process Rules v1: what ships, what waits

- **Rules match an exe file name, not a path.** Running processes come from
  the Toolhelp list, which has names only; reading each path would mean
  opening every process, which `09-safety.md` §2 forbids for listing. One rule
  per file name; `rules.set` refuses a second.
- **`when` is always.** "While Session Mode is active" and "while a chosen
  game runs" are not built yet.
- **Rules on library games are paused, not applied.** The spec allows a CPU
  set or Above normal on a game, "Lab first"; without the Lab there is no
  proof, so a game rule is stored and shown as paused, and the service opens
  no handle to the game. Applies to every library game, strict passive or not.
- **Not in v1:** hard affinity (CPU sets cover it and are softer), I/O
  priority (undocumented, needs a probe), Restraint (needs the Lab to show a
  gain first, per the spec), "Prove it" (needs M7), the 10 s drift check
  (drift is found when the rule is turned off, as for every action).
- **`rules.set`, `rules.enable`, `rules.delete` need an elevated client.**
  The spec lets a standard user set rules for their own session's apps; the
  caller's session is not known to the service yet, so v1 treats every rule as
  machine-wide.
- **Revert is per setting.** A rule changes up to four settings of one
  process. When another tool changed one of them since, that one is kept and
  the others go back; the row is marked `superseded`. Before this, one drifted
  setting left all four in Verity's state.
- **Priority is never raised past Above normal, and never touched when it is
  already High or Realtime** (someone else set it). The set call in
  `verity-sys` refuses any class but the four allowed ones, so a snapshot can
  never restore High either.
- **Memory priority verified.** `SetProcessInformation(ProcessMemoryPriority)`
  and its `Get` counterpart work on a child process without elevation on
  Windows 11 build 26300 (real test `rule_apply`).
- **CPU % for `processes.live` comes from the process snapshot**, never from
  opening processes: `SYSTEM_PROCESS_INFORMATION` user time (offset 40),
  kernel time (48) and base priority (72), x64, in the same snapshot as the
  start times. Verified on build 26300 against this process (CPU time above
  zero, base priority 8).
- **Rule applications live in their own journal transactions** (`rule-<id>`).
  Session Mode's 30 s retry sweep leaves them to the rule engine. Crash
  recovery reverts them like every session row, then the engine applies the
  still-enabled rules again. Panic and service stop revert them and do not
  re-apply to the same process instances; suspend reverts and re-applies after
  resume.

## 2026-12-08 — Phase 2 actions: verified tokens, a fixed purge gate

- **`dx.global_settings` token names verified** in Windows' own binaries on
  build 26200: `directxdatabasehelper.dll` contains `DirectXUserGlobalSettings`,
  `SwapEffectUpgradeEnable`, `VRROptimizeEnable` and `AutoHDREnable`; `dxgi.dll`
  contains `SwapEffectUpgradeEnable`. The real test applied and reverted the
  value on the laptop (it was not set before and is not set after).
- **`memory.standby_purge` gate corrected.** The spec said "available memory
  < 15% and standby > 25%", which can never hold: Windows counts the standby
  cache inside available memory. The gate is now free memory (available
  minus standby) < 15% with standby > 25%. On the laptop at the time: 15.7 GB
  RAM, 5.6 GB available, 4.0 GB standby, so 10.5% free and 25.2% standby.
  The purge itself needs an elevated or SYSTEM token; unelevated it is refused
  with `ERROR_NOT_ALL_ASSIGNED` before any call. Still **(verify)** until the
  admin test `standby_purge` runs.
- **Session actions can be switched on in the app.** A "During game sessions"
  section on the Changes screen edits the default profile through the
  existing `profile.get`/`profile.set` methods. Medium-risk actions carry a
  label and their downside, and stay off until the user turns them on
  (`09-safety.md` §5, explicit opt-in).
- **`services.session_pause` allowlist is compiled in** (`WSearch` only), and
  revert starts only allowlisted names whatever the stored snapshot says.
- **Strict passive detection** (`verity-actions::anticheat`), shared by every
  game-targeted action: the user's switch (`strict_passive` in the game's
  profile), Riot games (Vanguard), a list of kernel anti-cheat titles,
  anti-cheat files within three folders above the exe (Easy Anti-Cheat,
  BattlEye, mhyprot, XIGNCODE, GameGuard, any name containing "anticheat"),
  and FACEIT or ESEA running. Image-load events are not read yet; the folder
  check stands in for them because EAC and BattlEye ship their modules beside
  the game. Every check errs toward leaving the game alone. On the laptop:
  VALORANT is strict passive, BOMBANANA! Demo and RV There Yet? are not.
  Vanguard's `vgc.exe` does not by itself make other games strict passive:
  it runs whenever Vanguard is installed and guards only Riot games.
- **`sched.game_priority_ifeo` before `sched.game_priority`.** The IFEO
  variant gives the same Above normal class without Verity ever opening the
  game's process, so it is built first. The in-session variant, which opens
  the game with `PROCESS_SET_INFORMATION`, waits until image-load events feed
  the strict passive check. IFEO is a machine setting, so it needs an elevated
  client (`verity actions apply sched.game_priority_ifeo --param exe=<game.exe>`
  from an administrator terminal); the app does not offer it yet.
- **`power.session_scheme` waits for the Lab (M7).** It is "Off; Lab first"
  and `power.session_overlay` already gives Best performance during play, so
  without the Lab there is no way to show it adds anything (prime directive
  1). Its "minimum unparked cores" tuning also sits next to the blacklisted
  core-unparking tweak (`09-safety.md` §4), which the owner should weigh when
  the Lab can measure it.

## 2026-12-08 — M2 Doctor built here; facts split between service and app

The owner asked for the milestones that were behind to be finished, so M2 was
built here (the co-developer's M2 never reached GitHub, as with M3).

- **Rules are a function table, not a trait.** `RULES` in
  `crates/verity-doctor/src/rules.rs` lists `{ id, kind, eval }`; each rule is
  one plain function over a pure `DoctorContext` of `Option`s. Missing data
  means the rule does not fire. Same testability, less ceremony.
- **No `verity agent run`.** The roadmap planned a headless agent for the
  user-session reads. The CLI and the app already read displays, Game Mode,
  GPU preferences and startup items themselves (M3's agent actions), so they
  send those facts with `doctor.run` as `agent`. The service bounds them
  (500 items, 1 KiB strings, 16 displays) and only echoes them in findings.
- **Session statistics are stored as events** (`cpu_share`, `on_battery`,
  `ac_drain`) at the end of each Standard capture, so D010, D011 and D020 read
  the database instead of raw samples. Frame Story ignores these kinds. Light
  captures (`verity record`) have none, so those rules stay silent there.
- **Capped needs a cap rate, not just a steady frame time.** PresentMon's CPU
  busy time cannot separate a frame limiter's wait from game work: framegen's
  `--cost-ms 19` (steady CPU work) and `--fps 60` (a limiter) look alike. A
  steady window is "capped" only when its frame rate sits on a refresh divisor,
  just under the refresh rate, or at 30, 60 or 120 FPS. Otherwise it falls
  through to CPU-bound or mixed.
- **GPU type from vendor and memory.** "Integrated" is an Intel or AMD adapter
  with under 2 GiB of dedicated memory; D001 and D002 need one integrated and
  one discrete adapter.
- **D024 reads Windows' seek-penalty property** (`IOCTL_STORAGE_QUERY_PROPERTY`)
  on volumes the service listed itself, opened with no access rights.
- **framegen `--gpu-load <n>`** copies a 64 MiB texture `n` times a frame, for
  the GPU-bound end-to-end test (uncapped on the RTX 3050 Laptop: 471 frames in
  3 s at 0, 75 at 10, 27 at 30).

## 2026-12-01 — Background footprint: the window goes, the tray stays

Owner rule: Verity is a background app and must be light. Measured on the dev
laptop (debug build): with the window open the app and its WebView2 took 7
processes, 472 MB working set, 233 MB private, 0.78% of one core idle.
**Closing the window now destroys it** instead of hiding it; the tray, panic
hotkey and Session Mode agent stay, and "Open Verity" builds the window again.
Closed to the tray: 1 process, 37 MB working set, 9.5 MB private, 0.05% of one
core (16 ms CPU in 30 s). Also: the service's "is this a game?" check (a GPU
counter read and a database lookup) runs every 5 s instead of every second;
the agent lists audio sessions only while a session runs (the service says so
in its reply); the page stops polling while minimised. The idle service was
below the 0.8% resolution of the process CPU counter before these changes.

## 2026-12-01 — Games found without a launcher; the library rescans by itself

Owner report: the library kept uninstalled games (Forza) and missed repacks
and standalone installs. **Repacks are found by their game files**, not by
name or publisher: FitGirl-style entries register with no publisher and an
Inno Setup uninstaller, the same as ordinary apps, so only the folder's
engine and game-SDK files tell them apart. **The library rescans** every 10
minutes while idle, when the app opens and after each session; before, it
scanned only at service start, so installs and uninstalls went unseen.
Uninstalled games still leave only once their exe is gone (Forza left one
`ClockSkew.json`, so it goes on the next scan).

## 2026-12-01 — Performance programme Phase 1: every launcher, no handles to games

Owner direction (2026-12-01): find every installed game, and optimize deeply
without anti-cheat risk. Phase 1 of the approved three-phase programme.

**Six more launchers, from one documented source.** Riot, Ubisoft Connect, EA
app, Battle.net, Rockstar and Amazon Games are found through Windows'
installed-apps list (uninstall registry keys) instead of each launcher's
private files. Those formats (Battle.net's protobuf `product.db`, EA's
encrypted install list, Amazon's SQLite) are undocumented and only one
launcher is on the dev laptop. Only Riot's rule is verified here (VALORANT,
found in 28 ms on a 345-entry list). The others stay **(verify)** until a
machine with that launcher runs `cargo run -p verity-probes --bin games`.
User entries are read from each loaded user hive under `HKEY_USERS`, because
the service is SYSTEM and Riot writes to the user's own hive.

**Process lists open no process.** `WinActionSys::processes` used to open
every process, the game and anti-cheat included, with
`PROCESS_QUERY_LIMITED_INFORMATION` to read its start time. That went beyond
`09-safety.md` §2 and is what Vanguard-class anti-cheat watches for. Start
times now come from one `NtQuerySystemInformation(SystemProcessInformation)`
snapshot (`verity-sys::undocumented::process_start_times`). The start time
sits in the documented struct's `Reserved1` bytes (x64 offset 32), so the
code checks it against its own `GetProcessTimes` value before trusting it.
On a mismatch every start time is unknown, which leaves every process
untouched. Verified on build 26200.

**Client requests cannot target games or anti-cheat.** `actions.apply` used to
trust the process name in the request, so an elevated client could aim an
efficiency or CPU-set change at a game. The name now always comes from
Windows, anti-cheat and library games are refused, and single-app changes
wait while a session runs.

**No separate anti-cheat flag yet.** With the two fixes above, Verity opens no
handle to any game, so every game already gets strict passive treatment.
Per-game anti-cheat detection is needed only when actions that touch the game
land (M8: `sched.game_priority`, CPU set rules). Riot's
`product_settings.yaml` (`dependencies.vanguard: true`) is one source for it.

**The "is this a game?" fallback already existed** (foreground, 3D load for
10 s), so pirated, standalone and unknown games were already covered; it was
left as is.

## 2026-12-01 — M13: custom scans run in the app; game-time note points to maintenance settings

**"Scan a file or folder" runs in the app, under the user's account**, through
the same `MSFT_MpScan.Start` call (`ScanType` 3, `ScanPath`) as the service's
scans. The Defender code moved from the service into `verity-sys::defender` so
both share it; the service still builds only quick and full scans and accepts
no path. The app refuses while a game session runs. The file picker is
`tauri-plugin-dialog` (Tauri's own), which raised Tauri from 2.12 to 2.13.
Whether a standard user may start a custom scan is still **(verify)**: it
cannot be tested while Bitdefender is active. If Windows refuses (access
denied), Verity says so and points to File Explorer's "Scan with Microsoft
Defender" instead of adding an admin prompt it could not test.

**The game-time note uses Frame Story's stored `scan` events** (Defender
Operational log, M5) from the last 30 days, added to `security.status` as
`game_scans`. The spec said to explain moving the schedule "in Windows
Security", but Windows Security has no schedule setting: on Windows 10/11
Defender's regular scan usually runs during Automatic Maintenance, so the note
points to Control Panel's maintenance time **(verify on a Defender PC)**.
Verity changes nothing there.

## 2026-12-01 — M13: Security Center through IWSCProductList; first cut without custom scans

**Which antivirus is on comes from the documented `IWSCProductList` API**
(`verity-sys::wsc`), not from `root\SecurityCenter2`'s `productState`, whose
bit layout is undocumented. It reports On/Off/Snoozed/Expired and whether
definitions are up to date. On the dev laptop: Bitdefender on and up to date,
Microsoft Defender off (`AMRunningMode` "Not running").

**Defender scans cannot run on the dev laptop**, because Bitdefender is the
active antivirus. The scan path is built from the documentation and tested
with fakes; the probe (`tools/probes defender scan`) confirmed only that
`MSFT_MpScan.Start(ScanType)` accepts the argument and fails at Defender
(WBEM_E_FAILED) while Defender is off. The acceptance items that need a real
scan (quick scan result, EICAR) wait for a PC where Defender is active.

**Scan progress is elapsed time only.** `MSFT_MpScan.Start` returns when the
scan ends, so the service runs it on a worker thread and reports "running for
N min", then the result. No percentage is shown because Defender gives none.

**New detections are found by comparing detections before and after the
scan** (ThreatID plus Defender's first-detection time as Defender wrote it),
not by parsing and comparing timestamps. Detection file paths are never read.

**Not in this cut** (spec features left for later): "Scan a file or folder"
(needs a file picker dependency and a PC with Defender on to test whether it
needs admin), and the note when a scheduled Defender scan ran during play.

## 2026-11-26 — M3 built by us; agent actions run in the client

The co-developer's M3 had not reached GitHub after 8 days, so the owner chose
to build it here to unblock M4 ("Build M3 ourselves").

- **Agent actions run in the client process.** The spec has the service call
  `agent.apply` on the connected agent. Instead the agent (CLI or desktop
  app) runs per-user actions itself and journals each one in the service
  first (`journal.record` pending, `journal.mark` applied). Same journal
  protocol, no service-to-client calls, and the service never writes HKCU.
  Rows carry the caller's SID, read from its token; only that user can list
  or change them.
- **Client identity on the pipe.** The server reads SID and elevation from
  the client token after the first read. `actions.apply` for service actions
  needs an elevated client (verified: a standard-user CLI gets error -32005).
- **Power mode revert on battery waits.** `PowerSetActiveOverlayScheme` sets
  the mode for the current power source, so reverting while unplugged would
  write the battery setting. The revert is retried every 30 s and at service
  start until AC returns.
- **Background actions need a live agent.** Without the app's foreground and
  audio reports, Verity cannot honour the exclusion list, so background
  actions are skipped until reports are fresh (15 s); the app now reports at
  least every 5 s.
- **Startup items: current user only** in v1; machine-wide items would need
  an HKLM write not listed in `05-actions.md`.
- **Restore point.** `system.restore_point` runs once before the first
  persistent change. Windows' one-a-day limit is detected by comparing the
  newest `SystemRestore` sequence number before and after; when none is made
  the user must confirm (`--yes`, or the app's dialog). Seen on the dev laptop:
  "skipped", Windows had already made one that day.
- **Performance.** A session start first took 13.7 s for 118 processes
  because each target listed all processes again; it lists once now: 88
  processes in 0.22 s, reverted in 0.08 s (journal on disk).
- No new external crates. `windows` features added: `Win32_System_LibraryLoader`,
  `Win32_System_RemoteDesktop`, `Win32_System_Restore`, `Win32_System_Pipes`,
  `Win32_Media_Audio`.

## 2026-11-24 — One-click junk cleanup, nothing opens Explorer

The owner wants Storage to work like Microsoft PC Manager: detect junk and
delete it in the app with one click, never sending the user to File Explorer
or Settings. Asked and decided: Windows' junk through its own Disk Cleanup
handlers plus the user's own junk, "a mix of both but safe"; junk deleted for
good after one confirmation, the user's own files still to the Recycle Bin.

- `09-safety.md` §3 amended (owner-approved): permanent deletion of catalog
  junk; the service clears machine-wide junk only through allowlisted Windows
  handlers, never by path; no cleaning during a game session.
- The "Show in File Explorer" links and the "Open Storage Sense" button are
  gone. The temp-folder suggestion is replaced by the "Temporary Files"
  handler, which applies Windows' own rules for what is old enough to remove.
- Dependency added: `windows-core` 0.61 in `verity-sys`, already in the build
  through `windows`; the `implement` macro for the cleanup progress callback
  expands to its paths. Without a callback the D3D Shader Cache handler
  crashed the probe.

## 2026-11-24 — M12 Storage, from the probes

Dev laptop: Windows 11 25H2 build 26200, Micron 2400 NVMe SSD.

- **Scan speed and memory** (`tools/probes` `storage`, release): 1.6 million
  entries on C: in 14 to 40 s with 12 threads, 171 s single-threaded; about
  155 MB peak. The tree keeps names in one shared string and children as
  sibling links to stay that small.
- **Coverage:** the user's account counts 306 to 323 GB of about 373 GB used;
  the rest is in places it cannot open. The "within 2%" acceptance criterion
  could not be tested without admin rights, so it was rewritten: the screen
  shows the remainder as "Not visible to your account".
- **Reliability counters** are reached only through each physical disk's
  association (`ASSOCIATORS OF {disk} WHERE ResultClass =
  MSFT_StorageReliabilityCounter`); a plain `SELECT` returns no rows even
  elevated. The laptop's SSD reports temperature (60 °C) but 0 for wear and
  power-on hours.
- **Optimize Drives:** `MSFT_Volume.Optimize` with no arguments fails with
  `WBEM_E_INVALID_PARAMETER`; it needs an operation (`ReTrim` or `Defrag`) and
  the namespace-relative `__RELPATH`. Verity picks the operation from the drive
  type (volume, partition `DiskNumber`, physical disk `MediaType`); ReTrim on
  C: took 2.6 s.
- **Deleting** goes through `IFileOperation` with Recycle Bin and
  `FOF_WANTNUKEWARNING`, so Windows' own "delete permanently?" prompt is the
  second confirmation for items the Recycle Bin cannot take. Verified on the
  laptop: a test file landed in the Recycle Bin; Windows, another profile,
  Downloads itself and `pagefile.sys` were refused before any shell call.
- Dependency added: `sha2` in `verity-storage`, to confirm duplicates by
  content (already used by `verity-telemetry`).

## 2026-11-23 — Four added milestones (owner request)

The owner asked for Process Lasso-style CPU rules, NetLimiter-style network
control, a storage cleaner and a malware scan. Researched and specified as
M10–M13 (`12-process-rules.md` to `15-malware-scan.md`, roadmap section
"Added milestones").

- **No kernel driver for the network limiter.** NetLimiter's limits and
  priorities come from its own kernel driver; `09-safety.md` §2 forbids one.
  M11 uses Windows' Policy-based QoS (upload limits, DSCP tags), the Windows
  Firewall and Delivery Optimization limits. Download limits for arbitrary apps
  are not possible without a driver, and the screen says so.
- **No home-made antivirus.** M13 drives Microsoft Defender through its WMI
  interface and shows its results; Verity never changes Defender settings.
- **Storage scans and deletes in the app, not the service**, so a standard user
  never sees file names through SYSTEM, and the service never writes to a client
  path. Deletion goes to the Recycle Bin.
- **Order:** M12 and M13 change no system settings and are built next, beside
  the co-developer's M2/M3 (exception to "one milestone at a time", by the
  owner's request). M10 and M11 need M3's action framework and wait for it.
- **Approved by the owner the same day** and written into `09-safety.md`:
  Network uses Windows tools only (no driver); deletion goes to the Recycle Bin,
  with permanent deletion for items it cannot take after a second confirmation;
  CPU rules may open non-game processes, games get only CPU-set steering and
  never in strict passive mode, no High/Realtime priority; gateway-only ICMP
  during a user-started network test; the HKLM writes listed in
  `13-network.md`. Build order: M12 and M13 now, M10 and M11 after M3.

## 2026-11-17 — M4 Session Mode and M5 Frame Story

All probes ran on the dev laptop: Windows 11 25H2 build 26200, i5-11400H,
RTX 3050 + Intel UHD.

**Raw ETW in `verity-sys`, not ferrisetw.** ferrisetw always converts event
times to system time (no `PROCESS_TRACE_MODE_RAW_TIMESTAMP`), but a DPC's
duration is its event time minus its `InitialTime` field, which is a raw QPC
value, and frames from PresentMon are QPC too. Decoding by TDH per event is
also too slow at DPC rates (over 10 000 a second in the probe). Verity decodes
the few kernel layouts it uses by hand, bounds-checked, against payloads
captured by `tools/probes/src/bin/etw.rs`. ferrisetw is not a dependency.

**Process starts come from Microsoft-Windows-Kernel-Process, not the kernel
`PROCESS` flag.** The kernel class carries a 15-character image name; the
provider carries the full NT path and the creation time, which is the
process identity with the pid. ProcessStart is version 4 here: pid, sequence
number, creation time, ..., a mandatory-label SID of variable length, then the
image name; the decoder finds the name by its `\` prefix so older versions
(creation time at offset 4) also decode.

**`VerityKernel` runs only during Standard captures.** Nothing needs it between
sessions now that process starts come from the provider. In-place flag updates
were verified anyway (`update_flags -> Ok`, DPC events appeared only after it).

**DPC/ISR attribution uses the image rundown, not `EnumDeviceDrivers`.** The
rundown at enable time delivered every kernel module (pid 0, base, size, path).
Header process ids are -1 for PerfInfo, DiskIo and PageFault events, so disk
I/O and hard faults are attributed through their thread id and the `THREAD`
rundown.

**Per-process CPU comes from the `Process V2` counter set** (instances
`name:pid`). Wildcard counters pick up processes started after the query
opened on the next collection (probe `story_sampler`), so no re-expansion.

**Arming waits up to 120 s for the first frame**, then gives up. The spec said
10 s alive with frames, else Idle; games often compile shaders for longer than
10 s before their first frame. A process that exits within 10 s still never
applies a profile (tested).

**A game's session ends 15 s after it exits**, because a matching process in
that window continues the same session (the spec's relaunch rule). Relaunch
segments are joined with a capture gap between them.

**Session actions are a trait with a no-op implementation until M3 lands.**
`apply`, `on_new_process` (the background watcher), `pause`/`resume` (focus
lost for 60 s) and `revert_all` are called at the spec's moments. The M4
criteria about throttling background processes and reverting them wait for M3.

**The library does not read Steam's launch config** (binary `appinfo.vdf`). The
main exe is the largest one that is not an installer, crash handler, helper or
redistributable; an Unreal `*-Shipping.exe` wins over its bootstrapper. Steam
tool app ids (Steamworks redistributables, runtimes, SteamVR, Proton) are
skipped, and an app must have `StateFlags` bit 4 (fully installed). Verified on
three Steam games. Epic, GOG and Xbox scans are unit-tested only: none are
installed on the dev laptop.

**Notices go through the app.** The service runs in session 0 and cannot show
anything; the app polls `session.status` every 2 s and shows session start/end
notices and the "Is X a game?" question. Only processes seen starting after the
service started can be asked about, because their path is known without
opening a handle.

**Panic hotkey and tray live in the app** (`RegisterHotKey` in
`verity-sys::agent`, tray from tauri's `tray-icon` feature). Closing the window
hides it to the tray so both keep working. The app also reports the foreground
pid to the service (`agent.foreground`), never a window title.

**The Task Scheduler log is off on the dev laptop.** Verity reports "scheduled
task visibility unavailable" as a caveat and does not enable it. Windows Update
ids 44/41 (download) and 43/19/20 (install) are from documentation; only 26, 41
and 31 were seen on this machine.

**Cross-session pooling and "verified fixed"** (Frame Story steps 6 and the end
of 7) are M8 items in the roadmap and are not built.

**Dependencies:** none added to the product crates. tauri gains its
`tray-icon` feature. The test tool `stressors` gains the `windows` crate for
`stress hitch`, which signals framegen's named event.

## 2026-11-14 — M0

**Pipe uses byte mode, not message mode** (`02-architecture.md` said message mode).
The 4-byte length prefix already delimits messages. Message read mode makes partial
reads fail with `ERROR_MORE_DATA`, which adds handling for no benefit.

**Pipe DACL grants interactive users `0x0012008B`, not generic write.**
`FILE_GENERIC_WRITE` includes `FILE_APPEND_DATA`, which on a named pipe is
`FILE_CREATE_PIPE_INSTANCE`: a standard user could create server instances and
impersonate the service. Granted instead: `FILE_GENERIC_READ | FILE_WRITE_DATA`.
The first instance is created with `FILE_FLAG_FIRST_PIPE_INSTANCE` so a squatter
that grabbed the name first makes the service fail loudly instead of sharing it.

**Displays come from the CLI, not the service.** M0 asked `system.info` (served by
the service) to list displays, but the service runs in session 0 and per
`02-architecture.md` cannot see the desktop. The service still reports what it sees;
the CLI replaces that with its own view and prints a note when they differ. That
note is the probe: record on this machine whether the service sees the displays.

**The service binary is copied to `%ProgramFiles%\Verity` before registration.**
Registering it from `target\debug` would run a user-writable exe as SYSTEM.

**`verity-sys` depends on `verity-core`.** Core defines the OS traits and types;
sys implements them, so the dependency points from sys to core.

**`tracing-appender`** added for daily log rotation with a retention limit.

**Pipe clients open with `GENERIC_READ | FILE_WRITE_DATA`, not `GENERIC_WRITE`.**
Found by the round-trip test: with the strict DACL above, a `GENERIC_WRITE` open
(tokio's default) is denied, because it also requests `FILE_CREATE_PIPE_INSTANCE`.
`verity_sys::pipe::open_client` opens with the exact rights and identification-level
impersonation. Any future client (the Tauri app) must open the pipe the same way.

**Pipe DACL also grants the owner (`OW`) full control.** The owner is whoever
created the pipe: SYSTEM in production. It lets a non-admin test run a server
with the production DACL; it grants nothing to other users.

**GPU list is de-duplicated by hardware ID.** Probe result on the dev laptop
(Windows 11 25H2 build 26200, i5-11400H, RTX 3050 + Intel UHD): DXGI listed
"Intel(R) UHD Graphics" twice with different LUIDs. The second entry is the
Parsec Virtual Display Adapter, which DXGI reports with the IDs of the GPU that
renders for it. Entries with the same vendor/device/subsystem/revision are
collapsed. M1 GPU attribution and Doctor D001 must expect such virtual adapters.

**`Display` has no monitor name.** `EnumDisplayDevicesW` for the monitor returned
nothing on the dev laptop, and M0 does not need the name. Dropped.

## 2026-11-14 — M1 (in progress)

**Test tools under `tools/` hold their own Win32 calls.** `CLAUDE.md` puts all
`unsafe` in `verity-sys`; that rule is for the product. `tools/framegen` is a
standalone Direct3D test fixture, so its window and swap-chain code lives with
it, each `unsafe` block still carrying a `// SAFETY:` comment.

**framegen ships without `--gpu-load` and `--hitch-on-event` for now.** Nothing
in M1 uses them; they are added when M2 (rule D050) and M5 (planted causes) do.

**PresentMon pinned to 2.6.0 and probed** (elevated capture of framegen, dev
laptop). Flag names matched the spec's guesses. Two things the spec did not
say: redirected stdout is UTF-16 LE with a BOM, and capturing needs admin
rights. The 2.6.0 column list is now in `docs/03-telemetry.md`; the parser maps
columns by name and fails on a missing one. The binary is not committed
(`tools/presentmon/README.md` has the URL and SHA-256); its licence is.

**A hitch is reported at the start of the long frame.** In the probe each
planted 50 ms hitch appeared as a ~66.7 ms frame whose CPU start was 16.4 ms
(one frame) before framegen's logged time. Tests therefore check that the
planted time lies inside the long frame, with the roadmap's 20 ms as slack,
rather than comparing start times, which would fail below 50 FPS.

**Average FPS is frame count over the sum of frame times**, so warm-up and
capture gaps drop out without separate bookkeeping.

**Bottleneck classification (§6) is deferred to M2**, where rules D050–D052
test it and the refresh rate it needs is available.

**1% and 0.1% lows use frame time, not displayed time** (spec §6 said displayed
time when available). In the first end-to-end run framegen's window was hidden
behind other windows: 1,690 of 2,023 frames were never displayed and the rest
stayed up for up to 6.8 s, so a steady 60 FPS run reported a 0.3 FPS low. Frame
time was correct throughout (p99 17.6 ms). `percentile_source` is gone.

**The capture is stopped by a second PresentMon run** with
`--terminate_existing_session`, PresentMon's own way to end a session cleanly.
The same call at service start clears a `VerityPM` session orphaned by a crash,
so no raw ETW control code is needed yet.

**`record.run` blocks until the capture ends** and returns the summary; there is
no separate start/stop pair until Session Mode (M4) needs one. One capture at a
time: there is one `VerityPM` session.

**`process_start_filetime` is stored as 0 in M1.** Reading a creation time needs
a handle to the game, which `docs/09-safety.md` forbids in strict passive mode.
M4 gets it handle-free from kernel process events. Until then a session is
identified by pid for a capture the user started by hand.

**Frames are fetched one chunk per call** (`sessions.frames {id, seq}`), because a
whole long session does not fit the 1 MiB message limit. The CLI writes the CSV
itself, so the service never writes to a client-supplied path.

**The primary swap chain is the one with the most frames over the whole
capture**, not the last 5 s as the spec says. Marked `shortcut:` in
`capture.rs`.

**M1 samples three counters at 1 Hz**: total CPU, available memory, and the
game's GPU engine use (which gives the adapter). The rest of spec §2 and §3
(per-core and per-process CPU, throttling, disk, network, battery rate, RAM
modules, storage type) moves to M2, where the Doctor rules that read them are
built and tested.

Dependencies added in M1 and why: `rusqlite` (bundled SQLite) and `zstd`, both
named in `CLAUDE.md`; `sha2` to check PresentMon's hash before running it as
SYSTEM (`docs/09-safety.md` §6).

## 2026-11-14 — Scope: games and everyday use

**Verity covers everyday PC use, not only games** (decided by the project owner).
`docs/01-vision.md` gains pillar 6 with what is measured when no game runs. No
safety rule changes. Roadmap fit, so no milestone is derailed:
- right after M1: `verity record --desktop` (frame pacing of `dwm.exe`)
- M2: Doctor rules are written for any PC, plus rules for app hangs and boot time
- M4: Session Mode profiles can be triggered by any app the user picks
These are added to each milestone's acceptance criteria when that milestone starts.
