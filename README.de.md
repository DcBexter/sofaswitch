<h1 align="center"><img src="packaging/logo.png" alt="SofaSwitch" width="800"></h1>

<p align="center">
<a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/DcBexter/sofaswitch?label=Version" alt="Version"></a>
<a href="../../actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/sofaswitch/ci.yml?branch=main&amp;label=Build" alt="Build"></a>
<a href="../../actions/workflows/github-code-scanning/codeql"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/sofaswitch/github-code-scanning%2Fcodeql?label=Sicherheit" alt="Sicherheit"></a>
<a href="../../releases"><img src="https://img.shields.io/github/downloads/DcBexter/sofaswitch/total?label=Downloads" alt="Downloads"></a>
<a href="https://ko-fi.com/DcBexter"><img src="https://img.shields.io/badge/Ko--fi-unterst%C3%BCtzen-FF5E5B?logo=kofi&amp;logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center"><b>Schaltet Monitore, Ton und Fenster mit einem Klick, Tastenkürzel oder Controller um</b><br>
Für Windows und Linux, kostenlos und ohne Anmeldung</p>

Für alle, die am selben Computer mal am Schreibtisch und mal vor dem Fernseher sitzen: Eine Szene merkt sich, welche Monitore an sind, welcher der Hauptmonitor ist und wo der Ton herauskommt. Ein Klick oder ein Tastenkürzel stellt alles um, und die offenen Fenster und der Mauszeiger kommen mit. Ist der Fernseher in einer Szene aus, bleibt dort auch kein Fenster unsichtbar liegen.

## Herunterladen

- **Windows 10/11:** [SofaSwitch-Setup.exe](../../releases/latest/download/SofaSwitch-Setup.exe) herunterladen, starten und auf **Installieren** klicken. Beim ersten Mal fragt das Setup, ob nur für Sie oder für alle Benutzer dieses Computers. Danach liegt das Programm auf dem Desktop und im Startmenü. Warnt Windows vorher: „Weitere Informationen“ → „Trotzdem ausführen“.
- **Windows ohne Installation:** [SofaSwitch.exe](../../releases/latest/download/SofaSwitch.exe) herunterladen und starten.
- **Ubuntu ab 22.04, Debian ab 12, Linux Mint:** [SofaSwitch-Linux-amd64.deb](../../releases/latest/download/SofaSwitch-Linux-amd64.deb) herunterladen und mit `sudo apt install ./SofaSwitch-Linux-amd64.deb` installieren.
- **Fedora, openSUSE:** [SofaSwitch-Linux-x86_64.rpm](../../releases/latest/download/SofaSwitch-Linux-x86_64.rpm) herunterladen und mit `sudo dnf install ./SofaSwitch-Linux-x86_64.rpm` installieren, in openSUSE mit `sudo zypper install --allow-unsigned-rpm ./SofaSwitch-Linux-x86_64.rpm`.
- **Anderes Linux:** [SofaSwitch-Linux-x86_64.tar.gz](../../releases/latest/download/SofaSwitch-Linux-x86_64.tar.gz) entpacken und `bin/sofaswitch` starten.

## So geht’s

1. **Neue Szene** anklicken und einen Namen vergeben, etwa „Schreibtisch“. Hauptmonitor und Ton sind schon so ausgewählt, wie sie gerade eingestellt sind.
2. Soll die Szene Monitore ein- oder ausschalten, bei **Monitore** den Haken setzen, abwählen, was aus sein soll, und die übrigen so anordnen, wie sie stehen: mit der Maus ziehen, oder einen mit Tab auswählen und mit den Pfeiltasten schieben.
3. Auf Wunsch festlegen, womit die Szene startet: mit einem Tastenkürzel, mit einem Controller, der angeht, oder mit Tasten auf dem Controller. Dazu passt ein Programm, das mitstartet, etwa Steam Big Picture.
4. Eine zweite Szene für den anderen Platz anlegen, etwa „Fernseher“.
5. Wechseln: mit dem Tastenkürzel oder mit einem Klick auf das Symbol im Infobereich neben der Uhr. Unter Windows öffnet ein Doppelklick darauf das Fenster. Windows versteckt neue Symbole hinter dem kleinen Pfeil, von dort lässt es sich in die Taskleiste ziehen.

