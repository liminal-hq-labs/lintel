// Goldens, keyboard and streaming tests of progress, the log view and toasts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Determinate and indeterminate progress, a phase list, a log view with severity colours and
//! toasts of each tone with an action, at 1x and 2x, in three themes and mirrored for Arabic; the
//! accessibility tree of each (the progress bar's value, the log role, the status and alert
//! nodes, and what core announces); the keyboard and pointer operation of the log view and of the
//! toasts; and a log fed through a `Proxy` from another thread. Goldens are in
//! `tests/golden/progress/`.

use std::time::{Duration, Instant};

use lintel_core::a11y;
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::{Command, Task};
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::{Theme, ThemeId};
use lintel_widgets::heading::Heading;
use lintel_widgets::log_view::{BatchSummary, LogBuffer, LogView, Severity};
use lintel_widgets::progress::{Phase, ProgressBar, ProgressTone, Step, StepState, Steps};
use lintel_widgets::toast::{Toast, ToastId, ToastQueue, ToastTone, toast_layer};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Dismiss(ToastId),
	OpenLog,
	Undo,
	Follow(bool),
	Lines(Vec<(Severity, String)>),
	Start(usize),
	Notify(ToastTone),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Which {
	Determinate,
	Indeterminate(f32),
	Steps,
	Log,
	Toasts,
	Sheet,
}

struct Lab {
	which: Which,
	buffer: LogBuffer,
	toasts: ToastQueue<Msg>,
	received: Vec<Msg>,
	following: bool,
	summary: BatchSummary,
}

/// What a build prints: ordinary lines with a few warnings and an error.
fn sample_lines(count: usize) -> Vec<(Severity, String)> {
	(0..count)
		.map(|index| {
			let text = match index % 17 {
				3 => format!("warning: unused import in module_{index}"),
				11 => format!("error[E0425]: cannot find value `x{index}` in this scope"),
				7 => format!("   Compiling crate-{index} v0.{index}.0"),
				_ => format!("    Checking package-{index} v1.{index}.0 (/work/packages/{index})"),
			};
			(Severity::classify(&text), text)
		})
		.collect()
}

impl Lab {
	fn new(which: Which) -> Lab {
		Lab {
			which,
			buffer: LogBuffer::new(),
			toasts: ToastQueue::new(),
			received: Vec::new(),
			following: true,
			summary: BatchSummary::default(),
		}
	}

	fn with_lines(which: Which, count: usize) -> Lab {
		let lab = Lab::new(which);
		lab.buffer.extend(sample_lines(count));
		lab
	}

	fn bar(&self, fraction: f32) -> Element<Msg> {
		ProgressBar::determinate(t(msg::PROGRESS_SAMPLE_BUILD), fraction).into()
	}

	fn steps(&self) -> Element<Msg> {
		Steps::new(
			t(msg::PROGRESS_SAMPLE_STEPS),
			[
				Step::new(t(msg::PROGRESS_SAMPLE_FETCH)).state(StepState::Done),
				Step::new(t(msg::PROGRESS_SAMPLE_COMPILE)).state(StepState::Current),
				Step::new(t(msg::PROGRESS_SAMPLE_PACKAGE)),
				Step::new(t(msg::PROGRESS_SAMPLE_VERIFY)).state(StepState::Failed),
			],
		)
		.into()
	}

	fn log(&self) -> Element<Msg> {
		LogView::new(t(msg::LOG_SAMPLE_NAME), &self.buffer)
			.on_follow_change(Msg::Follow)
			.into()
	}

