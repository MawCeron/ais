// D-Bus side of the AIS Linux backend (spec §5.1). Runs inside GNOME
// Shell, where Mutter lets us do what a Wayland client can't: move a
// window to a monitor and keep it above everything (ADR-003).
import Gio from 'gi://Gio';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'org.attentioninterrupt.Shell';
const OBJECT_PATH = '/org/attentioninterrupt/Shell';
const ERROR_NOT_FOUND = 'org.attentioninterrupt.Shell.Error.NotFound';
const ERROR_INVALID = 'org.freedesktop.DBus.Error.InvalidArgs';

const IFACE_XML = `
<node>
  <interface name="org.attentioninterrupt.Shell">
    <method name="Pin">
      <arg type="u" direction="in" name="pid"/>
      <arg type="i" direction="in" name="monitor_index"/>
    </method>
    <method name="Unpin">
      <arg type="u" direction="in" name="pid"/>
    </method>
    <method name="ListMonitors">
      <arg type="a(iuuii)" direction="out" name="monitors"/>
    </method>
  </interface>
</node>`;

class ShellService {
    constructor() {
        // MetaWindow -> 'unmanaged' handler id. A pin lives exactly as long
        // as its window: if the overlay process dies, its windows are
        // unmanaged and the pin (and the Overview block) go with them.
        this._pinned = new Map();
        // FR-8: no escaping through the Overview while anything is pinned.
        this._overviewId = Main.overview.connect('showing', () => {
            if (this._pinned.size > 0)
                Main.overview.hide();
        });
    }

    PinAsync([pid, monitorIndex], invocation) {
        if (monitorIndex < 0 || monitorIndex >= global.display.get_n_monitors()) {
            invocation.return_dbus_error(ERROR_INVALID, `no monitor ${monitorIndex}`);
            return;
        }
        // The overlay titles each of its windows per monitor (overlay.rs).
        const title = `ais-overlay-${monitorIndex}`;
        const win = global.get_window_actors()
            .map(actor => actor.get_meta_window())
            .find(w => w.get_pid() === pid && w.get_title() === title);
        if (!win) {
            // Expected while the window is still being mapped; the caller retries.
            invocation.return_dbus_error(ERROR_NOT_FOUND, `no window "${title}" for pid ${pid}`);
            return;
        }

        win.move_to_monitor(monitorIndex);
        win.make_fullscreen();
        win.make_above();
        win.stick(); // visible on every workspace, so switching workspace doesn't escape it
        if (!this._pinned.has(win))
            this._pinned.set(win, win.connect('unmanaged', () => this._pinned.delete(win)));
        Main.overview.hide();
        Main.activateWindow(win);
        invocation.return_value(null);
    }

    Unpin(pid) {
        for (const [win, handlerId] of this._pinned) {
            if (win.get_pid() !== pid)
                continue;
            win.disconnect(handlerId);
            win.unstick();
            win.unmake_above();
            this._pinned.delete(win);
        }
    }

    ListMonitors() {
        const monitors = [];
        for (let i = 0; i < global.display.get_n_monitors(); i++) {
            const {x, y, width, height} = global.display.get_monitor_geometry(i);
            monitors.push([i, width, height, x, y]);
        }
        return monitors;
    }

    destroy() {
        Main.overview.disconnect(this._overviewId);
        for (const [win, handlerId] of this._pinned) {
            win.disconnect(handlerId);
            win.unstick();
            win.unmake_above();
        }
        this._pinned.clear();
    }
}

export default class AisExtension extends Extension {
    enable() {
        this._service = new ShellService();
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE_XML, this._service);
        // NFR-6: session bus only.
        this._dbus.export(Gio.DBus.session, OBJECT_PATH);
        this._nameId = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        Gio.bus_unown_name(this._nameId);
        this._dbus.unexport();
        this._service.destroy();
        this._nameId = 0;
        this._dbus = null;
        this._service = null;
    }
}