## Was unter Linux geht

Monitore, Ton, Controller und das Starten eines Programms gehen auf allen fünf Desktops. Beim Rest kommt es darauf an, was der Desktop erlaubt:

| Desktop | Fenster ziehen mit | Mauszeiger zieht mit | Tastenkürzel | Symbol im Infobereich |
| --- | --- | --- | --- | --- |
| KDE Plasma | ja | ja, mit installiertem Paket | ja, KDE fragt einmal nach | ja |
| GNOME | ja, mit Erweiterung | ja, mit Erweiterung | ja ab GNOME 48, GNOME fragt einmal nach | in Ubuntu ja, sonst mit der Erweiterung [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/) |
| Cinnamon | ja | ja | ja | ja |
| Xfce | ja | ja | ja | ja |
| MATE | ja | ja | ja | ja, das Programm schaltet es auf Klick ein |

- Die Erweiterung für GNOME ist ab GNOME 45 im Paket dabei: Im Fenster auf **Erweiterung einschalten** klicken und einmal ab- und wieder anmelden.
- KDE und GNOME sind hier mit Wayland gemeint, Cinnamon, Xfce und MATE mit X11. Das ist überall die Voreinstellung.
- Was auf Ihrem Desktop nicht geht, sagt auch das Programm selbst.
- Ohne Tastenkürzel hilft der Befehl `sofaswitch --scene "Fernseher"`. Er lässt sich in den Einstellungen des Desktops auf eine Taste legen. Läuft das Programm nicht, wechselt er zu Szenen, die Monitore ein- oder ausschalten, erst, wenn Sie sie einmal im Fenster bestätigt haben. Der Exit-Code sagt, wie es ausging: 0 fertig, 1 etwas hat nicht geklappt, 2 falsche Angaben.

## Gut zu wissen

