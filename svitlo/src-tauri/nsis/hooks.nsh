; Прибирає з реєстру все, що застосунок записав під час роботи.
; Макроси викликає шаблон інсталятора Tauri (NSIS).

!macro NSIS_HOOK_POSTUNINSTALL
  ; ім'я та значок у заголовку сповіщень Windows
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\ua.svitlo.tracker"
  ; автозапуск разом з Windows
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "svitlo"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Svitlo"
!macroend
