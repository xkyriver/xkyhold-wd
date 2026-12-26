# Starts the debug window with a user folder, settings and Google sign-ins of
# its own and no scheduled task, from the desktop session: the installed app
# is left alone. Everything is in C:\xkyvm\apart; delete it to start afresh.
$apart = 'C:\xkyvm\apart'
New-Item -ItemType Directory -Force "$apart\ana\Documents", "$apart\Roaming", "$apart\Local", C:\xkyvm\probe | Out-Null
if (-not (Test-Path "$apart\ana\Documents\notes.txt")) {
    1..5 | ForEach-Object { "Invented file $_" | Set-Content "$apart\ana\Documents\notes-$_.txt" }
    'Invented notes' | Set-Content "$apart\ana\Documents\notes.txt"
}
$env:USERPROFILE = "$apart\ana"
$env:APPDATA = "$apart\Roaming"
$env:LOCALAPPDATA = "$apart\Local"
$env:XKYHOLD_WD_SIGN_INS_APART = 'test'
$env:XKYHOLD_WD_NO_TASK = '1'
$env:XKYHOLD_WD_PROBE = 'C:\xkyvm\probe'
Start-Process -FilePath C:\xkyvm\wd\target\debug\xkyhold-wd.exe -WorkingDirectory C:\xkyvm -RedirectStandardError C:\xkyvm\window-stderr.txt
