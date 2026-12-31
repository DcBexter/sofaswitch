## Neu in 0.5.0

- **Kein Bild? Sicherer zurück (Linux):** Schließen Sie das Fenster, statt zu antworten, kommt das alte Bild jetzt sofort zurück. Es kommt auch dann von selbst wieder, wenn Sie das Programm beenden, sich abmelden oder das Terminal schließen, aus dem es läuft.
- **Monitore mit der Tastatur anordnen:** Einen mit Tab auswählen und mit den Pfeiltasten schieben.
- **Zwei gleiche Monitore:** Fehlt einer davon, geht beim Wechsel nicht mehr versehentlich der andere aus.
- **Kein Warten auf andere:** Ein Programm, das gerade nicht reagiert, hält den Wechsel unter Windows kaum noch auf. Fehlt nur noch der Ton, beginnt der nächste Wechsel gleich, statt bis zu 15 Sekunden zu warten.
- **Erst nachfragen:** Wer eine Szene bearbeitet und Esc drückt oder das Fenster schließt, wird gefragt, bevor die Eingaben weg sind.
- **Besser zu sehen:** Während eines Wechsels steht im Fenster, wohin es gerade geht. Auch auf einem kleinen Bildschirm und mit langen Namen bleiben alle Knöpfe im Fenster.
- **Hinweise beim Bearbeiten:** Das Programm sagt, wenn eine andere Szene genauso heißt, dasselbe Tastenkürzel hat oder viele Programme das Kürzel selbst brauchen, etwa Strg + C.
- **Bildschirmleser und Tastatur:** Auch „Wechseln“ nennt jetzt seine Szene, und bei Monitor und Ton steht dabei, was was ist. Bei „Welche Szene?“ nimmt die Eingabetaste auch die, die Sie mit Tab ausgewählt haben.
- **Controller:** Fällt die Rückkehr nach dem Controller mitten in einen Wechsel, den Sie selbst gewählt haben, bleibt es bei Ihrer Wahl. Was Sie an der laufenden Szene ändern, etwa die Zeit bis zur Rückkehr, gilt sofort.
- **Tastenkürzel (KDE):** Beim Umbenennen einer Szene fragt KDE nicht noch einmal nach. Heißen zwei Szenen gleich, startet jedes Kürzel seine eigene.
- **Szenen per Befehl wechseln (Linux):** „sofaswitch --scene“ wartet jetzt auch dann, wenn das Programm schon läuft, bis der Wechsel fertig ist, und sagt, was nicht geklappt hat. Läuft es nicht, geht der Befehl bei Szenen, die Monitore ein- oder ausschalten, erst, wenn Sie sie einmal im Fenster bestätigt haben.
- **Kommandozeile:** „--help“ zeigt, was sich mitgeben lässt, „--version“ die Version. Bei einem Tippfehler sagt das Programm, was nicht stimmt.
- **Setup für alle Benutzer (Windows):** Es fragt nicht mehr nach dem Ordner, das Programm kommt immer in den Programmordner von Windows. Bestehende Installationen bleiben, wo sie sind. Wer nur für das eigene Konto installiert, wählt den Ordner weiter selbst.
- **Updates:** Suchen und Laden enden sofort mit „Abbrechen“ oder Esc. In kleinen Fenstern bleiben alle Knöpfe sichtbar, nur der Text rollt.
- **Bildschirmleser und Tastatur:** Das Update-Fenster und sein Fortschritt haben einen Namen. Auf farbigen Knöpfen ist der Rahmen deutlicher.
- **Pakete installieren (Linux):** Wer die Frage nach dem Passwort schließt, bekommt keine Fehlermeldung mehr.
- **Einstellungen:** Sind sie ein Link auf eine Datei, die gerade fehlt, bleibt der Link beim Speichern erhalten.
- **Bildschirmleser:** Bei Kästchen, Knöpfen und Auswahlpunkten neben einer Beschriftung wird jetzt beides vorgelesen, die Beschriftung und der eigene Text. Ein Knopf, der ein Tastenkürzel zeigt, nennt also auch das Kürzel.

## New in 0.5.0

