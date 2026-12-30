# Entwickeln

Rust kommt über [rustup](https://rustup.rs), die Version steht in `rust-toolchain.toml`.

```
cargo run            # starten
cargo test           # Tests
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo rustdoc -- -D warnings
```

Für Bilder der Oberfläche: `sofaswitch --screenshot bild.png`, mit `--dialog` dahinter der Dialog einer Szene, mit `--settings` die Einstellungen, mit `--language en` auf Englisch. Alle zeigen erfundene Geräte. Was sich sonst mitgeben lässt, zeigt `--help`.

`cargo test -- --ignored --nocapture` schaltet auf dem eigenen Rechner wirklich um: der Reihe nach auf jeden Monitor als Hauptmonitor, auf jeden allein und auf jedes Audiogerät, und jedes Mal wieder zurück. Was Windows zu jeder Auswahl der Monitore sagen würde, prüft schon das einfache `cargo test`, ohne etwas umzuschalten. Dort laufen auch Wechsel und Rückweg auf einem ausgedachten Rechner (`src/switch/fake.rs`) und das Fenster ohne Bildschirm (`src/ui/tests.rs`).

Alles, was vom System abhängt, steht in `src/win` und `src/linux`, mit denselben Namen in beiden. Unter Linux kommt es außerdem auf den Desktop an: `src/linux/mod.rs` erkennt ihn, und `limits` sagt, was dort nicht geht.

## Gemeinsame Bausteine

Vieles kommt aus [rust-bausteine](https://github.com/DcBexter/rust-bausteine) und ist in allen Programmen gleich:

- **`look`:** [Farben, Schriften, Abstände und Knöpfe](https://github.com/DcBexter/rust-bausteine/tree/main/crates/egui-look). Ein Test meldet Farben und Abstände, die nicht von dort kommen.
- **`settings`:** [Einstellungen sicher laden und speichern](https://github.com/DcBexter/rust-bausteine/tree/main/crates/app-settings)
- **`update`:** [Updates, Zurückrollen und Über-Fenster](https://github.com/DcBexter/rust-bausteine/tree/main/crates/egui-app-update)

Fehler darin werden dort behoben. Neue Versionen bringt Renovate als PR hierher.

## Der frühere Name

Bis 0.2.0 hieß das Programm Szenenwechsel. Den Umzug machen `src/former.rs`, `rename_former` in den beiden `autostart.rs` und `packaging/windows.iss`, und `packaging/pruefen.ps1` spielt ihn bei jedem Release durch. Mutex und Fensterklasse unter Windows heißen weiter wie früher, damit alte und neue Version einander finden.

## Prüfungen

- **CI** (`.github/workflows/ci.yml`): Clippy, Tests und Verweise in der Doku auf Windows und Linux, dazu Format und Titel des PRs, bei jedem PR und Push auf `main`.
- **Gemeinsamer Ablauf**: Die Schritte von CI und Release stehen in [rust-bausteine](https://github.com/DcBexter/rust-bausteine/tree/main/ablauf), auch der gemeinsame Teil des Setups. Hier steht nur, was SofaSwitch eigen ist, der Rest wird dort geändert. Eigen ist der Rahmen um den Bau der Pakete, weil SofaSwitch unter Windows ohne Fenster weiterläuft und die gemeinsame Probe dort auf das Programmende wartet.
- **Renovate** sammelt Updates einmal im Monat. Sicherheitsupdates und neue Versionen der gemeinsamen Teile kommen sofort.

## Release

Änderungen sammeln sich auf `main`. Ein Release entsteht nur auf Zuruf, dabei vergibt der Ablauf die Nummer und den Tag:

```
gh workflow run release.yml -f veroeffentlichen=true
gh workflow run neuerungen.yml -R DcBexter/rust-bausteine -f repo=sofaswitch
```

Was in einen PR gehört, steht in [AGENTS.md](AGENTS.md) und gilt für alle, nicht nur für Agenten. Nach dem Release wandern die Texte aus `neuerungen` nach `NEUERUNGEN.md`. Das macht der zweite Befehl, er wartet auf das Release.

`release.yml` testet, baut, installiert und entfernt jedes Paket und veröffentlicht. Ohne `veroeffentlichen` macht der Workflow dasselbe zur Probe: `gh workflow run release.yml --ref <Branch>`.
