// Tests of the appearance event: reduced motion, text scale, light and dark, and the app hook.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of the appearance event: what core does with the system's settings (reduced motion, text
//! scale, light or dark), what it keeps for widgets (the accent, the button layout) and how the
//! app hears of a change.

mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use common::{Msg, runtime};
use lintel_core::anim::AnimCx;
use lintel_core::app::App;
use lintel_core::appearance::{Appearance, ButtonLayoutSetting};
use lintel_core::element::Element;
use lintel_core::event::Event;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::reference::Label;
use lintel_core::runtime::Runtime;
use lintel_core::task::{Command, Task, ThemeRequest};
use lintel_core::testing::FakeMeasure;
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Rgba, Scheme, Theme, ThemeId};

fn appearance(change: impl FnOnce(&mut Appearance)) -> Event {
	let mut appearance = Appearance::default();
	change(&mut appearance);
	Event::Appearance(appearance)
}

/// Measures the base text and reports the accent it paints with.
struct Reader {
	widths: Rc<RefCell<Vec<f64>>>,
	accents: Rc<RefCell<Vec<Rgba>>>,
}

impl Widget<Msg> for Reader {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let style = cx.text_style("ui-base");
		let size = cx.measure_text("abcd", &style, None);
		self.widths.borrow_mut().push(size.width);
		size
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		self.accents.borrow_mut().push(cx.accent());
		cx.request_frame();
	}
}

#[allow(clippy::type_complexity)]
fn reader() -> (
	Rc<RefCell<Vec<f64>>>,
	Rc<RefCell<Vec<Rgba>>>,
	Runtime<impl App<Msg = Msg>>,
) {
	let widths = Rc::new(RefCell::new(Vec::new()));
	let accents = Rc::new(RefCell::new(Vec::new()));
	let (widths_probe, accents_probe) = (Rc::clone(&widths), Rc::clone(&accents));
	let app = runtime(move |_| {
		column([Element::new(Reader {
			widths: Rc::clone(&widths_probe),
			accents: Rc::clone(&accents_probe),
		})])
	});
	(widths, accents, app)
}

#[test]
fn reduced_motion_collapses_the_clock_and_the_themes_durations() {
	let (_, _, mut app) = reader();
	assert!(app.theme().motion.fast_ms > 0);
	app.handle_event(appearance(|a| a.reduced_motion = true));
	assert!(app.reduced_motion());
	assert_eq!(app.theme().motion.fast_ms, 0);
	assert_eq!(app.theme().motion.base_ms, 0);
	app.handle_event(appearance(|a| a.reduced_motion = false));
	assert!(!app.reduced_motion());
	assert!(
		app.theme().motion.fast_ms > 0,
		"the theme's durations come back"
	);
}

#[test]
fn the_text_scale_changes_every_text_style_and_lays_out_again() {
	let (widths, _, mut app) = reader();
	app.frame();
	let layouts = app.stats().layouts;
	let before = *widths.borrow().last().expect("measured");
	app.handle_event(appearance(|a| a.text_scale = 1.5));
	app.frame();
	assert!(app.stats().layouts > layouts);
	let after = *widths.borrow().last().expect("measured again");
	assert!((after / before - 1.5).abs() < 1e-6, "{before} then {after}");
	// A nonsense scale reads as none.
	app.handle_event(appearance(|a| a.text_scale = f32::NAN));
	app.frame();
	assert_eq!(*widths.borrow().last().expect("measured"), before);
}

#[test]
fn the_accent_is_the_systems_when_it_has_one() {
	let (_, accents, mut app) = reader();
	app.frame();
	let themed = *accents.borrow().last().expect("painted");
	app.handle_event(appearance(|a| a.accent = Some([10, 20, 30])));
	app.frame();
	assert_eq!(
		*accents.borrow().last().expect("painted"),
		Rgba {
			r: 10,
			g: 20,
			b: 30,
			a: 255
		}
	);
	app.handle_event(appearance(|a| a.accent = None));
	app.frame();
	assert_eq!(*accents.borrow().last().expect("painted"), themed);
}

#[test]
fn light_or_dark_switches_the_theme_only_when_asked_to_follow() {
	let (_, _, mut app) = reader();
	let ground = app.theme().ground();
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Light)));
	assert_eq!(
		app.theme().ground(),
		ground,
		"an app that chose its theme keeps it"
	);

	let (_, _, mut app) = reader();
	app.follow_system_theme(true);
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Light)));
	let light = app.theme().ground();
	assert_eq!(app.theme().id, ThemeId::AfterglowLight);
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Dark)));
	assert_eq!(app.theme().id, ThemeId::AfterglowDark);
	assert_ne!(app.theme().ground(), light);
}

