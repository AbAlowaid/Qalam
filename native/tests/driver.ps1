# Drives one isolated Warraq process through UI Automation, the way a screen reader would.
# Dot-source it. Nothing here touches other processes, the real profile, the pointer or the keyboard.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
if (-not ('WarraqDriver' -as [type])) {
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class WarraqDriver {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  struct R { public int l, t, r, b; }
  public static IntPtr Find(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      var s = new StringBuilder(99); GetClassNameW(h, s, 99);
      if (p == pid && IsWindowVisible(h) && s.ToString().StartsWith("WarraqWindow")) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static string Title(IntPtr h) { var s = new StringBuilder(512); GetWindowTextW(h, s, 512); return s.ToString(); }
  public static void Post(int pid, IntPtr h, uint m, int w, int l) {
    uint p; GetWindowThreadProcessId(h, out p);
    if (p != pid) throw new Exception("Wrong process");
    PostMessageW(h, m, (IntPtr)w, (IntPtr)l);
  }
  public static System.Drawing.Bitmap Shot(IntPtr h) {
    R r; GetWindowRect(h, out r);
    var b = new System.Drawing.Bitmap(r.r - r.l, r.b - r.t);
    using (var g = System.Drawing.Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
    return b;
  }
}
"@ -ReferencedAssemblies System.Drawing
}
[void][WarraqDriver]::SetProcessDPIAware()
$script:exe = if ($env:WARRAQ_EXE) { $env:WARRAQ_EXE } else { Join-Path $PSScriptRoot '..\target\release\warraq-native.exe' }
function Start-Warraq([string[]]$Files = @()) {
  $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path -LiteralPath $script:exe).ProviderPath
  $si.UseShellExecute = $false
  $si.EnvironmentVariables['LOCALAPPDATA'] = $script:profileDir
  $si.Arguments = ($Files | ForEach-Object { '"' + $_ + '"' }) -join ' '
  $watch = [Diagnostics.Stopwatch]::StartNew()
  $script:p = [Diagnostics.Process]::Start($si)
  $script:h = [IntPtr]::Zero
  while ($script:h -eq [IntPtr]::Zero) {
    if ($script:p.HasExited -or $watch.ElapsedMilliseconds -gt 15000) { throw 'No window' }
    $script:h = [WarraqDriver]::Find($script:p.Id)
    if ($script:h -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 2 }
  }
  $script:started = $watch.ElapsedMilliseconds
  $script:root = [Windows.Automation.AutomationElement]::FromHandle($script:h)
}
function Wait-For([scriptblock]$Test, [string]$What, [int]$Ms = 10000) {
  $w = [Diagnostics.Stopwatch]::StartNew()
  while ($w.ElapsedMilliseconds -lt $Ms) {
    if ($script:p.HasExited) { throw "Exited with $($script:p.ExitCode) while waiting for $What" }
    $r = & $Test
    if ($r) { return $r }
    Start-Sleep -Milliseconds 30
  }
  throw "Timed out waiting for $What. Title: $([WarraqDriver]::Title($script:h)). Visible: $($n = (Get-Names) -join ' | '; $n.Substring(0, [Math]::Min(500, $n.Length)))"
}
function Get-Elements {
  $script:root.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
}
function Get-Names { Get-Elements | ForEach-Object { $_.Current.Name } }
function Find-Element([string]$Name) {
  $c = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $Name)
  $script:root.FindFirst([Windows.Automation.TreeScope]::Descendants, $c)
}
function Wait-Title([string]$Pattern) {
  [void](Wait-For { [WarraqDriver]::Title($script:h) -like $Pattern } "title $Pattern")
}
function Invoke-Element([string]$Name, [int]$Ms = 10000) {
  # The tree is rebuilt with every frame, so an element can vanish between finding and using it.
  for ($try = 0; ; $try++) {
    $e = Wait-For { Find-Element $Name } "'$Name'" $Ms
    $x = $null
    try {
      if ($e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$x)) { $x.Invoke() }
      elseif ($e.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern, [ref]$x)) { $x.Select() }
      elseif ($e.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$x)) { $x.Toggle() }
      elseif ($e.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$x)) { $x.Expand() }
      else { throw "'$Name' cannot be activated" }
      break
    } catch [Windows.Automation.ElementNotAvailableException] { if ($try -ge 5) { throw } }
  }
  Start-Sleep -Milliseconds 60
}
# Menus close when another window takes the focus, so open the menu again if its item is gone.
function Invoke-Menu([string]$Menu, [string]$Name) {
  for ($try = 0; $try -lt 6; $try++) {
    Invoke-Element $Menu
    for ($i = 0; $i -lt 20; $i++) {
      if (Find-Element $Name) { try { Invoke-Element $Name 300; return } catch { break } }
      Start-Sleep -Milliseconds 30
    }
  }
  throw "No '$Name' in '$Menu'"
}
function Set-Focus([string]$Name) { (Wait-For { Find-Element $Name } "'$Name'").SetFocus(); Start-Sleep -Milliseconds 80 }
function Send-Text([string]$Text) {
  foreach ($c in $Text.ToCharArray()) { [WarraqDriver]::Post($script:p.Id, $script:h, 0x102, [int]$c, 1) }
}
function Send-Key([int]$Vk) { [WarraqDriver]::Post($script:p.Id, $script:h, 0x100, $Vk, 1); [WarraqDriver]::Post($script:p.Id, $script:h, 0x101, $Vk, 1) }
function Save-Shot([string]$Path) { $b = [WarraqDriver]::Shot($script:h); $b.Save($Path); $b.Dispose() }
function Close-Warraq { [WarraqDriver]::Post($script:p.Id, $script:h, 16, 0, 0) }
function Wait-Exit([int]$Ms = 5000) {
  if (!$script:p.WaitForExit($Ms)) { throw 'Close failed' }
  if ($script:p.ExitCode -ne 0) { throw "Exit code $($script:p.ExitCode)" }
}
function New-Sandbox {
  $script:sandbox = Join-Path ([IO.Path]::GetTempPath()) ('warraq-test-' + [guid]::NewGuid())
  $script:profileDir = Join-Path $script:sandbox 'profile'
  [void](New-Item -ItemType Directory -Path $script:profileDir)
}
function Remove-Sandbox {
  if ($script:p -and !$script:p.HasExited) { $script:p.Kill(); $script:p.WaitForExit() }
  if ($script:sandbox -and (Split-Path $script:sandbox -Leaf) -like 'warraq-test-*') { Remove-Item -LiteralPath $script:sandbox -Recurse -Force }
}
