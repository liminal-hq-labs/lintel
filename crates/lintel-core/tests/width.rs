// The window's width reaches an app that asks for it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `App::width_changed`: called when the logical width changes (and when the window first gets
//! one), it rebuilds the view when the app says its view depends on the width, and costs nothing
//! when it does not.

mod common;

use common::{Msg, runtime};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::runtime::Runtime;
use lintel_core::task::Task;
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Theme, ThemeId};

struct Wide {
	widths: Vec<f32>,
	rebuild: bool,
}

impl App for Wide {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}

	fn width_changed(&mut self, width: f32) -> bool {
		self.widths.push(width);
		self.rebuild
	}
}

fn app(rebuild: bool) -> Runtime<Wide> {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	Runtime::new(
		Wide {
			widths: Vec::new(),
			rebuild,
		},
		theme,
		FakeMeasure,
	)
}

#[test]
fn the_app_is_told_each_new_width_and_a_true_answer_rebuilds_the_view() {
	let mut runtime = app(true);
	runtime.set_viewport(Size::new(400.0, 300.0), 1.0);
	runtime.rebuild();
	let built = runtime.stats().rebuilds;
	runtime.set_viewport(Size::new(400.0, 500.0), 1.0);
	runtime.frame();
	assert_eq!(
		runtime.stats().rebuilds,
		built,
		"a height alone is not a width"
	);
	runtime.set_viewport(Size::new(520.0, 500.0), 1.0);
	runtime.frame();
	assert_eq!(runtime.stats().rebuilds, built + 1, "a new width rebuilds");
	assert_eq!(runtime.app().widths, [400.0, 520.0]);
}

#[test]
fn an_app_that_answers_false_is_only_laid_out_again() {
	let mut runtime = app(false);
	runtime.set_viewport(Size::new(400.0, 300.0), 1.0);
	runtime.rebuild();
	let built = runtime.stats().rebuilds;
	runtime.set_viewport(Size::new(520.0, 300.0), 1.0);
	runtime.frame();
	assert_eq!(runtime.stats().rebuilds, built);
}

#[test]
fn an_app_that_does_not_ask_is_never_rebuilt_by_a_resize() {
	let mut runtime = runtime(|_| column([]));
	runtime.rebuild();
	let built = runtime.stats().rebuilds;
	runtime.set_viewport(Size::new(900.0, 300.0), 1.0);
	runtime.frame();
	assert_eq!(runtime.stats().rebuilds, built);
}
