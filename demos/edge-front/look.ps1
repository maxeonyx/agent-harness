# Run in Max's desktop session (by session.ps1's one-shot task): writes the
# foreground window's title and how long Max has been idle, in seconds, to
# the file named by its argument.
param([string]$out)
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Desk {
    [StructLayout(LayoutKind.Sequential)] public struct Input { public uint size; public uint time; }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr window, StringBuilder text, int max);
    [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref Input input);
}
"@
$text = [Text.StringBuilder]::new(512)
[void][Desk]::GetWindowText([Desk]::GetForegroundWindow(), $text, 512)
$input = New-Object Desk+Input
$input.size = 8
[void][Desk]::GetLastInputInfo([ref]$input)
$idle = [int](([Environment]::TickCount - $input.time) / 1000)
Set-Content -Path $out -Value (@{ foreground = $text.ToString(); idle = $idle } | ConvertTo-Json -Compress)
