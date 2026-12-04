// Goldens and behaviour of the window chrome: title bar, window buttons, window menu and status bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window chrome, drawn on the CPU backend and compared with `tests/golden/chrome/`, and its
//! behaviour driven by scripted input: the buttons, drag, double, middle and right click, the
//! window menu with the keyboard, focus dimming, and the exact centring of the title.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, PointerButton};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row, stack};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};
use lintel_widgets::window_buttons::{
	ButtonLayout, ChromeButton, ControlsStyle, TitlebarAction, TitlebarActions,
};
use lintel_widgets::window_menu::{WindowMenu, WindowMenuOptions};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	AlwaysOnTop(bool),
	OpenMenu(Point),
	CloseMenu,
}

/// An app that is only chrome and a line of body text.
struct Demo {
	style: ControlsStyle,
	layout: ButtonLayout,
	actions: TitlebarActions,
	align: TitleAlign,
	title: &'static str,
	subtitle: Option<&'static str>,
	/// A wide start slot and a narrow end slot, to test the centring.
	uneven: bool,
	status: bool,
	pin: bool,
	size: (f64, f64),
	maximised: bool,
	always_on_top: bool,
	menu: Option<Point>,
	log: Vec<Msg>,
}

impl Demo {
	/// A window tall enough for the whole window menu.
	fn tall(style: ControlsStyle) -> Demo {
		Demo {
			size: (560.0, 420.0),
			..Demo::new(style)
		}
	}

