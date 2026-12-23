!macro KABTAK_CLOSE
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  Sleep 1500
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM kabtak-backend.exe'
  Pop $0
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro KABTAK_CLOSE
  RMDir /r "$INSTDIR\kabtak-backend"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro KABTAK_CLOSE
!macroend
