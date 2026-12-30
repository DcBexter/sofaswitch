# Probiert das Setup aus: installieren, starten, Fenster schließen und wieder öffnen, beenden, darüber installieren, entfernen.
# Läuft in release.yml nach dem Bauen.
$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\Programs\SofaSwitch"
$exe = "$dir\SofaSwitch.exe"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$links = 'Desktop', 'Programs' | ForEach-Object { Join-Path ([Environment]::GetFolderPath($_)) 'SofaSwitch.lnk' }

function Install($file) {
  $setup = Start-Process $file '/VERYSILENT /SUPPRESSMSGBOXES /CURRENTUSER' -Wait -PassThru
  if ($setup.ExitCode) { throw "${file}: $($setup.ExitCode)" }
  foreach ($path in $links + $exe) { if (!(Test-Path $path)) { throw "Fehlt: $path" } }
}

function Uninstall {
  Start-Process "$dir\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES' -Wait
  # sich selbst löscht das Deinstallationsprogramm erst nach seinem Ende
  for ($i = 0; $i -lt 20 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
  foreach ($path in $links + $dir) { if (Test-Path $path) { throw "Nicht entfernt: $path" } }
}

function Wait-Window($app) {
  # auf den Titel warten: vor dem eigentlichen Fenster gibt es schon ein leeres Hilfsfenster
  for ($i = 0; $i -lt 60 -and !$app.HasExited -and !$app.MainWindowTitle; $i++) { Start-Sleep 1; $app.Refresh() }
  if ($app.HasExited -or !$app.MainWindowTitle) { throw "Kein Fenster, Exit: $($app.ExitCode)" }
}

function Close-Window($app) {
  $null = $app.CloseMainWindow()
  for ($i = 0; $i -lt 30 -and !$app.HasExited -and $app.MainWindowTitle; $i++) { Start-Sleep 1; $app.Refresh() }
  if ($app.HasExited) { throw "Mit dem Fenster beendet, Exit: $($app.ExitCode)" }
  if ($app.MainWindowTitle) { throw 'Fenster schließt nicht' }
}

Install dist\SofaSwitch-Setup.exe
$before = (Get-ChildItem $dir -Recurse).FullName
$app = Start-Process $exe -PassThru
$null = $app.Handle # sonst bleibt ExitCode leer
Wait-Window $app
Start-Sleep 10
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$pic = [Drawing.Bitmap]::new($b.Width, $b.Height)
[Drawing.Graphics]::FromImage($pic).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
$pic.Save("$env:RUNNER_TEMP\start.png")
Close-Window $app

# ein zweiter Start holt das Fenster des ersten zurück, statt ein weiteres Programm zu öffnen
$second = Start-Process $exe -PassThru
if (!$second.WaitForExit(20000)) { throw 'Läuft doppelt' }
Wait-Window $app
Close-Window $app
if (!(Test-Path "$env:APPDATA\SofaSwitch\settings.json")) { throw 'Einstellungen nicht gespeichert' }
$new = (Get-ChildItem $dir -Recurse).FullName | Where-Object { $_ -notin $before }
if ($new) { throw "Neben dem Programm entstanden: $new" }

# das Entfernen beendet das laufende Programm und nimmt es aus dem Autostart
if (!(Test-Path $run)) { $null = New-Item $run } # fehlt in frischen Windows-Profilen
Set-ItemProperty $run SofaSwitch "`"$exe`" --hidden"
Uninstall
if (!$app.WaitForExit(5000)) { throw 'Läuft nach dem Entfernen weiter' }
if ($app.ExitCode) { throw "Exit: $($app.ExitCode)" }
if ((Get-Item $run).GetValue('SofaSwitch')) { throw 'Noch im Autostart' }

# So kommt die neue Version bei allen an, die das Programm schon haben: Es läuft dabei ohne Fenster.
$old = "$env:RUNNER_TEMP\alt-Setup.exe"
$url = "$env:GITHUB_SERVER_URL/$env:GITHUB_REPOSITORY/releases/latest/download/SofaSwitch-Setup.exe"
$got = Invoke-WebRequest $url -OutFile $old -PassThru -SkipHttpErrorCheck -MaximumRetryCount 3 -RetryIntervalSec 5
if ($got.StatusCode -eq 404) {
  Write-Host '::notice::Noch keine frühere Version'
  $old = 'dist\SofaSwitch-Setup.exe'
} elseif ($got.StatusCode -ne 200) { throw "Letzte Version: HTTP $($got.StatusCode)" }
Install $old
$app = Start-Process $exe '--hidden' -PassThru
$null = $app.Handle
Start-Sleep 5
$app.Refresh()
if ($app.HasExited -or $app.MainWindowTitle) { throw '--hidden zeigt ein Fenster oder endet' }
Install dist\SofaSwitch-Setup.exe
if (!$app.WaitForExit(5000)) { throw 'Das Setup hat das laufende Programm nicht beendet' }
if ((Get-FileHash $exe).Hash -ne (Get-FileHash dist\SofaSwitch.exe).Hash) { throw 'Noch das alte Programm' }

# so startet es die Update-Funktion: Es muss ohne Klick durchlaufen und das laufende Programm in Ruhe lassen
$app = Start-Process $exe '--hidden' -PassThru
Start-Sleep 3
$setup = Start-Process dist\SofaSwitch-Setup.exe '/UPDATE=1 /CURRENTUSER' -PassThru
$null = $setup.Handle
if (!$setup.WaitForExit(90000)) { throw 'Das Update wartet auf jemanden' }
if ($setup.ExitCode) { throw "Update: $($setup.ExitCode)" }
if ($app.HasExited) { throw 'Das Update hat das laufende Programm beendet' }
# die neue Version wartet, bis die alte endet, und zeigt dann ihr Fenster
$next = Start-Process $exe '--replace' -PassThru
$null = $next.Handle
Start-Sleep 3
if ($next.HasExited) { throw 'Die neue Version hat nicht gewartet' }
& $exe --quit | Out-Null # nimmt das Fenster der alten, die neue hat noch keines
Wait-Window $next
& $exe --quit | Out-Null
if (!$next.WaitForExit(15000)) { throw '--quit beendet nicht' }
Get-ChildItem $dir -Recurse -Include *.exe.alt | Remove-Item
Uninstall

# Umzug von 0.2.0, da hieß das Programm noch Szenenwechsel: Es läuft, holt das Setup und startet danach wieder seine eigene Datei.
$new = $dir, $exe, $links
$dir = "$env:LOCALAPPDATA\Programs\Szenenwechsel"
$exe = "$dir\Szenenwechsel.exe"
$links = $links -replace 'SofaSwitch', 'Szenenwechsel'
$old = "$env:RUNNER_TEMP\szenenwechsel-Setup.exe"
$url = "$env:GITHUB_SERVER_URL/$env:GITHUB_REPOSITORY/releases/download/v0.2.0/Szenenwechsel-Setup.exe"
Invoke-WebRequest $url -OutFile $old -MaximumRetryCount 3 -RetryIntervalSec 5
if ((Get-FileHash $old).Hash -ne '757C7A37AABCDBFCA8BD2411752C339AE109BF43BF3966B1DE3ED7A537D1BDE6') { throw 'Nicht das Setup von 0.2.0' }
Install $old
Set-ItemProperty $run Szenenwechsel "`"$exe`" --hidden"
Remove-Item "$env:APPDATA\SofaSwitch" -Recurse
$conf = "$env:APPDATA\Szenenwechsel\settings.json"
$null = New-Item (Split-Path $conf) -ItemType Directory -Force
Set-Content $conf '{"scenes": [{"name": "Umzug"}], "told_tray": true}'
$app = Start-Process $exe '--hidden' -PassThru
$null = $app.Handle
Start-Sleep 3
$setup = Start-Process dist\SofaSwitch-Setup.exe '/UPDATE=1 /CURRENTUSER' -PassThru
$null = $setup.Handle
if (!$setup.WaitForExit(90000)) { throw 'Der Umzug wartet auf jemanden' }
if ($setup.ExitCode) { throw "Umzug: $($setup.ExitCode)" }
if ($app.HasExited) { throw 'Der Umzug hat das laufende Programm beendet' }
# ohne -Wait: Das wartet auch auf das Programm, an das es weitergibt
$next = Start-Process $exe '--replace' -PassThru
$null = $next.Handle
if (!$next.WaitForExit(15000)) { throw 'Gibt nicht weiter' }
if ($next.ExitCode) { throw "Weitergabe: $($next.ExitCode)" }
& $exe --quit | Out-Null
if (!$app.WaitForExit(15000)) { throw 'Die alte Version endet nicht' }
$exe = "$dir\SofaSwitch.exe"
$next = Get-Process SofaSwitch
$null = $next.Handle
if ($next.Path -ne $exe) { throw "Läuft von $($next.Path)" }
Wait-Window $next
if ((Get-Item $run).GetValue('SofaSwitch') -ne "`"$exe`" --hidden") { throw 'Nicht im Autostart' }
if ((Get-Item $run).GetValue('Szenenwechsel')) { throw 'Noch der alte Eintrag im Autostart' }
if ((Get-Content "$env:APPDATA\SofaSwitch\settings.json" -Raw) -notmatch 'Umzug') { throw 'Szenen verloren' }
foreach ($path in $links) { if (Test-Path $path) { throw "Noch da: $path" } }
foreach ($path in $new[2]) { if (!(Test-Path $path)) { throw "Fehlt: $path" } }
& $exe --quit | Out-Null
if (!$next.WaitForExit(15000)) { throw '--quit beendet nicht' }
Get-ChildItem $dir -Recurse -Include *.exe.alt | Remove-Item
$links = $new[2]
Uninstall
if ((Get-Item $run).GetValue('SofaSwitch')) { throw 'Noch im Autostart' }
