; What the installer for Windows does in addition to Tauri's own steps.

!macro NSIS_HOOK_PREUNINSTALL
  ; "Delete the application data" is ticked. The keys for the AI providers are not
  ; in the folders of the app, but in Windows' Credential Manager.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ; Tauri asks this a moment later. But whoever cancels then wants to keep them.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --forget-keys'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; If the app was still running, the browser part of Windows that shows its pages
  ; lets go of its files a moment later.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\*.*"
    Sleep 3000
    RmDir /r "$LOCALAPPDATA\${BUNDLEID}"
  ${EndIf}
!macroend