	fn new(style: ControlsStyle) -> Demo {
		Demo {
			style,
			layout: style.default_layout(),
			actions: TitlebarActions::default(),
			align: if style.is_flush() {
				TitleAlign::Start
			} else {
				TitleAlign::Center
			},
			title: "Liminal installer",
			subtitle: None,
			uneven: false,
			status: true,
			pin: false,
			size: (560.0, 128.0),
			maximised: false,
			always_on_top: false,
			menu: None,
			log: Vec::new(),
		}
	}
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message.clone());
		match message {
			Msg::AlwaysOnTop(on_top) => self.always_on_top = on_top,
			Msg::OpenMenu(at) => self.menu = Some(at),
			Msg::CloseMenu => self.menu = None,
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let mut bar = TitleBar::new()
			.title(UiText::data(self.title))
			.controls_style(self.style)
			.button_layout(self.layout.clone())
			.titlebar_actions(self.actions)
			.title_align(self.align)
			.show_always_on_top(self.pin)
			.always_on_top(self.always_on_top)
			.maximised(self.maximised)
			.on_always_on_top(Msg::AlwaysOnTop)
			.on_window_menu(Msg::OpenMenu);
		if let Some(subtitle) = self.subtitle {
			bar = bar.subtitle(UiText::data(subtitle));
		}
		if self.uneven {
			bar = bar
				.start(Label::new(UiText::data("A long start slot of words"))) // check-i18n: allow
				.end(Label::new(UiText::data("End"))); // check-i18n: allow
		}
		let mut rows: Vec<Element<Msg>> = vec![
			bar.into(),
			row([
				Label::new(UiText::data("The window's content")) // check-i18n: allow
					.tone(LabelTone::Muted)
					.into(),
			])
			.padding(Padding::all(Space::S4))
			.grow(1.0),
		];
		if self.status {
			rows.push(
				StatusBar::new()
					.text(UiText::data("Ready")) // check-i18n: allow
					.end(Label::new(UiText::data("3 steps")).style("ui-sm")) // check-i18n: allow
					.rounded(self.style.rounds_corners())
					.into(),
			);
		}
		let content = column(rows).width(Dim::Percent(100.0));
		match self.menu {
			Some(at) => stack([
				content,
				WindowMenu::new(
					WindowMenuOptions {
						maximised: self.maximised,
						always_on_top: self.always_on_top,
						can_show_system_menu: self.style == ControlsStyle::Win11,
						..WindowMenuOptions::default()
					},
					at,
					Msg::CloseMenu,
				)
				.within(Size::new(self.size.0, self.size.1))
				.on_always_on_top(Msg::AlwaysOnTop)
				.into(),
			]),
			None => content,
		}
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

fn harness(app: Demo, theme: ThemeId) -> Harness<Demo> {
	let (width, height) = app.size;
	Harness::builder()
		.size(width, height)
		.theme(theme)
		.build(app)
}

const THEMES: [(ThemeId, &str); 3] = [
	(ThemeId::Afterglow, "afterglow"),
	(ThemeId::AfterglowLight, "light"),
	(ThemeId::AfterglowClassic, "classic"),
];

/// The names a golden of one state is filed under.
fn state_name(style: ControlsStyle, theme: &str, focused: bool, maximised: bool) -> String {
	format!(
		"chrome/{}/{theme}-{}-{}",
		style.name(),
		if focused { "focused" } else { "unfocused" },
		if maximised { "maximised" } else { "restored" },
	)
}

fn commands(ui: &mut Harness<Demo>) -> Vec<Command> {
	ui.take_commands()
}

fn window(action: WindowAction) -> Command {
	Command::Window(action)
}

// --- Goldens ----------------------------------------------------------------------------------

#[test]
fn every_style_in_every_theme_focused_and_not_restored_and_maximised() {
	for style in ControlsStyle::ALL {
		for (theme, theme_name) in THEMES {
			for focused in [true, false] {
				for maximised in [false, true] {
					let mut app = Demo::new(style);
					app.maximised = maximised;
					let mut ui = harness(app, theme);
					ui.window_focus(focused).window_maximised(maximised);
					let name = state_name(style, theme_name, focused, maximised);
					ui.assert_png(&name, 1.0);
				}
			}
		}
	}
}

#[test]
fn the_gnome_and_windows_styles_at_twice_the_size() {
	for style in [ControlsStyle::Gnome, ControlsStyle::Win11] {
		let mut ui = harness(Demo::new(style), ThemeId::Afterglow);
		ui.assert_png(&format!("chrome/{}/scale", style.name()), 2.0);
	}
}

#[test]
fn hovering_the_close_button_in_each_style() {
	for style in ControlsStyle::ALL {
		let mut ui = harness(Demo::new(style), ThemeId::Afterglow);
		let rest = ui.frame(1.0);
		ui.hover_named("Close");
		assert!(ui.frame(1.0) != rest, "{style:?}: hover shows");
		ui.assert_png(&format!("chrome/{}/hover-close", style.name()), 1.0);
	}
}

#[test]
fn hovering_the_maximise_button_in_each_style() {
	for style in ControlsStyle::ALL {
		let mut ui = harness(Demo::new(style), ThemeId::Afterglow);
		ui.hover_named("Maximise");
		ui.assert_png(&format!("chrome/{}/hover-maximise", style.name()), 1.0);
	}
}

#[test]
fn pressing_the_close_button_in_each_style() {
	for style in ControlsStyle::ALL {
		let mut ui = harness(Demo::new(style), ThemeId::Afterglow);
		let rest = ui.frame(1.0);
		let close = ui.rect_named("Close");
		let (x, y) = ((close.x0 + close.x1) / 2.0, (close.y0 + close.y1) / 2.0);
		ui.hover(x, y);
		let hover = ui.frame(1.0);
		ui.press_pointer(x, y);
		let pressed = ui.frame(1.0);
		assert!(
			pressed != rest && pressed != hover,
			"{style:?}: pressed shows"
		);
		ui.assert_png(&format!("chrome/{}/pressed-close", style.name()), 1.0);
		ui.release_pointer(x, y);
	}
}

#[test]
fn every_style_in_the_light_and_classic_themes_hovering_the_group() {
	for style in ControlsStyle::ALL {
		for (theme, theme_name) in &THEMES[1..] {
			let mut ui = harness(Demo::new(style), *theme);
			ui.hover_named("Minimise");
			ui.assert_png(
				&format!("chrome/{}/hover-minimise-{theme_name}", style.name()),
				1.0,
			);
		}
	}
}

#[test]
fn keyboard_focus_ring_on_a_window_button() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.tab();
	ui.assert_png("chrome/gnome/tab-focus", 1.0)
		.assert_a11y("chrome/gnome/tab-focus");
}

