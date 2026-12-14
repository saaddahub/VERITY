# Verity user guide

Verity is a Windows performance tool for games and everyday use. It
**measures first, changes second, and proves every change**. Every change it
makes is recorded before it is made and can be undone.

This guide covers what Verity does, what it never does, and how to undo
everything.

## Installing

Run the Verity installer and accept the administrator prompt. The installer:

- puts Verity in `C:\Program Files\Verity`, a folder only administrators can
  change;
- registers the **Verity service**, which runs in the background and makes
  the changes that need administrator rights (start type: automatic, delayed);
- keeps its data in `C:\ProgramData\Verity` (history, the change journal,
  logs), readable by users and writable only by Windows and administrators.

Verity works offline. It never connects to the internet: no update checks,
no telemetry, no accounts.

Supported systems: Windows 10 22H2 and Windows 11.

## What Verity does

| Screen | What it does |
|---|---|
| **Home** | A check-up of this PC: what holds games back here, with the evidence. |
| **Games** | Finds installed games (Steam, Epic, GOG, Xbox, EA, Ubisoft, Battle.net, Riot, Rockstar, Amazon) and lets you add your own. |
| **Record** and **Sessions** | Records frame times while you play, through Intel's PresentMon, and shows each session: frame rate, 1% lows, hitches, and what the PC was doing when a stutter happened (the Frame Story). |
| **Changes** | Every change Verity can make, what it does, its downside and how to undo it, and every change it has made. |
| **Processes** | Your rules for background programs (priority, efficiency mode, CPU sets), applied only when you ask. |
| **Network** | Which programs use the network, and Windows' own QoS and firewall controls to hold them back while you play. |
| **Storage** | What fills the disks, with junk clean-up through Windows' own Disk Cleanup. Nothing is deleted without your confirmation. |
| **Security** | A malware scan through Microsoft Defender. Verity never weakens a security product. |
| **Lab** | Tests a change properly: it runs your game with and without the change several times in a random order and tells you whether the difference is real, too small to measure, or noise. |
| **Settings** | Game session options, programs Verity never touches, start with Windows, settings backup. |

### Session Mode

With Session Mode on, Verity notices when a game starts and applies the
session changes you allowed: a full-speed power plan, background programs
in efficiency mode, indexing paused, and others listed on the Changes screen.
When the game closes, every session change is undone. Session changes are
also undone if the service stops, the PC sleeps or shuts down, or Verity
crashes; the next start of the service finishes the job.

### The Lab and restarts

Some changes, such as hardware-accelerated GPU scheduling, take effect only
after a restart. The Lab tests them **across restarts**: three runs, then a
restart, about twelve times. Verity changes the setting and then asks you to
restart. **Verity never restarts your PC.** When the test ends or you stop
it, the setting is put back; that also takes effect after the next restart.

### Evidence, not scores

Verity does not give scores. When it cannot show an effect, it says "no
measurable effect". A change is kept only if you keep it.

## What Verity never does

**With games:**

- It never reads or writes a game's memory, never injects code, never hooks,
  and never draws an overlay inside a game.
- It never changes game files, settings or launch options, and never sends
  input.
- It installs no kernel driver.
- Games with anti-cheat run in strict passive mode: Verity does not open the
  game process at all and only observes. Verity is designed to stay out of
  anti-cheat's way by being passive, but no third-party tool can guarantee
  how an anti-cheat vendor will treat it.

**With Windows:**

- It never disables or weakens Microsoft Defender or any security product,
  security mitigations, memory integrity or UAC.
- It never disables Windows Update, never edits boot configuration, never
  changes the paging file, and never sets a program to realtime priority.
- It never changes battery power settings.
- It never removes Windows components or apps, and never deletes anything on
  its own.
- It never restarts the PC.
- It never connects to the internet. The one exception is the network test
  you start yourself, which pings your router.

**With your data:** everything stays on this PC. Verity stores process
names and paths, counters and frame timings. It never stores window titles,
command lines, file names you open, network addresses or anything you type.

Verity also refuses well-known "optimizer" tweaks that have no measured
benefit or cause harm, such as RAM cleaners, disabling the paging file or
registry "GPU priority" keys.

## How to undo everything

Every change is written to a journal **before** it is made, together with
the value it replaces. Undo puts that value back. If you or another program
changed the setting since, Verity leaves it alone and says so.

Any of these undoes every change Verity has made:

- **Changes screen:** *Undo everything*.
- **Tray icon:** right-click, *Undo all Verity changes*. Works without the
  main window.
- **Hotkey:** Ctrl+Alt+Shift+V undoes the current game session's changes.
- **Command line** (terminal as administrator):

  ```
  "C:\Program Files\Verity\verity.exe" journal revert-all
  ```

- **Uninstalling** Verity (below).

A few changes take effect only after a restart (the Changes screen marks
them). Undoing them also takes effect after the next restart.

Before its first lasting change, Verity asks Windows for a System Restore
point. If System Restore is off, it tells you and goes on only if you agree.

## Uninstalling

Use *Settings > Apps > Installed apps > Verity > Uninstall*. The uninstaller:

1. undoes every change Verity made, through the journal;
2. switches away from and deletes the "Verity game session" power plan if
   one is left;
3. removes the start-with-Windows entry and the Verity service;
4. deletes the program files.

Tick *Delete the application data* to remove `C:\ProgramData\Verity` as
well (history, journal and logs). Otherwise it is kept, so a reinstall still
knows what was changed.

If something cannot be undone (for example, the service fails to start),
the uninstaller says so and keeps the journal. Reinstall Verity and use
*Undo everything*.

## Troubleshooting

- **"Service not installed" or "Service stopped":** in a terminal as
  administrator, run `"C:\Program Files\Verity\verity.exe" setup install`.
- **Logs:** `C:\ProgramData\Verity\logs`. They contain process names and
  paths only.
- **A recording shows no frames:** the game must be in front, and some games
  in exclusive full screen present through a path PresentMon cannot see;
  try borderless window.

## Licences

Verity is licensed under the Apache License 2.0. It includes Intel's
PresentMon (MIT) and open-source libraries listed with their licences in
`THIRD-PARTY-NOTICES.txt` in the install folder.
