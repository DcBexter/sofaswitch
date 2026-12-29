; ISCC /DVersion=0.1.0 packaging\windows.iss
; Der gemeinsame Teil liegt in https://github.com/DcBexter/rust-bausteine, hier steht nur, was Szenenwechsel eigen ist.
; Auf dem eigenen Rechner vorher: git clone https://github.com/DcBexter/rust-bausteine .gemeinsam
#define Id "C2999A9E-C9EF-4126-B9A0-A2F222F99D4F"
#define Name "Szenenwechsel"
#define Datei "Szenenwechsel"
#define Programm "szenenwechsel"
#define Repo "szenenwechsel"

#include "..\.gemeinsam\installer\basis.iss"

[Registry]
; „Mit Windows starten“ stellt das Programm selbst ein, beim Entfernen geht der Eintrag mit
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Szenenwechsel"; Flags: dontcreatekey uninsdeletevalue

[UninstallRun]
; es läuft meist ohne Fenster, und eine laufende Datei lässt sich nicht löschen
Filename: "{app}\{#Exe}"; Parameters: "--quit"; RunOnceId: "Beenden"

[Code]
// Von Hand darüber installiert: Das laufende Programm hat kein Fenster, das jemand schließen könnte.
// Beim Update aus dem Programm heraus bleibt es an, danach übernimmt die neue Version.
<event('PrepareToInstall')>
function QuitPrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if not IsUpdate and FileExists(ExpandConstant('{app}\{#Exe}')) then
    Exec(ExpandConstant('{app}\{#Exe}'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;