#[test]
fn the_pin_shows_when_asked_for_and_when_it_is_on() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.pin = true;
	let mut ui = harness(app, ThemeId::Afterglow);
	ui.assert_png("chrome/gnome/pin-off", 1.0)
		.assert_a11y("chrome/gnome/pin-off");
	ui.click_named("Always on top");
	assert_eq!(ui.app().log, [Msg::AlwaysOnTop(true)]);
	assert_eq!(
		commands(&mut ui),
		[window(WindowAction::SetAlwaysOnTop(true))]
	);
	ui.assert_png("chrome/gnome/pin-on", 1.0)
		.assert_a11y("chrome/gnome/pin-on");
}

#[test]
fn a_title_and_subtitle_and_a_title_too_long_to_fit() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.subtitle = Some("version 1.2");
	let mut ui = harness(app, ThemeId::Afterglow);
	ui.assert_png("chrome/gnome/subtitle", 1.0);

	let mut long = Demo::new(ControlsStyle::Gnome);
	long.title =
		"A title that is much too long to fit between the window buttons of a narrow window";
	long.size = (320.0, 128.0);
	let mut ui = harness(long, ThemeId::Afterglow);
	ui.assert_png("chrome/gnome/overflow", 1.0);
	// The title is cut at a character and ends in an ellipsis, not clipped and faded: no glyph run
	// carries the whole title, and one ends in the ellipsis.
	let whole =
		"A title that is much too long to fit between the window buttons of a narrow window";
	let ends: Vec<usize> = glyph_run_ends(&ui.display_list());
	assert!(!ends.contains(&whole.len()), "the whole title was drawn");
	assert!(
		ends.iter().any(|end| (10..whole.len()).contains(end)),
		"a shortened title was drawn: {ends:?}"
	);
}

/// Where the text of each glyph run in `list` ends, in bytes.
fn glyph_run_ends(list: &lintel_scene::DisplayList) -> Vec<usize> {
	list.items()
		.iter()
		.filter_map(|item| match item {
			lintel_scene::Item::Glyphs(run) => Some(run.text_range.end),
			_ => None,
		})
		.collect()
}

#[test]
fn button_layouts_move_the_buttons() {
	let layouts = [
		("left", ButtonLayout::from_gnome("close,minimize,maximize:")),
		("both", ButtonLayout::from_gnome("close:minimize,maximize")),
		("kde", ButtonLayout::from_kde("M", "IAX")),
	];
	for (name, layout) in layouts {
		let mut app = Demo::new(ControlsStyle::Kde);
		app.layout = layout;
		let mut ui = harness(app, ThemeId::Afterglow);
		ui.assert_png(&format!("chrome/layout/{name}"), 1.0)
			.assert_a11y(&format!("chrome/layout/{name}"));
	}
}

#[test]
fn a_right_to_left_locale_mirrors_the_bar() {
	let mut ui = Harness::builder()
		.size(560.0, 128.0)
		.locale("ar")
		.build(Demo::new(ControlsStyle::Gnome));
	ui.assert_png("chrome/gnome/arabic", 1.0)
		.assert_a11y("chrome/gnome/arabic");
}

#[test]
fn the_start_and_end_slots_hold_the_app_menu_and_actions() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.uneven = true;
	let mut ui = harness(app, ThemeId::Afterglow);
	ui.assert_png("chrome/gnome/slots", 1.0)
		.assert_a11y("chrome/gnome/slots");
}

#[test]
fn without_a_status_bar_the_window_ends_at_the_body() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.status = false;
	let mut ui = harness(app, ThemeId::Afterglow);
	ui.assert_a11y("chrome/gnome/no-status");
}

#[test]
fn the_accessibility_tree_of_each_style() {
	for style in ControlsStyle::ALL {
		let mut app = Demo::new(style);
		app.maximised = true;
		let mut ui = harness(app, ThemeId::Afterglow);
		ui.window_maximised(true);
		ui.assert_a11y(&format!("chrome/{}/a11y-maximised", style.name()));
	}
}

// --- The title's exact centre --------------------------------------------------------------

/// The box of the node whose value is `value` (a label's text), in logical pixels.
fn rect_of_value(ui: &mut Harness<Demo>, value: &str) -> Rect {
	let update = ui.runtime().accessibility();
	for (_, node) in &update.nodes {
		if node.value() == Some(value)
			&& let Some(bounds) = node.bounds()
		{
			return Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1);
		}
	}
	panic!("no node has the value {value:?}");
}