- **No picture? A safer way back (Linux):** If you close the window instead of answering, the old picture now returns right away. It also returns by itself if you quit the program, log out or close the terminal it runs from.
- **Arrange displays with the keyboard:** Pick one with Tab and move it with the arrow keys.
- **Two identical displays:** If one of them is missing, switching no longer turns off the other one by mistake.
- **No waiting for others:** On Windows, a program that is not responding hardly holds up the switch any more. If only the sound is still missing, the next switch starts at once instead of waiting for up to 15 seconds.
- **Asking first:** If you press Esc or close the window while editing a scene, the program asks before your changes are gone.
- **Easier to see:** During a switch, the window shows where it is going. Even on a small screen and with long names, all buttons stay in the window.
- **Hints while editing:** The program tells you if another scene has the same name or hotkey, or if many programs need the hotkey themselves, such as Ctrl + C.
- **Screen readers and keyboard:** “Switch” now names its scene too, and displays and sound say which is which. In “Which scene?”, Enter also takes the one you picked with Tab.
- **Controller:** If going back after the controller falls into a switch you chose yourself, your choice stays. What you change in the running scene, such as the time until it goes back, applies right away.
- **Hotkeys (KDE):** When you rename a scene, KDE does not ask again. If two scenes have the same name, each hotkey starts its own.
- **Switch scenes with a command (Linux):** “sofaswitch --scene” now waits until the switch is done and says what did not work, even if the program is already running. If it is not running, the command only works for scenes that turn displays on or off once you have confirmed them in the window.
- **Command line:** “--help” shows what the program accepts, “--version” the version. If you mistype something, the program tells you what is wrong.
- **Setup for all users (Windows):** It no longer asks for the folder, the program always goes into the program folder of Windows. Existing installations stay where they are. If you install only for your own account, you still choose the folder.
- **Updates:** Searching and downloading stop at once with “Cancel” or Esc. In small windows all buttons stay visible, only the text scrolls.
- **Screen readers and keyboard:** The update window and its progress have a name. On coloured buttons the frame is easier to see.
- **Installing packages (Linux):** Closing the question for the password no longer leads to an error message.
- **Settings:** If they are a link to a file that is missing at the moment, the link is kept when saving.
- **Screen readers:** For checkboxes, buttons and options beside a label, both are now read aloud: the label and their own text. So a button that shows a shortcut also says which one it is.

## Neu in 0.4.0

- Unter Windows steht bei **Startet mit** jetzt der Controller selbst statt des Bluetooth-Adapters. So lassen sich auch mehrere Controller am selben Adapter unterscheiden. Wer schon den Adapter ausgewählt hat, wählt bitte den Controller neu aus.
- **Der Ton zieht sofort mit um.** Bisher wartete er, bis jemand bestätigt hatte, dass ein Bild zu sehen ist, und blieb ohne Antwort im falschen Raum. Für die Antwort ist jetzt eine Minute Zeit statt 20 Sekunden.
- Der Ton eines ausgeschalteten Fernsehers gilt nicht mehr als Fehler, wenn die Szene den Fernseher selbst einschaltet, und lässt sich auch auswählen, solange der Fernseher aus ist, sobald ihn eine Szene benutzt.
- **Auf Englisch:** SofaSwitch spricht jetzt Deutsch und Englisch, von selbst wie das System.
- **Einstellungen:** Sprache, helles oder dunkles Aussehen, Start mit Windows und die Suche nach Updates stehen an einem Ort.
- Unter Windows öffnet ein Doppelklick auf das Symbol im Infobereich das Fenster.
- **Nach Updates suchen** steht jetzt auch im Menü des Symbols, unter Windows und Linux.

## New in 0.4.0

- On Windows, **Startet mit** now lists the controller itself instead of the Bluetooth adapter, so several controllers on the same adapter can be told apart. If you had picked the adapter, please pick your controller again.
- **The sound moves right away.** Until now it waited until someone confirmed that there is a picture, and without an answer it stayed in the wrong room. There is now a minute for the answer instead of 20 seconds.
- The sound of a TV that is off no longer counts as an error when the scene turns the TV on itself, and once a scene uses it, it can be chosen even while the TV is off.
- **In English:** SofaSwitch now speaks English and German, by itself like the system.
- **Settings:** Language, light or dark look, starting with Windows and the search for updates are in one place.
- On Windows, a double-click on the tray icon opens the window.
- **Nach Updates suchen** (look for updates) is now in the menu of the tray icon too, on Windows and Linux.

## Neu in 0.3.0

