#!/usr/bin/env python3
# Captures one frame of the private headless mutter's virtual monitor to a PNG, through its ScreenCast
# D-Bus API and a private PipeWire daemon (started by `session.sh start`). Usage: capture.py OUT.png
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

import subprocess
import sys

import dbus
import dbus.mainloop.glib
from gi.repository import GLib

out = sys.argv[1]
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
loop = GLib.MainLoop()
screencast = bus.get_object("org.gnome.Mutter.ScreenCast", "/org/gnome/Mutter/ScreenCast")
session_path = screencast.CreateSession({}, dbus_interface="org.gnome.Mutter.ScreenCast")
session = bus.get_object("org.gnome.Mutter.ScreenCast", session_path)
session_iface = dbus.Interface(session, "org.gnome.Mutter.ScreenCast.Session")
stream_path = session_iface.RecordMonitor("Meta-0", {"cursor-mode": dbus.UInt32(0)})
stream = bus.get_object("org.gnome.Mutter.ScreenCast", stream_path)
state = {"node": None}


def on_added(node_id):
	state["node"] = int(node_id)
	loop.quit()


stream.connect_to_signal("PipeWireStreamAdded", on_added, dbus_interface="org.gnome.Mutter.ScreenCast.Stream")
session_iface.Start()
GLib.timeout_add_seconds(10, loop.quit)
loop.run()
if state["node"] is None:
	sys.exit("no PipeWire stream appeared")
result = subprocess.run(
	[
		"gst-launch-1.0", "-q", "pipewiresrc", f"path={state['node']}", "num-buffers=1", "!", "videoconvert", "!",
		"pngenc", "snapshot=true", "!", "filesink", f"location={out}",
	],
	capture_output=True,
	text=True,
	timeout=20,
)
session_iface.Stop()
if result.returncode != 0:
	sys.exit(result.stderr)
