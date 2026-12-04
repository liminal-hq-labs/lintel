// Tests of the Linux appearance reader: fixtures for each source, and fake tools for the watcher.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::mpsc;

use super::*;

/// A machine that answers from a table: which tool call prints what, which variables and files exist.
#[derive(Default)]
struct Fake {
	vars: HashMap<String, String>,
	tools: Mutex<HashMap<String, Result<String, String>>>,
	files: Mutex<HashMap<String, String>>,
}

impl Fake {
	fn desktop(name: &str) -> Fake {
		let mut fake = Fake::default();
		fake.vars.insert("XDG_CURRENT_DESKTOP".into(), name.into());
		fake
	}

	fn tool(self, call: &str, output: &str) -> Fake {
		self.tools
			.lock()
			.unwrap()
			.insert(call.to_string(), Ok(output.to_string()));
		self
	}

	fn portal(self, reply: &str) -> Fake {
		self.tool(&format!("gdbus {}", PORTAL_READ.join(" ")), reply)
	}

	fn gsettings(self, schema: &str, key: &str, value: &str) -> Fake {
		self.tool(&format!("gsettings get {schema} {key}"), value)
	}

	fn file(self, name: &str, text: &str) -> Fake {
		self.files
			.lock()
			.unwrap()
			.insert(name.to_string(), text.to_string());
		self
	}
}

impl Env for Fake {
	fn var(&self, name: &str) -> Option<String> {
		self.vars.get(name).cloned()
	}

	fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
		let call = format!("{program} {}", args.join(" "));
		self.tools
			.lock()
			.unwrap()
			.get(&call)
			.cloned()
			.unwrap_or_else(|| Err(format!("{program}: not found")))
	}

	fn config_file(&self, name: &str) -> Option<String> {
		self.files.lock().unwrap().get(name).cloned()
	}
}

const GNOME_PORTAL: &str = "({'org.freedesktop.appearance': {'color-scheme': <uint32 1>, \
	'accent-color': <(0.2078, 0.5176, 0.8941)>, 'contrast': <uint32 1>, 'reduced-motion': <uint32 0>}, \
	'org.gnome.desktop.wm.preferences': {'button-layout': <'appmenu:minimize,maximize,close'>, \
	'action-double-click-titlebar': <'toggle-maximize'>, 'action-middle-click-titlebar': <'none'>, \
	'action-right-click-titlebar': <'menu'>}, 'org.gnome.desktop.interface': \
	{'text-scaling-factor': <1.25>, 'enable-animations': <true>}},)";

#[test]
fn gnome_through_the_portal_gives_everything() {
	let appearance = read_with(&Fake::desktop("ubuntu:GNOME").portal(GNOME_PORTAL));
	assert_eq!(appearance.scheme, Some(Scheme::Dark));
	assert_eq!(appearance.accent, Some([53, 132, 228]));
	assert!(appearance.high_contrast);
	assert!(!appearance.reduced_motion);
	assert_eq!(appearance.text_scale, 1.25);
	assert_eq!(
		appearance.button_layout,
		Some(ButtonLayoutSetting::Gnome(
			"appmenu:minimize,maximize,close".into()
		))
	);
	let actions = appearance.titlebar_actions.expect("actions");
	assert_eq!(actions.double_click, "toggle-maximize");
	assert_eq!(actions.middle_click, "none");
	assert_eq!(actions.right_click, "menu");
}

#[test]
fn the_portal_saying_no_preference_is_no_preference_even_if_gsettings_disagrees() {
	let portal = "({'org.freedesktop.appearance': {'color-scheme': <uint32 0>}},)";
	let fake =
		Fake::desktop("GNOME")
			.portal(portal)
			.gsettings(INTERFACE, "color-scheme", "'prefer-dark'");
	assert_eq!(read_with(&fake).scheme, None);
}

#[test]
fn reduced_motion_comes_from_the_portal_or_from_animations_being_off() {
	let portal = "({'org.freedesktop.appearance': {'reduced-motion': <uint32 1>}},)";
	assert!(read_with(&Fake::desktop("GNOME").portal(portal)).reduced_motion);
	let off = "({'org.gnome.desktop.interface': {'enable-animations': <false>}},)";
	assert!(read_with(&Fake::desktop("GNOME").portal(off)).reduced_motion);
}

