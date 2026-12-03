// Tests of what the paint, event and access contexts tell a widget: text sizes, window state.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of what the paint, event and access contexts tell a widget: the size of text while
//! painting, and the window's own state (maximised, focused) wherever a widget describes itself.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use accesskit::{Node, Role};
use common::{Msg, runtime};
use lintel_core::element::Element;
use lintel_core::event::Event;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, Widget};

/// Measures text while painting and names itself after the window's state.
struct Probe {
	measured: Rc<RefCell<Vec<Size>>>,
}

impl Widget<Msg> for Probe {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(40.0, 10.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = cx.text_style("ui-base");
		let one_line = cx.measure_text("abcdefgh", &style, None);
		let wrapped = cx.measure_text("abcdefgh", &style, Some(style.size * 2.0));
		self.measured.borrow_mut().extend([one_line, wrapped]);
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let window = cx.window();
		let mut node = Node::new(Role::Button);
		node.set_label(match (window.maximised, window.focused) {
			(true, true) => "maximised, focused",
			(true, false) => "maximised, unfocused",
			(false, true) => "restored, focused",
			(false, false) => "restored, unfocused",
		});
		Some(Access::new(node))
	}
}

fn probe(measured: &Rc<RefCell<Vec<Size>>>) -> Element<Msg> {
	Element::new(Probe {
		measured: Rc::clone(measured),
	})
}

#[test]
fn text_can_be_measured_while_painting() {
	let measured = Rc::new(RefCell::new(Vec::new()));
	let shared = Rc::clone(&measured);
	let mut app = runtime(move |_| column([probe(&shared)]));
	app.frame();
	let sizes = measured.borrow();
	let (one_line, wrapped) = (sizes[0], sizes[1]);
	// The fake measurer gives each character half an em and wraps at the character.
	assert_eq!(one_line.width, 8.0 * 13.0 / 2.0);
	assert!(wrapped.width < one_line.width);
	assert!(
		wrapped.height > one_line.height,
		"it wrapped onto more lines"
	);
}

#[test]
fn the_window_state_reaches_a_widgets_accessible_node() {
	let measured = Rc::new(RefCell::new(Vec::new()));
	let shared = Rc::clone(&measured);
	let mut app = runtime(move |_| column([probe(&shared)]));
	let name = |app: &mut lintel_core::runtime::Runtime<_>| {
		let update = app.accessibility();
		update
			.nodes
			.iter()
			.find_map(|(_, node)| {
				(node.role() == Role::Button).then(|| node.label().map(str::to_string))
			})
			.flatten()
			.expect("the probe has a node")
	};
	assert_eq!(name(&mut app), "restored, focused");
	app.handle_event(Event::WindowMaximised(true));
	assert!(
		app.outcome().access,
		"a change of state asks for a new tree"
	);
	assert_eq!(name(&mut app), "maximised, focused");
	app.handle_event(Event::WindowFocused(false));
	assert_eq!(name(&mut app), "maximised, unfocused");
	app.handle_event(Event::WindowMaximised(false));
	assert_eq!(name(&mut app), "restored, unfocused");
}