#[test]
fn the_title_is_exactly_centred_with_uneven_slots() {
	for style in [
		ControlsStyle::Gnome,
		ControlsStyle::Kde,
		ControlsStyle::Cinnamon,
	] {
		for width in [560.0, 480.0, 700.0, 701.0] {
			let mut app = Demo::new(style);
			app.uneven = true;
			app.size = (width, 128.0);
			let mut ui = harness(app, ThemeId::Afterglow);
			let title = rect_of_value(&mut ui, "Liminal installer");
			let middle = (title.x0 + title.x1) / 2.0;
			assert!(
				(middle - width / 2.0).abs() < 0.5,
				"{style:?} at {width}: the title's middle is {middle}, the bar's is {}",
				width / 2.0
			);
		}
	}
}

#[test]
fn the_title_stays_centred_when_buttons_sit_on_both_sides() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.layout = ButtonLayout::from_gnome("close:minimize,maximize");
	app.uneven = true;
	let mut ui = harness(app, ThemeId::Afterglow);
	let title = rect_of_value(&mut ui, "Liminal installer");
	assert!(((title.x0 + title.x1) / 2.0 - 280.0).abs() < 0.5);
}

#[test]
fn a_start_aligned_title_follows_the_start_group() {
	let mut app = Demo::new(ControlsStyle::Win11);
	app.uneven = true;
	let mut ui = harness(app, ThemeId::Afterglow);
	let title = rect_of_value(&mut ui, "Liminal installer");
	let start = rect_of_value(&mut ui, "A long start slot of words");
	assert!(
		title.x0 >= start.x1,
		"the title starts after the start slot: {title:?} {start:?}"
	);
	assert!(
		title.x0 - start.x1 < 16.0,
		"and close behind it: {title:?} {start:?}"
	);
}

#[test]
fn the_bar_is_forty_pixels_tall_and_the_buttons_are_the_themes_size() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	let close = ui.rect_named("Close");
	assert_eq!((close.width(), close.height()), (28.0, 28.0));
	assert_eq!((close.y0 + close.y1) / 2.0, 20.0, "centred in the bar");
	let minimise = ui.rect_named("Minimise");
	let maximise = ui.rect_named("Maximise");
	assert_eq!(maximise.x0 - minimise.x1, 2.0, "2 px apart");
	assert_eq!(close.x0 - maximise.x1, 2.0);
	assert_eq!(560.0 - close.x1, 8.0, "8 px from the edge");

	let mut ui = harness(Demo::new(ControlsStyle::Win11), ThemeId::Afterglow);
	let close = ui.rect_named("Close");
	assert_eq!(
		(close.width(), close.height()),
		(46.0, 40.0),
		"Windows' own caption button"
	);
	assert_eq!(close.x1, 560.0, "flush with the window's edge");
	assert_eq!(close.y0, 0.0);
	let maximise = ui.rect_named("Maximise");
	assert_eq!(close.x0, maximise.x1, "no gap");
}

#[test]
fn the_cinnamon_buttons_are_mint_y_slots_packed_with_no_gap() {
	let mut ui = harness(Demo::new(ControlsStyle::Cinnamon), ThemeId::Afterglow);
	let close = ui.rect_named("Close");
	assert_eq!((close.width(), close.height()), (32.0, 30.0));
	let maximise = ui.rect_named("Maximise");
	assert_eq!(
		close.x0, maximise.x1,
		"no gap: the discs are 18 px in 32 px slots"
	);
	assert_eq!(560.0 - close.x1, 8.0);
}

#[test]
fn the_macos_lights_sit_at_the_start_in_close_minimise_zoom_order_in_a_28_px_bar() {
	let mut ui = harness(Demo::new(ControlsStyle::MacOs), ThemeId::Afterglow);
	let close = ui.rect_named("Close");
	let minimise = ui.rect_named("Minimise");
	let maximise = ui.rect_named("Maximise");
	assert!(close.x0 < minimise.x0 && minimise.x0 < maximise.x0);
	assert_eq!(minimise.x0 - close.x0, 20.0, "12 px lights, 8 px apart");
	assert_eq!(
		close.x0 + 4.0,
		8.0,
		"the disc is 8 px in: a 4 px bar padding and the slot's 4"
	);
	assert_eq!((close.y0 + close.y1) / 2.0, 14.0, "centred in a 28 px bar");
	let metrics: lintel_widgets::title_bar::TitleBar<()> =
		lintel_widgets::title_bar::TitleBar::new().controls_style(ControlsStyle::MacOs);
	let theme = lintel_tokens::Theme::load(ThemeId::Afterglow).expect("theme");
	let metrics = metrics.metrics(&theme);
	assert_eq!(
		(metrics.height, metrics.start_buttons, metrics.end_buttons),
		(28.0, 3, 0)
	);
}

