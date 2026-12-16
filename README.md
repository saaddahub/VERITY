<div align="center">

# Verity

**Evidence-based performance management for Windows. Verity measures first, changes second, and proves every change on the machine it runs on.**

[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4?logo=windows)](#system-requirements)
[![Rust](https://img.shields.io/badge/rust-stable-B7410E?logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Version](https://img.shields.io/badge/version-0.1.0-lightgrey)](#installation)

</div>

---

## Overview

Conventional "PC optimizer" and "game booster" products apply a fixed list of tweaks without
measuring the system they run on. They cannot show that a change helped, many of their changes
have no effect or a negative one, and they rarely provide a reliable way back.

Verity replaces that model with a closed loop: **measure → attribute → act → verify**.

1. **Measure.** Record how the machine actually performs, in games and in everyday use.
2. **Attribute.** Identify the specific causes of lost performance, with the data behind each finding.
3. **Act.** Apply only the relevant changes, journaled in advance and reversible.
4. **Verify.** Keep a change only if a controlled test shows a measurable benefit. Where no effect
   can be shown, Verity reports *no measurable effect*.

> [!IMPORTANT]
> **Verity is pre-release software (version 0.1.0).** Release verification and code signing are in
> progress. Until the first signed release, install Verity only on machines you own and are
> prepared to test on.

## Contents

- [Capabilities](#capabilities)
- [Design principles](#design-principles)
- [How it works](#how-it-works)
- [System requirements](#system-requirements)
- [Installation](#installation)
- [Usage](#usage)
- [Security and privacy](#security-and-privacy)
- [Development](#development)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)

## Capabilities

| Area | Description |
|---|---|
| **Frame capture** | Records every presented frame of a game or application: average frame rate, 1% and 0.1% lows, frame pacing and hitches, with the GPU the frames were actually rendered on. |
| **Doctor** | Diagnostic rules covering the graphics path, power configuration, background CPU load, storage, startup programs, Game Mode, and GPU- or CPU-bound sessions. Every finding states its evidence and, where the catalog allows, offers a reversible fix. |
| **Reversible actions** | A fixed catalog of system changes. Each change is written to a journal before it is made and can be undone individually, per session, or in full, including after a crash or power loss. |
| **Session Mode** | Detects game launches across Steam, Epic, GOG, Xbox, EA, Ubisoft, Battle.net, Riot, Rockstar and Amazon, as well as standalone installs. Applies the session changes the user has approved and reverts them when the game exits. |
| **Frame Story** | Correlates each stutter with concurrent system activity, such as driver work, disk and memory pressure, background CPU or GPU load, power events, antivirus scans and Windows Update, and reports the strength of each association. |
| **The Lab** | Randomized, repeated A/B experiments with seeded randomization and standard statistical tests. Each verdict is *improves*, *hurts*, *no measurable effect* or *inconclusive*. Settings that need a restart are tested across restarts; Verity never restarts the machine itself. |
| **Process rules** | Per-application CPU sets, priority, efficiency mode and memory priority, applied through the journal. |
| **Network control** | Per-application network visibility and prioritization, built only on Windows QoS policies and Windows Firewall. No network driver is installed. |
| **Storage** | Disk usage analysis and space recovery through Windows' own Disk Cleanup. Nothing is deleted without explicit confirmation. |
| **Security status** | Reports which antivirus protects the machine and runs Microsoft Defender scans outside game sessions. Verity never weakens a security product. |
| **Desktop application** | A Tauri application with a system tray, an "Undo all Verity changes" command, and a panic hotkey (Ctrl+Alt+Shift+V) that reverts every session change immediately. |

## Design principles

The following rules are binding. A violation is treated as a defect, not a trade-off. The complete
set is maintained in [`docs/09-safety.md`](docs/09-safety.md).

- **Evidence over folklore.** No optimization ships without a way to measure its effect on the target machine.
- **Reversible by construction.** The prior state is journaled before any change is made. Session changes are temporary by default and reverted automatically.
- **Throttle, never terminate.** Background work is managed with Windows' own scheduling controls. Verity does not end processes; during a session it pauses only services on a fixed allowlist and restores them afterwards.
- **No interference with games.** Verity never reads or writes another process's memory, injects code, installs hooks or kernel drivers, or modifies game files. It holds no handle to a game process, and it switches to a strict passive mode when anti-cheat software is detected.
- **No snake oil.** Memory cleaners, "debloat" scripts, mass service disabling and registry tweak packs are explicitly excluded, each with a documented reason.
- **Honest reporting.** No composite scores and no unsupported percentages.

## How it works

### In practice

1. **Check-up.** The Home screen runs the Doctor, which inspects the machine and lists what is holding performance back, with the measurements behind each finding.
2. **Play.** With Session Mode on, Verity detects the game, applies the session changes you approved, and records every frame. When the game closes, every session change is reverted.
3. **Review.** Each session shows frame rate, lows and hitches, the GPU in use, and a Frame Story that links each stutter to what the system was doing at that moment.
4. **Fix.** Findings with a catalog fix offer a one-click change. Each change is journaled first and appears on the Changes screen with its downside and how to undo it.
5. **Prove.** The Lab runs the game with and without a change in a randomized order and reports whether the difference is real. Changes the Lab rejects are no longer suggested.
6. **Undo.** Any change can be reverted individually, or everything at once from the app, the tray, the panic hotkey or `verity journal revert-all`. Uninstalling reverts everything as well.

### Architecture

```mermaid
flowchart LR
    subgraph user["User session"]
        UI["Desktop app (Tauri)"]
        CLI["verity CLI"]
    end
    subgraph svc["Verity service (LocalSystem)"]
        IPC["JSON-RPC server"]
        ENG["Capture, Doctor, Actions,<br/>Session Mode, Frame Story, Lab"]
        DB[("SQLite + journal")]
    end
    PM["PresentMon"]
    WIN["Windows performance counters,<br/>ETW, power, QoS, firewall"]

    UI -- "named pipe" --> IPC
    CLI -- "named pipe" --> IPC
    IPC --> ENG
    ENG --> PM
    ENG --> WIN
    ENG --> DB
```

- **Service.** A Windows service running as LocalSystem performs all privileged work. It accepts requests from user-level clients over a named pipe protected by an explicit DACL, treats every client as untrusted, and executes only actions from its compiled-in catalog with schema-validated parameters.
- **Clients.** The desktop application (Tauri 2, React, TypeScript) and the `verity` command-line client are unprivileged and communicate with the service exclusively through IPC.
- **Frame data.** Supplied by [PresentMon](https://github.com/GameTechDev/PresentMon), Intel's open-source frame-timing tool, run as a hash-verified child process. It consumes system-wide graphics events, so no handle to the measured process is opened.
- **Storage.** Sessions, findings, experiments and the change journal are stored in SQLite under `C:\ProgramData\Verity`, with frame data compressed in chunks.
- **Platform isolation.** All `unsafe` code and raw Win32 calls are confined to the `verity-sys` crate behind safe wrappers. All other crates reach the operating system through traits, so their logic is unit-tested against fakes.

Further detail: [`docs/02-architecture.md`](docs/02-architecture.md).

## System requirements

| Component | Requirement |
|---|---|
| Operating system | Windows 10 22H2 or Windows 11, x64 |
| Privileges | Administrator rights to install; day-to-day use runs as a standard user |
| Building from source | [Rust](https://rustup.rs/) stable (`x86_64-pc-windows-msvc`), [Visual Studio Build Tools 2022](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022) with *Desktop development with C++*, Node.js and npm, Git |

## Installation

### Installer

Run `Verity_0.1.0_x64-setup.exe` and accept the administrator prompt. The installer places Verity
in `C:\Program Files\Verity` and registers the Verity service. Uninstalling through Windows Settings
reverts every change Verity has made and removes the service.

Signed installers will be published on the
[Releases](https://github.com/saaddahub/VERITY/releases) page with the first release. Until then,
build the installer from source as described below.

### From source

```powershell
git clone https://github.com/saaddahub/VERITY.git
cd VERITY
cargo build --workspace
```

PresentMon is not committed to the repository. Download the pinned build into `tools\presentmon\`;
Verity refuses to launch any binary whose SHA-256 hash differs from the pinned value. See
[`tools/presentmon/README.md`](tools/presentmon/README.md).

```powershell
Invoke-WebRequest https://github.com/GameTechDev/PresentMon/releases/download/v2.6.0/PresentMon-2.6.0-x64.exe -OutFile tools\presentmon\PresentMon-2.6.0-x64.exe
```

Install and start the service from an **elevated** terminal:

```powershell
.\target\debug\verity.exe service install --start
```

Then run the desktop application:

```powershell
cd apps\verity-ui; npm install; npm run tauri dev
```

To build the release installer, run `tools\release.ps1`. It signs the binaries when
`VERITY_SIGN_THUMBPRINT` names a code-signing certificate.

## Usage

The desktop application is the primary interface. The [user guide](docs/user-guide.md) covers each
screen, Session Mode, the Lab, and how to undo every change.

The command-line client exposes the same service for scripting and diagnostics:

```text
verity system info [--json]
verity doctor [--session <id>] [--json]
verity record --pid <pid> | --exe <name> [--duration <seconds>]
verity sessions list | show <id> [--json] | export <id> --csv <path>
verity story show <session> [--json] | export <session> --html <path>
verity games scan | list | add <exe> | remove <id>
verity session status | start --exe <name> | stop | panic | on | off
verity profile show [--game <id>] | set [--game <id>] --file profile.json
verity actions list | plan <id> | apply <id> [--yes] | revert <journal-id>
verity journal list [--open] | revert-all
verity service install | start | stop | uninstall
```

`verity actions plan` prints the exact change an action would make and makes none.
`verity journal revert-all` reverts every change currently in effect.

## Security and privacy

- **Privilege boundary.** The service runs as LocalSystem and is treated as a security boundary. It never runs a command line, loads a library, or writes to a path supplied by a client. Registry paths, service names and power scheme GUIDs come only from constants or allowlists.
- **No telemetry.** Verity has no accounts and sends no data about the machine anywhere.
- **Network activity.** Verity makes no network connections, with two user-initiated exceptions: a router latency test (ICMP to the default gateway only), and an optional update check, off by default, that queries GitHub Releases. Downloaded updates are verified against a public key built into the application before they run.
- **Data and logs.** Data is stored locally in `C:\ProgramData\Verity`. Logs record process names and paths only, never file contents or window titles.

Please report suspected vulnerabilities privately to the maintainers rather than in a public issue.

## Development

### Quality gate

A change is complete only when build, tests, Clippy (`-D warnings`) and formatting all pass:

```powershell
.\tools\check.ps1
```

Integration tests that install the service, capture frames or apply real system changes require
administrator rights and are skipped by default. Run them from an elevated terminal:

```powershell
.\tools\check.ps1 -Admin
```

Further elevated acceptance scripts live in `tools\` (for example `m3-admin.ps1`).

### Test tooling

| Tool | Purpose |
|---|---|
| `framegen` | A synthetic Direct3D 11 workload at a fixed frame rate, with stutters planted at known times and logged as ground truth. |
| `stressors` | Controlled CPU, disk and memory load, plus an idle decoy process used as a false-positive control. |
| `probes` | Small programs that confirm actual Windows behavior on the test machine before production code relies on it. |

### Repository layout

```text
apps/
  verity-ui/          desktop application (Tauri 2, React, TypeScript)
  verity-cli/         command-line client
  verity-service/     Windows service host and IPC methods
crates/
  verity-core/        domain types, OS traits, frame metrics
  verity-sys/         all unsafe code and Win32 calls, behind safe wrappers
  verity-ipc/         JSON-RPC protocol, named-pipe server and client
  verity-telemetry/   PresentMon capture and parsing
  verity-store/       SQLite schema, sessions and journal storage
  verity-doctor/      diagnostic rules
  verity-actions/     action catalog, journal protocol, session runner
  verity-session/     game library, detection and profiles
  verity-story/       stutter attribution
  verity-lab/         experiment design and statistics
  verity-storage/     disk usage analysis and clean-up
tools/                test tooling, probes, acceptance and release scripts
docs/                 specification, decisions, status and user guide
```

## Documentation

| Document | Contents |
|---|---|
| [User guide](docs/user-guide.md) | Installation, screens, Session Mode, undoing changes, uninstallation |
| [Vision](docs/01-vision.md) | Product scope, differentiation and explicit non-goals |
| [Architecture](docs/02-architecture.md) | Processes, crates, IPC, storage schema, timekeeping |
| [Telemetry](docs/03-telemetry.md) | Frame pacing, system counters, kernel tracing |
| [Doctor](docs/04-doctor.md) | Diagnostic rules and report schema |
| [Actions](docs/05-actions.md) | Action catalog and the reversible Action framework |
| [Session Mode](docs/06-session-mode.md) | Game detection, profiles, automatic apply and revert |
| [Frame Story](docs/07-frame-story.md) | Stutter attribution |
| [The Lab](docs/08-lab.md) | Experiment design and statistics |
| [Safety](docs/09-safety.md) | Reversibility, anti-cheat rules, excluded tweaks, release checklist |
| [UI](docs/10-ui.md) | Screens, tray behavior, design direction |
| [Process rules](docs/12-process-rules.md) · [Network](docs/13-network.md) · [Storage](docs/14-storage.md) · [Malware scan](docs/15-malware-scan.md) | Specifications for process rules, network control, storage and malware scanning |

## Contributing

1. Read [`CLAUDE.md`](CLAUDE.md), the project's standing engineering rules, and [`docs/09-safety.md`](docs/09-safety.md).
2. Create a branch from `main` for each change and open a pull request.
3. Run `.\tools\check.ps1` before each commit, and `.\tools\check.ps1 -Admin` for changes to the service, capture or actions.
4. Where Windows behaves differently from the specification, add a probe in `tools\probes\`, align the code with observed behavior, update the specification, and record the decision in `docs/notes/decisions.md`.
5. State the reason for any new dependency in the commit message.

## License

Verity is licensed under the [Apache License 2.0](LICENSE).

Verity runs [PresentMon](https://github.com/GameTechDev/PresentMon) by Intel Corporation under the
MIT license, included at [`tools/presentmon/LICENSE.txt`](tools/presentmon/LICENSE.txt). Notices for
all bundled third-party components are in [`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt).
