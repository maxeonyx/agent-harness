# Over SSH: runs close-kibra.ps1 once in Max's desktop session, where
# Edge's windows are (an SSH session sees none), and prints what it did.
$dir = Join-Path $env:LOCALAPPDATA 'harness-edge'
$out = Join-Path $dir 'close-kibra.out'
Remove-Item $out -ErrorAction SilentlyContinue
$action = New-ScheduledTaskAction -Execute "$env:windir\System32\conhost.exe" `
    -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dir\close-kibra.ps1`" `"$out`""
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName 'HarnessDemoCloseKibra' -Action $action -Principal $principal -Force | Out-Null
Start-ScheduledTask -TaskName 'HarnessDemoCloseKibra'
for ($i = 0; $i -lt 100 -and -not (Test-Path $out); $i++) { Start-Sleep -Milliseconds 200 }
Unregister-ScheduledTask -TaskName 'HarnessDemoCloseKibra' -Confirm:$false
if (Test-Path $out) { Get-Content $out } else { 'the window closer did not run within 20s' }
