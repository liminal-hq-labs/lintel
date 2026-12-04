#!/usr/bin/env python3
# A stand-in for the XDG desktop portal's Settings interface, whose values a test changes live.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Owns org.freedesktop.portal.Desktop on the session bus and answers Settings.ReadAll and
# Settings.Read from a table. Commands arrive on standard input, one per line, and each emits the
# portal's SettingChanged signal for what it changed:
#   scheme dark|light|none        org.freedesktop.appearance color-scheme
#   accent R G B                  accent-color, each 0 to 255
#   contrast more|normal          contrast
#   motion reduced|normal         reduced-motion
#   scale FACTOR                  org.gnome.desktop.interface text-scaling-factor
#   layout BUTTON-LAYOUT          org.gnome.desktop.wm.preferences button-layout, such as close:
#   dblclick ACTION               action-double-click-titlebar
#   quit                          leave
# It only runs on the private session bus of `session.sh` (LINTEL_SHELL_RUN set): the real portal
# that bus activated is stopped (it is that bus's own child) so this one can own the name; on the
# desktop's own bus it refuses.
# It prints "ready" once the name is owned, and "ok" after each command.

import os
import signal
import sys
import time

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

APPEARANCE = "org.freedesktop.appearance"
INTERFACE = "org.gnome.desktop.interface"
WM = "org.gnome.desktop.wm.preferences"
SETTINGS = "org.freedesktop.portal.Settings"


class Portal(dbus.service.Object):
	def __init__(self, bus):
		super().__init__(bus, "/org/freedesktop/portal/desktop")
		self.values = {
			APPEARANCE: {
				"color-scheme": dbus.UInt32(2),
				"contrast": dbus.UInt32(0),
				"reduced-motion": dbus.UInt32(0),
			},
			INTERFACE: {"text-scaling-factor": dbus.Double(1.0)},
			WM: {
				"button-layout": dbus.String("appmenu:minimize,maximize,close"),
				"action-double-click-titlebar": dbus.String("toggle-maximize"),
			},
		}

	@dbus.service.method(SETTINGS, in_signature="as", out_signature="a{sa{sv}}")
	def ReadAll(self, namespaces):
		wanted = [str(name) for name in namespaces]
		return {
			namespace: dbus.Dictionary(keys, signature="sv")
			for namespace, keys in self.values.items()
			if not wanted or namespace in wanted
		}

	@dbus.service.method(SETTINGS, in_signature="ss", out_signature="v")
	def Read(self, namespace, key):
		return self.values[str(namespace)][str(key)]

	@dbus.service.signal(SETTINGS, signature="ssv")
	def SettingChanged(self, namespace, key, value):
		pass

	def put(self, namespace, key, value):
		self.values[namespace][key] = value
		self.SettingChanged(namespace, key, value)


def command(portal, line):
	words = line.split()
	if not words:
		return True
	name, args = words[0], words[1:]
	if name == "scheme":
		portal.put(APPEARANCE, "color-scheme", dbus.UInt32({"dark": 1, "light": 2, "none": 0}[args[0]]))
	elif name == "accent":
		red, green, blue = (int(part) / 255 for part in args)
		portal.put(APPEARANCE, "accent-color", dbus.Struct((red, green, blue), signature="ddd"))
	elif name == "contrast":
		portal.put(APPEARANCE, "contrast", dbus.UInt32(1 if args[0] == "more" else 0))
	elif name == "motion":
		portal.put(APPEARANCE, "reduced-motion", dbus.UInt32(1 if args[0] == "reduced" else 0))
	elif name == "scale":
		portal.put(INTERFACE, "text-scaling-factor", dbus.Double(float(args[0])))
	elif name == "layout":
		portal.put(WM, "button-layout", dbus.String(args[0]))
	elif name == "dblclick":
		portal.put(WM, "action-double-click-titlebar", dbus.String(args[0]))
	elif name == "quit":
		return False
	else:
		print(f"unknown command {name}", file=sys.stderr)
	print("ok", flush=True)
	return True


def take_the_name(bus):
	name = "org.freedesktop.portal.Desktop"
	address = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "")
	if not os.environ.get("LINTEL_SHELL_RUN") or f"/run/user/{os.getuid()}/bus" in address:
		sys.exit("refusing to replace a portal outside the private test session")
	if bus.name_has_owner(name):
		daemon = bus.get_object("org.freedesktop.DBus", "/org/freedesktop/DBus")
		pid = int(daemon.GetConnectionUnixProcessID(name, dbus_interface="org.freedesktop.DBus"))
		os.kill(pid, signal.SIGTERM)
		for _ in range(50):
			if not bus.name_has_owner(name):
				break
			time.sleep(0.1)
	return dbus.service.BusName(name, bus, do_not_queue=True)


def main():
	dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
	bus = dbus.SessionBus()
	name = take_the_name(bus)  # noqa: F841 - held for the life of the process
	portal = Portal(bus)
	loop = GLib.MainLoop()

	def on_input(source, condition):
		line = sys.stdin.readline()
		if not line or not command(portal, line.strip()):
			loop.quit()
			return False
		return True

	GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, on_input)
	print("ready", flush=True)
	loop.run()


main()
