// Goldens and behaviour of the gallery pages, driven through the harness.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every gallery page at 1x and 2x with its accessibility tree, every page in the two
//! pseudo-locales, a selected matrix of themes, the open menu and toasts, and what the switchers
//! and the page buttons do. Goldens are in `tests/golden/gallery/`. With `LINTEL_GPU_PARITY=1`
//! every frame is also drawn on the GPU backend and held to its golden.

use std::cell::RefCell;
use std::rc::Rc;

use lintel_core::app::App;
use lintel_gallery::app::{DialogKind, ListId};
use lintel_gallery::{Gallery, Msg, Page, Renderer, Settings};
use lintel_test::Harness;
use lintel_tokens::{ThemeId, ThemeOverride};
use lintel_widgets::dialog::DialogAnswer;
use lintel_widgets::list::Selection;
use lintel_widgets::log_view::Severity;
use lintel_widgets::toast::ToastTone;
use lintel_widgets::window_buttons::ControlsStyle;

/// The window's width in logical pixels, as the binary opens it.
const WIDTH: f64 = 880.0;

/// A window tall enough to show the whole of `page` without scrolling, so the golden holds all of
/// it. The binary's window is 600 high and scrolls.
fn tall(page: Page) -> f64 {
	match page {
		Page::Chrome => 1070.0,
		Page::Forms => 1380.0,
		Page::Menus => 790.0,
		Page::Lists => 1410.0,
		Page::Progress => 1050.0,
		Page::Toasts => 590.0,
		Page::Dialogs => 970.0,
		Page::Ribbon => 1000.0,
		Page::Canvas => 1560.0,
		Page::Inputs => 1120.0,
		Page::Layout => 1400.0,
		Page::Tasks => 660.0,
	}
}

type Calls = Rc<RefCell<Vec<(Settings, Page)>>>;

fn gallery_with(settings: Settings, page: Page) -> (Gallery, Calls) {
	let calls: Calls = Rc::default();
	let record = Rc::clone(&calls);
	let app = Gallery::new(
		settings,
		page,
		Box::new(move |settings, page| record.borrow_mut().push((settings.clone(), page))),
	)
	// One platform's chrome for every golden, so Windows draws the same bytes as Linux.
	.on_platform(ControlsStyle::Gnome, true);
	(app, calls)
}

fn shown(page: Page, theme: ThemeId, locale: &str, height: f64) -> Harness<Gallery> {
	let settings = Settings {
		theme,
		locale: locale.to_string(),
		..Settings::default()
	};
	let (app, _) = gallery_with(settings, page);
	let mut ui = Harness::builder()
		.size(WIDTH, height)
		.theme(theme)
		.locale(locale)
		.build(app);
	// The first frame registers where the widgets are, as the shell's first paint does. Then the
	// frame clock runs for 700 ms, so an indeterminate bar's segment is on its track.
	ui.describe();
	ui.advance(700);
	ui
}

fn page(page: Page) -> Harness<Gallery> {
	shown(page, ThemeId::Afterglow, "en-CA", tall(page))
}

fn slug(tag: &str) -> String {
	tag.to_lowercase()
}

// --- Goldens ---------------------------------------------------------------------------------

#[test]
fn every_page_draws_at_both_scales_with_its_tree() {
	for which in Page::ALL {
		let name = format!("gallery/{}", which.name());
		page(which)
			.assert_png(&name, 1.0)
			.assert_png(&name, 2.0)
			.assert_a11y(&name);
	}
}

#[test]
fn every_page_draws_in_the_pseudo_locales() {
	// en-XA is accented and 30% longer, so it shows what is cut off; ar-XB is wrapped to read right
	// to left, so it shows what does not mirror.
	for locale in ["en-XA", "ar-XB"] {
		for which in Page::ALL {
			let mut ui = shown(which, ThemeId::Afterglow, locale, tall(which));
			ui.assert_png(&format!("gallery/{}-{}", which.name(), slug(locale)), 1.0);
		}
	}
}

