// The shortcuts table and dispatcher.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The shortcuts table and dispatcher.
//!
//! A [`Shortcut`] is a key and the modifiers held with it. A [`Shortcuts`] table maps shortcuts to
//! messages, and the menu model builds one from the shortcuts its items show, so the key that
//! runs a command and the text beside it in the menu cannot drift apart. [`ShortcutHost`] is the
//! widget that sits at the top of the window and runs the table: any key press that the focused
//! widget and its ancestors left alone reaches it.
//!
//! A held shortcut ([`Shortcuts::bind_hold`], for a key held to compare or to peek) sends one message
//! when the key goes down and another when it comes up.
//!
//! The host also owns the menu keys that belong to no menu: F10 and a lone Alt press (a press and
//! release of Alt with no other key between) open the first menu, and Alt with a letter opens the
//! menu whose mnemonic it is.

use std::rc::Rc;

use lintel_core::element::Element;
use lintel_core::event::{Key, KeyEvent, WidgetEvent};
use lintel_core::widget::{EventCx, Widget};
use lintel_i18n::{msg, t};

use crate::menu_model::Menus;

/// A key that is not a character.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NamedKey {
	/// Enter.
	Enter,
	/// Escape.
	Escape,
	/// Space.
	Space,
	/// Tab.
	Tab,
	/// Backspace.
	Backspace,
	/// Delete.
	Delete,
	/// Home.
	Home,
	/// End.
	End,
	/// Page up.
	PageUp,
	/// Page down.
	PageDown,
	/// Arrow up.
	ArrowUp,
	/// Arrow down.
	ArrowDown,
	/// Arrow left.
	ArrowLeft,
	/// Arrow right.
	ArrowRight,
}

impl NamedKey {
	fn of(key: &Key) -> Option<NamedKey> {
		Some(match key {
			Key::Enter => NamedKey::Enter,
			Key::Escape => NamedKey::Escape,
			Key::Space => NamedKey::Space,
			Key::Tab => NamedKey::Tab,
			Key::Backspace => NamedKey::Backspace,
			Key::Delete => NamedKey::Delete,
			Key::Home => NamedKey::Home,
			Key::End => NamedKey::End,
			Key::PageUp => NamedKey::PageUp,
			Key::PageDown => NamedKey::PageDown,
			Key::ArrowUp => NamedKey::ArrowUp,
			Key::ArrowDown => NamedKey::ArrowDown,
			Key::ArrowLeft => NamedKey::ArrowLeft,
			Key::ArrowRight => NamedKey::ArrowRight,
			_ => return None,
		})
	}

	fn label(self) -> String {
		match self {
			NamedKey::Enter => t(msg::MENU_KEY_ENTER),
			NamedKey::Escape => t(msg::MENU_KEY_ESCAPE),
			NamedKey::Space => t(msg::MENU_KEY_SPACE),
			NamedKey::Tab => t(msg::MENU_KEY_TAB),
			NamedKey::Backspace => t(msg::MENU_KEY_BACKSPACE),
			NamedKey::Delete => t(msg::MENU_KEY_DELETE),
			NamedKey::Home => t(msg::MENU_KEY_HOME),
			NamedKey::End => t(msg::MENU_KEY_END),
			NamedKey::PageUp => t(msg::MENU_KEY_PAGEUP),
			NamedKey::PageDown => t(msg::MENU_KEY_PAGEDOWN),
			NamedKey::ArrowUp => t(msg::MENU_KEY_UP),
			NamedKey::ArrowDown => t(msg::MENU_KEY_DOWN),
			NamedKey::ArrowLeft => t(msg::MENU_KEY_LEFT),
			NamedKey::ArrowRight => t(msg::MENU_KEY_RIGHT),
		}
		.resolve()
	}
}

/// The key of a shortcut.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutKey {
	/// A character key, stored in lower case.
	Char(char),
	/// A function key, 1 to 24.
	Function(u8),
	/// A key with a name.
	Named(NamedKey),
}

/// A key and the modifiers held with it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
	/// The key.
	pub key: ShortcutKey,
	/// Control is held.
	pub ctrl: bool,
	/// Shift is held.
	pub shift: bool,
	/// Alt is held.
	pub alt: bool,
}

impl Shortcut {
	/// A key with no modifier.
	pub fn plain(key: ShortcutKey) -> Shortcut {
		Shortcut {
			key,
			ctrl: false,
			shift: false,
			alt: false,
		}
	}

	/// Control and a character: `Shortcut::ctrl('s')` is Ctrl+S.
	pub fn ctrl(character: char) -> Shortcut {
		Shortcut {
			ctrl: true,
			..Shortcut::plain(ShortcutKey::Char(lower(character)))
		}
	}