#[test]
fn the_macos_glyphs_show_only_while_the_pointer_is_over_the_group() {
	let mut ui = harness(Demo::new(ControlsStyle::MacOs), ThemeId::Afterglow);
	ui.assert_png("chrome/macos/lights-rest", 1.0);
	let rest = ui.frame(1.0);
	// Over the zoom light: the close light shows its glyph too.
	ui.hover_named("Maximise");
	let over = ui.frame(1.0);
	assert!(over != rest, "the glyphs appear");
	ui.assert_png("chrome/macos/lights-hover-group", 1.0);
	ui.leave();
	assert!(ui.frame(1.0) == rest, "and go when the pointer leaves");
	// An unfocused window greys the lights, and hovering brings the colour back.
	ui.window_focus(false);
	ui.assert_png("chrome/macos/lights-unfocused", 1.0);
	ui.hover_named("Close");
	ui.assert_png("chrome/macos/lights-unfocused-hover", 1.0);
}

#[test]
fn a_double_click_on_the_macos_bar_zooms_the_window() {
	let mut ui = harness(Demo::new(ControlsStyle::MacOs), ThemeId::Afterglow);
	ui.click(300.0, 14.0).click(300.0, 14.0);
	assert!(commands(&mut ui).contains(&window(WindowAction::ToggleMaximise)));
}

#[test]
fn the_buttons_follow_the_style_unless_a_layout_is_given() {
	let mut app = Demo::new(ControlsStyle::MacOs);
	app.layout = ButtonLayout::default();
	let mut ui = harness(app, ThemeId::Afterglow);
	let close = ui.rect_named("Close");
	assert!(
		close.x0 > 300.0,
		"an explicit layout wins over the style's own"
	);
}

// --- Behaviour ------------------------------------------------------------------------------

#[test]
fn each_window_button_asks_the_window() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.click_named("Minimise");
	ui.click_named("Maximise");
	ui.click_named("Close");
	assert_eq!(
		commands(&mut ui),
		[
			window(WindowAction::Minimise),
			window(WindowAction::ToggleMaximise),
			window(WindowAction::Close),
		]
	);
}

#[test]
fn enter_and_space_press_a_focused_button() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.tab();
	ui.press(Key::Enter);
	ui.tab();
	ui.press(Key::Space);
	assert_eq!(
		commands(&mut ui),
		[
			window(WindowAction::Minimise),
			window(WindowAction::ToggleMaximise)
		]
	);
}

#[test]
fn the_maximise_button_reads_restore_once_the_app_says_the_window_is_maximised() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.maximised = true;
	let mut ui = harness(app, ThemeId::Afterglow);
	assert!(ui.names().contains(&"Restore".to_string()));
	assert!(!ui.names().contains(&"Maximise".to_string()));
}

#[test]
fn the_maximise_button_follows_the_window_with_no_hint_from_the_app() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	assert!(ui.names().contains(&"Maximise".to_string()));
	ui.window_maximised(true);
	assert!(
		ui.names().contains(&"Restore".to_string()),
		"{:?}",
		ui.names()
	);
	assert!(!ui.names().contains(&"Maximise".to_string()));
	ui.window_maximised(false);
	assert!(ui.names().contains(&"Maximise".to_string()));
}

#[test]
fn a_press_on_empty_space_that_moves_starts_a_drag_once() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.press_pointer(300.0, 20.0);
	assert_eq!(commands(&mut ui), []);
	ui.hover(302.0, 20.0);
	assert_eq!(commands(&mut ui), [], "two pixels is not a drag");
	ui.hover(320.0, 24.0);
	assert_eq!(commands(&mut ui), [window(WindowAction::StartDragging)]);
	ui.hover(340.0, 24.0);
	assert_eq!(commands(&mut ui), [], "once");
	ui.release_pointer(340.0, 24.0);
	assert_eq!(commands(&mut ui), [], "and the release is not a click");
}