	fn content(&self) -> Element<Msg> {
		match self.which {
			Which::Determinate => self.bar(0.45),
			Which::Indeterminate(phase) => {
				ProgressBar::indeterminate(t(msg::PROGRESS_SAMPLE_BUILD))
					.phase(Phase::new(phase))
					.into()
			}
			Which::Steps => self.steps(),
			Which::Log => self.log().grow(1.0),
			Which::Toasts => Heading::section(t(msg::PROGRESS_SAMPLE_BUILD)).into(),
			Which::Sheet => column([
				Heading::section(t(msg::PROGRESS_SAMPLE_BUILD)).into(),
				self.bar(0.45),
				ProgressBar::indeterminate(t(msg::PROGRESS_SAMPLE_BUILD))
					.phase(Phase::new(0.5))
					.into(),
				ProgressBar::determinate(t(msg::PROGRESS_SAMPLE_BUILD), 1.0)
					.tone(ProgressTone::Success)
					.into(),
				ProgressBar::determinate(t(msg::PROGRESS_SAMPLE_BUILD), 0.3)
					.tone(ProgressTone::Error)
					.into(),
				self.steps(),
				self.log().height(Dim::Px(150.0)),
			])
			.gap(Space::S3),
		}
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let mut task = Task::none();
		match &message {
			Msg::Dismiss(id) => self.toasts.dismiss(*id),
			Msg::Follow(follow) => self.following = *follow,
			Msg::Lines(lines) => {
				self.summary = self.buffer.extend(lines.iter().cloned());
				if let Some(text) = self.summary.announcement() {
					task = Task::command(Command::Announce(text));
				}
			}
			Msg::Start(batches) => {
				let batches = *batches;
				task = Task::spawn(move |proxy| {
					for batch in 0..batches {
						let lines = sample_lines(100)
							.into_iter()
							.map(|(severity, text)| (severity, format!("{batch}: {text}")))
							.collect();
						if !proxy.send(Msg::Lines(lines)) {
							return;
						}
					}
				});
			}
			Msg::Notify(tone) => {
				let toast = Toast::new(*tone, t(msg::TOAST_SAMPLE_FINISHED))
					.action(t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog);
				task = self.toasts.push(toast).1;
			}
			Msg::OpenLog | Msg::Undo => {}
		}
		self.received.push(message);
		task
	}

	fn view(&self) -> Element<Msg> {
		let content = column([self.content()])
			.padding(Padding::all(Space::S4))
			.align(Align::Stretch);
		toast_layer(content.grow(1.0), &self.toasts, Msg::Dismiss)
	}

	fn title(&self) -> UiText {
		t(msg::PROGRESS_SAMPLE_BUILD)
	}
}

fn show(app: Lab, width: f64, height: f64) -> Harness<Lab> {
	Harness::builder().size(width, height).build(app)
}

// --- Progress -----------------------------------------------------------------------------------

#[test]
fn a_determinate_bar() {
	let mut ui = show(Lab::new(Which::Determinate), 360.0, 76.0);
	ui.assert_png("progress/bar-determinate", 1.0)
		.assert_png("progress/bar-determinate", 2.0)
		.assert_a11y("progress/bar-determinate");
	let tree = ui.a11y_text();
	assert!(tree.contains("ProgressIndicator"), "{tree}");
	assert!(tree.contains("now=45 min=0 max=100"), "{tree}");
	assert!(tree.contains("value=\"45%\""), "{tree}");
}

#[test]
fn an_indeterminate_bar_at_three_phases() {
	let mut frames = Vec::new();
	for (name, phase) in [("start", 0.15), ("middle", 0.5), ("end", 0.85)] {
		let mut ui = show(Lab::new(Which::Indeterminate(phase)), 360.0, 76.0);
		ui.assert_png(&format!("progress/bar-indeterminate-{name}"), 1.0)
			.assert_png(&format!("progress/bar-indeterminate-{name}"), 2.0);
		if name == "middle" {
			ui.assert_a11y("progress/bar-indeterminate");
			let tree = ui.a11y_text();
			assert!(tree.contains("value=\"Working…\""), "{tree}");
			assert!(!tree.contains("now="), "no value to read: {tree}");
		}
		frames.push(ui.frame(1.0));
	}
	assert!(frames[0] != frames[1] && frames[1] != frames[2], "it moves");
}

#[test]
fn reduced_motion_holds_the_indeterminate_segment_still() {
	let mut theme = Theme::load(ThemeId::Afterglow).expect("the theme loads");
	theme.motion = theme.motion.reduced();
	let still = |phase: f32| {
		let mut ui = show(Lab::new(Which::Indeterminate(phase)), 360.0, 76.0);
		ui.runtime().set_theme(theme.clone());
		ui.frame(1.0)
	};
	assert!(still(0.1) == still(0.9), "the phase is ignored");
}

#[test]
fn the_phase_wraps() {
	assert_eq!(Phase::START.advance(1400).fraction(), 0.0);
	assert!((Phase::START.advance(700).fraction() - 0.5).abs() < 1e-6);
	assert!((Phase::new(-0.25).fraction() - 0.75).abs() < 1e-6);
}

#[test]
fn a_phase_list() {
	let mut ui = show(Lab::new(Which::Steps), 360.0, 150.0);
	ui.assert_png("progress/steps", 1.0)
		.assert_png("progress/steps", 2.0)
		.assert_a11y("progress/steps");
	let tree = ui.a11y_text();
	assert!(
		tree.contains("name=\"Compile\" value=\"In progress\""),
		"{tree}"
	);
	assert!(tree.contains("name=\"Verify\" value=\"Failed\""), "{tree}");
}