	/// A function key: `Shortcut::function(5)` is F5.
	pub fn function(number: u8) -> Shortcut {
		Shortcut::plain(ShortcutKey::Function(number))
	}

	/// A named key on its own.
	pub fn named(key: NamedKey) -> Shortcut {
		Shortcut::plain(ShortcutKey::Named(key))
	}

	/// The same shortcut with Shift held too.
	pub fn with_shift(mut self) -> Shortcut {
		self.shift = true;
		self
	}

	/// The same shortcut with Alt held too.
	pub fn with_alt(mut self) -> Shortcut {
		self.alt = true;
		self
	}

	/// The same shortcut with Control held too.
	pub fn with_ctrl(mut self) -> Shortcut {
		self.ctrl = true;
		self
	}

	/// Whether `event` is this shortcut's key press.
	pub fn matches(&self, event: &KeyEvent) -> bool {
		if !event.pressed
			|| event.modifiers.logo
			|| event.modifiers.ctrl != self.ctrl
			|| event.modifiers.alt != self.alt
		{
			return false;
		}
		match (self.key, &event.key) {
			(ShortcutKey::Char(wanted), Key::Character(typed)) => {
				// Shift changes the character a layout produces, so a letter is compared by its
				// base letter and Shift only has to agree; a symbol is compared as typed.
				let mut chars = typed.chars();
				let (Some(first), None) = (chars.next(), chars.next()) else {
					return false;
				};
				let letter = first.is_alphabetic();
				lower(first) == wanted && (!letter || event.modifiers.shift == self.shift)
			}
			(ShortcutKey::Function(wanted), Key::Function(number)) => {
				*number == wanted && event.modifiers.shift == self.shift
			}
			(ShortcutKey::Named(wanted), key) => {
				NamedKey::of(key) == Some(wanted) && event.modifiers.shift == self.shift
			}
			_ => false,
		}
	}

	/// The text a menu shows beside its item, in the active locale: `Ctrl+Shift+S`. In a
	/// right-to-left locale it is one left-to-right run: the embeddings that pseudo-localised or
	/// translated key names carry are removed and the whole is wrapped in a left-to-right
	/// isolate, so it reads "Ctrl+P" and not "+CtrlP" in the middle of a right-to-left line.
	pub fn label(&self) -> String {
		let text = self.label_parts();
		if lintel_i18n::direction() == lintel_i18n::Direction::RightToLeft {
			lintel_i18n::isolate_ltr(&text)
		} else {
			text
		}
	}

	fn label_parts(&self) -> String {
		let mut text = String::new();
		if self.ctrl {
			text.push_str(&t(msg::MENU_SHORTCUT_CTRL).resolve());
		}
		if self.alt {
			text.push_str(&t(msg::MENU_SHORTCUT_ALT).resolve());
		}
		if self.shift {
			text.push_str(&t(msg::MENU_SHORTCUT_SHIFT).resolve());
		}
		match self.key {
			ShortcutKey::Char(character) => text.extend(character.to_uppercase()),
			ShortcutKey::Function(number) => {
				text.push_str(&t(msg::MENU_KEY_FUNCTION).arg("number", number).resolve());
			}
			ShortcutKey::Named(key) => text.push_str(&key.label()),
		}
		text
	}
}

fn lower(character: char) -> char {
	character.to_lowercase().next().unwrap_or(character)
}

struct Binding<Msg> {
	shortcut: Shortcut,
	message: Msg,
	enabled: bool,
	/// What a held shortcut sends when its key comes up; `None` for an ordinary one.
	release: Option<Msg>,
}

/// A table of shortcuts and what each one sends.
pub struct Shortcuts<Msg> {
	bindings: Vec<Binding<Msg>>,
}

impl<Msg> Default for Shortcuts<Msg> {
	fn default() -> Self {
		Shortcuts {
			bindings: Vec::new(),
		}
	}
}

impl<Msg> Shortcuts<Msg> {
	/// An empty table.
	pub fn new() -> Shortcuts<Msg> {
		Shortcuts::default()
	}

	/// Binds `shortcut` to `message`.
	pub fn bind(mut self, shortcut: Shortcut, message: Msg) -> Shortcuts<Msg> {
		self.push(shortcut, message, true);
		self
	}

	/// Binds `shortcut` as a held key: `start` is sent on its first press that nothing else took, and
	/// `end` when that key comes up, whatever modifiers are held by then. Repeated presses send
	/// nothing. While a text field has the focus it takes the typed character, so no hold starts.
	pub fn bind_hold(mut self, shortcut: Shortcut, start: Msg, end: Msg) -> Shortcuts<Msg> {
		self.bindings.push(Binding {
			shortcut,
			message: start,
			enabled: true,
			release: Some(end),
		});
		self
	}

