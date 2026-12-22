# Crash, reopen the recovery prompt and exercise both close decisions.
# All messages target only the process launched in the temporary profile.
$ErrorActionPreference = 'Stop'
if (-not ('WarraqRecoveryTest' -as [type])) {
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class WarraqRecoveryTest {
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr prev,string cls,string text);
    [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr parent,int id);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder b,int length);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern bool PostMessage(IntPtr h,uint msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h,uint msg,IntPtr w,StringBuilder b,uint flags,uint ms,out IntPtr result);
    static bool Owned(int pid,IntPtr h){
        int owner;
        return h!=IntPtr.Zero && GetWindowThreadProcessId(h,out owner)!=0 && owner==pid;
    }
    public static IntPtr Find(int pid,string cls,string title){
        IntPtr h=IntPtr.Zero;
        while ((h=FindWindowEx(IntPtr.Zero,h,cls,null))!=IntPtr.Zero){
            if(!Owned(pid,h))continue;
            var b=new StringBuilder(512);
            GetWindowText(h,b,b.Capacity);
            if(b.ToString().Contains(title))return h;
        }
        return IntPtr.Zero;
    }
    public static void Post(int pid,IntPtr h,uint msg,int w){
        if(!Owned(pid,h)||!PostMessage(h,msg,(IntPtr)w,IntPtr.Zero))throw new Exception("Wrong process or message failed");
    }
    public static void Click(int pid,IntPtr dialog,int id){
        if(!Owned(pid,dialog))throw new Exception("Missing dialog");
        Post(pid,GetDlgItem(dialog,id),0xF5,0); // BM_CLICK
    }
    public static string Text(int pid,IntPtr main,string insert){
        IntPtr edit=FindWindowEx(main,IntPtr.Zero,"RICHEDIT50W",null);
        if(!Owned(pid,edit))throw new Exception("Missing editor");
        IntPtr result;
        var b=new StringBuilder(1024);
        if(insert.Length>0){
            // EM_SETSEL and EM_REPLACESEL leave the original file untouched.
            if(SendMessageTimeout(edit,177,IntPtr.Zero,null,2,3000,out result)==IntPtr.Zero ||
               SendMessageTimeout(edit,194,(IntPtr)1,new StringBuilder(insert),2,3000,out result)==IntPtr.Zero)
                throw new Exception("Edit timed out");
        }
        if(SendMessageTimeout(edit,13,(IntPtr)b.Capacity,b,2,3000,out result)==IntPtr.Zero)throw new Exception("Read timed out");
        return b.ToString();
    }
}
"@
}
function Wait-WarraqWindow([string]$className,[string]$title,[switch]$Absent){
    for($i=0;$i -lt 150;$i++){
        if($p.HasExited){throw "Unexpected exit $($p.ExitCode)"}
        $h=[WarraqRecoveryTest]::Find($p.Id,$className,$title)
        if(($h -eq [IntPtr]::Zero) -eq $Absent.IsPresent){return $h}
        Start-Sleep -Milliseconds 40
    }
    throw "Timed out on window $className $title (absent=$Absent)"
}
$temp=(Resolve-Path -LiteralPath $env:TEMP).ProviderPath
$profileId=[guid]::NewGuid().ToString()
$root=New-Item -ItemType Directory -Path (Join-Path $temp $profileId)
$exe=Join-Path $root.FullName 'warraq-native.exe'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'target\release\warraq-native.exe') -Destination $exe
$oldProfile=$env:LOCALAPPDATA
$p=$null
try {
    $env:LOCALAPPDATA=$root.FullName
    $file=Join-Path $root.FullName 'sample.txt'
    $original='Warraq '+[char]0x642+[char]0x644+[char]0x645
    $edited='unsaved '+$original
    [IO.File]::WriteAllText($file,$original)
    $p=Start-Process -FilePath $exe -ArgumentList "--en ""$file""" -WindowStyle Hidden -PassThru
    $main=Wait-WarraqWindow 'WarraqNative' 'sample.txt'
    if([WarraqRecoveryTest]::Text($p.Id,$main,'unsaved ') -cne $edited){throw 'Edit failed'}
    [WarraqRecoveryTest]::Post($p.Id,$main,275,2)
    $drafts=Join-Path $root.FullName 'WarraqNative\Recovery'
    for($i=0;$i -lt 100;$i++){
        $draft=Get-ChildItem -LiteralPath $drafts -Filter '*.txt' -ErrorAction SilentlyContinue | Select-Object -First 1
        if($draft){break}
        Start-Sleep -Milliseconds 50
    }
    if(!$draft -or [IO.File]::ReadAllText($draft.FullName) -cne $edited){throw 'Checkpoint failed'}
    $p.Kill()
    $p.WaitForExit()
    $p=Start-Process -FilePath $exe -ArgumentList '--en' -WindowStyle Hidden -PassThru
    $recovery=Wait-WarraqWindow '#32770' 'Recovery'
    [WarraqRecoveryTest]::Click($p.Id,$recovery,6)
    $main=Wait-WarraqWindow 'WarraqNative' '* Untitled'
    if([WarraqRecoveryTest]::Find($p.Id,'WarraqNative','Midad') -ne $main){throw 'Incorrect recovery title'}
    if([WarraqRecoveryTest]::Text($p.Id,$main,'') -cne $edited){throw 'Wrong recovered text'}
    [WarraqRecoveryTest]::Post($p.Id,$main,16,0)
    $close=Wait-WarraqWindow '#32770' 'Untitled'
    [WarraqRecoveryTest]::Click($p.Id,$close,2)
    [void](Wait-WarraqWindow '#32770' 'Untitled' -Absent)
    if([WarraqRecoveryTest]::Text($p.Id,$main,'') -cne $edited -or [IO.File]::ReadAllText($draft.FullName) -cne $edited){throw 'Cancel lost edits'}
    [WarraqRecoveryTest]::Post($p.Id,$main,16,0)
    $close=Wait-WarraqWindow '#32770' 'Untitled'
    [WarraqRecoveryTest]::Click($p.Id,$close,7)
    if(!$p.WaitForExit(5000) -or $p.ExitCode -ne 0){throw 'Discard failed'}
    if(Get-ChildItem -LiteralPath $drafts -File){throw 'Discard left recovery files behind'}
    if([IO.File]::ReadAllText($file) -cne $original){throw 'Original changed'}
    Write-Output 'PASS forced termination, Recovery Yes, dirty untitled Midad, bilingual text, Cancel, Discard and draft cleanup'
} finally {
    $env:LOCALAPPDATA=$oldProfile
    if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
    $actual=(Resolve-Path -LiteralPath $root.FullName).ProviderPath
    if($actual -eq (Join-Path $temp $profileId) -and !((Get-Item -LiteralPath $actual).Attributes -band [IO.FileAttributes]::ReparsePoint)){
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