#[test]
fn the_pages_with_the_most_colour_draw_in_every_theme() {
	for (suffix, theme) in [
		("dark", ThemeId::AfterglowDark),
		("charcoal", ThemeId::AfterglowCharcoal),
		("light", ThemeId::AfterglowLight),
		("classic", ThemeId::AfterglowClassic),
	] {
		for which in [
			Page::Chrome,
			Page::Forms,
			Page::Lists,
			Page::Progress,
			Page::Canvas,
		] {
			let mut ui = shown(which, theme, "en-CA", tall(which));
			ui.assert_png(&format!("gallery/{}-{suffix}", which.name()), 1.0);
		}
	}
}

#[test]
fn the_other_charcoal_ground_is_an_override_of_the_app_ground() {
	// The owner's two candidates for Charcoal's ground: `#1f1f1f` (shipped) and `#2b2b2b`, which is
	// `surface.app` overridden and the rest of the palette following it.
	let over = ThemeOverride::from_pairs([("surface.app", "#2b2b2b")]).expect("a valid override");
	for which in [Page::Forms, Page::Canvas] {
		let mut ui = shown(which, ThemeId::AfterglowCharcoal, "en-CA", tall(which));
		ui.runtime()
			.set_theme_override(Some(over.clone()))
			.expect("the other ground keeps its contrast");
		ui.assert_png(&format!("gallery/{}-charcoal-2b", which.name()), 1.0);
	}
}

#[test]
fn the_window_as_the_binary_opens_it_scrolls() {
	let mut ui = shown(Page::Forms, ThemeId::Afterglow, "en-CA", 600.0);
	ui.assert_png("gallery/window-forms", 1.0)
		.assert_png("gallery/window-forms", 2.0);
}

#[test]
fn the_view_menu_open_on_its_theme_submenu() {
	let mut ui = shown(Page::Forms, ThemeId::Afterglow, "en-CA", 460.0);
	ui.click_named("View");
	ui.hover_named("Theme");
	ui.assert_png("gallery/view-theme", 1.0)
		.assert_png("gallery/view-theme", 2.0)
		.assert_a11y("gallery/view-theme");
}

#[test]
fn the_language_submenu_lists_the_pseudo_locales() {
	let mut ui = shown(Page::Forms, ThemeId::Afterglow, "en-CA", 460.0);
	ui.click_named("View");
	ui.hover_named("Language");
	ui.assert_png("gallery/view-language", 1.0);
}

#[test]
fn a_toast_of_each_tone_floats_over_the_page() {
	let mut ui = shown(Page::Toasts, ThemeId::Afterglow, "en-CA", 520.0);
	for tone in [ToastTone::Info, ToastTone::Success, ToastTone::Warning] {
		ui.dispatch(Msg::Notify(tone));
	}
	ui.assert_png("gallery/toasts-open", 1.0)
		.assert_png("gallery/toasts-open", 2.0)
		.assert_a11y("gallery/toasts-open");
	let mut ui = shown(Page::Toasts, ThemeId::Afterglow, "en-CA", 520.0);
	ui.dispatch(Msg::Notify(ToastTone::Error));
	ui.assert_png("gallery/toasts-error", 1.0);
}

#[test]
fn the_context_menu_opens_on_a_right_click() {
	use lintel_core::event::{Event, PointerButton};
	use lintel_core::geometry::Point;
	let mut ui = page(Page::Menus);
	let at = ui.rect_named("Context menu");
	let pos = Point::new(at.x0 + 10.0, at.y0 + 4.0);
	ui.hover(pos.x, pos.y);
	ui.event(Event::PointerPressed {
		pos,
		button: PointerButton::Secondary,
	});
	ui.event(Event::PointerReleased {
		pos,
		button: PointerButton::Secondary,
	});
	ui.assert_png("gallery/menus-context", 1.0);
}

