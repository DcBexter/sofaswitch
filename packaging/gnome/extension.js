// Nimmt nach einem Szenenwechsel Fenster und Mauszeiger mit. GNOME erlaubt das unter Wayland nur Erweiterungen.
// Das Programm ruft sie über D-Bus auf (src/linux/gnome.rs), von selbst tut sie nichts.
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const NAME = 'io.github.dcbexter.Szenenwechsel.Gnome';
const PATH = '/io/github/dcbexter/Szenenwechsel/Gnome';
// Ein Monitor steht hier für seine linke obere Ecke.
const INTERFACE = `<node><interface name="${NAME}">
  <method name="MoveWindows">
    <arg type="(ii)" direction="in" name="from"/>
    <arg type="(ii)" direction="in" name="to"/>
  </method>
  <method name="MovePointer">
    <arg type="i" direction="in" name="x"/>
    <arg type="i" direction="in" name="y"/>
  </method>
</interface></node>`;

const TYPES = [Meta.WindowType.NORMAL, Meta.WindowType.DIALOG, Meta.WindowType.UTILITY];

function monitorAt([x, y]) {
    for (let index = 0; index < global.display.get_n_monitors(); index++) {
        const area = global.display.get_monitor_geometry(index);
        if (area.x === x && area.y === y)
            return index;
    }
    throw new Error(`Kein Monitor bei ${x}, ${y}`);
}

// etwas mehr als ein Rahmen oder eine Leiste
const NEAR = 48;

function isNear(one, two) {
    return ['x', 'y', 'width', 'height'].every(side => Math.abs(one[side] - two[side]) <= NEAR);
}

class Service {
    // Wo ein Fenster stand, bevor es mit umzog, und wohin es kam. Mit Leisten mal hier und mal dort gerechnet, würde es
    // bei jedem Hin und Her ein Stück wandern.
    _origins = new WeakMap();

    MoveWindows(from, to) {
        const [source, target] = [monitorAt(from), monitorAt(to)];
        if (source === target)
            return;
        for (const {meta_window: window} of global.get_window_actors()) {
            // ohne die Symbole auf dem Schreibtisch, sie sind auch ein Fenster
            if (TYPES.includes(window.get_window_type()) && !window.is_skip_taskbar() && window.get_monitor() === source)
                this._move(window, `${from}`, `${to}`, target);
        }
    }

    _move(window, from, to, target) {
        const area = window.get_frame_rect();
        const origin = this._origins.get(window);
        window.move_to_monitor(target);
        if (window.maximized_horizontally || window.maximized_vertically || window.is_fullscreen())
            return;
        // nur wenn es seitdem niemand bewegt hat
        if (origin?.screen === to && isNear(origin.sent, area)) {
            const {x, y, width, height} = origin.area;
            window.move_resize_frame(false, x, y, width, height);
        }
        this._origins.set(window, {screen: from, area, sent: window.get_frame_rect()});
    }

    MovePointer(x, y) {
        // bis GNOME 47 nur auf dem zweiten Weg
        const backend = global.stage.get_context?.().get_backend?.() ?? Clutter.get_default_backend();
        backend.get_default_seat().warp_pointer(x, y);
    }
}

export default class SzenenwechselExtension extends Extension {
    enable() {
        this._service = Gio.DBusExportedObject.wrapJSObject(INTERFACE, new Service());
        this._service.export(Gio.DBus.session, PATH);
        this._owner = Gio.bus_own_name_on_connection(Gio.DBus.session, NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        Gio.bus_unown_name(this._owner);
        this._service.unexport();
        this._owner = this._service = null;
    }
}