#[test]
fn gnome_without_a_portal_falls_back_to_gsettings() {
	let fake = Fake::desktop("GNOME")
		.gsettings(INTERFACE, "color-scheme", "'prefer-light'")
		.gsettings(INTERFACE, "accent-color", "'purple'")
		.gsettings(INTERFACE, "enable-animations", "false")
		.gsettings(INTERFACE, "text-scaling-factor", "1.5")
		.gsettings(A11Y, "high-contrast", "true")
		.gsettings(WM, "button-layout", "':minimize,maximize,close'")
		.gsettings(WM, "action-double-click-titlebar", "'minimize'");
	let appearance = read_with(&fake);
	assert_eq!(appearance.scheme, Some(Scheme::Light));
	assert_eq!(appearance.accent, Some([0x91, 0x41, 0xac]));
	assert!(appearance.reduced_motion);
	assert_eq!(appearance.text_scale, 1.5);
	assert!(appearance.high_contrast);
	assert_eq!(
		appearance.button_layout,
		Some(ButtonLayoutSetting::Gnome(
			":minimize,maximize,close".into()
		))
	);
	let actions = appearance.titlebar_actions.expect("actions");
	assert_eq!(actions.double_click, "minimize");
	assert_eq!(
		actions.middle_click, "lower",
		"an absent key keeps the stock action"
	);
}

#[test]
fn kde_reads_its_own_files() {
	let fake = Fake::desktop("KDE")
		.file(
			"kwinrc",
			"[org.kde.kdecoration2]\nButtonsOnLeft=M\nButtonsOnRight=IAX\n[Windows]\nTitlebarDoubleClickCommand=Shade\n",
		)
		.file(
			"kdeglobals",
			"[Colors:Window]\nBackgroundNormal=252,252,252\n[General]\nAccentColor=61,174,233\n[KDE]\nAnimationDurationFactor=0\n",
		)
		.file("kcmfonts", "[General]\nforceFontDPI=120\n")
		// gsettings must not be asked on KDE.
		.gsettings(INTERFACE, "color-scheme", "'prefer-dark'");
	let appearance = read_with(&fake);
	assert_eq!(appearance.scheme, Some(Scheme::Light));
	assert_eq!(appearance.accent, Some([61, 174, 233]));
	assert!(appearance.reduced_motion);
	assert_eq!(appearance.text_scale, 1.25);
	assert!(!appearance.high_contrast);
	assert_eq!(
		appearance.button_layout,
		Some(ButtonLayoutSetting::Kde {
			left: "M".into(),
			right: "IAX".into()
		})
	);
	assert_eq!(
		appearance.titlebar_actions.expect("actions").double_click,
		"toggle-shade"
	);
}

#[test]
fn kde_with_no_kwinrc_has_kwins_default_layout() {
	let appearance = read_with(&Fake::desktop("KDE"));
	assert_eq!(
		appearance.button_layout,
		Some(ButtonLayoutSetting::Kde {
			left: layout::KDE_DEFAULT_LEFT.into(),
			right: layout::KDE_DEFAULT_RIGHT.into()
		})
	);
	assert_eq!(appearance.scheme, None);
}

#[test]
fn kde_portal_values_win_over_its_files() {
	let portal = "({'org.freedesktop.appearance': {'color-scheme': <uint32 1>}},)";
	let fake = Fake::desktop("KDE").portal(portal).file(
		"kdeglobals",
		"[Colors:Window]\nBackgroundNormal=252,252,252\n",
	);
	assert_eq!(read_with(&fake).scheme, Some(Scheme::Dark));
}

#[test]
fn xfce_reads_xfconf() {
	let fake = Fake::desktop("XFCE")
		.tool("xfconf-query -c xfwm4 -p /general/button_layout", "O|HMC")
		.tool(
			"xfconf-query -c xfwm4 -p /general/double_click_action",
			"shade",
		);
	let appearance = read_with(&fake);
	assert_eq!(
		appearance.button_layout,
		Some(ButtonLayoutSetting::Gnome(
			"menu:minimize,maximize,close".into()
		))
	);
	assert_eq!(
		appearance.titlebar_actions.expect("actions").double_click,
		"toggle-shade"
	);
}