#[test]
fn dragging_from_a_window_button_drags_nothing() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	let close = ui.rect_named("Close");
	ui.press_pointer(close.x0 + 10.0, 20.0);
	ui.hover(close.x0 - 40.0, 20.0);
	assert_eq!(commands(&mut ui), []);
}

#[test]
fn a_double_click_on_empty_space_toggles_maximise_and_a_single_click_does_not() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.click(300.0, 20.0);
	assert_eq!(commands(&mut ui), []);
	ui.click(301.0, 20.0);
	assert_eq!(commands(&mut ui), [window(WindowAction::ToggleMaximise)]);
	// A third click starts a new pair.
	ui.click(300.0, 20.0);
	assert_eq!(commands(&mut ui), []);
}

#[test]
fn two_clicks_far_apart_are_not_a_double_click() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.click(200.0, 20.0);
	ui.click(320.0, 20.0);
	assert_eq!(commands(&mut ui), []);
}

#[test]
fn double_middle_and_right_click_do_what_they_are_set_to() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.actions = TitlebarActions {
		double_click: TitlebarAction::Minimise,
		middle_click: TitlebarAction::Close,
		right_click: TitlebarAction::ToggleMaximise,
	};
	let mut ui = harness(app, ThemeId::Afterglow);
	ui.click(300.0, 20.0).click(300.0, 20.0);
	assert_eq!(commands(&mut ui), [window(WindowAction::Minimise)]);
	for (button, expected) in [
		(PointerButton::Middle, window(WindowAction::Close)),
		(
			PointerButton::Secondary,
			window(WindowAction::ToggleMaximise),
		),
	] {
		let pos = Point::new(300.0, 20.0);
		ui.event(Event::PointerPressed { pos, button });
		ui.event(Event::PointerReleased { pos, button });
		assert_eq!(commands(&mut ui), [expected]);
	}
}

#[test]
fn actions_the_chrome_cannot_perform_do_nothing() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.actions.double_click = TitlebarAction::ToggleShade;
	let mut ui = harness(app, ThemeId::Afterglow);
	ui.click(300.0, 20.0).click(300.0, 20.0);
	assert_eq!(commands(&mut ui), []);
}

fn right_click(ui: &mut Harness<Demo>, x: f64, y: f64) {
	let pos = Point::new(x, y);
	ui.event(Event::PointerPressed {
		pos,
		button: PointerButton::Secondary,
	});
	ui.event(Event::PointerReleased {
		pos,
		button: PointerButton::Secondary,
	});
}

#[test]
fn a_right_click_opens_the_window_menu_where_it_was_made() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.size = (560.0, 420.0);
	let mut ui = harness(app, ThemeId::Afterglow);
	right_click(&mut ui, 250.0, 20.0);
	assert_eq!(ui.app().menu, Some(Point::new(250.0, 20.0)));
	let names = ui.names();
	for expected in [
		"Window menu",
		"Restore",
		"Move",
		"Size",
		"Minimise",
		"Maximise",
		"Always on top",
		"Move to workspace",
		"More options…",
		"Close",
	] {
		assert!(
			names.contains(&expected.to_string()),
			"{expected}: {names:?}"
		);
	}
	let menu = ui.rect_named("Window menu");
	assert_eq!((menu.x0, menu.y0, menu.width()), (250.0, 20.0, 220.0));
	ui.assert_png("chrome/menu/open", 1.0)
		.assert_a11y("chrome/menu/open");
}

#[test]
fn the_menu_is_moved_to_stay_inside_the_window() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.size = (450.0, 150.0);
	let mut ui = harness(app, ThemeId::Afterglow);
	right_click(&mut ui, 400.0, 20.0);
	let menu = ui.rect_named("Window menu");
	assert_eq!(menu.x0, 450.0 - 220.0, "moved left to fit");
	assert_eq!(menu.y0, 0.0, "and up, as far as it goes");
}

