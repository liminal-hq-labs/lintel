// The harness window: painting, pointer handling, accessibility and the appearance readout.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::num::NonZeroU32;
use std::sync::Arc;

use accesskit::{Action, Node, NodeId, Rect as AccessRect, Role, TreeId, TreeInfo, TreeUpdate};
use lintel_core::window_controls::WindowControls;
use lintel_shell::windows::appearance::WindowsAppearance;
use lintel_shell::windows::{Chrome, ChromeLayout, WindowsControls, dpi};
use lintel_tokens::Scheme;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use crate::font;

const TITLE: &str = "Lintel Windows shell harness";
const WINDOW: NodeId = NodeId(1);
const TITLE_BAR: NodeId = NodeId(2);
const MINIMISE: NodeId = NodeId(3);
const MAXIMISE: NodeId = NodeId(4);
const CLOSE: NodeId = NodeId(5);
const READOUT: NodeId = NodeId(6);
const PRESS: NodeId = NodeId(7);
const COUNTER: NodeId = NodeId(8);

enum UserEvent {
	Accessibility(accesskit_winit::Event),
	Appearance(WindowsAppearance),
}

impl From<accesskit_winit::Event> for UserEvent {
	fn from(event: accesskit_winit::Event) -> Self {
		Self::Accessibility(event)
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Button {
	Minimise,
	Maximise,
	Close,
	Press,
}

struct Palette {
	background: u32,
	panel: u32,
	text: u32,
	hover: u32,
}

fn palette(scheme: Option<Scheme>) -> Palette {
	match scheme {
		Some(Scheme::Dark) => Palette {
			background: 0x1b1a22,
			panel: 0x2a2833,
			text: 0xeeeaf2,
			hover: 0x3d3a49,
		},
		_ => Palette {
			background: 0xf4f1ea,
			panel: 0xe4dfd3,
			text: 0x1d1b22,
			hover: 0xcfc9ba,
		},
	}
}

struct Harness {
	window: Arc<Window>,
	surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
	chrome: Chrome,
	controls: WindowsControls,
	adapter: accesskit_winit::Adapter,
	appearance: WindowsAppearance,
	hover: Option<Button>,
	pressed: Option<Button>,
	clicks: u32,
	focused: bool,
}

struct App {
	proxy: EventLoopProxy<UserEvent>,
	harness: Option<Harness>,
}

pub fn run() {
	let event_loop = EventLoop::<UserEvent>::with_user_event()
		.build()
		.expect("event loop");
	event_loop.set_control_flow(ControlFlow::Wait);
	let mut app = App {
		proxy: event_loop.create_proxy(),
		harness: None,
	};
	event_loop.run_app(&mut app).expect("run");
}

fn describe(appearance: &WindowsAppearance) -> String {
	let scheme = match appearance.appearance.scheme {
		Some(Scheme::Dark) => "dark",
		Some(Scheme::Light) => "light",
		None => "none",
	};
	let accent = appearance.accent.map_or("none".to_string(), |[r, g, b]| {
		format!("#{r:02x}{g:02x}{b:02x}")
	});
	format!(
		"scheme {scheme}, accent {accent}, text scale {:.2}, reduced motion {}",
		appearance.appearance.text_scale, appearance.appearance.reduced_motion
	)
}

impl ApplicationHandler<UserEvent> for App {
	fn resumed(&mut self, event_loop: &ActiveEventLoop) {
		if self.harness.is_some() {
			return;
		}
		let attributes = Window::default_attributes()
			.with_title(TITLE)
			.with_decorations(false)
			.with_visible(false)
			.with_min_inner_size(LogicalSize::new(360.0, 280.0))
			.with_inner_size(LogicalSize::new(900.0, 560.0));
		let window = Arc::new(event_loop.create_window(attributes).expect("window"));
		let adapter = accesskit_winit::Adapter::with_event_loop_proxy(
			event_loop,
			&window,
			self.proxy.clone(),
		);
		let hwnd = match window.window_handle().map(|handle| handle.as_raw()) {
			Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
			other => panic!("not a Win32 window: {other:?}"),
		};
		let chrome = Chrome::attach(hwnd, ChromeLayout::default()).expect("subclass");
		let proxy = self.proxy.clone();
		chrome.on_appearance_change(move |appearance| {
			let _ = proxy.send_event(UserEvent::Appearance(appearance));
		});
		let report = chrome.frame_report();
		let appearance = lintel_shell::windows::appearance::read_full();
		eprintln!(
			"harness: style {:#010x} caption={} sizebox={} maxbox={} minbox={} sysmenu={}",
			report.style,
			report.caption,
			report.size_box,
			report.maximise_box,
			report.minimise_box,
			report.system_menu
		);
		eprintln!(
			"harness: per-monitor v2 {}, dpi {}",
			dpi::is_per_monitor_v2(hwnd),
			dpi::dpi(hwnd)
		);
		eprintln!("harness: appearance {}", describe(&appearance));
		let context = softbuffer::Context::new(window.clone()).expect("softbuffer context");
		let surface = softbuffer::Surface::new(&context, window.clone()).expect("surface");
		window.set_visible(true);
		window.request_redraw();
		self.harness = Some(Harness {
			controls: chrome.controls(),
			chrome,
			adapter,
			window,
			surface,
			appearance,
			hover: None,
			pressed: None,
			clicks: 0,
			focused: true,
		});
	}

	fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
		let Some(harness) = self.harness.as_mut() else {
			return;
		};
		harness.adapter.process_event(&harness.window, &event);
		match event {
			WindowEvent::CloseRequested => event_loop.exit(),
			WindowEvent::RedrawRequested => harness.paint(),
			WindowEvent::Resized(size) => {
				eprintln!(
					"harness: resized {}x{} physical, maximised {}",
					size.width,
					size.height,
					harness.window.is_maximized()
				);
				harness.window.request_redraw();
			}
			WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
				eprintln!(
					"harness: scale factor {scale_factor}, dpi {}",
					dpi::dpi(harness.chrome.hwnd())
				);
				harness.window.request_redraw();
			}
			WindowEvent::Focused(focused) => {
				harness.focused = focused;
				harness.window.request_redraw();
			}
			WindowEvent::CursorMoved { position, .. } => {
				let scale = harness.window.scale_factor();
				let hover = harness.button_at(position.x / scale, position.y / scale);
				if hover != harness.hover {
					harness.hover = hover;
					harness.window.request_redraw();
				}
			}
			WindowEvent::CursorLeft { .. } => {
				if harness.hover.take().is_some() {
					harness.window.request_redraw();
				}
			}
			WindowEvent::MouseInput {
				state,
				button: MouseButton::Left,
				..
			} => {
				match state {
					ElementState::Pressed => harness.pressed = harness.hover,
					ElementState::Released => {
						let pressed = harness.pressed.take();
						if let Some(button) = pressed
							&& Some(button) == harness.hover
						{
							harness.activate(button);
						}
					}
				}
				harness.window.request_redraw();
			}
			_ => {}
		}
	}

	fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
		let Some(harness) = self.harness.as_mut() else {
			return;
		};
		match event {
			UserEvent::Appearance(appearance) => {
				eprintln!("harness: appearance changed: {}", describe(&appearance));
				harness.appearance = appearance;
				harness.window.request_redraw();
			}
			UserEvent::Accessibility(event) => match event.window_event {
				accesskit_winit::WindowEvent::InitialTreeRequested => {
					let tree = harness.tree(true);
					harness.adapter.update_if_active(|| tree);
				}
				accesskit_winit::WindowEvent::ActionRequested(request) => {
					if request.action == Action::Click {
						match request.target_node {
							MINIMISE => harness.activate(Button::Minimise),
							MAXIMISE => harness.activate(Button::Maximise),
							CLOSE => harness.activate(Button::Close),
							PRESS => harness.activate(Button::Press),
							_ => {}
						}
					}
					harness.window.request_redraw();
				}
				accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
			},
		}
	}
}

/// A rectangle as `(x0, y0, x1, y1)` in logical pixels.
type Box4 = (f64, f64, f64, f64);

impl Harness {
	fn logical_size(&self) -> (f64, f64) {
		let size = self.window.inner_size();
		let scale = self.window.scale_factor();
		(
			f64::from(size.width) / scale,
			f64::from(size.height) / scale,
		)
	}

