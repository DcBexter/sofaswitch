<!-- en: Switches main display, sound and windows with one click or hotkey -->
<h1 align="center"><img src="packaging/logo.png" alt="Szenenwechsel" width="800"></h1>

<p align="center">
<a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/DcBexter/szenenwechsel?label=Version" alt="Version"></a>
<a href="../../actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/szenenwechsel/ci.yml?branch=main&amp;label=Build" alt="Build"></a>
<a href="../../actions/workflows/github-code-scanning/codeql"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/szenenwechsel/github-code-scanning%2Fcodeql?label=Sicherheit" alt="Sicherheit"></a>
<a href="../../releases"><img src="https://img.shields.io/github/downloads/DcBexter/szenenwechsel/total?label=Downloads" alt="Downloads"></a>
<a href="https://ko-fi.com/DcBexter"><img src="https://img.shields.io/badge/Ko--fi-unterst%C3%BCtzen-FF5E5B?logo=kofi&amp;logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center"><b>Schaltet Hauptmonitor, Ton und Fenster mit einem Klick oder Tastenkürzel um</b><br>
Für Windows und Linux, kostenlos und ohne Anmeldung</p>

Für alle, die am selben Computer mal am Schreibtisch und mal vor dem Fernseher sitzen: Eine Szene merkt sich Hauptmonitor und Tonausgabe. Ein Klick oder ein Tastenkürzel stellt beides um, und die offenen Fenster und der Mauszeiger kommen mit.

## Herunterladen

- **Windows 10/11:** [Szenenwechsel-Setup.exe](../../releases/latest/download/Szenenwechsel-Setup.exe) herunterladen, starten und auf **Installieren** klicken. Beim ersten Mal fragt das Setup, ob nur für Sie oder für alle Benutzer dieses Computers. Danach liegt das Programm auf dem Desktop und im Startmenü. Warnt Windows vorher: „Weitere Informationen“ → „Trotzdem ausführen“.
- **Windows ohne Installation:** [Szenenwechsel.exe](../../releases/latest/download/Szenenwechsel.exe) herunterladen und starten.
- **Ubuntu ab 22.04, Debian ab 12, Linux Mint:** [Szenenwechsel-Linux-amd64.deb](../../releases/latest/download/Szenenwechsel-Linux-amd64.deb) herunterladen und mit `sudo apt install ./Szenenwechsel-Linux-amd64.deb` installieren.
- **Fedora, openSUSE:** [Szenenwechsel-Linux-x86_64.rpm](../../releases/latest/download/Szenenwechsel-Linux-x86_64.rpm) herunterladen und mit `sudo dnf install ./Szenenwechsel-Linux-x86_64.rpm` installieren, in openSUSE mit `sudo zypper install --allow-unsigned-rpm ./Szenenwechsel-Linux-x86_64.rpm`.
- **Anderes Linux:** [Szenenwechsel-Linux-x86_64.tar.gz](../../releases/latest/download/Szenenwechsel-Linux-x86_64.tar.gz) entpacken und `bin/szenenwechsel` starten.

## So geht’s

1. **Neue Szene** anklicken und einen Namen vergeben, etwa „Schreibtisch“. Hauptmonitor und Ton sind schon so ausgewählt, wie sie gerade eingestellt sind.
2. Auf Wunsch ein Tastenkürzel festlegen und ein Programm, das mit der Szene startet.
3. Eine zweite Szene für den anderen Platz anlegen, etwa „Fernseher“.
4. Wechseln: mit dem Tastenkürzel oder mit einem Klick auf das Symbol im Infobereich neben der Uhr. Windows versteckt neue Symbole hinter dem kleinen Pfeil, von dort lässt es sich in die Taskleiste ziehen.

## Was unter Linux geht

Hauptmonitor, Ton und das Starten eines Programms gehen auf allen fünf Desktops. Beim Rest kommt es darauf an, was der Desktop erlaubt:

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
- Ohne Tastenkürzel hilft der Befehl `szenenwechsel --scene "Fernseher"`. Er lässt sich in den Einstellungen des Desktops auf eine Taste legen.

## Gut zu wissen

- **Anordnung:** Alle Monitore bleiben an und behalten Anordnung, Auflösung und Bildrate. Es wechselt nur, welcher der Hauptmonitor ist.
- **Fenster:** Mit umziehen die Fenster vom bisherigen Hauptmonitor, alle anderen bleiben, wo sie sind. Unter Windows bleiben auch die von Programmen mit Administratorrechten und auf anderen virtuellen Desktops stehen.
- **Fernseher aus?** Ist der Monitor einer Szene gerade nicht zu finden, ändert sich nichts, und das Programm sagt Bescheid.
- **Im Hintergrund:** Schließt man das Fenster, läuft das Programm im Infobereich weiter. Beenden lässt es sich dort im Menü.
- **Updates:** Das Programm meldet neue Versionen und installiert sie auf Klick. Unter **Hilfe → Über Szenenwechsel** lassen sich auch frühere wählen.
- **Datenschutz:** Beim Start fragt das Programm höchstens alle sechs Stunden bei GitHub nach einer neuen Version. Das lässt sich unter **Hilfe → Über Szenenwechsel** abschalten. Sonst geht es nicht ins Internet, und die Szenen bleiben auf dem Computer.
- **Entfernen:** in Windows über **Einstellungen → Apps**, in Ubuntu, Debian und Mint mit `sudo apt remove szenenwechsel`, in Fedora mit `sudo dnf remove szenenwechsel`, in openSUSE mit `sudo zypper remove szenenwechsel`. Ohne Installation: im Programm **Mit Windows starten** oder **Beim Anmelden starten** abschalten und die Datei löschen. Die Einstellungen bleiben in `%APPDATA%\Szenenwechsel`, unter Linux in `~/.config/szenenwechsel`.

## Einblicke

<table>
<tr>
<td width="50%" align="center"><img src="packaging/bildschirm.png" alt="Drei Szenen mit Monitor, Ton und Tastenkürzel, eine davon ist aktiv"><br><b>Alle Szenen auf einen Blick</b><br>Man sieht, was gerade gilt und welches Tastenkürzel wohin führt.</td>
<td width="50%" align="center"><img src="packaging/szene.png" alt="Dialog mit Hauptmonitor, Ton, Tastenkürzel und Programm einer Szene"><br><b>In einer Minute eingerichtet</b><br>Monitor und Ton auswählen, Tasten drücken, fertig.</td>
</tr>
</table>

---

[MIT-Lizenz](LICENSE) · [Lizenzen der Bibliotheken](../../releases/latest/download/LIZENZEN.txt) · [Fehler melden](../../issues) · [Sicherheitslücke melden](SECURITY.md) · [Mitentwickeln](CONTRIBUTING.md) · [Weitere Programme](https://dcbexter.github.io)
