# End to end checks of the release program in disposable profiles, driven through UI Automation.
# Cases run at the same time, each in its own process. Use -Case to run one.
param([string]$Case, [string]$Shots)
$ErrorActionPreference = 'Stop'
$cases = 'home', 'editors', 'save', 'recovery', 'forward', 'pdf', 'word', 'sheet'
if (!$Case) {
  $runs = foreach ($c in $cases) {
    $si = New-Object Diagnostics.ProcessStartInfo 'powershell.exe'
    $si.Arguments = "-NoProfile -ExecutionPolicy Bypass -File ""$PSCommandPath"" -Case $c" + $(if ($Shots) { " -Shots ""$Shots""" })
    $si.UseShellExecute = $false; $si.RedirectStandardOutput = $true; $si.RedirectStandardError = $true
    $p = [Diagnostics.Process]::Start($si)
    [pscustomobject]@{ Name = $c; P = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
  }
  $bad = 0
  foreach ($r in $runs) {
    if (!$r.P.WaitForExit(120000)) { $r.P.Kill() }
    if ($r.P.ExitCode -eq 0) { "PASS $($r.Name): $($r.Out.Result.Trim())" }
    else { $bad++; "FAIL $($r.Name): $($r.Out.Result) $($r.Err.Result)" }
  }
  exit $bad
}
. "$PSScriptRoot\tests\driver.ps1"
function Get-Data([string]$Path) { Join-Path $script:profileDir "WarraqNative\$Path" }
function Set-Settings([hashtable]$Values) {
  [void](New-Item -ItemType Directory -Force -Path (Get-Data ''))
  [IO.File]::WriteAllText((Get-Data 'settings.json'), ($Values | ConvertTo-Json))
}
function Get-Drafts { @(Get-ChildItem -LiteralPath (Get-Data 'Recovery') -File -ErrorAction SilentlyContinue | Where-Object Extension -notin '.lock') }
function Shot([string]$Name) { if ($Shots) { Save-Shot (Join-Path $Shots "$Name.png") } }
# Another test window can take the focus and close the menu between finding and choosing Save.
function Save-Document([string]$Name, [string]$Confirm) {
  for ($try = 0; $try -lt 4; $try++) {
    Invoke-Menu 'File' 'Save'
    if ($Confirm) { try { Invoke-Element $Confirm 1500 } catch { continue } }
    for ($i = 0; $i -lt 50; $i++) { if (Find-Element $Name) { return }; Start-Sleep -Milliseconds 40 }
  }
  throw "$Name was not saved"
}
function Close-Unsaved { Close-Warraq; Invoke-Element "Don't save"; Wait-Exit }
$editors = [ordered]@{ Qalam = 'New PDF editor file in Qalam'; Midad = 'New Documents file in Midad'; Daftar = 'New Spreadsheets file in Daftar'; Minbar = 'New Presentations file in Minbar' }
$dots = [char]0x2026
New-Sandbox
try {
  Set-Settings @{ version = 3; arabic = $false; autosave = 5 }
  switch ($Case) {
    home {
      Start-Warraq
      [void](Wait-For { Find-Element 'File' } 'the menu bar')
      if (($script:p.Modules | ForEach-Object ModuleName) -match 'webview|msedge|libcef|node\.dll') { throw 'Browser module loaded' }
      Invoke-Menu 'File' "Settings$dots"; Invoke-Element 'Dark'
      Shot 'settings-dark'
      Send-Key 27
      $script:p.Refresh()
      "window after $script:started ms, working set $([math]::Round($script:p.WorkingSet64 / 1MB)) MB"
      Close-Warraq; Wait-Exit
      if ((Get-Content -Raw (Get-Data 'settings.json')) -notmatch '(?i)dark') { throw 'Theme was not kept' }
    }
    editors {
      Start-Warraq
      foreach ($e in $editors.Keys) {
        Invoke-Element $editors[$e]
        Wait-Title "*$e*"
        Shot "new-$e"
        Invoke-Element 'Home'
        Wait-Title 'Warraq*'
      }
      "$($editors.Count) blank documents"
      Close-Warraq; Wait-Exit
    }
    save {
      $file = Join-Path $script:sandbox 'deck.pptx'
      Copy-Item -LiteralPath "$PSScriptRoot\tests\fixtures\deck.pptx" $file
      $before = (Get-FileHash $file).Hash
      Start-Warraq $file
      Wait-Title 'deck.pptx*'
      Invoke-Element 'Hide this slide in the show'
      if ((Get-FileHash $file).Hash -ne $before) { throw 'File changed before saving' }
      Save-Document 'deck.pptx'
      [void](Wait-For { (Get-FileHash $file).Hash -ne $before } 'the saved file')
      Close-Warraq; Wait-Exit
      'file kept until saved, then replaced'
    }
    recovery {
      Start-Warraq
      Invoke-Element $editors.Minbar
      Wait-Title '*Minbar*'
      Invoke-Element 'Hide this slide in the show'
      [void](Wait-For { Get-Drafts } 'a recovery copy' 15000)
      Start-Sleep -Milliseconds 500
      $script:p.Kill(); $script:p.WaitForExit()
      Start-Warraq
      Shot 'recovery'
      Invoke-Element 'Open all'
      Wait-Title '*Minbar*'
      Close-Warraq
      Invoke-Element 'Cancel'
      Wait-Title '*Minbar*'
      Close-Unsaved
      if (Get-Drafts) { throw 'Discarding left recovery files behind' }
      'forced exit, restore, cancel, discard'
    }
    forward {
      $file = Join-Path $script:sandbox 'deck.pptx'
      Copy-Item -LiteralPath "$PSScriptRoot\tests\fixtures\deck.pptx" $file
      Start-Warraq
      $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path -LiteralPath $script:exe).ProviderPath
      $si.UseShellExecute = $false; $si.EnvironmentVariables['LOCALAPPDATA'] = $script:profileDir; $si.Arguments = """$file"""
      $second = [Diagnostics.Process]::Start($si)
      if (!$second.WaitForExit(8000)) { $second.Kill(); throw 'Second copy kept running' }
      Wait-Title 'deck.pptx*'
      Close-Warraq; Wait-Exit
      'second launch opened its file in the first window'
    }
    pdf {
      $file = Join-Path $script:sandbox 'notes.pdf'
      Copy-Item -LiteralPath "$PSScriptRoot\..\assets\field-notes.pdf" $file
      $before = (Get-FileHash $file).Hash
      Start-Warraq $file
      Wait-Title 'notes.pdf*Qalam*'
      Invoke-Element 'Rotate page right'
      [void](Wait-For { !(Find-Element 'notes.pdf') } 'the edited state')
      Save-Document 'notes.pdf'
      [void](Wait-For { (Get-FileHash $file).Hash -ne $before } 'the saved file')
      Shot 'pdf'
      Close-Warraq; Wait-Exit
      if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file), 0, 5) -ne '%PDF-') { throw 'Not a PDF' }
      'page rotated and saved'
    }
    word {
      $sample = 'Warraq ' + [char]0x642 + [char]0x644 + [char]0x645
      $file = Join-Path $script:sandbox 'note.txt'
      [IO.File]::WriteAllText($file, $sample)
      Start-Warraq $file
      Wait-Title 'note.txt*Midad*'
      Send-Text ('Test ' + [char]0x648 + ' ')
      [void](Wait-For { !(Find-Element 'note.txt') } 'the edited state')
      if ([IO.File]::ReadAllText($file) -cne $sample) { throw 'File changed before saving' }
      Save-Document 'note.txt'
      $want = 'Test ' + [char]0x648 + ' ' + $sample
      [void](Wait-For { [IO.File]::ReadAllText($file) -ceq $want } 'the saved text')
      Shot 'word'
      Close-Warraq; Wait-Exit
      'typed Arabic and English, saved as UTF-8'
    }
    sheet {
      $file = Join-Path $script:sandbox 'book.csv'
      [IO.File]::WriteAllText($file, "1,2`n3,4`n")
      Start-Warraq $file
      Wait-Title 'book.csv*Daftar*'
      Send-Text '=B1*21'
      Send-Key 13
      [void](Wait-For { !(Find-Element 'book.csv') } 'the edited state')
      Save-Document 'book.csv' 'Save anyway'
      Shot 'sheet'
      $rows = [IO.File]::ReadAllLines($file)
      if ($rows[0] -ne '42,2' -or $rows[1] -ne '3,4') { throw "Wrong rows: $($rows -join ' / ')" }
      Close-Warraq; Wait-Exit
      'typed a formula, was warned, and saved its result as CSV'
    }
    default { throw "Unknown case $Case" }
  }
} finally { Remove-Sandbox }
