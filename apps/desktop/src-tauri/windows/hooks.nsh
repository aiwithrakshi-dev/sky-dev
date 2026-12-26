; What the installer for Windows does in addition to Tauri's own steps.

!macro NSIS_HOOK_PREUNINSTALL
  ; "Delete the application data" is ticked. The keys for the AI providers are not
  ; in the folders of the app, but in Windows' Credential Manager.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --forget-keys'
  ${EndIf}
!macroend
