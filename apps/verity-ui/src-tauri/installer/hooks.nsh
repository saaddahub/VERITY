; Verity's installer hooks (docs/11-roadmap.md, M9). The work is done by
; `verity setup`, so installing and removing are the same tested code the
; CLI runs; this file only calls it.

!macro NSIS_HOOK_PREINSTALL
  ; Stop a running Verity service so its files can be replaced. By name, not
  ; through verity.exe: a developer install has the service but no verity.exe.
  ; `net stop` waits until it has stopped; it fails harmlessly when there is none.
  nsExec::ExecToLog '"$SYSDIR\net.exe" stop Verity'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Registers the service from $INSTDIR (admin-write only) and starts it.
  nsExec::ExecToLog '"$INSTDIR\verity.exe" setup install'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_ICONEXCLAMATION|MB_OK "Verity is installed, but its service did not start. Open a terminal as administrator and run:$\r$\n$\r$\n$\"$INSTDIR\verity.exe$\" setup install$\r$\n$\r$\nLogs are in %ProgramData%\Verity\logs."
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; An upgrade runs the old uninstaller with /UPDATE: only stop the service
  ; so its files can be replaced; the user's changes stay, and the new
  ; installer registers the service again.
  ; A real uninstall undoes every change Verity made, deletes its power plan
  ; if one is left, removes the start-with-Windows entry and the service.
  ; The checkbox on the uninstall page also deletes history, journal and logs.
  ${If} $UpdateMode = 1
    nsExec::ExecToLog '"$INSTDIR\verity.exe" service stop'
  ${ElseIf} $DeleteAppDataCheckboxState = 1
    nsExec::ExecToLog '"$INSTDIR\verity.exe" setup remove --purge'
  ${Else}
    nsExec::ExecToLog '"$INSTDIR\verity.exe" setup remove'
  ${EndIf}
  Pop $0
  ${If} $0 != 0
  ${AndIf} $UpdateMode <> 1
    MessageBox MB_ICONEXCLAMATION|MB_OK "Verity could not undo every change. Its journal is kept in %ProgramData%\Verity; reinstall Verity and use Undo everything on the Changes screen."
  ${EndIf}
!macroend