// --- What the controls do ---------------------------------------------------------------------

#[test]
fn the_sidebar_changes_the_page() {
	let mut ui = page(Page::Chrome);
	ui.click_named("Menus");
	assert_eq!(ui.app().page(), Page::Menus);
	ui.click_named("Dialogs and file picker");
	assert_eq!(ui.app().page(), Page::Dialogs);
}

#[test]
fn a_switcher_starts_the_gallery_again_with_the_new_setting_and_closes_this_window() {
	let calls: Calls = Rc::default();
	let record = Rc::clone(&calls);
	let app = Gallery::new(
		Settings::default(),
		Page::Lists,
		Box::new(move |settings, page| record.borrow_mut().push((settings.clone(), page))),
	)
	.on_platform(ControlsStyle::Gnome, true);
	let mut ui = Harness::builder().size(WIDTH, 460.0).build(app);
	ui.describe();
	ui.click_named("View");
	ui.hover_named("Theme");
	ui.click_named("Afterglow light");
	let calls = calls.borrow();
	assert_eq!(calls.len(), 1, "one new window is started");
	assert_eq!(calls[0].0.theme, ThemeId::AfterglowLight);
	assert_eq!(calls[0].1, Page::Lists, "on the page that was open");
	let commands = ui.take_commands();
	assert!(
		commands.contains(&lintel_core::task::Command::Quit),
		"and this one closes: {commands:?}"
	);
}

#[test]
fn every_switch_is_in_the_view_menu() {
	let mut ui = shown(Page::Forms, ThemeId::Afterglow, "en-CA", 460.0);
	ui.click_named("View");
	let names = ui.names();
	for name in [
		"Theme",
		"Language",
		"Scale",
		"Renderer",
		"Underlined letters",
	] {
		assert!(
			names.iter().any(|candidate| candidate == name),
			"{name}: {names:?}"
		);
	}
	ui.hover_named("Renderer");
	let names = ui.names();
	for name in ["Automatic", "CPU", "GPU"] {
		assert!(
			names.iter().any(|candidate| candidate == name),
			"{name}: {names:?}"
		);
	}
	let _ = Renderer::Auto;
}

#[test]
fn the_underlined_letters_switch_changes_the_setting_in_place() {
	let mut ui = shown(Page::Forms, ThemeId::Afterglow, "en-CA", 460.0);
	assert_eq!(
		ui.app().settings().mnemonics,
		lintel_widgets::menu_model::MnemonicMode::OnAlt
	);
	ui.click_named("View");
	ui.hover_named("Underlined letters");
	ui.click_named("Always");
	assert_eq!(
		ui.app().settings().mnemonics,
		lintel_widgets::menu_model::MnemonicMode::Always
	);
	assert!(
		ui.take_commands().is_empty(),
		"it changes in place: no new window"
	);
}

#[test]
fn every_window_controls_style_can_be_chosen_on_any_system_and_draws_in_the_window() {
	use lintel_widgets::window_buttons::ControlsStyle;
	for style in ControlsStyle::ALL {
		let mut ui = shown(Page::Forms, ThemeId::Afterglow, "en-CA", 460.0);
		assert_eq!(ui.app().controls_style(), ControlsStyle::Gnome);
		ui.click_named("View");
		ui.hover_named("Window control style");
		let label = match style {
			ControlsStyle::Gnome => "GNOME",
			ControlsStyle::Kde => "KDE Plasma",
			ControlsStyle::Cinnamon => "Cinnamon",
			ControlsStyle::Win11 => "Windows 11",
			ControlsStyle::Win10 => "Windows 10",
			ControlsStyle::MacOs => "macOS",
		};
		ui.click_named(label);
		assert_eq!(ui.app().controls_style(), style);
		assert!(ui.take_commands().is_empty(), "in place: no new window");
		ui.assert_png(&format!("gallery/controls-{}", style.name()), 1.0);
	}
}

