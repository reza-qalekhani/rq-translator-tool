function Show-TranslatorTab {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    if (!('Translator.RQWindow' -as [type])) {
        Add-Type -Name RQWindow -Namespace Translator -MemberDefinition @"
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool SetForegroundWindow(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool IsIconic(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool ShowWindowAsync(System.IntPtr hwnd, int command);
"@
    }
    $ui = [Windows.Automation.AutomationElement]
    $tabs = [Windows.Automation.PropertyCondition]::new(
        $ui::ControlTypeProperty, [Windows.Automation.ControlType]::TabItem)
    $windows = $ui::RootElement.FindAll([Windows.Automation.TreeScope]::Children,
        [Windows.Automation.Condition]::TrueCondition)
    foreach ($window in $windows) {
        try {
            if ($window.Current.ClassName -notin 'Chrome_WidgetWin_1','MozillaWindowClass') { continue }
            if ((Get-Process -Id $window.Current.ProcessId).ProcessName -notin 'chrome','msedge','brave','firefox','vivaldi') { continue }
            foreach ($tab in $window.FindAll([Windows.Automation.TreeScope]::Descendants, $tabs)) {
                if ($tab.Current.Name -notlike '*| RQ Translator*') { continue }
                $handle = [IntPtr]$window.Current.NativeWindowHandle
                if ([Translator.RQWindow]::IsIconic($handle)) {
                    [void][Translator.RQWindow]::ShowWindowAsync($handle, 9)
                }
                $tab.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
                if (![Translator.RQWindow]::SetForegroundWindow($handle)) { $tab.SetFocus() }
                return $true
            }
        } catch {
            Write-Verbose $_.Exception.Message
        }
    }
    return $false
}