#[test]
fn cinnamon_and_mate_use_their_own_schemas() {
	let cinnamon = Fake::desktop("X-Cinnamon").gsettings(
		"org.cinnamon.desktop.wm.preferences",
		"button-layout",
		"'close,minimize,maximize:'",
	);
	assert_eq!(
		read_with(&cinnamon).button_layout,
		Some(ButtonLayoutSetting::Gnome(
			"close,minimize,maximize:".into()
		))
	);
	let mate = Fake::desktop("MATE").gsettings(
		"org.mate.Marco.general",
		"button-layout",
		"'menu:minimize,maximize,close'",
	);
	assert_eq!(
		read_with(&mate).button_layout,
		Some(ButtonLayoutSetting::Gnome(
			"menu:minimize,maximize,close".into()
		))
	);
}

#[test]
fn a_machine_with_no_sources_has_sensible_defaults() {
	for desktop in ["", "GNOME", "KDE", "XFCE", "sway", "MATE", "X-Cinnamon"] {
		let appearance = read_with(&Fake::desktop(desktop));
		let expected = CoreAppearance {
			button_layout: appearance.button_layout.clone(),
			titlebar_actions: appearance.titlebar_actions.clone(),
			..CoreAppearance::default()
		};
		assert_eq!(appearance, expected, "{desktop}");
		if desktop != "KDE" {
			assert_eq!(appearance.button_layout, None, "{desktop}");
			assert_eq!(appearance.titlebar_actions, None, "{desktop}");
		}
	}
}

#[test]
fn garbage_from_a_tool_is_ignored() {
	let fake = Fake::desktop("GNOME")
		.portal("Error: nonsense")
		.gsettings(INTERFACE, "color-scheme", "'plaid'")
		.gsettings(INTERFACE, "text-scaling-factor", "banana")
		.gsettings(WM, "button-layout", "'appmenu:close'");
	let appearance = read_with(&fake);
	assert_eq!(appearance.scheme, None);
	assert_eq!(appearance.text_scale, 1.0);
	assert_eq!(
		appearance.button_layout,
		Some(ButtonLayoutSetting::Gnome("appmenu:close".into()))
	);
}

#[test]
fn desktops_are_named_from_the_first_known_token() {
	assert_eq!(Desktop::from_name("ubuntu:GNOME"), Desktop::Gnome);
	assert_eq!(Desktop::from_name("KDE"), Desktop::Kde);
	assert_eq!(Desktop::from_name("X-Cinnamon"), Desktop::Cinnamon);
	assert_eq!(Desktop::from_name("Budgie:GNOME"), Desktop::Gnome);
	assert_eq!(Desktop::from_name("sway"), Desktop::Unknown);
	assert_eq!(Desktop::from_name(""), Desktop::Unknown);
}

// --- The worker -------------------------------------------------------------------------------

#[test]
fn the_worker_reports_a_change_once_and_ignores_a_repeat() {
	let fake =
		Arc::new(Fake::desktop("GNOME").gsettings(INTERFACE, "color-scheme", "'prefer-light'"));
	let (told, heard) = mpsc::channel();
	let (signals, inbox) = mpsc::channel();
	let env = Arc::clone(&fake);
	let worker = std::thread::spawn(move || {
		let notify: Notify = Box::new(move |appearance| {
			let _ = told.send(appearance);
		});
		let initial = CoreAppearance {
			scheme: Some(Scheme::Light),
			..CoreAppearance::default()
		};
		work(&*env, &inbox, initial, &notify);
	});
	// Nothing changed since the initial reading: a signal says nothing.
	signals.send(Signal::Changed).unwrap();
	assert!(heard.recv_timeout(Duration::from_millis(600)).is_err());
	// The setting changes, with a burst of signals.
	fake.tools.lock().unwrap().insert(
		format!("gsettings get {INTERFACE} color-scheme"),
		Ok("'prefer-dark'".into()),
	);
	for _ in 0..4 {
		signals.send(Signal::Changed).unwrap();
	}
	let changed = heard
		.recv_timeout(Duration::from_secs(2))
		.expect("a change");
	assert_eq!(changed.scheme, Some(Scheme::Dark));
	signals.send(Signal::Changed).unwrap();
	assert!(
		heard.recv_timeout(Duration::from_millis(600)).is_err(),
		"the burst was one read and a repeat is silent"
	);
	signals.send(Signal::Stop).unwrap();
	worker.join().unwrap();
}

