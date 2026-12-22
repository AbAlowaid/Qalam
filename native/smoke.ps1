$ErrorActionPreference='Stop'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WarraqTest {
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int msg,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,System.Text.StringBuilder s,int size);
 public static IntPtr Find(int id){
  IntPtr h=IntPtr.Zero;
  while((h=FindWindowEx(IntPtr.Zero,h,"WarraqNative",null))!=IntPtr.Zero){
   int pid;GetWindowThreadProcessId(h,out pid);if(pid==id)return h;
  }
  return h;
 }
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int msg,IntPtr w,IntPtr l);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr prev,string cls,string text);
 [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr Insert(IntPtr h,int msg,IntPtr w,string s);
}
"@
function Wait-Title($pattern){
 for($i=0;$i -lt 100;$i++){
  $p.Refresh()
  if($p.HasExited){throw "Exit $($p.ExitCode)"}
  $script:h=[WarraqTest]::Find($p.Id)
  $title=New-Object Text.StringBuilder 512
  [void][WarraqTest]::GetWindowText($script:h,$title,512)
  if($title.ToString() -like $pattern){return}
  Start-Sleep -Milliseconds 50
 }
 throw "Expected $pattern, found $title"
}
function Invoke-CommandId([int]$id){
 [void][WarraqTest]::SendMessage($script:h,273,[IntPtr]$id,[IntPtr]::Zero)
 Start-Sleep -Milliseconds 120
}
$exe=Join-Path $PSScriptRoot 'target\release\warraq-native.exe'
$dir=New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid()))
$file=Join-Path $dir.FullName 'note.txt'
$env:LOCALAPPDATA=$dir.FullName
$sample='Warraq '+[char]0x642+[char]0x644+[char]0x645
[IO.File]::WriteAllText($file,$sample)
$pdf=(Resolve-Path "$PSScriptRoot\..\assets\field-notes.pdf").Path
foreach($path in @($file,$pdf)){
 $watch=[Diagnostics.Stopwatch]::StartNew()
 $p=Start-Process -FilePath $exe -ArgumentList "--en ""$path""" -WindowStyle Hidden -PassThru
 try{
 if($path -eq $file){
 Wait-Title 'note.txt*Midad*'
 Write-Output "Launch to title observed $($watch.ElapsedMilliseconds) ms. Working set $($p.WorkingSet64) bytes."
 $edit=[WarraqTest]::FindWindowEx($script:h,[IntPtr]::Zero,'RICHEDIT50W',$null)
 if(!$edit.ToInt64()){throw 'Missing text control'}
 [void][WarraqTest]::SendMessage($edit,177,[IntPtr]0,[IntPtr]0)
 [void][WarraqTest]::Insert($edit,194,[IntPtr]1,'Test ')
 Start-Sleep -Milliseconds 400
 Invoke-CommandId 4
 if([IO.File]::ReadAllText($file) -ne "Test $sample"){throw "Round trip failed $([IO.File]::ReadAllText($file))"}
 Invoke-CommandId 2
 Wait-Title '*Daftar*'
 Invoke-CommandId 10
 Wait-Title 'note.txt*'
 Invoke-CommandId 12
 Wait-Title ('*'+[char]0x645+[char]0x62f+[char]0x627+[char]0x62f+'*')
 }else{Wait-Title '*Qalam*'}
 Invoke-CommandId 9
 if(!$p.WaitForExit(3000)){throw 'Close failed'}
 }finally{if(!$p.HasExited){$p.Kill()}}
}
$p=Start-Process -FilePath $exe -ArgumentList "--en ""$file""" -WindowStyle Hidden -PassThru
try{
 Wait-Title 'note.txt*Midad*'
 if($p.Modules.ModuleName -match 'webview|msedge'){throw 'Unexpected browser module'}
 $edit=[WarraqTest]::FindWindowEx($script:h,[IntPtr]::Zero,'RICHEDIT50W',$null)
 [void][WarraqTest]::SendMessage($edit,177,[IntPtr]0,[IntPtr]0)
 [void][WarraqTest]::Insert($edit,194,[IntPtr]1,'Recover ')
 [void][WarraqTest]::PostMessage($script:h,275,[IntPtr]2,[IntPtr]0)
 $drafts=Join-Path $dir.FullName 'WarraqNative/Recovery'
 for($i=0;$i -lt 50;$i++){
  Start-Sleep -Milliseconds 50
  $copy=Get-ChildItem $drafts -Filter '*.txt' -ErrorAction SilentlyContinue | Select-Object -First 1
  if($copy){break}
 }
}finally{if(!$p.HasExited){$p.Kill();$p.WaitForExit()}}
if(!$copy -or [IO.File]::ReadAllText($copy.FullName) -ne "Recover Test $sample"){throw 'Missing recovery copy'}
if([IO.File]::ReadAllText($file) -ne "Test $sample"){throw 'Original changed'}
Write-Output 'PASS text, UTF-8 save, grid, tabs, Arabic switch, PDF, close and forced exit backup'
