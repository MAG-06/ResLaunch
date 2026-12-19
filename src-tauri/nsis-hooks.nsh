; Hooks del instalador NSIS de ResLaunch.
;
; Cuando activas "Iniciar con Windows", ResLaunch escribe un valor llamado
; "ResLaunch" en HKCU\Software\Microsoft\Windows\CurrentVersion\Run con la ruta
; de su .exe y --minimized. Ese valor lo pone y lo quita la propia app, no el
; instalador.
;
; Al DESINSTALAR de verdad borramos ese valor, para no dejarlo apuntando a un
; .exe que ya no existe. Pero NO lo borramos cuando el desinstalador corre como
; parte de una ACTUALIZACIÓN (instalar una versión encima de otra): en ese caso
; la app se queda instalada y queremos conservar tu preferencia de inicio con
; Windows. Windows pone $UpdateMode en 1 solo cuando el desinstalador lo lanza
; el instalador durante una actualización.
;
; Además, solo borramos el valor si apunta EXACTAMENTE al .exe de esta
; instalación ($INSTDIR\reslaunch.exe). Así, si tienes otra copia de ResLaunch
; en otra carpeta (por ejemplo una versión portable) que puso su propio valor,
; no la tocamos.

!include LogicLib.nsh

!macro NSIS_HOOK_PREUNINSTALL
  ; Guardamos $0 para no pisar lo que el desinstalador de Tauri tenga ahí.
  Push $0
  ${If} $UpdateMode <> 1
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ResLaunch"
    ${If} $0 == '"$INSTDIR\reslaunch.exe" --minimized'
      DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "ResLaunch"
    ${EndIf}
  ${EndIf}
  Pop $0
!macroend