// --- The log view -------------------------------------------------------------------------------

fn log(lines: usize) -> Harness<Lab> {
	show(Lab::with_lines(Which::Log, lines), 520.0, 260.0)
}

#[test]
fn a_log_view_with_severity_colours() {
	let mut ui = log(60);
	ui.assert_png("progress/log-tail", 1.0)
		.assert_png("progress/log-tail", 2.0)
		.assert_a11y("progress/log-tail");
	let tree = ui.a11y_text();
	assert!(
		tree.contains("Log name=\"Build log\" value=\"60 lines\""),
		"{tree}"
	);
}

#[test]
fn a_short_log_shows_from_the_top() {
	let mut ui = log(5);
	ui.assert_png("progress/log-short", 1.0)
		.assert_png("progress/log-short", 2.0);
}

#[test]
fn the_log_follows_the_tail_until_scrolled_away() {
	let mut ui = log(200);
	ui.tab();
	let tail = ui.frame(1.0);
	ui.press(Key::ArrowUp);
	assert!(!ui.app().following, "scrolling up stops following");
	let paused = ui.frame(1.0);
	assert!(paused != tail);
	ui.assert_png("progress/log-paused", 1.0)
		.assert_png("progress/log-paused", 2.0);

	// New lines do not move a view that is not following.
	let in_view = |ui: &mut Harness<Lab>| {
		ui.a11y_text()
			.lines()
			.filter(|line| line.contains("Label value="))
			.map(|line| line.split(" bounds").next().unwrap_or("").to_string())
			.collect::<Vec<_>>()
	};
	let before = in_view(&mut ui);
	ui.dispatch(Msg::Lines(sample_lines(30)));
	assert_eq!(in_view(&mut ui), before, "the lines in view stay");
	assert_eq!(ui.app().buffer.len(), 230);

	// End resumes it and shows the newest line.
	ui.press(Key::End);
	assert!(ui.app().following);
	assert!(ui.a11y_text().contains("value=\"230 lines\""));
	ui.dispatch(Msg::Lines(sample_lines(1)));
	assert!(ui.a11y_text().contains("value=\"231 lines\""));
}

#[test]
fn appending_while_following_keeps_the_newest_line_in_view() {
	let mut ui = log(100);
	let last = |ui: &mut Harness<Lab>| {
		ui.a11y_text()
			.lines()
			.rfind(|line| line.contains("Label value="))
			.expect("a line is in view")
			.to_string()
	};
	let before = last(&mut ui);
	ui.dispatch(Msg::Lines(vec![(
		Severity::Info,
		"the newest line".to_string(),
	)]));
	let after = last(&mut ui);
	assert_ne!(before, after);
	assert!(after.contains("the newest line"), "{after}");
}

#[test]
fn the_wheel_pages_and_home_end_move_the_view() {
	let mut ui = log(500);
	ui.wheel(100.0, 100.0, 0.0, -80.0);
	assert!(!ui.app().following);
	ui.tab();
	ui.press(Key::Home);
	assert!(ui.a11y_text().contains("package-0 v1.0.0"));
	ui.press(Key::PageDown);
	ui.assert_png("progress/log-page-down", 1.0);
	ui.press(Key::End);
	assert!(ui.app().following);
	ui.press(Key::PageUp);
	assert!(!ui.app().following);
	// Scrolling back down to the bottom follows again.
	ui.wheel(100.0, 100.0, 0.0, 100_000.0);
	assert!(ui.app().following);
}

#[test]
fn the_jump_pill_resumes_following() {
	let mut ui = log(300);
	ui.wheel(100.0, 100.0, 0.0, -200.0);
	assert!(!ui.app().following);
	// The pill is at the bottom end of the view: the log is 520 by 260 inside 16 px of padding.
	ui.click(520.0 - 16.0 - 8.0 - 20.0, 260.0 - 16.0 - 8.0 - 12.0);
	assert!(ui.app().following, "the pill was clicked");
}