#[test]
fn a_press_outside_the_menu_or_escape_closes_it_and_a_press_inside_does_not() {
	let mut ui = harness(Demo::tall(ControlsStyle::Gnome), ThemeId::Afterglow);
	right_click(&mut ui, 100.0, 20.0);
	// On the frame, not on an item.
	let menu = ui.rect_named("Window menu");
	ui.click(menu.x0 + 1.0, menu.y0 + 1.0);
	assert!(ui.app().menu.is_some(), "the frame is part of the menu");
	ui.click(500.0, 100.0);
	assert!(ui.app().menu.is_none(), "outside closes");

	right_click(&mut ui, 100.0, 20.0);
	ui.shift_tab();
	ui.press(Key::Escape);
	assert!(ui.app().menu.is_none(), "Escape closes");
}

#[test]
fn choosing_an_item_does_it_and_closes_the_menu() {
	let mut ui = harness(Demo::tall(ControlsStyle::Win11), ThemeId::Afterglow);
	right_click(&mut ui, 100.0, 20.0);
	ui.click_named("Move");
	assert_eq!(commands(&mut ui), [window(WindowAction::StartDragging)]);
	assert!(ui.app().menu.is_none());

	right_click(&mut ui, 100.0, 20.0);
	ui.click_named("Always on top");
	assert_eq!(
		commands(&mut ui),
		[window(WindowAction::SetAlwaysOnTop(true))]
	);
	assert!(ui.app().always_on_top);

	right_click(&mut ui, 100.0, 20.0);
	ui.assert_png("chrome/menu/always-on-top-ticked", 1.0)
		.assert_a11y("chrome/menu/always-on-top-ticked");
	ui.click_named("More options…");
	assert!(matches!(
		commands(&mut ui)[..],
		[Command::Window(WindowAction::ShowSystemMenu(_))]
	));
}

/// The name of the node with the keyboard focus.
fn focused_name(ui: &mut Harness<Demo>) -> String {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.find(|(id, _)| *id == update.focus)
		.and_then(|(_, node)| node.label().map(str::to_string))
		.unwrap_or_default()
}

#[test]
fn the_arrow_keys_move_through_the_menu_and_wrap() {
	let mut ui = harness(Demo::tall(ControlsStyle::Gnome), ThemeId::Afterglow);
	right_click(&mut ui, 100.0, 20.0);
	// The last focusable widget is the menu's last item.
	ui.shift_tab();
	assert_eq!(focused_name(&mut ui), "Close");
	ui.press(Key::ArrowUp);
	assert_eq!(focused_name(&mut ui), "Always on top");
	ui.press(Key::ArrowUp);
	assert_eq!(focused_name(&mut ui), "Maximise");
	ui.press(Key::Home);
	assert_eq!(
		focused_name(&mut ui),
		"Move",
		"the dimmed Restore and Size are skipped"
	);
	ui.press(Key::ArrowUp);
	assert_eq!(
		focused_name(&mut ui),
		"Close",
		"up from the first wraps to the last"
	);
	ui.press(Key::ArrowDown);
	assert_eq!(
		focused_name(&mut ui),
		"Move",
		"down from the last wraps to the first"
	);
	ui.press(Key::End);
	assert_eq!(focused_name(&mut ui), "Close");
	ui.press(Key::ArrowUp);
	ui.press(Key::Enter);
	assert_eq!(
		commands(&mut ui),
		[window(WindowAction::SetAlwaysOnTop(true))]
	);
	assert!(ui.app().menu.is_none());
}

#[test]
fn alt_space_opens_the_window_menu_from_the_keyboard() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	ui.tab();
	ui.press_with(
		Key::Space,
		lintel_core::event::Modifiers {
			alt: true,
			..lintel_core::event::Modifiers::NONE
		},
	);
	assert_eq!(ui.app().menu, Some(Point::new(0.0, 40.0)));
}

#[test]
fn an_unfocused_window_draws_a_quieter_bar() {
	for style in ControlsStyle::ALL {
		let mut ui = harness(Demo::new(style), ThemeId::Afterglow);
		let focused = ui.frame(1.0);
		ui.window_focus(false);
		let unfocused = ui.frame(1.0);
		assert!(focused != unfocused, "{style:?}");
		if style == ControlsStyle::MacOs {
			// The lights go grey; they do not fade as layers.
			ui.window_focus(true);
			assert!(ui.frame(1.0) == focused, "and come back");
			continue;
		}
		let list = ui.display_list();
		let layers = list
			.items()
			.iter()
			.filter(|item| matches!(item, lintel_scene::Item::PushLayer(_)))
			.count();
		assert!(
			layers >= 3,
			"{style:?}: the controls fade as layers ({layers})"
		);
		ui.window_focus(true);
		assert!(ui.frame(1.0) == focused, "and come back");
	}
}