// --- Real processes: fake tools on a folder --------------------------------------------------

/// A folder of small shell scripts standing in for `gdbus` and `dbus-monitor`.
struct Tools {
	dir: PathBuf,
}

impl Tools {
	fn new(name: &str) -> Tools {
		let dir =
			std::env::temp_dir().join(format!("lintel-appearance-{name}-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		Tools { dir }
	}

	fn script(&self, name: &str, body: &str) {
		use std::os::unix::fs::PermissionsExt;
		let path = self.dir.join(name);
		std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
		std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
	}

	fn env(&self) -> SystemEnv {
		SystemEnv {
			bin_dir: Some(self.dir.clone()),
			config_home: Some(self.dir.join("config")),
			vars: vec![("XDG_CURRENT_DESKTOP".into(), "GNOME".into())],
		}
	}
}

impl Drop for Tools {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.dir);
	}
}

#[test]
fn a_fake_gdbus_is_read_through_a_real_process() {
	let tools = Tools::new("read");
	tools.script(
		"gdbus",
		&format!("echo \"{}\"", GNOME_PORTAL.replace('"', "\\\"")),
	);
	let appearance = read_with(&tools.env());
	assert_eq!(appearance.scheme, Some(Scheme::Dark));
	assert_eq!(appearance.text_scale, 1.25);
}

#[test]
fn a_changed_setting_arrives_through_a_fake_monitor() {
	let tools = Tools::new("watch");
	let state = tools.dir.join("scheme");
	std::fs::write(&state, "1").unwrap();
	// gdbus prints the portal's answer with the colour scheme the state file holds.
	tools.script(
		"gdbus",
		&format!(
			"echo \"({{'org.freedesktop.appearance': {{'color-scheme': <uint32 $(cat {})>}}}},)\"",
			state.display()
		),
	);
	// dbus-monitor prints noise, then a SettingChanged line once the file flips.
	tools.script(
		"dbus-monitor",
		&format!(
			"echo 'signal member=NameAcquired'; while [ \"$(cat {0})\" = 1 ]; do sleep 0.05; done; echo 'signal time=1 member=SettingChanged'; sleep 30",
			state.display()
		),
	);
	let (told, heard) = mpsc::channel();
	let initial = read_with(&tools.env());
	assert_eq!(initial.scheme, Some(Scheme::Dark));
	let watcher = watch(
		tools.env(),
		initial,
		Box::new(move |appearance| {
			let _ = told.send(appearance);
		}),
	);
	assert!(
		heard.recv_timeout(Duration::from_millis(700)).is_err(),
		"nothing changed yet"
	);
	std::fs::write(&state, "2").unwrap();
	let changed = heard
		.recv_timeout(Duration::from_secs(5))
		.expect("a change");
	assert_eq!(changed.scheme, Some(Scheme::Light));
	let started = std::time::Instant::now();
	drop(watcher);
	assert!(
		started.elapsed() < Duration::from_secs(2),
		"dropping the watcher stops it promptly"
	);
}

#[test]
fn a_machine_with_no_tools_at_all_reads_defaults_and_watches_quietly() {
	let tools = Tools::new("none");
	let env = tools.env();
	let appearance = read_with(&env);
	assert_eq!(appearance.scheme, None);
	let (told, heard) = mpsc::channel();
	let watcher = watch(
		env,
		appearance,
		Box::new(move |appearance| {
			let _ = told.send(appearance);
		}),
	);
	assert!(heard.recv_timeout(Duration::from_millis(500)).is_err());
	drop(watcher);
}

/// A read of the machine this runs on: not a pass or fail on values, only that it answers.
#[test]
#[ignore = "reads the real desktop; run with --ignored --nocapture"]
fn live_read_of_this_desktop() {
	let appearance = read_full();
	println!("{appearance:#?}");
	assert!(appearance.text_scale > 0.0);
}