	fn rect_of(&self, button: Button) -> Box4 {
		let layout = self.chrome.layout();
		let (width, _) = self.logical_size();
		let strip = layout.strip_area(width);
		let control = layout.control_width;
		match button {
			Button::Minimise => (strip.x0, 0.0, strip.x0 + control, layout.title_bar_height),
			Button::Maximise => {
				let area = layout.maximise_area(width);
				(area.x0, area.y0, area.x1, area.y1)
			}
			Button::Close => (strip.x1 - control, 0.0, strip.x1, layout.title_bar_height),
			Button::Press => {
				let text = self.text_unit_logical();
				(
					24.0,
					64.0 + 9.0 * text * 8.0 + 24.0,
					24.0 + 220.0,
					64.0 + 9.0 * text * 8.0 + 64.0,
				)
			}
		}
	}

	fn button_at(&self, x: f64, y: f64) -> Option<Button> {
		[
			Button::Minimise,
			Button::Maximise,
			Button::Close,
			Button::Press,
		]
		.into_iter()
		.find(|button| {
			let (x0, y0, x1, y1) = self.rect_of(*button);
			x >= x0 && x < x1 && y >= y0 && y < y1
		})
	}

	fn activate(&mut self, button: Button) {
		match button {
			Button::Minimise => self.controls.minimise(),
			Button::Maximise => self.controls.toggle_maximise(),
			Button::Close => self.controls.close(),
			Button::Press => self.clicks += 1,
		}
	}

	/// One dot of the font, in logical pixels, which follows the system's text scale.
	fn text_unit_logical(&self) -> f64 {
		2.0 * f64::from(self.appearance.appearance.text_scale)
	}

	fn tree(&self, first: bool) -> TreeUpdate {
		let scale = self.window.scale_factor();
		let rect = |(x0, y0, x1, y1): Box4| AccessRect {
			x0: x0 * scale,
			y0: y0 * scale,
			x1: x1 * scale,
			y1: y1 * scale,
		};
		let (width, height) = self.logical_size();
		let layout = self.chrome.layout();
		let button = |label: &str, bounds: Box4| {
			let mut node = Node::new(Role::Button);
			node.set_label(label);
			node.set_bounds(rect(bounds));
			node.add_action(Action::Click);
			node.add_action(Action::Focus);
			node
		};
		let mut window = Node::new(Role::Window);
		window.set_label(TITLE);
		window.set_bounds(rect((0.0, 0.0, width, height)));
		window.set_children(vec![TITLE_BAR, READOUT, PRESS, COUNTER]);
		let mut title_bar = Node::new(Role::TitleBar);
		title_bar.set_label(TITLE);
		title_bar.set_bounds(rect((0.0, 0.0, width, layout.title_bar_height)));
		title_bar.set_children(vec![MINIMISE, MAXIMISE, CLOSE]);
		let maximise_label = if self.window.is_maximized() {
			"Restore"
		} else {
			"Maximise"
		};
		let mut readout = Node::new(Role::Label);
		readout.set_value(describe(&self.appearance));
		readout.set_bounds(rect((24.0, 64.0, width - 24.0, 140.0)));
		let mut counter = Node::new(Role::Label);
		counter.set_value(format!("Pressed: {}", self.clicks));
		counter.set_bounds(rect((
			260.0,
			64.0 + 9.0 * self.text_unit_logical() * 8.0 + 24.0,
			480.0,
			400.0,
		)));
		TreeUpdate {
			nodes: vec![
				(WINDOW, window),
				(TITLE_BAR, title_bar),
				(MINIMISE, button("Minimise", self.rect_of(Button::Minimise))),
				(
					MAXIMISE,
					button(maximise_label, self.rect_of(Button::Maximise)),
				),
				(CLOSE, button("Close", self.rect_of(Button::Close))),
				(READOUT, readout),
				(PRESS, button("Press me", self.rect_of(Button::Press))),
				(COUNTER, counter),
			],
			tree: first.then(|| {
				let mut info = TreeInfo::new(WINDOW);
				info.toolkit_name = Some("Lintel".to_string());
				info
			}),
			tree_id: TreeId::ROOT,
			focus: WINDOW,
		}
	}