#[test]
fn the_same_appearance_twice_does_nothing_the_second_time() {
	let (_, _, mut app) = reader();
	app.frame();
	app.handle_event(appearance(|a| a.text_scale = 1.25));
	app.frame();
	let rebuilds = app.stats().rebuilds;
	app.handle_event(appearance(|a| a.text_scale = 1.25));
	assert_eq!(app.stats().rebuilds, rebuilds);
	assert_eq!(app.appearance().text_scale, 1.25);
}

/// An app that keeps the appearance it is told of.
struct Keeper {
	heard: Vec<Appearance>,
}

impl App for Keeper {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([Label::new(t(msg::COMMON_OK)).into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<()> {
		self.heard.push(appearance.clone());
		Task::none()
	}
}

#[test]
fn the_app_hears_of_each_change_with_the_button_layout() {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut app = Runtime::new(Keeper { heard: Vec::new() }, theme, FakeMeasure);
	app.set_viewport(Size::new(400.0, 300.0), 1.0);
	let layout = ButtonLayoutSetting::Gnome("close:minimize,maximize".to_string());
	app.handle_event(appearance(|a| a.button_layout = Some(layout.clone())));
	app.handle_event(appearance(|a| a.reduced_motion = true));
	let heard = &app.app().heard;
	// The first is the default appearance, told when the window opens.
	assert_eq!(heard.len(), 3);
	assert_eq!(heard[0], Appearance::default());
	assert_eq!(heard[1].button_layout, Some(layout));
	assert!(heard[2].reduced_motion);
	app.advance(Duration::from_millis(16));
}

/// An app that asks for a theme when it is sent one.
struct Switcher;

impl App for Switcher {
	type Msg = ThemeRequest;

	fn update(&mut self, request: ThemeRequest) -> Task<ThemeRequest> {
		Task::command(Command::set_theme(request))
	}

	fn view(&self) -> Element<ThemeRequest> {
		column([Label::new(t(msg::COMMON_OK)).into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

#[test]
fn an_app_can_change_the_theme_and_ask_to_follow_the_system() {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut app = Runtime::new(Switcher, theme, FakeMeasure);
	app.set_viewport(Size::new(400.0, 300.0), 1.0);
	let near_black = app.theme().ground();
	let dark = Theme::load(ThemeId::AfterglowDark).expect("loads").ground();
	let light = Theme::load(ThemeId::AfterglowLight)
		.expect("loads")
		.ground();
	assert_ne!(dark, light);
	assert_ne!(dark, near_black);

	app.dispatch(ThemeRequest::Fixed(ThemeId::AfterglowLight));
	assert_eq!(app.theme().ground(), light);
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Dark)));
	assert_eq!(
		app.theme().ground(),
		light,
		"a named theme does not follow the desktop"
	);

	app.dispatch(ThemeRequest::System);
	assert_eq!(app.theme().ground(), dark, "the desktop said dark");
	assert_eq!(app.theme().id, ThemeId::AfterglowDark);
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Light)));
	assert_eq!(app.theme().ground(), light, "and now follows it");

	assert_eq!(app.theme().id, ThemeId::AfterglowLight);

	app.dispatch(ThemeRequest::Fixed(ThemeId::Afterglow));
	assert_eq!(app.theme().ground(), near_black);
	assert_eq!(app.theme().id, ThemeId::Afterglow);
}

#[test]
fn the_system_theme_is_afterglow_dark_on_a_dark_desktop_and_light_on_a_light_one() {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut app = Runtime::new(Switcher, theme, FakeMeasure);
	app.set_viewport(Size::new(400.0, 300.0), 1.0);
	// Before the desktop has said, "system" is the dark one.
	app.dispatch(ThemeRequest::System);
	assert_eq!(app.theme().id, ThemeId::AfterglowDark);
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Light)));
	assert_eq!(app.theme().id, ThemeId::AfterglowLight);
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Dark)));
	assert_eq!(app.theme().id, ThemeId::AfterglowDark);
	// A named theme stops the following, including a named Afterglow.
	app.dispatch(ThemeRequest::Fixed(ThemeId::Afterglow));
	app.handle_event(appearance(|a| a.scheme = Some(Scheme::Light)));
	assert_eq!(app.theme().id, ThemeId::Afterglow);
}
