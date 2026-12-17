; DockUI se llamaba Dockly. Si el Dockly antiguo sigue instalado, se desinstala
; antes de instalar DockUI para no tener las dos. Tus ajustes, chats y datos se
; conservan: van con el identificador de la app, que no cambia, y el
; desinstalador solo los borra si se le pide con /DELETEAPPDATA.
!macro NSIS_HOOK_PREINSTALL
  IfFileExists "$LOCALAPPDATA\Dockly\uninstall.exe" 0 dockui_no_old_dockly
    ExecWait '"$LOCALAPPDATA\Dockly\uninstall.exe" /S _?=$LOCALAPPDATA\Dockly'
    Delete "$LOCALAPPDATA\Dockly\uninstall.exe"
    RMDir /r "$LOCALAPPDATA\Dockly"
  dockui_no_old_dockly:
!macroend
