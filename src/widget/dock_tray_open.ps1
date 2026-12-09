$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NativeTray {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern bool SetProp(IntPtr hwnd, string name, IntPtr value);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr RemoveProp(IntPtr hwnd, string name);
}
'@

$flyout = 'TopLevelWindowForOverflowXamlIsland'
if ([NativeTray]::IsWindowVisible([NativeTray]::FindWindow($flyout, $null))) {
    '{"opened":true}'
    return
}
$taskbar = [NativeTray]::FindWindow('Shell_TrayWnd', $null)
if ($taskbar -eq [IntPtr]::Zero) { throw 'Taskbar Explorer tidak ditemukan.' }

$wasHidden = -not [NativeTray]::IsWindowVisible($taskbar)
$opened = $false
try {
    if ($wasHidden) {
        [void][NativeTray]::SetProp($taskbar, 'FeatherpaperOpeningTray',
            [IntPtr][DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
        [void][NativeTray]::ShowWindow($taskbar, 4)
    }
    $root = [Windows.Automation.AutomationElement]::FromHandle($taskbar)
    $matchIcon = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::AutomationIdProperty, 'SystemTrayIcon')
    $scope = [Windows.Automation.TreeScope]::Descendants
    $glyph = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty, [string][char]0xe971)
    foreach ($item in $root.FindAll($scope, $matchIcon)) {
        if ($item.Current.Name -notmatch '^(Show hidden icons|Tampilkan ikon tersembunyi)$' -and
            $null -eq $item.FindFirst($scope, $glyph)) { continue }
        $pattern = $null
        if (!$item.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) { continue }
        $pattern.Invoke()
        for ($i = 0; $i -lt 15; $i++) {
            if ([NativeTray]::IsWindowVisible([NativeTray]::FindWindow($flyout, $null))) {
                $opened = $true
                break
            }
            Start-Sleep -Milliseconds 80
        }
        break
    }
    if (!$opened) { throw 'Windows tidak membuka panel tray. Periksa apakah ikon panah tray diaktifkan.' }
    '{"opened":true}'
} finally {
    if ($wasHidden) {
        if (!$opened) { [void][NativeTray]::ShowWindow($taskbar, 0) }
        [void][NativeTray]::RemoveProp($taskbar, 'FeatherpaperOpeningTray')
    }
}