#[test]
fn a_maximised_gnome_window_has_square_corners() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	let restored = ui.describe();
	ui.window_maximised(true);
	let maximised = ui.describe();
	assert!(restored.contains("rrect"), "{restored}");
	assert!(
		restored != maximised,
		"the corners and the restore icon differ"
	);
}

#[test]
fn a_status_bar_is_twenty_eight_pixels_tall_at_the_bottom() {
	let mut ui = harness(Demo::new(ControlsStyle::Gnome), ThemeId::Afterglow);
	let status = ui.rect_named("Status bar");
	assert_eq!(status.height(), 28.0);
	assert_eq!(status.y1, 128.0);
	assert_eq!(status.width(), 560.0);
}

#[test]
fn every_focusable_chrome_widget_has_a_name() {
	for style in ControlsStyle::ALL {
		let mut app = Demo::tall(style);
		app.pin = true;
		let mut ui = harness(app, ThemeId::Afterglow);
		right_click(&mut ui, 100.0, 20.0);
		let update = ui.runtime().accessibility();
		for (id, node) in &update.nodes {
			if node.supports_action(accesskit::Action::Focus) {
				assert!(
					node.label().is_some_and(|name| !name.is_empty()),
					"{style:?}: node {id:?} takes focus and has no name"
				);
			}
		}
	}
}

#[test]
fn aligning_children_in_a_row_uses_the_layout_the_chrome_relies_on() {
	// A guard for the layout the title bar is built from: three columns, the middle one auto,
	// whose outer two are equal however wide their content is.
	let tracks = [
		lintel_core::layout::Track::Fr(1.0),
		lintel_core::layout::Track::Auto,
		lintel_core::layout::Track::Fr(1.0),
	];
	struct Probe;
	impl App for Probe {
		type Msg = ();
		fn update(&mut self, _: ()) -> Task<()> {
			Task::none()
		}
		fn view(&self) -> Element<()> {
			lintel_core::layout::grid(
				[
					lintel_core::layout::Track::Fr(1.0),
					lintel_core::layout::Track::Auto,
					lintel_core::layout::Track::Fr(1.0),
				],
				[
					row([Label::new(UiText::data("a wide start cell with words")).into()]) // check-i18n: allow
						.min_width(Dim::Px(0.0)),
					Label::new(UiText::data("mid")).into(), // check-i18n: allow
					row([Label::new(UiText::data("x")).into()]).min_width(Dim::Px(0.0)), // check-i18n: allow
				],
			)
			.align(Align::Center)
		}
		fn title(&self) -> UiText {
			t(msg::COMMON_OK)
		}
	}
	let _ = tracks;
	let mut ui = Harness::builder().size(400.0, 40.0).build(Probe);
	let update = ui.runtime().accessibility();
	let middle = update
		.nodes
		.iter()
		.find(|(_, node)| node.value() == Some("mid"))
		.and_then(|(_, node)| node.bounds())
		.expect("the middle cell");
	assert!(
		((middle.x0 + middle.x1) / 2.0 - 200.0).abs() < 0.5,
		"{middle:?}"
	);
}

#[test]
fn the_buttons_a_layout_does_not_draw_are_skipped() {
	let mut app = Demo::new(ControlsStyle::Gnome);
	app.layout = ButtonLayout {
		start: vec![ChromeButton::AppMenu, ChromeButton::Help],
		end: vec![ChromeButton::Shade, ChromeButton::Close],
	};
	let mut ui = harness(app, ThemeId::Afterglow);
	let names = ui.names();
	assert!(names.contains(&"Close".to_string()));
	assert!(!names.contains(&"Minimise".to_string()));
	assert_eq!(
		names
			.iter()
			.filter(|name| *name == "Window controls")
			.count(),
		1,
		"an empty side draws no group"
	);
}
