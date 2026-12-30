; ISCC /DVersion=0.1.0 packaging\windows.iss
; Der gemeinsame Teil liegt in https://github.com/DcBexter/rust-bausteine, hier steht nur, was SofaSwitch eigen ist.
; Auf dem eigenen Rechner vorher: git clone https://github.com/DcBexter/rust-bausteine .gemeinsam
#define Id "C2999A9E-C9EF-4126-B9A0-A2F222F99D4F"
#define Name "SofaSwitch"
#define Datei "SofaSwitch"
#define Programm "sofaswitch"
#define Repo "sofaswitch"

#include "..\.gemeinsam\installer\basis.iss"

[Registry]
; „Mit Windows starten“ stellt das Programm selbst ein, beim Entfernen geht der Eintrag mit
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "SofaSwitch"; Flags: dontcreatekey uninsdeletevalue

[Files]
; Bis 0.2.0 hieß das Programm Szenenwechsel, und das Update von dort startet danach wieder diese Datei. Von ihr geht es
; weiter zur richtigen, siehe src/former.rs. Auch Autostart und angeheftete Symbole zeigen vielleicht noch darauf.
Source: "..\target\release\{#Programm}.exe"; DestDir: "{app}"; DestName: "Szenenwechsel.exe"; Flags: ignoreversion; Check: WasSzenenwechsel

[InstallDelete]
Type: files; Name: "{autoprograms}\Szenenwechsel.lnk"
Type: files; Name: "{autodesktop}\Szenenwechsel.lnk"

[UninstallRun]
; es läuft meist ohne Fenster, und eine laufende Datei lässt sich nicht löschen
Filename: "{app}\{#Exe}"; Parameters: "--quit"; RunOnceId: "Beenden"

[Code]
// Beim Update liegt die alte Datei schon beiseite.
function WasSzenenwechsel: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\Szenenwechsel.exe')) or FileExists(ExpandConstant('{app}\Szenenwechsel.exe.alt'));
end;

// Von Hand darüber installiert: Das laufende Programm hat kein Fenster, das jemand schließen könnte.
// Beim Update aus dem Programm heraus bleibt es an, danach übernimmt die neue Version.
// Beendet wird es als die Person, die das Setup gestartet hat.
<event('PrepareToInstall')>
function QuitPrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Exe: String;
begin
  Result := '';
  Exe := ExpandConstant('{app}\{#Exe}');
  if not FileExists(Exe) then
    Exe := ExpandConstant('{app}\Szenenwechsel.exe');
  if not IsUpdate and FileExists(Exe) then
    ExecAsOriginalUser(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;
