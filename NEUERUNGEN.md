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
