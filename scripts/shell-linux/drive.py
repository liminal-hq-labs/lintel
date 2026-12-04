#!/usr/bin/env python3
# Drives a private headless mutter through its RemoteDesktop D-Bus API: real pointer and key input.
# Carried from the shell spike (spike/shell, tools/linux/drive.py).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Reads commands from stdin, one per line:
#   goto X Y        move the pointer to screen position X Y (it homes to 0,0 first, then moves relative)
#   move DX DY      move relative, in steps
#   down | up       left button
#   click           left button down and up
#   rightclick      right button down and up
#   wheel N         scroll the wheel N notches (positive is down)
#   key NAME        press and release a keysym by name, for example Tab, Return, a
#   keydown NAME | keyup NAME
#   type TEXT       press each character
#   sleep SECONDS
#   run COMMAND...  run a shell command (for example a window probe) and print its output

import subprocess
import sys
import time

import dbus
import gi

gi.require_version("Gdk", "4.0")
from gi.repository import Gdk  # noqa: E402

BUTTON_LEFT = 272
BUTTON_RIGHT = 273


def keysym(name):
	value = Gdk.keyval_from_name(name)
	if value == 0:
		raise SystemExit(f"unknown keysym {name!r}")
	return value


def main():
	bus = dbus.SessionBus()
	remote = bus.get_object("org.gnome.Mutter.RemoteDesktop", "/org/gnome/Mutter/RemoteDesktop")
	session_path = remote.CreateSession(dbus_interface="org.gnome.Mutter.RemoteDesktop")
	session = bus.get_object("org.gnome.Mutter.RemoteDesktop", session_path)
	iface = dbus.Interface(session, "org.gnome.Mutter.RemoteDesktop.Session")
	iface.Start()
	time.sleep(0.5)
	# The first key of a new session is dropped by mutter: send a harmless one.
	iface.NotifyKeyboardKeysym(dbus.UInt32(keysym("Shift_R")), True)
	time.sleep(0.1)
	iface.NotifyKeyboardKeysym(dbus.UInt32(keysym("Shift_R")), False)
	time.sleep(0.4)

	def relative(dx, dy):
		iface.NotifyPointerMotionRelative(float(dx), float(dy))

	def goto(x, y):
		for _ in range(8):
			relative(-400, -400)
			time.sleep(0.01)
		move(x, y)

	def move(dx, dy, steps=12):
		for _ in range(steps):
			relative(dx / steps, dy / steps)
			time.sleep(0.015)

	def key(name, state):
		iface.NotifyKeyboardKeysym(dbus.UInt32(keysym(name)), state)

	for line in sys.stdin:
		parts = line.strip().split(None, 1)
		if not parts or parts[0].startswith("#"):
			continue
		command, rest = parts[0], (parts[1] if len(parts) > 1 else "")
		if command == "goto":
			x, y = rest.split()
			goto(float(x), float(y))
		elif command == "move":
			dx, dy = rest.split()
			move(float(dx), float(dy))
		elif command == "down":
			iface.NotifyPointerButton(dbus.Int32(BUTTON_LEFT), True)
		elif command == "up":
			iface.NotifyPointerButton(dbus.Int32(BUTTON_LEFT), False)
		elif command == "click":
			iface.NotifyPointerButton(dbus.Int32(BUTTON_LEFT), True)
			time.sleep(0.05)
			iface.NotifyPointerButton(dbus.Int32(BUTTON_LEFT), False)
		elif command == "rightclick":
			iface.NotifyPointerButton(dbus.Int32(BUTTON_RIGHT), True)
			time.sleep(0.05)
			iface.NotifyPointerButton(dbus.Int32(BUTTON_RIGHT), False)
		elif command == "wheel":
			notches = int(rest)
			for _ in range(abs(notches)):
				iface.NotifyPointerAxisDiscrete(dbus.UInt32(0), dbus.Int32(1 if notches > 0 else -1))
				time.sleep(0.05)
		elif command == "key":
			key(rest, True)
			time.sleep(0.08)
			key(rest, False)
		elif command == "keydown":
			key(rest, True)
		elif command == "keyup":
			key(rest, False)
		elif command == "type":
			for char in rest:
				name = {" ": "space"}.get(char, char)
				key(name, True)
				time.sleep(0.08)
				key(name, False)
				time.sleep(0.08)
		elif command == "sleep":
			time.sleep(float(rest))
		elif command == "run":
			print(subprocess.run(rest, shell=True, capture_output=True, text=True).stdout.strip(), flush=True)
		else:
			raise SystemExit(f"unknown command {command!r}")
		time.sleep(0.1)
	iface.Stop()


main()