	pub(crate) fn push(&mut self, shortcut: Shortcut, message: Msg, enabled: bool) {
		self.bindings.push(Binding {
			shortcut,
			message,
			enabled,
			release: None,
		});
	}

	/// How many shortcuts are bound.
	pub fn len(&self) -> usize {
		self.bindings.len()
	}

	/// Whether nothing is bound.
	pub fn is_empty(&self) -> bool {
		self.bindings.is_empty()
	}

	/// What `event` should send: the first enabled binding it matches.
	pub fn find(&self, event: &KeyEvent) -> Option<&Msg> {
		self.find_binding(event).map(|binding| &binding.message)
	}

	fn find_binding(&self, event: &KeyEvent) -> Option<&Binding<Msg>> {
		self.bindings
			.iter()
			.find(|binding| binding.enabled && binding.shortcut.matches(event))
	}

	/// The release message of the held shortcut whose key is `key`, if one is bound.
	fn release_of(&self, shortcut: Shortcut) -> Option<&Msg> {
		self.bindings
			.iter()
			.find(|binding| binding.release.is_some() && binding.shortcut == shortcut)
			.and_then(|binding| binding.release.as_ref())
	}

	/// Whether `shortcut` is bound to anything.
	pub(crate) fn binds(&self, shortcut: Shortcut) -> bool {
		self.bindings
			.iter()
			.any(|binding| binding.shortcut == shortcut)
	}

	/// Adds the bindings of `other` whose shortcut this table does not bind yet.
	pub(crate) fn absorb_new(&mut self, other: &Shortcuts<Msg>)
	where
		Msg: Clone,
	{
		for binding in &other.bindings {
			if !self.binds(binding.shortcut) {
				self.bindings.push(Binding {
					shortcut: binding.shortcut,
					message: binding.message.clone(),
					enabled: binding.enabled,
					release: binding.release.clone(),
				});
			}
		}
	}

	/// Adds every binding of `other`, held ones included, after this table's own.
	pub(crate) fn absorb(&mut self, other: &Shortcuts<Msg>)
	where
		Msg: Clone,
	{
		self.bindings
			.extend(other.bindings.iter().map(|binding| Binding {
				shortcut: binding.shortcut,
				message: binding.message.clone(),
				enabled: binding.enabled,
				release: binding.release.clone(),
			}));
	}

	/// Shortcuts bound more than once, each listed once. A table with any is a mistake: only the
	/// first binding would ever run.
	pub fn duplicates(&self) -> Vec<Shortcut> {
		let mut seen: Vec<Shortcut> = Vec::new();
		let mut duplicates: Vec<Shortcut> = Vec::new();
		for binding in &self.bindings {
			if seen.contains(&binding.shortcut) {
				if !duplicates.contains(&binding.shortcut) {
					duplicates.push(binding.shortcut);
				}
			} else {
				seen.push(binding.shortcut);
			}
		}
		duplicates
	}
}

/// What the host remembers between rebuilds.
#[derive(Default)]
struct HostState {
	/// Alt went down and nothing else has been pressed since.
	alt_alone: bool,
	/// The held shortcuts that are down, with the key each went down on.
	held: Vec<(Key, Shortcut)>,
}

/// Whether `a` and `b` are the same physical key: a letter held with Shift reports a different
/// character when Shift comes up first, so characters compare in lower case.
fn same_key(a: &Key, b: &Key) -> bool {
	match (a, b) {
		(Key::Character(a), Key::Character(b)) => a.to_lowercase() == b.to_lowercase(),
		_ => a == b,
	}
}

/// The widget at the top of a window that runs the shortcuts table and opens the menus from the
/// keyboard. It holds the window's content as its one child.
pub struct ShortcutHost<Msg> {
	table: Rc<Shortcuts<Msg>>,
	menus: Option<Menus<Msg>>,
}

