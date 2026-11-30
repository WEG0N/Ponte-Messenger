;; Ganchos do instalador (NSIS). O próprio app registra, ao abrir, o nome e o ícone dos avisos e o ativador COM
;; que abre o app fechado por um aviso antigo (notify.rs). Ao desinstalar, esses registros saem junto.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\CLSID\{F119F91D-974E-47C3-96C2-F15551CCBEF0}"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\PonteMessenger.App"
!macroend
