// Tests of the app-level colour override: set at run time, kept across theme changes, rejected on a break.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of `Command::SetThemeOverride`: an override applies at once, is laid over each theme the
//! window changes to (including the desktop's, when following it), and is refused, reported and
//! kept out when it would take text or the focus ring below its minimum contrast.

use std::cell::RefCell;
use std::rc::Rc;

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::event::Event;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::reference::Label;
use lintel_core::runtime::Runtime;
use lintel_core::task::{Command, Task, ThemeRequest};
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{OverrideError, Rgba, Scheme, Theme, ThemeId, ThemeOverride};

enum Ask {
	Theme(ThemeRequest),
	Override(ThemeOverride),
	Clear,
}

/// An app that passes each request on as a command and keeps what it hears of a rejection.
struct Painter {
	rejected: Rc<RefCell<Vec<OverrideError>>>,
}

impl App for Painter {
	type Msg = Ask;

	fn update(&mut self, ask: Ask) -> Task<Ask> {
		Task::command(match ask {
			Ask::Theme(request) => Command::set_theme(request),
			Ask::Override(theme_override) => Command::set_theme_override(theme_override),
			Ask::Clear => Command::clear_theme_override(),
		})
	}

	fn view(&self) -> Element<Ask> {
		column([Label::new(t(msg::COMMON_OK)).into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}

	fn theme_override_rejected(&mut self, error: &OverrideError) -> Task<Ask> {
		self.rejected.borrow_mut().push(error.clone());
		Task::none()
	}
}

fn painter(id: ThemeId) -> (Rc<RefCell<Vec<OverrideError>>>, Runtime<Painter>) {
	let rejected = Rc::new(RefCell::new(Vec::new()));
	let theme = Theme::load(id).expect("a shipped theme loads");
	let mut app = Runtime::new(
		Painter {
			rejected: Rc::clone(&rejected),
		},
		theme,
		FakeMeasure,
	);
	app.set_viewport(Size::new(400.0, 300.0), 1.0);
	(rejected, app)
}

fn over(pairs: &[(&str, &str)]) -> ThemeOverride {
	ThemeOverride::from_pairs(pairs.iter().copied()).expect("a valid override")
}

const BLACK: Rgba = Rgba::rgb(0, 0, 0);

#[test]
fn an_override_applies_at_once_and_comes_off_again() {
	let (rejected, mut app) = painter(ThemeId::AfterglowDark);
	let plain = app.theme().surface.app;
	app.dispatch(Ask::Override(over(&[("surface.app", "#000000")])));
	assert_eq!(app.theme().surface.app, BLACK);
	assert!(app.theme().override_applied());
	assert_eq!(app.theme().id, ThemeId::AfterglowDark);
	app.dispatch(Ask::Clear);
	assert_eq!(app.theme().surface.app, plain);
	assert!(!app.theme().override_applied());
	assert!(rejected.borrow().is_empty());
}

#[test]
fn an_override_is_laid_over_each_theme_the_window_changes_to() {
	let (_, mut app) = painter(ThemeId::Afterglow);
	app.dispatch(Ask::Override(over(&[("surface.app", "#000000")])));
	for id in [
		ThemeId::AfterglowDark,
		ThemeId::AfterglowCharcoal,
		ThemeId::Afterglow,
	] {
		app.dispatch(Ask::Theme(ThemeRequest::Fixed(id)));
		assert_eq!(app.theme().id, id);
		assert_eq!(app.theme().surface.app, BLACK, "{}", id.as_str());
	}
}

#[test]
fn a_theme_the_override_would_break_is_drawn_without_it_and_the_app_is_told() {
	let (rejected, mut app) = painter(ThemeId::AfterglowDark);
	app.dispatch(Ask::Override(over(&[("surface.app", "#000000")])));
	assert!(rejected.borrow().is_empty());
	// Black behind the light theme's dark text cannot be read.
	app.dispatch(Ask::Theme(ThemeRequest::Fixed(ThemeId::AfterglowLight)));
	assert_eq!(app.theme().id, ThemeId::AfterglowLight);
	assert!(!app.theme().override_applied());
	assert_eq!(rejected.borrow().len(), 1);
	assert!(matches!(
		rejected.borrow()[0],
		OverrideError::Contrast { .. }
	));
	// The override was kept, so it is back on the next theme it suits.
	app.dispatch(Ask::Theme(ThemeRequest::Fixed(ThemeId::AfterglowCharcoal)));
	assert_eq!(app.theme().surface.app, BLACK);
	assert!(app.theme().override_applied());
}

#[test]
fn an_override_that_breaks_the_theme_in_use_is_refused_and_the_old_one_stays() {
	let (rejected, mut app) = painter(ThemeId::AfterglowCharcoal);
	app.dispatch(Ask::Override(over(&[("surface.app", "#000000")])));
	app.dispatch(Ask::Override(over(&[("text.primary", "#101010")])));
	assert_eq!(rejected.borrow().len(), 1);
	let findings = match &rejected.borrow()[0] {
		OverrideError::Contrast { findings, .. } => findings.clone(),
		other => panic!("expected a contrast report, got {other}"),
	};
	assert!(findings.iter().any(|f| f.foreground == "text.primary"));
	// Still the first override: black ground, and the light text it came with.
	assert_eq!(app.theme().surface.app, BLACK);
	assert_eq!(
		app.theme().text.primary,
		Theme::load(ThemeId::AfterglowCharcoal)
			.unwrap()
			.text
			.primary
	);
	// A ring the colour of the ground is refused the same way.
	app.dispatch(Ask::Override(over(&[("accent.focus_ring", "#050505")])));
	assert_eq!(rejected.borrow().len(), 2);
}

#[test]
fn the_runtime_method_gives_the_error_back_to_the_caller() {
	let (rejected, mut app) = painter(ThemeId::AfterglowCharcoal);
	let error = app
		.set_theme_override(Some(over(&[("text.primary", "#101010")])))
		.expect_err("dark text on charcoal breaks the minimum");
	assert!(matches!(error, OverrideError::Contrast { .. }));
	assert!(app.theme_override().is_none());
	assert_eq!(rejected.borrow().len(), 1);
	assert!(
		app.set_theme_override(Some(over(&[("surface.app", "#000000")])))
			.is_ok()
	);
	assert_eq!(app.theme_override().map(ThemeOverride::len), Some(1));
}

#[test]
fn an_override_follows_the_desktop_along_with_the_theme() {
	let (rejected, mut app) = painter(ThemeId::AfterglowDark);
	app.dispatch(Ask::Theme(ThemeRequest::System));
	app.dispatch(Ask::Override(over(&[("accent.brand_pink", "#40c0ff")])));
	for (scheme, id) in [
		(Scheme::Light, ThemeId::AfterglowLight),
		(Scheme::Dark, ThemeId::AfterglowDark),
	] {
		app.handle_event(Event::Appearance(Appearance {
			scheme: Some(scheme),
			..Appearance::default()
		}));
		assert_eq!(app.theme().id, id);
		assert_eq!(app.theme().accent.brand_pink, Rgba::rgb(0x40, 0xc0, 0xff));
	}
	assert!(rejected.borrow().is_empty());
}
