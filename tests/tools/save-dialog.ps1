param([int]$AppId,[string]$Target)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root=[Windows.Automation.AutomationElement]::FromHandle((Get-Process -Id $AppId).MainWindowHandle)
function Find-ControlById($Parent,$Id) {
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,[string]$Id)
    $Parent.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
}
for ($attempt=0;$attempt -lt 40;$attempt++){
    $dialog=$root.FindAll([Windows.Automation.TreeScope]::Children,[Windows.Automation.Condition]::TrueCondition) | Where-Object {$_.Current.ClassName -in @('#32770','Zed::Window')} | Select-Object -First 1
    if ($dialog) {
        $field=Find-ControlById $dialog 1001
        if($field){break}
    }
    Start-Sleep -Milliseconds 150
}
if(-not $field){throw 'Save dialog not found'}
if(Test-Path -LiteralPath $Target){throw 'Test requires a new file'}
$field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Target)
(Find-ControlById $dialog 1).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
