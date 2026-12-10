"""A private D-Bus FileChooser fixture for the installed Flatpak test."""

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib


class FileChooser(dbus.service.Object):
    @dbus.service.method(
        "org.freedesktop.portal.FileChooser",
        in_signature="ssa{sv}",
        out_signature="o",
        sender_keyword="sender",
    )
    def OpenFile(self, parent_window, title, options, sender=None):
        assert parent_window == ""
        assert title == "Open video"
        assert not options["multiple"]
        assert not options["directory"]
        token = options["handle_token"]
        sender_path = sender.removeprefix(":").replace(".", "_")
        path = f"/org/freedesktop/portal/desktop/request/{sender_path}/{token}"
        response = dbus.lowlevel.SignalMessage(
            path, "org.freedesktop.portal.Request", "Response"
        )
        response.set_destination(sender)
        response.append(
            dbus.UInt32(0),
            {"uris": dbus.Array(["file:///tmp/video-player-chooser-fixture.mkv"], signature="s")},
            signature="ua{sv}",
        )
        self.connection.send_message(response)
        return dbus.ObjectPath(path)


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus, do_not_queue=True)
chooser = FileChooser(name, "/org/freedesktop/portal/desktop")
print("FileChooser fixture ready", flush=True)
GLib.MainLoop().run()