	fn paint(&mut self) {
		let size = self.window.inner_size();
		let (Some(width), Some(height)) =
			(NonZeroU32::new(size.width), NonZeroU32::new(size.height))
		else {
			return;
		};
		let scale = self.window.scale_factor();
		let colours = palette(self.appearance.appearance.scheme);
		let accent = self.appearance.accent.map_or(0x0078d7, |[r, g, b]| {
			u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
		});
		let maximised = self.window.is_maximized();
		let report = self.chrome.frame_report();
		let layout = self.chrome.layout();
		let hwnd = self.chrome.hwnd();
		let unit = self.text_unit_logical();
		let title_bar_colour = if self.focused {
			colours.panel
		} else {
			colours.background
		};
		let buttons = [
			Button::Minimise,
			Button::Maximise,
			Button::Close,
			Button::Press,
		]
		.map(|button| (button, self.rect_of(button)));
		let (hover, pressed, clicks) = (self.hover, self.pressed, self.clicks);
		let Ok(mut buffer) = self
			.surface
			.resize(width, height)
			.and_then(|()| self.surface.buffer_mut())
		else {
			return;
		};
		let mut canvas = Canvas {
			pixels: &mut buffer,
			width: size.width as usize,
			height: size.height as usize,
			scale,
		};
		canvas.fill((0.0, 0.0, 1e6, 1e6), colours.background);
		canvas.fill((0.0, 0.0, 1e6, layout.title_bar_height), title_bar_colour);
		canvas.text(
			14.0,
			14.0,
			2.0,
			colours.text,
			"LINTEL WINDOWS SHELL HARNESS",
		);
		for (button, bounds) in buttons {
			if button == Button::Press {
				continue;
			}
			let state = if pressed == Some(button) && hover == Some(button) {
				2
			} else if hover == Some(button) {
				1
			} else {
				0
			};
			let background = match (button, state) {
				(Button::Close, 1) => Some(0xc42b1c),
				(Button::Close, 2) => Some(0x8f2015),
				(_, 1) => Some(colours.hover),
				(_, 2) => Some(colours.background),
				_ => None,
			};
			if let Some(colour) = background {
				canvas.fill(bounds, colour);
			}
			let ink = if button == Button::Close && state > 0 {
				0xffffff
			} else {
				colours.text
			};
			canvas.glyph(button, maximised, bounds, ink);
		}
		let line = 9.0 * unit;
		let mut y = 64.0;
		let rows = [
			format!(
				"SCHEME: {}",
				match self.appearance.appearance.scheme {
					Some(Scheme::Dark) => "DARK",
					Some(Scheme::Light) => "LIGHT",
					None => "NONE",
				}
			),
			format!("ACCENT: #{accent:06X}"),
			format!("TEXT SCALE: {:.2}", self.appearance.appearance.text_scale),
			format!(
				"MOTION: {}",
				if self.appearance.appearance.reduced_motion {
					"REDUCED"
				} else {
					"FULL"
				}
			),
			format!("DPI: {} ({:.0}%)", dpi::dpi(hwnd), scale * 100.0),
			format!(
				"STYLES: CAPTION {} SIZEBOX {} MAXBOX {}",
				u8::from(report.caption),
				u8::from(report.size_box),
				u8::from(report.maximise_box)
			),
			format!(
				"WINDOW: {}",
				if maximised { "MAXIMISED" } else { "RESTORED" }
			),
		];
		for row in rows {
			canvas.text(24.0, y, unit, colours.text, &row);
			y += line;
		}
		canvas.fill((560.0, 64.0, 700.0, 204.0), accent);
		let press = buttons[3].1;
		let press_fill = match (pressed == Some(Button::Press), hover == Some(Button::Press)) {
			(true, true) => colours.background,
			(_, true) => colours.hover,
			_ => colours.panel,
		};
		canvas.fill(press, press_fill);
		canvas.text(
			press.0 + 12.0,
			press.1 + 12.0,
			2.0,
			colours.text,
			"PRESS ME",
		);
		canvas.text(
			press.2 + 16.0,
			press.1 + 12.0,
			2.0,
			colours.text,
			&format!("PRESSED: {clicks}"),
		);
		self.window.pre_present_notify();
		let _ = buffer.present();
		let tree = self.tree(false);
		self.adapter.update_if_active(|| tree);
	}
}