#[test]
fn lines_are_selected_by_pointer_and_copied() {
	let mut ui = log(40);
	ui.tab();
	// Lines are 18 px tall from y = 16 + 8; the top of the 40 lines is hidden, so drag over rows
	// near the top of the view.
	ui.press_pointer(60.0, 16.0 + 8.0 + 9.0);
	ui.hover(60.0, 16.0 + 8.0 + 9.0 + 36.0);
	ui.release_pointer(60.0, 16.0 + 8.0 + 9.0 + 36.0);
	ui.assert_png("progress/log-selected", 1.0)
		.assert_png("progress/log-selected", 2.0);
	ui.press_with(Key::Character("c".into()), Modifiers::CTRL);
	let commands = ui.take_commands();
	let Some(Command::SetClipboard(text)) = commands.first() else {
		panic!("nothing was copied: {commands:?}");
	};
	assert_eq!(text.lines().count(), 3, "{text}");
	assert!(text.lines().all(|line| !line.is_empty()));

	// Escape clears it and copying then does nothing.
	ui.press(Key::Escape);
	ui.press_with(Key::Character("c".into()), Modifiers::CTRL);
	assert!(ui.take_commands().is_empty());
}

#[test]
fn select_all_copies_every_line() {
	let mut ui = log(25);
	ui.tab();
	ui.press_with(Key::Character("a".into()), Modifiers::CTRL);
	ui.press_with(Key::Character("c".into()), Modifiers::CTRL);
	let commands = ui.take_commands();
	let Some(Command::SetClipboard(text)) = commands.first() else {
		panic!("nothing was copied: {commands:?}");
	};
	assert_eq!(text.lines().count(), 25);
	assert!(text.starts_with("    Checking package-0"));
}

#[test]
fn errors_are_announced_once_per_batch() {
	let mut ui = log(0);
	ui.dispatch(Msg::Lines(sample_lines(40)));
	let live = a11y::live_text(&ui.runtime().accessibility());
	assert_eq!(live, vec!["2 new errors in the log".to_string()]);
	assert_eq!(ui.app().summary.errors, 2);
	assert_eq!(ui.app().summary.warnings, 3);
	// A batch with no error says nothing new.
	ui.dispatch(Msg::Lines(vec![(Severity::Info, "fine".to_string())]));
	assert_eq!(
		a11y::live_text(&ui.runtime().accessibility()),
		vec!["2 new errors in the log".to_string()],
		"the earlier announcement stands"
	);
}

#[test]
fn a_log_line_is_cleaned() {
	let buffer = LogBuffer::new();
	buffer.push(Severity::Info, "a\tb\r\n");
	buffer.push(Severity::Info, "\u{1b}[31mred\u{1b}[0m text");
	buffer.push(Severity::Info, "10%\r50%\r100%");
	assert_eq!(buffer.line(0).unwrap().1, "a    b");
	assert_eq!(buffer.line(1).unwrap().1, "red text");
	assert_eq!(buffer.line(2).unwrap().1, "100%");
	assert_eq!(Severity::classify("error: nope"), Severity::Error);
	assert_eq!(Severity::classify("Warning: hm"), Severity::Warning);
	assert_eq!(Severity::classify("all good"), Severity::Info);
}

#[test]
fn a_wide_line_ends_in_an_ellipsis_and_the_log_mirrors_for_arabic() {
	let app = Lab::with_lines(Which::Log, 30);
	app.buffer.push(Severity::Error, &"x".repeat(400));
	let mut ui = show(app, 520.0, 260.0);
	ui.assert_png("progress/log-wide", 1.0);
	let mut ui = Harness::builder()
		.size(520.0, 260.0)
		.locale("ar-XB")
		.build(Lab::with_lines(Which::Log, 60));
	ui.wheel(100.0, 100.0, 0.0, -90.0);
	ui.assert_png("progress/log-ar-xb", 1.0)
		.assert_png("progress/log-ar-xb", 2.0)
		.assert_a11y("progress/log-ar-xb");
}

#[test]
fn lines_streamed_through_a_proxy_arrive_in_order() {
	let mut ui = log(0);
	ui.dispatch(Msg::Start(50));
	let deadline = Instant::now() + Duration::from_secs(20);
	while ui.app().buffer.len() < 5000 {
		assert!(Instant::now() < deadline, "the stream stalled");
		ui.pump();
		std::thread::sleep(Duration::from_millis(2));
	}
	assert_eq!(ui.app().buffer.len(), 5000);
	assert!(ui.app().buffer.line(0).unwrap().1.starts_with("0: "));
	assert!(ui.app().buffer.line(4999).unwrap().1.starts_with("49: "));
	assert!(ui.a11y_text().contains("value=\"5000 lines\""));
}

// --- Toasts ---------------------------------------------------------------------------------------

fn toast_lab() -> Lab {
	Lab::new(Which::Toasts)
}

