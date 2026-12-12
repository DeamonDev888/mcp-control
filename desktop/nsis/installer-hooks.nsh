; Points d'ancrage du wizard NSIS (Tauri v2) — référencés par
; tauri.conf.json > bundle > windows > nsis > installerHooks.
;
; Épinglage barre des tâches (Win10/11) : le verbe shell « taskbarpin » copie
; le raccourci du menu Démarrer dans User Pinned\TaskBar — l'épingle apparaît
; immédiatement, sans redémarrage d'Explorer. Le désinstallateur désépingle
; AVANT de supprimer les fichiers : le verbe a besoin que le .lnk source
; existe encore. ExecShell n'est jamais fatale : un verbe refusé par une
; stratégie de parquet ne bloque pas l'installation.

; Auto-mise à jour lancée par MCP Control : l'app pose MCC_UPDATE_WAIT_PID (pid de
; l'ancienne instance) et lance l'installateur en mode passif (/P, fenêtre de
; progression sans question). La variable, plutôt que IfSilent, couvre /P comme /S
; et ne déclenche rien lors d'une installation manuelle.
!macro NSIS_HOOK_PREINSTALL
  ; MC-C03 : laisser le temps au processus parent qui vient d'appeler exit(0)
  ; de libérer son handle binaire.
  Push $R9
  ReadEnvStr $R9 "MCC_UPDATE_WAIT_PID"
  StrCmp $R9 "" +2 0
    Sleep 600
  Pop $R9
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Épingler le raccourci du menu Démarrer à la barre des tâches.
  ExecShell "taskbarpin" "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
  ; Auto-mise à jour (MCC_UPDATE_WAIT_PID posé par MCP Control) : relancer
  ; automatiquement l'application sitôt l'installation terminée.
  Push $R9
  ReadEnvStr $R9 "MCC_UPDATE_WAIT_PID"
  StrCmp $R9 "" +2 0
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $R9
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Désépingler avant la suppression du raccourci.
  ExecShell "taskbarunpin" "$SMPROGRAMS\$AppStartMenuFolder\${PRODUCTNAME}.lnk"
!macroend