- **Anordnung:** Ohne Haken bei **Monitore** bleiben alle an und behalten Anordnung, Auflösung und Bildrate, nur der Hauptmonitor wechselt. Mit Haken gilt, was beim Speichern eingestellt war. **Wie jetzt** übernimmt den aktuellen Stand neu.
- **Ton vom Fernseher:** Über HDMI gibt es ihn nur, solange der Fernseher an ist. Eine Szene, die ihn einschaltet, wartet deshalb bis zu 15 Sekunden darauf.
- **Kein Bild?** Schaltet eine Szene zum ersten Mal Monitore ein oder aus, fragt das Programm, ob alles gut zu sehen ist. Ohne Antwort ist nach einer Minute alles wieder wie vorher, auch der Ton. Dasselbe geschieht sofort, wenn Sie vor der Antwort das Fenster schließen, das Programm beenden oder sich abmelden. Später führt **Letzten Wechsel rückgängig machen** zurück, im Fenster und im Infobereich.
- **Fenster:** Mit umziehen die Fenster vom bisherigen Hauptmonitor und die von Monitoren, die ausgehen. Geht so ein Monitor wieder an, kommen sie dorthin zurück, in GNOME nur die, die jemand selbst dorthin gezogen hatte. Alle anderen bleiben, wo sie sind. Unter Windows bleiben auch die von Programmen mit Administratorrechten und auf anderen virtuellen Desktops stehen.
- **Fernseher aus?** Ist der Monitor einer Szene gerade nicht zu finden, ändert sich nichts, und das Programm sagt Bescheid.
- **Controller:** Jede Szene kann auf einen bestimmten hören, auf jeden per Bluetooth, auf jeden per USB oder auf jeden. So startet der eine den Fernseher und der andere den Schreibtisch, oder derselbe je nachdem, ob er am Kabel hängt. Passen mehrere Szenen, fragt das Programm nach, das geht mit Steuerkreuz, A und B vom Sofa aus.
- **Controller wieder aus?** Je Szene geht es nach 10 Sekunden bis 5 Minuten zurück oder gar nicht. Kommt er vorher wieder oder hat inzwischen jemand selbst etwas umgestellt, bleibt alles.
- **Empfänger, der immer steckt?** Dann merkt der Computer oft nicht, wann der Controller angeht. Dafür gibt es die Tasten auf dem Controller, etwa Ansicht + Menü eine Sekunde halten. Unter Windows geht das mit Controllern von Xbox und solchen, die sich so verhalten.
- **Im Hintergrund:** Schließt man das Fenster, läuft das Programm im Infobereich weiter. Beenden lässt es sich dort im Menü.
- **Einstellungen:** Sprache (Deutsch oder Englisch), helles oder dunkles Aussehen, der Start mit Windows und die Suche nach Updates stehen im Fenster unter **Einstellungen**.
- **Updates:** Das Programm meldet neue Versionen und installiert sie auf Klick. **Nach Updates suchen** im Menü des Symbols sieht sofort nach. Unter **Hilfe → Über SofaSwitch** lassen sich auch frühere wählen.
- **Datenschutz:** Beim Start fragt das Programm höchstens alle sechs Stunden bei GitHub nach einer neuen Version. Das lässt sich unter **Einstellungen** abschalten. Sonst geht es nicht ins Internet, und die Szenen bleiben auf dem Computer. Wer `settings.json` weitergibt, etwa mit einer Fehlermeldung, gibt neben Szenen und Programmpfaden auch Namen und Kennungen der Geräte mit. Darin stecken bei Controllern die Bluetooth-Adresse oder die Seriennummer, unter Linux auch bei Monitoren die Seriennummer und bei Tongeräten die Bluetooth-Adresse oder die Seriennummer. Unter Windows stehen Monitore mit Modell und Anschluss darin und Tongeräte mit einer Nummer, die Windows vergibt.
- **Kommandozeile:** `--help` zeigt alles, was sich mitgeben lässt, `--version` die Version.
- **Entfernen:** in Windows über **Einstellungen → Apps**, in Ubuntu, Debian und Mint mit `sudo apt remove sofaswitch`, in Fedora mit `sudo dnf remove sofaswitch`, in openSUSE mit `sudo zypper remove sofaswitch`. Ohne Installation: in den Einstellungen des Programms **Mit Windows starten** oder **Beim Anmelden starten** abschalten und die Datei löschen. Die Einstellungen bleiben in `%APPDATA%\SofaSwitch`, unter Linux in `~/.config/sofaswitch`.

## Einblicke

<table>
<tr>
<td width="50%" align="center"><img src="packaging/bildschirm.png" alt="Drei Szenen mit Monitoren, Ton und Tastenkürzel, eine davon ist aktiv"><br><b>Alle Szenen auf einen Blick</b><br>Man sieht, was gerade gilt, was an- und ausgeht und welches Tastenkürzel wohin führt.</td>
<td width="50%" align="center"><img src="packaging/szene.png" alt="Dialog einer Szene, in dem man Monitore abwählt und mit Maus oder Tastatur anordnet"><br><b>In einer Minute eingerichtet</b><br>Monitore an- oder abwählen, mit Maus oder Tastatur anordnen, Ton auswählen, fertig.</td>
</tr>
</table>

---

[English](README.md) · [MIT-Lizenz](LICENSE) · [Lizenzen der Bibliotheken](../../releases/latest/download/LIZENZEN.txt) · [Fehler melden](../../issues) · [Sicherheitslücke melden](SECURITY.md) · [Mitentwickeln](CONTRIBUTING.md) · [Weitere Programme](https://dcbexter.github.io)