#[test]
fn the_live_controls_on_the_forms_page_change_the_model() {
	let mut ui = page(Page::Forms);
	ui.dispatch(Msg::Name("Ada".to_string()));
	ui.dispatch(Msg::Check(false));
	ui.dispatch(Msg::Switch(false));
	ui.dispatch(Msg::Radio(0));
	ui.dispatch(Msg::DropdownPick(0));
	ui.assert_png("gallery/forms-changed", 1.0);
}

#[test]
fn a_selection_on_the_lists_page_is_drawn() {
	let mut ui = page(Page::Lists);
	ui.dispatch(Msg::Select(ListId::Licences, Selection::of([2, 3, 4])));
	ui.dispatch(Msg::Tab(2));
	ui.dispatch(Msg::Step(3));
	ui.assert_png("gallery/lists-selected", 1.0);
}

#[test]
fn a_pretend_build_fills_the_bar_and_the_log() {
	let mut ui = page(Page::Progress);
	ui.dispatch(Msg::StartBuild);
	assert!(ui.app().is_building());
	ui.dispatch(Msg::Built(
		1.0,
		vec![(Severity::Error, "error: build failed".to_string())],
	));
	assert!(!ui.app().is_building());
	ui.assert_png("gallery/progress-built", 1.0);
}

#[test]
fn the_filter_narrows_the_long_list() {
	let mut ui = page(Page::Lists);
	ui.click_named("Filter");
	ui.type_text("Package 7777");
	assert_eq!(ui.app().filter(), "Package 7777");
	let names = ui.names();
	assert!(names.iter().any(|name| name == "Package 7777"), "{names:?}");
	assert!(!names.iter().any(|name| name == "Package 0"), "{names:?}");
	ui.assert_png("gallery/lists-filtered", 1.0);
}

#[test]
fn toasts_stack_and_can_be_dismissed() {
	let mut ui = page(Page::Toasts);
	ui.dispatch(Msg::Notify(ToastTone::Error));
	ui.dispatch(Msg::Notify(ToastTone::Info));
	assert_eq!(ui.app().toast_count(), 2);
	ui.click_named("Dismiss");
	assert_eq!(ui.app().toast_count(), 1);
}

#[test]
fn a_dialog_answer_is_shown() {
	let mut ui = page(Page::Dialogs);
	ui.dispatch(Msg::Answered(DialogKind::Confirm, DialogAnswer::Dismissed));
	assert_eq!(ui.app().last_answer(), Some(DialogAnswer::Dismissed));
	ui.assert_png("gallery/dialogs-answered", 1.0);
}

#[test]
fn opening_a_dialog_without_a_shell_does_nothing() {
	let mut ui = page(Page::Dialogs);
	ui.click_named("Confirm…");
	assert_eq!(ui.app().last_answer(), None);
}

#[test]
fn the_title_is_from_the_catalogue() {
	let ui = page(Page::Chrome);
	assert_eq!(ui.app().window_title().resolve(), "Window chrome");
	assert_eq!(
		ui.app().title().resolve(),
		"Lintel gallery",
		"the app's own name"
	);
}

/// The picture's box in the canvas page's accessibility tree: where the image viewer draws it.
fn viewer_picture(ui: &mut Harness<Gallery>) -> String {
	ui.a11y_text()
		.lines()
		.find(|line| line.contains("Image name=\"Test pattern\""))
		.expect("the viewer's picture is in the tree")
		.trim()
		.to_string()
}

#[test]
fn the_image_viewers_zoom_buttons_change_what_it_shows() {
	let mut ui = page(Page::Canvas);
	let fitted = viewer_picture(&mut ui);
	ui.click_named("Zoom in");
	let zoomed = viewer_picture(&mut ui);
	assert_ne!(fitted, zoomed, "zooming in changes the picture's box");
	ui.click_named("Fit");
	assert_eq!(
		viewer_picture(&mut ui),
		fitted,
		"Fit goes back to the whole picture"
	);
}