struct Canvas<'a> {
	pixels: &'a mut [u32],
	width: usize,
	height: usize,
	scale: f64,
}

impl Canvas<'_> {
	fn fill(&mut self, (x0, y0, x1, y1): Box4, colour: u32) {
		let clamp = |value: f64, limit: usize| {
			(value * self.scale).round().clamp(0.0, limit as f64) as usize
		};
		let (x0, x1) = (clamp(x0, self.width), clamp(x1, self.width));
		let (y0, y1) = (clamp(y0, self.height), clamp(y1, self.height));
		for y in y0..y1 {
			self.pixels[y * self.width + x0..y * self.width + x1].fill(colour);
		}
	}

	fn text(&mut self, x: f64, y: f64, unit: f64, colour: u32, text: &str) {
		let mut cursor = x;
		for character in text.chars() {
			let mut dots = Vec::new();
			font::glyph(character, |column, row| dots.push((column, row)));
			for (column, row) in dots {
				let left = cursor + column as f64 * unit;
				let top = y + row as f64 * unit;
				self.fill((left, top, left + unit, top + unit), colour);
			}
			cursor += font::ADVANCE as f64 * unit;
		}
		let _ = font::HEIGHT;
	}

	fn line(&mut self, from: (f64, f64), to: (f64, f64), colour: u32) {
		let steps = ((to.0 - from.0).abs().max((to.1 - from.1).abs()) * self.scale)
			.ceil()
			.max(1.0) as usize;
		for step in 0..=steps {
			let t = step as f64 / steps as f64;
			let x = from.0 + (to.0 - from.0) * t;
			let y = from.1 + (to.1 - from.1) * t;
			self.fill(
				(
					x,
					y,
					x + 1.0 / self.scale.max(1.0),
					y + 1.0 / self.scale.max(1.0),
				),
				colour,
			);
		}
	}

	fn outline(&mut self, (x0, y0, x1, y1): Box4, colour: u32) {
		let t = 1.0 / self.scale.max(1.0);
		self.fill((x0, y0, x1, y0 + t), colour);
		self.fill((x0, y1 - t, x1, y1), colour);
		self.fill((x0, y0, x0 + t, y1), colour);
		self.fill((x1 - t, y0, x1, y1), colour);
	}

	/// The caption button's icon, centred in its bounds: 10 logical pixels, as Windows 11 draws it.
	fn glyph(&mut self, button: Button, maximised: bool, (x0, y0, x1, y1): Box4, ink: u32) {
		let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
		match button {
			Button::Minimise => self.line((cx - 5.0, cy), (cx + 5.0, cy), ink),
			Button::Maximise if maximised => {
				self.outline((cx - 5.0, cy - 2.0, cx + 3.0, cy + 5.0), ink);
				self.line((cx - 3.0, cy - 5.0), (cx + 5.0, cy - 5.0), ink);
				self.line((cx + 5.0, cy - 5.0), (cx + 5.0, cy + 3.0), ink);
			}
			Button::Maximise => self.outline((cx - 5.0, cy - 5.0, cx + 5.0, cy + 5.0), ink),
			Button::Close => {
				self.line((cx - 5.0, cy - 5.0), (cx + 5.0, cy + 5.0), ink);
				self.line((cx - 5.0, cy + 5.0), (cx + 5.0, cy - 5.0), ink);
			}
			Button::Press => {}
		}
	}
}
