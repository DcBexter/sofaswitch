<!-- en: Switches displays, sound and windows with one click, hotkey or controller -->
<h1 align="center"><img src="packaging/logo.png" alt="SofaSwitch" width="800"></h1>

<p align="center">
<a href="../../releases/latest"><img src="https://img.shields.io/github/v/release/DcBexter/sofaswitch?label=Version" alt="Version"></a>
<a href="../../actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/sofaswitch/ci.yml?branch=main&amp;label=Build" alt="Build"></a>
<a href="../../actions/workflows/github-code-scanning/codeql"><img src="https://img.shields.io/github/actions/workflow/status/DcBexter/sofaswitch/github-code-scanning%2Fcodeql?label=Security" alt="Security"></a>
<a href="../../releases"><img src="https://img.shields.io/github/downloads/DcBexter/sofaswitch/total?label=Downloads" alt="Downloads"></a>
<a href="https://ko-fi.com/DcBexter"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=kofi&amp;logoColor=white" alt="Ko-fi"></a>
</p>

<p align="center"><b>Switch displays, sound and windows with one click, hotkey or controller</b><br>
For Windows and Linux, free and without sign-in</p>

For everyone who uses the same computer at the desk and in front of the TV: A scene remembers which displays are on, which one is the main display and where the sound comes out. One click or hotkey switches everything, and open windows and the mouse pointer come along. If a scene turns the TV off, no window stays behind on it unseen.

## Download

- **Windows 10/11:** Download [SofaSwitch-Setup.exe](../../releases/latest/download/SofaSwitch-Setup.exe), start it and click **Install**. The first time, the setup asks whether to install only for you or for all users of this computer. Afterwards the program is on the desktop and in the Start menu. If Windows warns first: "More info" → "Run anyway".
- **Windows without installation:** Download [SofaSwitch.exe](../../releases/latest/download/SofaSwitch.exe) and start it.
- **Ubuntu 22.04 and newer, Debian 12 and newer, Linux Mint:** Download [SofaSwitch-Linux-amd64.deb](../../releases/latest/download/SofaSwitch-Linux-amd64.deb) and install it with `sudo apt install ./SofaSwitch-Linux-amd64.deb`.
- **Fedora, openSUSE:** Download [SofaSwitch-Linux-x86_64.rpm](../../releases/latest/download/SofaSwitch-Linux-x86_64.rpm) and install it with `sudo dnf install ./SofaSwitch-Linux-x86_64.rpm`; on openSUSE use `sudo zypper install --allow-unsigned-rpm ./SofaSwitch-Linux-x86_64.rpm`.
- **Other Linux:** Download [SofaSwitch-Linux-x86_64.tar.gz](../../releases/latest/download/SofaSwitch-Linux-x86_64.tar.gz), unpack it and start `bin/sofaswitch`.

## How to use it

1. Click **New scene** and give it a name, such as "Desk". The main display and the sound are already set to what you use right now.
2. If the scene should turn displays on or off, tick the box next to **Displays**, untick the ones that should be off, and arrange the others to match how they stand: drag them with the mouse, or pick one with Tab and move it with the arrow keys.
3. If you like, choose what starts the scene: a hotkey, a controller that turns on, or buttons on the controller. A program can start with it, for example Steam Big Picture.
4. Create a second scene for the other place, such as "TV".
5. Switch with the hotkey or by clicking the icon in the system tray next to the clock. On Windows, a double-click on it opens the window. Windows hides new icons behind the small arrow; from there you can drag it onto the taskbar.

## What works on Linux

Displays, sound, controllers and starting a program work on all five desktops. The rest depends on what the desktop allows:

| Desktop | Windows move along | Mouse pointer moves along | Hotkeys | Tray icon |
| --- | --- | --- | --- | --- |
| KDE Plasma | yes | yes, with the package installed | yes, KDE asks once | yes |
| GNOME | yes, with an extension | yes, with an extension | yes from GNOME 48, GNOME asks once | yes on Ubuntu, otherwise with the extension [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/) |
| Cinnamon | yes | yes | yes | yes |
| Xfce | yes | yes | yes | yes |
| MATE | yes | yes | yes | yes, the program turns it on with one click |