- **Monitore ein- und ausschalten:** Eine Szene kann jetzt festlegen, welche Monitore an sind, etwa nur der Fernseher oder nur der Schreibtisch. Was auf einem Monitor offen war, der ausgeht, kommt auf den Hauptmonitor statt unsichtbar liegen zu bleiben.
- **Monitore anordnen:** Im Dialog einer Szene lassen sie sich mit der Maus so ziehen, wie sie wirklich stehen.
- **Kein Bild?** Beim ersten Mal fragt das Programm nach, ob alles zu sehen ist. Ohne Antwort ist nach 20 Sekunden alles wieder wie vorher.
- **Rückgängig:** Im Fenster und im Infobereich führt ein Klick zurück zum Stand vor dem letzten Wechsel.
- **Controller starten Szenen:** Je Szene ein bestimmter, jeder per Bluetooth, jeder per USB oder jeder. Verschiedene Controller können also verschiedene Szenen starten. Passen mehrere, erscheint eine Auswahl, die sich mit dem Controller bedienen lässt.
- **Zurück, wenn er aus ist:** Je Szene nach 10 Sekunden bis 5 Minuten oder gar nicht.
- **Tasten auf dem Controller:** Eine Szene kann auch starten, wenn man zum Beispiel Ansicht + Menü eine Sekunde lang hält.
- **Steam Big Picture** lässt sich mit einem Klick als Programm einer Szene eintragen, zum Öffnen oder Schließen.
- **Reihenfolge:** Szenen lassen sich in der Liste nach oben schieben.
- **Neuer Name:** Szenenwechsel heißt jetzt SofaSwitch. Szenen und Einstellungen bleiben erhalten.
- Unter Windows zieht das installierte Programm beim Update von selbst um. Wer die einzelne `Szenenwechsel.exe` oder ein Linux-Paket benutzt, lädt SofaSwitch bitte einmal neu herunter.
- Unter Linux heißt der Befehl jetzt `sofaswitch`. Wer ihn auf eine Taste gelegt hat, ändert ihn dort.

## New in 0.3.0

- **Turn displays on and off:** A scene can now decide which displays are on, for example only the TV or only the desk. Windows on a display that turns off move to the main display instead of staying there unseen.
- **Arrange displays:** Drag them in the scene dialog to match how they really stand.
- **No picture?** The first time, the program asks whether you can see everything. Without an answer, everything is back as it was after 20 seconds.
- **Undo:** One click in the window or the tray menu returns to how things were before the last switch.
- **Controllers start scenes:** For each scene, pick one controller, any Bluetooth one, any USB one or any at all, so different controllers can start different scenes. If several fit, a picker opens that works with the controller.
- **Go back when it turns off:** For each scene after 10 seconds to 5 minutes, or not at all.
- **Buttons on the controller:** A scene can also start when you hold, for example, View + Menu for a second.
- **Steam Big Picture** can be set as the program of a scene with one click, to open or to close it.
- **Order:** Scenes can be moved up in the list.
- **New name:** Szenenwechsel is now called SofaSwitch. Your scenes and settings are kept.
- On Windows, the installed program moves over by itself when it updates. If you use the single `Szenenwechsel.exe` or a Linux package, please download SofaSwitch once.
- On Linux the command is now `sofaswitch`. If you assigned it to a key, please change it there.

## Neu in 0.2.0

- In GNOME ziehen jetzt auch Fenster und Mauszeiger mit: mit einer kleinen Erweiterung, die im Paket steckt und sich im Programm einschalten lässt
- In MATE lässt sich das Symbol im Infobereich mit einem Klick einschalten
- Szenenwechsel gibt es jetzt auch für Linux, als `.deb`, `.rpm` und Archiv, für KDE Plasma, GNOME, Cinnamon, Xfce und MATE.
- Szenen lassen sich unter Linux auch mit einem Befehl wechseln: `szenenwechsel --scene "Fernseher"`
- Neues Programmsymbol: Monitor und Filmklappe im gleichen Stil
- Kleine Verbesserungen im Hintergrund

## New in 0.2.0

- In GNOME, windows and the mouse pointer now move along too: with a small extension that comes with the package and can be turned on in the app
- In MATE, the notification area icon can be turned on with one click
- Szenenwechsel is now available for Linux as `.deb`, `.rpm` and archive, for KDE Plasma, GNOME, Cinnamon, Xfce and MATE.
- On Linux you can also switch scenes with a command: `szenenwechsel --scene "TV"`
- New app icon: monitor and clapperboard in the same style
- Small improvements behind the scenes

## Für Entwickler

- rust-bausteine v0.4.19, der Release-Ablauf braucht kein eigenes Secret mehr.

## Neu in 0.1.0

- Szenen schalten Hauptmonitor und Ton gemeinsam um, offene Fenster und der Mauszeiger kommen mit
- Wechseln aus dem Infobereich oder mit einem eigenen Tastenkürzel je Szene
- Auf Wunsch startet mit einer Szene ein Programm
- Startet auf Wunsch mit Windows

## New in 0.1.0

- Scenes switch main display and sound together, open windows and the mouse pointer come along
- Switch from the notification area or with a hotkey for each scene
- A scene can start a program
- Can start with Windows

## Für Entwickler

- Fenster, die auf dem Fernseher an ihre Mindestgröße stoßen, kommen in alter Größe zurück.
