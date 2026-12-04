#!/usr/bin/env python3
# Sets the private headless mutter's one virtual monitor to a scale, through DisplayConfig.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: scale.py SCALE   (for example 1.25; the monitor offers 1, 1.25, 1.333, 1.667 and 2). Only the
# private session's D-Bus (from `source $LINTEL_SHELL_RUN/env`) is used, never the desktop's.

import sys

import dbus

wanted = float(sys.argv[1])
bus = dbus.SessionBus()
config = dbus.Interface(
	bus.get_object("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig"),
	"org.gnome.Mutter.DisplayConfig",
)
serial, monitors, _logical, _props = config.GetCurrentState()
connector = str(monitors[0][0][0])
mode = next(m for m in monitors[0][1] if m[6].get("is-current"))
scales = [float(s) for s in mode[5]]
scale = min(scales, key=lambda s: abs(s - wanted))
# method 1: temporary, so nothing is saved.
config.ApplyMonitorsConfig(
	serial,
	1,
	[(0, 0, dbus.Double(scale), dbus.UInt32(0), True, [(connector, str(mode[0]), {})])],
	{},
)
print(scale)
