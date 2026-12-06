; Quasar Windows NSIS Installer Hooks
; Automatically registers silent System Tray startup on login and cleans up on uninstall.

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Quasar" '"$INSTDIR\${MAINBINARYNAME}.exe" --minimized'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Quasar"
  nsExec::ExecToLog 'schtasks.exe /Delete /F /TN QuasarElevatedBoot'
!macroend
