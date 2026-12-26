"""Small XDG GlobalShortcuts portal adapter. All recorder actions stay in Rust."""
import json
import sys
import uuid
import dbus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
try:
    registry = dbus.Interface(bus.get_object("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop"), "org.freedesktop.host.portal.Registry")
    registry.Register("io.clipforge.ClipForge", dbus.Dictionary({}, signature="sv"))
except dbus.DBusException:
    pass
portal = dbus.Interface(
    bus.get_object("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop"),
    "org.freedesktop.portal.GlobalShortcuts",
)
loop = GLib.MainLoop()
session = None
requests = {}
pressed = set()

def emit(kind, value):
    print(json.dumps({"kind": kind, "value": value}), flush=True)

def token():
    return "mangoclips_" + uuid.uuid4().hex

def response(code, results, path=None):
    global session
    stage = requests.pop(str(path), None)
    if stage is None:
        return
    if code != 0:
        emit("error", "Desktop shortcut request was declined.")
        loop.quit()
        return
    if stage == "create":
        session = str(results["session_handle"])
        try:
            shortcuts = dbus.Array([
                ("save", {"description": dbus.String("Save MangoClips replay"), "preferred_trigger": dbus.String(sys.argv[1])}),
                ("long-toggle", {"description": dbus.String("Start/stop MangoClips long recording"), "preferred_trigger": dbus.String(sys.argv[2])}),
            ], signature="(sa{sv})")
            request = portal.BindShortcuts(dbus.ObjectPath(session), shortcuts, "", {"handle_token": token()})
            requests[str(request)] = "bind"
        except dbus.DBusException as error:
            emit("error", str(error))
            loop.quit()
    elif stage == "bind":
        bound = dict(results.get("shortcuts", []))
        if "save" in bound and "long-toggle" in bound:
            emit("bound", " / ".join(str(bound[key].get("trigger_description", key)) for key in ("save", "long-toggle")))
        else:
            emit("error", "The desktop did not grant both shortcuts. Use the command fallback.")
            loop.quit()

def activated(handle, shortcut, timestamp, options):
    if str(handle) == session and shortcut in ("save", "long-toggle") and shortcut not in pressed:
        pressed.add(shortcut)
        emit("action", str(shortcut))

def deactivated(handle, shortcut, timestamp, options):
    if str(handle) == session:
        pressed.discard(shortcut)

bus.add_signal_receiver(response, signal_name="Response", dbus_interface="org.freedesktop.portal.Request", path_keyword="path")
bus.add_signal_receiver(activated, signal_name="Activated", dbus_interface="org.freedesktop.portal.GlobalShortcuts")
bus.add_signal_receiver(deactivated, signal_name="Deactivated", dbus_interface="org.freedesktop.portal.GlobalShortcuts")
try:
    request = portal.CreateSession({"handle_token": token(), "session_handle_token": token()})
    requests[str(request)] = "create"
    loop.run()
except Exception as error:
    emit("error", str(error))
