# Run in Max's desktop session (by run.ps1's one-shot task): asks every
# window of Edge's Kibra profile to close, as Max clicking its X would,
# and writes the titles it closed to the file named by its argument.
param([string]$out)
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Windows {
    public delegate bool Each(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] public static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr window, StringBuilder text, int max);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
}
"@
$closed = [Collections.Generic.List[string]]::new()
[void][Windows]::EnumWindows({
    param($window, $data)
    $text = [Text.StringBuilder]::new(512)
    [void][Windows]::GetWindowText($window, $text, 512)
    $title = $text.ToString()
    if ($title -match ' - Kibra - Microsoft') {
        [void][Windows]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) # WM_CLOSE
        $closed.Add($title)
    }
    $true
}, [IntPtr]::Zero)
Set-Content -Path $out -Value ("closed " + $closed.Count + " Kibra windows: " + ($closed -join '; '))