- The GNOME extension comes with the package, from GNOME 45: Click **Turn on extension** in the window, then log out and in again once.
- KDE and GNOME here mean the Wayland session, Cinnamon, Xfce and MATE the X11 one. These are the defaults.
- The program also tells you what does not work on your desktop.
- Without hotkeys, use the command `sofaswitch --scene "TV"`. You can assign it to a key in the settings of your desktop. If the program is not running, this only switches to scenes that turn displays on or off once you have confirmed them in the window. The exit code says how it went: 0 done, 1 something did not work, 2 wrong options.

## Good to know

- **Arrangement:** Without the tick next to **Displays**, all displays stay on and keep their arrangement, resolution and refresh rate; only the main display changes. With the tick, the scene uses what was set when you saved it. **As now** takes over the current state again.
- **Sound from the TV:** Over HDMI it exists only while the TV is on. A scene that turns the TV on therefore waits up to 15 seconds for it.
- **No picture?** The first time a scene turns displays on or off, the program asks whether you can see everything. Without an answer, everything is back as it was after a minute, including the sound. The same happens right away if you close the window, quit the program or log out before you have answered. Later, **Undo last switch** in the window or the tray menu takes you back.
- **Windows:** The windows on the previous main display move along, and so do those on displays that turn off. When such a display turns on again, they return to it; on GNOME only the ones you had dragged there yourself. All others stay where they are. On Windows, those of programs with administrator rights and on other virtual desktops stay too.
- **TV switched off?** If the display of a scene cannot be found, nothing changes and the program tells you.
- **Controllers:** Each scene can listen for one particular controller, any Bluetooth one, any USB one or any at all. So one controller can start the TV and another the desk, or the same one does either, depending on whether it is plugged in. If several scenes fit, the program asks, and you can answer from the sofa with the D-pad, A and B.
- **Controller off again?** For each scene, the program goes back after 10 seconds to 5 minutes, or not at all. If the controller returns before that, or someone has changed something in the meantime, everything stays.
- **A receiver that is always plugged in?** Then the computer often does not notice when the controller turns on. Use the buttons on the controller instead, for example hold View + Menu for a second. On Windows this works with Xbox controllers and those that behave like one.
- **In the background:** When you close the window, the program keeps running in the system tray. Its menu there lets you quit.
- **Settings:** Language (English or German), light or dark look, starting with Windows and the search for updates are in the window under **Settings**.
- **Updates:** The program tells you about new versions and installs them with one click. **Look for updates** in the menu of the tray icon checks right away. Under **Help → About SofaSwitch** you can also choose earlier ones.
- **Privacy:** On start, the program asks GitHub for a new version at most every six hours. You can turn this off under **Settings**. Otherwise it does not go online, and your scenes stay on your computer. If you share `settings.json`, for example with a bug report, it contains not only scenes and program paths but also names and identifiers of your devices. For controllers, these include the Bluetooth address or serial number, on Linux also the serial number of displays and the Bluetooth address or serial number of sound devices. On Windows, displays are listed with model and port, and sound devices with a number assigned by Windows.
- **Command line:** `--help` lists everything the program accepts, `--version` shows the version.
- **Uninstall:** on Windows under **Settings → Apps**, on Ubuntu, Debian and Mint with `sudo apt remove sofaswitch`, on Fedora with `sudo dnf remove sofaswitch`, on openSUSE with `sudo zypper remove sofaswitch`. Without installation: turn off **Start with Windows** or **Start at login** in the settings of the program and delete the file. The settings stay in `%APPDATA%\SofaSwitch`, on Linux in `~/.config/sofaswitch`.

## Screenshots

<table>
<tr>
<td width="50%" align="center"><img src="packaging/screen.png" alt="Three scenes with displays, sound and hotkeys, one of them is active"><br><b>All scenes at a glance</b><br>See what is active, what turns on and off, and which hotkey leads where.</td>
<td width="50%" align="center"><img src="packaging/scene.png" alt="Dialog of a scene for choosing displays and arranging them with mouse or keyboard"><br><b>Set up in a minute</b><br>Choose displays, arrange them with mouse or keyboard, pick the sound, done.</td>
</tr>
</table>

---

[Deutsch](README.de.md) · [MIT License](LICENSE) · [Licenses of the libraries](../../releases/latest/download/LIZENZEN.txt) · [Report a bug](../../issues) · [Report a security issue](SECURITY.md) · [Contribute](CONTRIBUTING.md) · [More software](https://dcbexter.github.io/en/)
