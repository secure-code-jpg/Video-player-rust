"""A private D-Bus FileChooser fixture for the installed Flatpak test."""

import os
from pathlib import Path
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib


def document_uri(bus, source):
    service = "org.freedesktop.portal.Documents"
    documents = dbus.Interface(
        bus.get_object(service, "/org/freedesktop/portal/documents"), service
    )
    mount = Path(os.fsdecode(bytes(documents.GetMountPoint()).rstrip(b"\0")))
    descriptor = os.open(source, os.O_PATH | os.O_CLOEXEC)
    try:
        document_id = documents.Add(dbus.types.UnixFd(descriptor), False, False)
    finally:
        os.close(descriptor)
    documents.GrantPermissions(
        document_id, "io.github.secure_code_jpg.VideoPlayer", ["read"]
    )
    assert (mount / document_id / source.name).is_file()
    # Flatpak binds the app's document view at this path, regardless of the host runtime directory.
    return (Path("/run/flatpak/doc") / document_id / source.name).as_uri()


class FileChooser(dbus.service.Object):
    def __init__(self, name, uri):
        super().__init__(name, "/org/freedesktop/portal/desktop")
        self.uri = uri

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
            {"uris": dbus.Array([self.uri], signature="s")},
            signature="ua{sv}",
        )
        self.connection.send_message(response)
        print("OpenFile fixture request", flush=True)
        return dbus.ObjectPath(path)


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus, do_not_queue=True)
uri = (
    document_uri(bus, Path(sys.argv[1]))
    if len(sys.argv) > 1
    else "file:///tmp/video-player-chooser-fixture.mkv"
)
chooser = FileChooser(name, uri)
print("FileChooser fixture ready", flush=True)
GLib.MainLoop().run()
