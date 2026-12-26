# Задача «раз в час» для текущего пользователя. schtasks не умеет разрешить работу от батареи,
# поэтому задача регистрируется здесь. Имя и программа приходят через переменные среды.
$ErrorActionPreference = 'Stop'
$action = New-ScheduledTaskAction -Execute ('"{0}"' -f $env:GOSTKIT_PROGRAM)
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Hours 1)
# StartWhenAvailable: пропущенный из-за выключенного компьютера запуск выполняется потом.
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
$task = New-ScheduledTask -Action $action -Trigger $trigger -Settings $settings
Register-ScheduledTask -TaskName $env:GOSTKIT_TASK -InputObject $task -Force | Out-Null
