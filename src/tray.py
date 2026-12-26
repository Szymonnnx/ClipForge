"""Small StatusNotifierItem adapter for desktop environments with a tray."""
import os
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
ITEM = 'org.kde.StatusNotifierItem'
PROPERTIES = 'org.freedesktop.DBus.Properties'
MENU = 'com.canonical.dbusmenu'

class Menu(dbus.service.Object):
    @dbus.service.method(MENU, in_signature='iias', out_signature='u(ia{sv}av)')
    def GetLayout(self, parent_id, recursion_depth, property_names):
        nodes = [dbus.Struct((dbus.Int32(1), dbus.Dictionary({'label': 'Open MangoClips'}, signature='sv'), dbus.Array([], signature='v'))), dbus.Struct((dbus.Int32(2), dbus.Dictionary({'label': 'Quit MangoClips'}, signature='sv'), dbus.Array([], signature='v')))]
        return dbus.UInt32(1), dbus.Struct((dbus.Int32(0), dbus.Dictionary({}, signature='sv'), dbus.Array(nodes, signature='v')))

    @dbus.service.method(MENU, in_signature='i', out_signature='b')
    def AboutToShow(self, item_id):
        return False

    @dbus.service.method(MENU, in_signature='isvu', out_signature='')
    def Event(self, item_id, event_id, data, timestamp):
        if event_id == 'clicked':
            print('open' if item_id == 1 else 'quit' if item_id == 2 else '', flush=True)

    @dbus.service.method(PROPERTIES, in_signature='s', out_signature='a{sv}')
    def GetAll(self, interface):
        return {'Version': dbus.UInt32(3), 'Status': 'normal', 'TextDirection': 'ltr', 'IconThemePath': dbus.Array([], signature='s')}

class Item(dbus.service.Object):
    def properties(self):
        return {'Category': 'ApplicationStatus', 'Id': 'mangoclips', 'Title': 'MangoClips', 'Status': 'Active', 'IconName': 'mangoclips', 'Menu': dbus.ObjectPath('/Menu'), 'ItemIsMenu': dbus.Boolean(False), 'WindowId': dbus.Int32(0), 'ToolTip': dbus.Struct(('mangoclips', dbus.Array([], signature='(iiay)'), 'MangoClips', 'Gaming clips and activity'))}

    @dbus.service.method(PROPERTIES, in_signature='s', out_signature='a{sv}')
    def GetAll(self, interface):
        return self.properties() if interface == ITEM else {}

    @dbus.service.method(PROPERTIES, in_signature='ss', out_signature='v')
    def Get(self, interface, name):
        return self.properties()[name]

    @dbus.service.method(ITEM, in_signature='ii', out_signature='')
    def Activate(self, x, y):
        print('open', flush=True)

    @dbus.service.method(ITEM, in_signature='ii', out_signature='')
    def SecondaryActivate(self, x, y):
        print('open', flush=True)

    @dbus.service.method(ITEM, in_signature='ii', out_signature='')
    def ContextMenu(self, x, y):
        print('open', flush=True)

    @dbus.service.method(ITEM, in_signature='is', out_signature='')
    def Scroll(self, delta, orientation):
        pass

try:
    bus = dbus.SessionBus()
    name = 'org.kde.StatusNotifierItem-%d-1' % os.getpid()
    service = dbus.service.BusName(name, bus)
    item = Item(service, '/StatusNotifierItem')
    menu = Menu(service, '/Menu')
    watcher = dbus.Interface(bus.get_object('org.kde.StatusNotifierWatcher', '/StatusNotifierWatcher'), 'org.kde.StatusNotifierWatcher')
    watcher.RegisterStatusNotifierItem(name)
    print('ready', flush=True)
    GLib.MainLoop().run()
except Exception:
    print('System tray unavailable. Use mangoclips open.', flush=True)
