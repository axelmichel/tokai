; Added to Tauri's Windows installer (`bundle.windows.nsis.installerHooks` in
; tauri.conf.json); runs just before its own "is the app running" check.
;
; An update started from inside Tokai (/UPDATE) runs while something can still
; have tokai.exe open for a moment: the Tokai that started it and is on its way
; out, or Windows and antivirus services looking at the file. Tauri's check
; asks once, tries to close whatever it finds and aborts with "Failed to kill
; Tokai" when it cannot (#164; tauri-apps/tauri#16277, #16809). So wait for the
; file to be free first, about 15 seconds at most, then let that check decide.
; An installer the user opened by hand does not wait: it asks right away.

!define /ifndef ERROR_MORE_DATA 234
!define TOKAI_WAIT_STEP_MS 250
!define TOKAI_WAIT_STEPS 60

!macro NSIS_HOOK_PREINSTALL
  ${If} $UpdateMode = 1
    StrCpy $4 0
    ${Do}
      ; A new session each time, so the answer is always about now.
      !insertmacro RestartManager_StartSession $5
      ${If} $5 == ""
        ${ExitDo}
      ${EndIf}
      !insertmacro RestartManager_RegisterFile $5 "$INSTDIR\${MAINBINARYNAME}.exe"
      ${If} $0 = 0
        ; ERROR_MORE_DATA: something has the file open.
        System::Call 'RSTRTMGR::RmGetList(p $5, *i .r1, *i .r2, p 0, *i .r3) i .r0'
      ${EndIf}
      !insertmacro RestartManager_EndSession $5
      ${If} $0 <> ${ERROR_MORE_DATA}
      ${OrIf} $4 >= ${TOKAI_WAIT_STEPS}
        ${ExitDo}
      ${EndIf}
      ${If} $4 = 0
        DetailPrint "Waiting for ${PRODUCTNAME} to close..."
      ${EndIf}
      Sleep ${TOKAI_WAIT_STEP_MS}
      IntOp $4 $4 + 1
    ${Loop}
  ${EndIf}
!macroend