/// A lab with one toast of `tone` and an action.
fn with_toast(tone: ToastTone, text: UiText, action: Option<(UiText, Msg)>) -> Lab {
	let mut lab = toast_lab();
	let mut toast = Toast::new(tone, text);
	if let Some((label, message)) = action {
		toast = toast.action(label, message);
	}
	let _ = lab.toasts.push(toast);
	lab
}

fn toast_cases() -> [(&'static str, Lab); 4] {
	[
		(
			"info",
			with_toast(
				ToastTone::Info,
				t(msg::TOAST_SAMPLE_PIN),
				Some((t(msg::TOAST_SAMPLE_UNDO), Msg::Undo)),
			),
		),
		(
			"success",
			with_toast(
				ToastTone::Success,
				t(msg::TOAST_SAMPLE_FINISHED),
				Some((t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog)),
			),
		),
		(
			"warning",
			with_toast(
				ToastTone::Warning,
				t(msg::TOAST_SAMPLE_WARNING),
				Some((t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog)),
			),
		),
		(
			"error",
			with_toast(
				ToastTone::Error,
				t(msg::TOAST_SAMPLE_ERROR),
				Some((t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog)),
			),
		),
	]
}

#[test]
fn a_toast_of_each_tone() {
	for (name, lab) in toast_cases() {
		let mut ui = show(lab, 600.0, 160.0);
		ui.assert_png(&format!("progress/toast-{name}"), 1.0)
			.assert_png(&format!("progress/toast-{name}"), 2.0)
			.assert_a11y(&format!("progress/toast-{name}"));
	}
}

#[test]
fn toasts_stack_in_three_themes_and_mirror_for_arabic() {
	let build = || {
		let mut lab = toast_lab();
		let _ = lab.toasts.push(
			Toast::new(ToastTone::Success, t(msg::TOAST_SAMPLE_FINISHED))
				.action(t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog),
		);
		let _ = lab
			.toasts
			.push(Toast::new(ToastTone::Warning, t(msg::TOAST_SAMPLE_WARNING)));
		let _ = lab.toasts.push(
			Toast::new(ToastTone::Error, t(msg::TOAST_SAMPLE_ERROR))
				.action(t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog),
		);
		let _ = lab
			.toasts
			.push(Toast::new(ToastTone::Info, t(msg::TOAST_SAMPLE_PIN)));
		lab
	};
	for (suffix, theme) in [
		("afterglow", ThemeId::Afterglow),
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut ui = Harness::builder()
			.size(640.0, 300.0)
			.theme(theme)
			.build(build());
		ui.assert_png(&format!("progress/toasts-{suffix}"), 1.0)
			.assert_png(&format!("progress/toasts-{suffix}"), 2.0);
		if suffix == "afterglow" {
			ui.assert_a11y("progress/toasts");
			let tree = ui.a11y_text();
			assert!(tree.contains("Alert name=\"The build failed\""), "{tree}");
			assert!(tree.contains("Status name=\"Build finished\""), "{tree}");
			assert!(!tree.contains("Pin moved"), "only three show: {tree}");
		}
	}
	let mut ui = Harness::builder()
		.size(640.0, 300.0)
		.locale("ar-XB")
		.build(build());
	ui.assert_png("progress/toasts-ar-xb", 1.0)
		.assert_png("progress/toasts-ar-xb", 2.0)
		.assert_a11y("progress/toasts-ar-xb");
}

#[test]
fn a_pushed_toast_is_announced_by_core() {
	let mut ui = show(toast_lab(), 600.0, 160.0);
	ui.dispatch(Msg::Notify(ToastTone::Success));
	assert_eq!(ui.app().toasts.len(), 1);
	assert_eq!(
		a11y::live_text(&ui.runtime().accessibility()),
		vec!["Build finished".to_string()],
		"the polite live region speaks it"
	);
	let tree = ui.a11y_text();
	assert!(tree.contains("Status name=\"Build finished\""), "{tree}");
	ui.assert_a11y("progress/toast-announced");
	// An error is an alert node as well as an announcement.
	ui.dispatch(Msg::Notify(ToastTone::Error));
	assert_eq!(ui.app().toasts.len(), 2);
	// ...and it is spoken at once, by the assertive region, without disturbing the polite one.
	let update = ui.runtime().accessibility();
	// (The lab's toasts all say "Build finished"; the regions are told apart by where it sits.)
	assert_eq!(
		a11y::assertive_text(&update),
		vec!["Build finished".to_string()]
	);
	assert_eq!(a11y::live_text(&update), vec!["Build finished".to_string()]);
}

#[test]
fn the_action_and_dismiss_buttons_work_from_the_keyboard() {
	let mut ui = show(
		with_toast(
			ToastTone::Success,
			t(msg::TOAST_SAMPLE_FINISHED),
			Some((t(msg::TOAST_SAMPLE_OPEN_LOG), Msg::OpenLog)),
		),
		600.0,
		160.0,
	);
	ui.tab();
	ui.press(Key::Enter);
	assert_eq!(ui.app().received.last(), Some(&Msg::OpenLog));
	ui.tab();
	ui.assert_png("progress/toast-focus-dismiss", 1.0)
		.assert_a11y("progress/toast-focus-dismiss");
	ui.press(Key::Enter);
	assert!(matches!(ui.app().received.last(), Some(Msg::Dismiss(_))));
	assert!(ui.app().toasts.is_empty());
	assert!(!ui.a11y_text().contains("Build finished"));
}

#[test]
fn clicking_dismiss_removes_the_toast() {
	let mut ui = show(
		with_toast(ToastTone::Info, t(msg::TOAST_SAMPLE_PIN), None),
		600.0,
		160.0,
	);
	ui.click_named("Dismiss");
	assert!(ui.app().toasts.is_empty());
}

#[test]
fn toasts_expire_and_errors_stay() {
	let mut queue: ToastQueue<Msg> = ToastQueue::new();
	let _ = queue.push(Toast::new(ToastTone::Info, t(msg::TOAST_SAMPLE_PIN)));
	let _ = queue.push(Toast::new(ToastTone::Warning, t(msg::TOAST_SAMPLE_WARNING)));
	let _ = queue.push(Toast::new(ToastTone::Error, t(msg::TOAST_SAMPLE_ERROR)));
	assert!(queue.is_timed());
	assert!(!queue.tick(4_000));
	assert!(
		queue.tick(1_000),
		"the information toast is up at five seconds"
	);
	assert_eq!(queue.len(), 2);
	assert!(queue.tick(3_000), "the warning is up at eight");
	assert_eq!(queue.len(), 1);
	assert!(!queue.tick(1_000_000), "an error stays");
	assert!(!queue.is_timed());
	assert_eq!(queue.len(), 1);
}

#[test]
fn waiting_toasts_do_not_count_down() {
	let mut queue: ToastQueue<Msg> = ToastQueue::new();
	for _ in 0..4 {
		let _ = queue.push(Toast::new(ToastTone::Info, t(msg::TOAST_SAMPLE_PIN)));
	}
	assert!(queue.tick(5_000), "the three showing go");
	assert_eq!(queue.len(), 1);
	assert!(!queue.tick(4_000), "the fourth had not started");
	assert!(queue.tick(1_000));
	assert!(queue.is_empty());
}

#[test]
fn the_toast_layer_does_not_block_the_content_beneath() {
	// With no toast the layer has nothing that takes a click: the log below still scrolls.
	let mut ui = log(300);
	ui.wheel(100.0, 100.0, 0.0, -200.0);
	assert!(!ui.app().following);
}

#[test]
fn every_focusable_node_in_the_sheet_is_named() {
	let mut ui = show(Lab::with_lines(Which::Sheet, 80), 460.0, 720.0);
	assert!(a11y::unnamed_focusable(&ui.runtime().accessibility()).is_empty());
}

// --- The sheet ------------------------------------------------------------------------------------

#[test]
fn the_sheet_in_three_themes() {
	for (suffix, theme) in [
		("afterglow", ThemeId::Afterglow),
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut ui = Harness::builder()
			.size(460.0, 720.0)
			.theme(theme)
			.build(Lab::with_lines(Which::Sheet, 80));
		ui.assert_png(&format!("progress/sheet-{suffix}"), 1.0)
			.assert_png(&format!("progress/sheet-{suffix}"), 2.0);
		if suffix == "afterglow" {
			ui.assert_a11y("progress/sheet");
		}
	}
}

#[test]
fn the_sheet_mirrors_in_a_right_to_left_locale() {
	let mut ui = Harness::builder()
		.size(460.0, 720.0)
		.locale("ar-XB")
		.build(Lab::with_lines(Which::Sheet, 80));
	ui.assert_png("progress/sheet-ar-xb", 1.0)
		.assert_png("progress/sheet-ar-xb", 2.0)
		.assert_a11y("progress/sheet-ar-xb");
}