impl<Msg: Clone + 'static> ShortcutHost<Msg> {
	/// A host running `table` and, when given, opening `menus` from the keyboard.
	pub fn new(table: Rc<Shortcuts<Msg>>, menus: Option<Menus<Msg>>) -> ShortcutHost<Msg> {
		ShortcutHost { table, menus }
	}

	/// The host as an element wrapping `content`, which fills it.
	pub fn wrap(self, content: Element<Msg>) -> Element<Msg> {
		Element::new(self).child(content.grow(1.0))
	}

	/// Shows or hides the marked letters that Alt reveals, repainting when that changes.
	fn hint(&self, cx: &mut EventCx<'_, Msg>, shown: bool) {
		if let Some(menus) = &self.menus
			&& menus.state().alt_hint() != shown
		{
			menus.state().set_alt_hint(shown);
			cx.request_repaint();
		}
	}

	fn open_menu_key(&self, cx: &mut EventCx<'_, Msg>, key: &KeyEvent) -> bool {
		let Some(menus) = &self.menus else {
			return false;
		};
		let alone = key.modifiers.alt && !key.modifiers.ctrl && !key.modifiers.logo;
		if key.key == Key::Function(10) && !key.modifiers.ctrl && !key.modifiers.alt {
			if key.modifiers.shift {
				return false;
			}
			return menus.open_first(cx);
		}
		if alone
			&& !key.modifiers.shift
			&& let Key::Character(typed) = &key.key
			&& let Some(letter) = typed.chars().next()
		{
			return menus.open_by_mnemonic(cx, letter);
		}
		false
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for ShortcutHost<Msg> {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if let WidgetEvent::PointerDown { .. } = event {
			// The next pointer press hides the Alt hint (UIK-196); a press a widget consumed
			// reaches the menus' own widgets, which hide it themselves.
			self.hint(cx, false);
			return;
		}
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed {
			let held = &mut cx.state_mut::<HostState>().held;
			if let Some(at) = held.iter().position(|(down, _)| same_key(down, &key.key)) {
				let (_, shortcut) = held.remove(at);
				if let Some(message) = self.table.release_of(shortcut) {
					cx.emit(message.clone());
					cx.consume();
				}
				return;
			}
			if key.key == Key::Alt {
				let alone = std::mem::take(&mut cx.state_mut::<HostState>().alt_alone);
				// Alt+Tab, for one: the desktop took the rest of the chord.
				if cx.interrupted() {
					self.hint(cx, false);
				} else if alone
					&& let Some(menus) = &self.menus
					&& menus.open_first(cx)
				{
					cx.consume();
				} else if !alone {
					self.hint(cx, false);
				}
			}
			return;
		}
		if key.key == Key::Alt {
			if !key.repeat {
				cx.state_mut::<HostState>().alt_alone = true;
				self.hint(cx, true);
			}
			return;
		}
		cx.state_mut::<HostState>().alt_alone = false;
		if !key.modifiers.alt {
			self.hint(cx, false);
		}
		if self.open_menu_key(cx, key) {
			cx.consume();
			return;
		}
		let Some(binding) = self.table.find_binding(key) else {
			return;
		};
		if binding.release.is_some() {
			let held = &mut cx.state_mut::<HostState>().held;
			let down = held.iter().any(|(down, _)| same_key(down, &key.key));
			if down {
				// A repeat of the held key: the hold already started.
				cx.consume();
			} else if !key.repeat {
				held.push((key.key.clone(), binding.shortcut));
				cx.emit(binding.message.clone());
				cx.consume();
			}
			return;
		}
		cx.emit(binding.message.clone());
		cx.consume();
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_core::event::Modifiers;

	fn chord(text: &str, modifiers: Modifiers) -> KeyEvent {
		KeyEvent::typed(text).with(modifiers)
	}

	#[test]
	fn a_shortcut_matches_its_letter_with_exactly_its_modifiers() {
		let save = Shortcut::ctrl('s');
		assert!(save.matches(&chord("s", Modifiers::CTRL)));
		assert!(!save.matches(&chord("s", Modifiers::NONE)));
		let save_as = Shortcut::ctrl('s').with_shift();
		assert!(save_as.matches(&chord(
			"S",
			Modifiers {
				ctrl: true,
				shift: true,
				..Modifiers::NONE
			}
		)));
		assert!(!save_as.matches(&chord("s", Modifiers::CTRL)));
	}

	#[test]
	fn function_and_named_keys_match() {
		assert!(Shortcut::function(5).matches(&KeyEvent::press(Key::Function(5))));
		assert!(!Shortcut::function(5).matches(&KeyEvent::press(Key::Function(6))));
		let delete = Shortcut::named(NamedKey::Delete);
		assert!(delete.matches(&KeyEvent::press(Key::Delete)));
		assert!(!delete.matches(&KeyEvent::press(Key::Delete).with(Modifiers::CTRL)));
	}

	#[test]
	fn a_release_never_matches() {
		let mut release = chord("s", Modifiers::CTRL);
		release.pressed = false;
		assert!(!Shortcut::ctrl('s').matches(&release));
	}

	#[test]
	fn a_table_finds_enabled_bindings_and_reports_duplicates() {
		let mut table = Shortcuts::new()
			.bind(Shortcut::ctrl('s'), 1)
			.bind(Shortcut::ctrl('o'), 2);
		table.push(Shortcut::ctrl('p'), 3, false);
		assert_eq!(table.find(&chord("o", Modifiers::CTRL)), Some(&2));
		assert_eq!(table.find(&chord("p", Modifiers::CTRL)), None);
		assert!(table.duplicates().is_empty());
		let table = table.bind(Shortcut::ctrl('s'), 4);
		assert_eq!(table.duplicates(), vec![Shortcut::ctrl('s')]);
		assert_eq!(table.len(), 4);
	}
}
