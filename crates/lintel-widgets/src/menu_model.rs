// The menu model, declared once for the app menu and the menu bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The menu model, declared once for the app menu, the menu bar and context menus.
//!
//! A [`MenuModel`] is a list of [`Menu`]s (File, Edit, View, Help), each a list of entries: items,
//! separators and submenus. The menu bar shows the menus as titles; the app menu button shows the
//! same entries as one flat list with a separator between menus, so labels, shortcuts, ticks and
//! disabled items cannot drift between the two. [`Menus`] bundles the model with the open state
//! and builds each widget that shows it.
//!
//! **Labels** may mark a mnemonic with `&` before a letter (`&Save`; `&&` is a literal ampersand),
//! the letter that opens or chooses the entry while a menu is open.
//!
//! **Disabled items stay visible**, dimmed, and cannot be highlighted or chosen.
//!
//! **State.** Which menu is open and what is highlighted is a [`Session`], held by the app in a
//! [`MenuState`] and changed only by [`MenuEvent`]s the widgets send. The layout and drawing of
//! the open menus are in `menu_popup.rs`; the keyboard rules are here, as plain functions of the
//! model and the session, so they are tested without a window.

use std::cell::{Cell, Ref, RefCell};
use std::rc::Rc;

use lintel_core::element::Element;
use lintel_core::event::{Key, KeyEvent};
use lintel_core::geometry::{Point, Rect};
use lintel_core::id::WidgetId;
use lintel_core::overlay::{Anchor, Overlay};
use lintel_core::widget::EventCx;
use lintel_i18n::UiText;

use crate::app_menu::AppMenuButton;
use crate::context_menu::ContextMenu;
use crate::menu_bar::MenuBar;
use crate::menu_popup::MenuLayer;
use crate::ribbon::RibbonIcon;
use crate::shortcuts::{Shortcut, ShortcutHost, Shortcuts};

/// What kind of item an entry is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
	/// Does something when chosen.
	Action,
	/// A tick that is on or off.
	Check(bool),
	/// One of a group, ticked with a dot when it is the chosen one.
	Radio(bool),
}

/// One item of a menu: a label, what it sends and how it looks.
#[derive(Clone, Debug)]
pub struct MenuItem<Msg> {
	pub(crate) label: UiText,
	pub(crate) kind: ItemKind,
	pub(crate) icon: Option<RibbonIcon>,
	pub(crate) shortcut: Option<Shortcut>,
	pub(crate) enabled: bool,
	pub(crate) message: Msg,
}

impl<Msg> MenuItem<Msg> {
	/// An item labelled `label` that sends `message` when chosen.
	pub fn new(label: UiText, message: Msg) -> MenuItem<Msg> {
		MenuItem {
			label,
			kind: ItemKind::Action,
			icon: None,
			shortcut: None,
			enabled: true,
			message,
		}
	}

	/// A tick item: `checked` is whether it is on now, and `message` should toggle it.
	pub fn check(label: UiText, checked: bool, message: Msg) -> MenuItem<Msg> {
		MenuItem {
			kind: ItemKind::Check(checked),
			..MenuItem::new(label, message)
		}
	}

	/// A radio item: `selected` is whether it is the chosen one now.
	pub fn radio(label: UiText, selected: bool, message: Msg) -> MenuItem<Msg> {
		MenuItem {
			kind: ItemKind::Radio(selected),
			..MenuItem::new(label, message)
		}
	}

	/// A glyph drawn before the label, in the label's colour. Every row of a panel keeps the icon
	/// column when any entry has an icon, so labels line up.
	pub fn icon(mut self, icon: RibbonIcon) -> MenuItem<Msg> {
		self.icon = Some(icon);
		self
	}

	/// The shortcut shown beside the item and run by the host's table.
	pub fn shortcut(mut self, shortcut: Shortcut) -> MenuItem<Msg> {
		self.shortcut = Some(shortcut);
		self
	}

	/// Whether the item can be chosen. A disabled item stays in the menu.
	pub fn enabled(mut self, enabled: bool) -> MenuItem<Msg> {
		self.enabled = enabled;
		self
	}

	/// The shortcut the item shows and binds, if it has one. Named apart from the builder
	/// [`shortcut`](MenuItem::shortcut), which sets it.
	pub fn shortcut_key(&self) -> Option<Shortcut> {
		self.shortcut
	}
}

/// One line of a menu.
#[derive(Clone, Debug)]
pub enum MenuEntry<Msg> {
	/// An item.
	Item(MenuItem<Msg>),
	/// A line between groups of items.
	Separator,
	/// An item that opens a menu beside it.
	Submenu(Menu<Msg>),
	/// A small title over the group of items beneath it. It cannot be chosen.
	Heading(UiText),
	/// The app's mark and name, at the head of the app menu. It cannot be chosen.
	Header(MenuHeader),
}

/// What the header at the head of the app menu draws beside the app's name.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AppMark {
	/// An icon, from the paths of an SVG master (`assets/icon.svg`), filled in the accent colour.
	/// The master is on a 32 px grid.
	Icon(&'static str),
	/// A lockup, the mark and the name drawn from one SVG master (`assets/wordmark.svg`) 22 px
	/// tall: Planboard's header. The mark takes the accent and the lettering the text colour. The
	/// header's name stays its accessible name and is not drawn.
	Wordmark(&'static str),
}

/// The app's mark and name, shown at the head of the app menu (`MenuEntry::Header`).
#[derive(Clone, Debug)]
pub struct MenuHeader {
	/// The mark.
	pub mark: AppMark,
	/// The app's name.
	pub name: UiText,
}

impl MenuHeader {
	/// A header of `mark` and `name`.
	pub fn new(mark: AppMark, name: UiText) -> MenuHeader {
		MenuHeader { mark, name }
	}
}

impl<Msg> From<MenuItem<Msg>> for MenuEntry<Msg> {
	fn from(item: MenuItem<Msg>) -> Self {
		MenuEntry::Item(item)
	}
}

impl<Msg> From<Menu<Msg>> for MenuEntry<Msg> {
	fn from(menu: Menu<Msg>) -> Self {
		MenuEntry::Submenu(menu)
	}
}

impl<Msg> MenuEntry<Msg> {
	/// Whether the keyboard and pointer can land on the entry.
	pub fn selectable(&self) -> bool {
		match self {
			MenuEntry::Item(item) => item.enabled,
			MenuEntry::Separator | MenuEntry::Heading(_) | MenuEntry::Header(_) => false,
			MenuEntry::Submenu(menu) => menu.enabled,
		}
	}

	pub(crate) fn icon(&self) -> Option<RibbonIcon> {
		match self {
			MenuEntry::Item(item) => item.icon,
			MenuEntry::Submenu(menu) => menu.icon,
			_ => None,
		}
	}

	pub(crate) fn label(&self) -> Option<&UiText> {
		match self {
			MenuEntry::Item(item) => Some(&item.label),
			MenuEntry::Separator | MenuEntry::Heading(_) | MenuEntry::Header(_) => None,
			MenuEntry::Submenu(menu) => Some(&menu.label),
		}
	}
}

/// A menu: a title and its entries. A submenu is a menu inside another.
#[derive(Clone, Debug)]
pub struct Menu<Msg> {
	pub(crate) label: UiText,
	pub(crate) entries: Vec<MenuEntry<Msg>>,
	pub(crate) icon: Option<RibbonIcon>,
	pub(crate) enabled: bool,
	pub(crate) strong: bool,
}

impl<Msg> Menu<Msg> {
	/// A menu titled `label` holding `entries`.
	pub fn new(label: UiText, entries: impl IntoIterator<Item = MenuEntry<Msg>>) -> Menu<Msg> {
		Menu {
			label,
			entries: entries.into_iter().collect(),
			icon: None,
			enabled: true,
			strong: false,
		}
	}

	/// A glyph drawn before the label when this menu is a submenu entry of another. The bar's
	/// titles do not show it.
	pub fn icon(mut self, icon: RibbonIcon) -> Menu<Msg> {
		self.icon = Some(icon);
		self
	}

	/// Whether the menu's title in the bar is bold: macOS' application menu, named after the app.
	pub fn strong(mut self, strong: bool) -> Menu<Msg> {
		self.strong = strong;
		self
	}

	/// Whether the menu can be opened. A disabled menu stays visible.
	pub fn enabled(mut self, enabled: bool) -> Menu<Msg> {
		self.enabled = enabled;
		self
	}

	/// The entries.
	pub fn entries(&self) -> &[MenuEntry<Msg>] {
		&self.entries
	}
}

/// Every menu of a window, declared once.
#[derive(Clone, Debug)]
pub struct MenuModel<Msg> {
	pub(crate) menus: Vec<Menu<Msg>>,
}

impl<Msg> MenuModel<Msg> {
	/// A model of `menus`, in the order the bar shows them.
	pub fn new(menus: impl IntoIterator<Item = Menu<Msg>>) -> MenuModel<Msg> {
		MenuModel {
			menus: menus.into_iter().collect(),
		}
	}

	/// The menus.
	pub fn menus(&self) -> &[Menu<Msg>] {
		&self.menus
	}

	/// The shortcuts the menus show, in the order shown, without repeats. An app that binds keys
	/// of its own checks them against this list instead of keeping a copy of what the menu has.
	pub fn shown_shortcuts(&self) -> Vec<Shortcut> {
		let mut out = Vec::new();
		for menu in &self.menus {
			listed_shortcuts(&menu.entries, &mut out);
		}
		dedup_keep_order(out)
	}
}

fn dedup_keep_order(list: Vec<Shortcut>) -> Vec<Shortcut> {
	let mut seen: Vec<Shortcut> = Vec::with_capacity(list.len());
	for shortcut in list {
		if !seen.contains(&shortcut) {
			seen.push(shortcut);
		}
	}
	seen
}

impl<Msg: Clone> MenuModel<Msg> {
	/// The app menu's flat list: every menu's entries one after another, with one separator
	/// between menus and none at either end. Submenus stay submenus.
	pub fn flat(&self) -> Vec<MenuEntry<Msg>> {
		let mut flat: Vec<MenuEntry<Msg>> = Vec::new();
		for menu in &self.menus {
			if menu.entries.is_empty() {
				continue;
			}
			if !flat.is_empty() && !matches!(flat.last(), Some(MenuEntry::Separator)) {
				flat.push(MenuEntry::Separator);
			}
			for entry in &menu.entries {
				let repeated = matches!(
					(flat.last(), entry),
					(Some(MenuEntry::Separator), MenuEntry::Separator)
				);
				if !repeated {
					flat.push(entry.clone());
				}
			}
		}
		while matches!(flat.last(), Some(MenuEntry::Separator)) {
			flat.pop();
		}
		flat
	}

	/// The shortcuts every item in the model shows, as a table that sends each item's message.
	pub fn shortcuts(&self) -> Shortcuts<Msg> {
		let mut table = Shortcuts::new();
		for menu in &self.menus {
			collect_shortcuts(&menu.entries, menu.enabled, &mut table);
		}
		table
	}
}

/// Every shortcut the items of `entries` show, submenus included, in the order shown.
fn listed_shortcuts<Msg>(entries: &[MenuEntry<Msg>], out: &mut Vec<Shortcut>) {
	for entry in entries {
		match entry {
			MenuEntry::Item(item) => out.extend(item.shortcut),
			MenuEntry::Submenu(menu) => listed_shortcuts(&menu.entries, out),
			MenuEntry::Separator | MenuEntry::Heading(_) | MenuEntry::Header(_) => {}
		}
	}
}

fn collect_shortcuts<Msg: Clone>(
	entries: &[MenuEntry<Msg>],
	enabled: bool,
	table: &mut Shortcuts<Msg>,
) {
	for entry in entries {
		match entry {
			MenuEntry::Item(item) => {
				if let Some(shortcut) = item.shortcut {
					table.push(shortcut, item.message.clone(), enabled && item.enabled);
				}
			}
			MenuEntry::Separator | MenuEntry::Heading(_) | MenuEntry::Header(_) => {}
			MenuEntry::Submenu(menu) => {
				collect_shortcuts(&menu.entries, enabled && menu.enabled, table);
			}
		}
	}
}

// --- Mnemonics ----------------------------------------------------------------------------

/// A label split into the text to show and the letter marked with `&`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mnemonic {
	/// The label without its marker.
	pub text: String,
	/// The byte range of the marked character inside `text`, when there is one.
	pub mark: Option<(usize, usize)>,
}

impl Mnemonic {
	/// Splits `label`: `&Save` marks the S, `&&` is a literal ampersand, and only the first
	/// marker counts.
	pub fn parse(label: &str) -> Mnemonic {
		let mut text = String::with_capacity(label.len());
		let mut mark = None;
		let mut chars = label.chars().peekable();
		while let Some(character) = chars.next() {
			if character != '&' {
				text.push(character);
				continue;
			}
			match chars.peek() {
				Some('&') => {
					chars.next();
					text.push('&');
				}
				Some(next) if mark.is_none() && !next.is_whitespace() => {
					let start = text.len();
					let marked = chars.next().unwrap_or(' ');
					text.push(marked);
					mark = Some((start, text.len()));
				}
				_ => {}
			}
		}
		Mnemonic { text, mark }
	}

	/// The marked letter, in lower case.
	pub fn letter(&self) -> Option<char> {
		let (start, end) = self.mark?;
		self.text[start..end]
			.chars()
			.next()
			.and_then(|character| character.to_lowercase().next())
	}
}

// --- Open state ---------------------------------------------------------------------------

/// What opened the menu.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Source {
	/// A menu of the menu bar, by index.
	Bar {
		/// Which menu.
		menu: usize,
	},
	/// The app menu button's flat list.
	App,
	/// A context menu, by index, at a point in the window.
	Context {
		/// Which context menu.
		id: usize,
		/// Where it was asked for.
		at: Point,
	},
}

/// An open menu: where it came from and what is highlighted in each open panel.
///
/// `highlight[0]` is the first panel's highlighted entry and the last element is the panel the
/// keyboard is in. A panel after the first is open because the entry highlighted before it is a
/// submenu.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
	/// What opened it.
	pub source: Source,
	/// The highlighted entry of each open panel.
	pub highlight: Vec<Option<usize>>,
	/// What has been typed to find an entry.
	pub find: String,
	/// The widget to give the focus back to when the menu closes.
	pub return_focus: Option<WidgetId>,
	/// Whether the keyboard opened it (F10, a lone Alt, Alt with a letter, Enter or Down on a
	/// title). In [`MnemonicMode::OnAlt`] the marked letters show only in such a session.
	pub by_keyboard: bool,
}

impl Session {
	/// A session for `source` with nothing highlighted.
	pub fn new(source: Source, return_focus: Option<WidgetId>) -> Session {
		Session {
			source,
			highlight: vec![None],
			find: String::new(),
			return_focus,
			by_keyboard: false,
		}
	}

	/// The same session, marked as opened by the keyboard (or not).
	pub fn keyboard(mut self, by_keyboard: bool) -> Session {
		self.by_keyboard = by_keyboard;
		self
	}

	/// The same session with the first entry highlighted, as the keyboard opens one.
	pub fn highlighted(mut self, entry: Option<usize>) -> Session {
		self.highlight = vec![entry];
		self
	}

	/// The index of the panel the keyboard is in.
	pub fn level(&self) -> usize {
		self.highlight.len() - 1
	}

	/// The entry highlighted in the active panel.
	pub fn current(&self) -> Option<usize> {
		self.highlight.last().copied().flatten()
	}
}

/// A change to the open menu, sent by the widgets and applied with [`MenuState::apply`].
#[derive(Clone, Debug, PartialEq)]
pub enum MenuEvent {
	/// Open a menu, or change the open one; `None` closes it.
	Set(Option<Session>),
}

/// Where the widgets that show menus put their boxes, so the open menu can sit under its title.
#[derive(Default, Debug)]
pub struct Anchors {
	/// The window-sized layer the open menu draws in.
	pub layer: Option<WidgetId>,
	/// The menu bar.
	pub bar: Option<WidgetId>,
	/// The box of each menu title.
	pub titles: Vec<Rect>,
	/// The app menu button and its box.
	pub app_button: Option<(WidgetId, Rect)>,
}

/// The app's part of the menus: what is open, and where the anchors are. Keep one in the model,
/// pass `apply` the [`MenuEvent`]s that arrive, and hand a clone to [`Menus::new`] in the view.
#[derive(Clone, Default, Debug)]
pub struct MenuState {
	session: Option<Session>,
	anchors: Rc<RefCell<Anchors>>,
	/// Alt is down, or was pressed alone and nothing has happened since: the marked letters show
	/// for a moment even with no menu open ([`MnemonicMode::OnAlt`]).
	alt_hint: Rc<Cell<bool>>,
}

impl MenuState {
	/// Nothing open.
	pub fn new() -> MenuState {
		MenuState::default()
	}

	/// The open menu, if any.
	pub fn session(&self) -> Option<&Session> {
		self.session.as_ref()
	}

	/// Whether a menu is open.
	pub fn is_open(&self) -> bool {
		self.session.is_some()
	}

	/// Applies an event the widgets sent.
	pub fn apply(&mut self, event: MenuEvent) {
		match event {
			MenuEvent::Set(session) => self.session = session,
		}
	}

	/// Whether the Alt hint is showing the marked letters.
	pub fn alt_hint(&self) -> bool {
		self.alt_hint.get()
	}

	pub(crate) fn set_alt_hint(&self, shown: bool) {
		self.alt_hint.set(shown);
	}

	pub(crate) fn anchors(&self) -> Ref<'_, Anchors> {
		self.anchors.borrow()
	}

	pub(crate) fn anchors_mut(&self) -> std::cell::RefMut<'_, Anchors> {
		self.anchors.borrow_mut()
	}
}

/// When the marked letter of a label is underlined (UIK-196).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum MnemonicMode {
	/// Always, as the first version drew them.
	Always,
	/// Only after Alt is pressed or a menu was opened from the keyboard, and again hidden when the
	/// menu closes or the next pointer press comes (Windows and GTK).
	#[default]
	OnAlt,
}

impl MnemonicMode {
	/// Both modes, in the order a menu lists them.
	pub const ALL: [MnemonicMode; 2] = [MnemonicMode::OnAlt, MnemonicMode::Always];

	/// The name a setting and `--mnemonics` take.
	pub const fn name(self) -> &'static str {
		match self {
			MnemonicMode::Always => "always",
			MnemonicMode::OnAlt => "on-alt",
		}
	}

	/// The mode called `name`.
	pub fn from_name(name: &str) -> Option<MnemonicMode> {
		MnemonicMode::ALL
			.into_iter()
			.find(|mode| mode.name() == name)
	}
}

// --- Menus --------------------------------------------------------------------------------

type ToMessage<Msg> = Rc<dyn Fn(MenuEvent) -> Msg>;

struct Inner<Msg> {
	model: MenuModel<Msg>,
	flat: Vec<MenuEntry<Msg>>,
	contexts: Vec<Menu<Msg>>,
	state: MenuState,
	to_message: ToMessage<Msg>,
	bar_visible: bool,
	extra: Shortcuts<Msg>,
	mnemonics: MnemonicMode,
}

/// The model, the open state and the way to reach the app, bundled so each widget gets the same
/// ones. Cloning is cheap.
pub struct Menus<Msg> {
	inner: Rc<Inner<Msg>>,
}

impl<Msg> Clone for Menus<Msg> {
	fn clone(&self) -> Self {
		Menus {
			inner: self.inner.clone(),
		}
	}
}

impl<Msg: Clone + 'static> Menus<Msg> {
	/// Menus for `model`, with the open `state` and a function wrapping a [`MenuEvent`] in the
	/// app's own message.
	pub fn new(
		model: MenuModel<Msg>,
		state: &MenuState,
		to_message: impl Fn(MenuEvent) -> Msg + 'static,
	) -> Menus<Msg> {
		let flat = model.flat();
		Menus {
			inner: Rc::new(Inner {
				model,
				flat,
				contexts: Vec::new(),
				state: state.clone(),
				to_message: Rc::new(to_message),
				bar_visible: true,
				extra: Shortcuts::new(),
				mnemonics: MnemonicMode::default(),
			}),
		}
	}

	fn edit(self, change: impl FnOnce(&mut Inner<Msg>)) -> Menus<Msg> {
		let mut inner = Rc::try_unwrap(self.inner)
			.unwrap_or_else(|_| panic!("Menus is configured before it is cloned into widgets"));
		change(&mut inner);
		Menus {
			inner: Rc::new(inner),
		}
	}

	/// Adds a context menu; its index (in the order added) is what [`Menus::context`] takes.
	pub fn with_context_menu(self, menu: Menu<Msg>) -> Menus<Msg> {
		self.edit(|inner| inner.contexts.push(menu))
	}

	/// Whether the menu bar is shown. With it off, F10 and a lone Alt open the app menu instead,
	/// and the mnemonic keys do nothing outside an open menu.
	pub fn bar_visible(self, visible: bool) -> Menus<Msg> {
		self.edit(|inner| inner.bar_visible = visible)
	}

	/// Gives the app menu button its own list instead of every bar menu one after another. Used
	/// where the bar is not the app's whole menu (the gallery's toggles lead its list).
	pub fn app_entries(self, entries: Vec<MenuEntry<Msg>>) -> Menus<Msg> {
		self.edit(|inner| inner.flat = entries)
	}

	/// When the marked letters are underlined; the default is [`MnemonicMode::OnAlt`].
	pub fn mnemonics(self, mode: MnemonicMode) -> Menus<Msg> {
		self.edit(|inner| inner.mnemonics = mode)
	}

	/// Whether the marked letters show now, for `session` (the open one, if any).
	pub(crate) fn mnemonics_visible(&self, session: Option<&Session>) -> bool {
		match self.inner.mnemonics {
			MnemonicMode::Always => true,
			MnemonicMode::OnAlt => {
				self.inner.state.alt_hint() || session.is_some_and(|session| session.by_keyboard)
			}
		}
	}

	/// Extra shortcuts beside those the menu items show.
	pub fn with_shortcuts(self, extra: Shortcuts<Msg>) -> Menus<Msg> {
		self.edit(|inner| inner.extra = extra)
	}

	/// The shortcuts the menus bind: those of the bar's menus, then those of the app menu's own
	/// list ([`app_entries`](Menus::app_entries)), in the order shown, without repeats. It is the
	/// key set of [`shortcut_table`](Menus::shortcut_table) less the app's
	/// [`with_shortcuts`](Menus::with_shortcuts) extras, so an app that binds keys of its own
	/// skips these instead of keeping a list of what the menu has. Context menus' keys are shown
	/// but not bound, and are not in it.
	pub fn shown_shortcuts(&self) -> Vec<Shortcut> {
		let mut out = self.inner.model.shown_shortcuts();
		listed_shortcuts(&self.inner.flat, &mut out);
		dedup_keep_order(out)
	}

	/// The table the host runs: the menu items' shortcuts, those of the app menu's own list
	/// ([`app_entries`](Menus::app_entries)) that the model does not show, then the extras. So a
	/// key the app menu shows is a key that works.
	pub fn shortcut_table(&self) -> Shortcuts<Msg> {
		let mut table = self.inner.model.shortcuts();
		let mut flat = Shortcuts::new();
		collect_shortcuts(&self.inner.flat, true, &mut flat);
		table.absorb_new(&flat);
		table.absorb(&self.inner.extra);
		table
	}

	// --- The widgets --------------------------------------------------------------------

	/// The menu bar: one title per menu.
	pub fn bar(&self) -> Element<Msg> {
		Element::new(MenuBar::new(self.clone()))
	}

	/// The app menu button, which opens the flat list. `label` is its accessible name.
	pub fn app_button(&self, label: UiText) -> Element<Msg> {
		Element::new(AppMenuButton::new(self.clone(), label))
	}

	/// The app menu button as the app's `mark` and `name`, in place of the three lines: the
	/// convention on GNOME and Windows. It opens the same list; `label` is its accessible name.
	pub fn app_button_branded(
		&self,
		label: UiText,
		mark: crate::app_menu::AppButtonMark,
		name: UiText,
	) -> Element<Msg> {
		Element::new(AppMenuButton::branded(self.clone(), label, mark, name))
	}

	/// `content` with the context menu `id` on a right click or Shift+F10.
	pub fn context(&self, id: usize, content: Element<Msg>) -> Element<Msg> {
		Element::new(ContextMenu::new(self.clone(), id)).child(content.grow(1.0))
	}

	/// The window root: runs the shortcuts, opens menus from the keyboard, and draws the open menu
	/// over `content`. The view returns this as its root so the open menu covers everything.
	pub fn host(&self, content: Element<Msg>) -> Element<Msg> {
		// The layer floats on core's overlay stack while a menu is open, filling the window; core
		// moves the focus into it as it appears and gives it back as it goes (UIK-174).
		let mut layers = vec![content];
		if self.inner.state.is_open() {
			layers.push(
				Element::new(MenuLayer::new(self.clone()))
					.overlay(Overlay::new(Anchor::Fill).take_focus(true)),
			);
		}
		let stacked = lintel_core::layout::stack(layers).grow(1.0);
		ShortcutHost::new(Rc::new(self.shortcut_table()), Some(self.clone())).wrap(stacked)
	}

	// --- What the widgets read ----------------------------------------------------------

	pub(crate) fn state(&self) -> &MenuState {
		&self.inner.state
	}

	pub(crate) fn model(&self) -> &MenuModel<Msg> {
		&self.inner.model
	}

	pub(crate) fn context_menu(&self, id: usize) -> Option<&Menu<Msg>> {
		self.inner.contexts.get(id)
	}

	pub(crate) fn send(&self, event: MenuEvent) -> Msg {
		(self.inner.to_message)(event)
	}

	/// The entries the first panel of `source` shows.
	pub fn root_entries(&self, source: &Source) -> &[MenuEntry<Msg>] {
		match source {
			Source::Bar { menu } => self
				.inner
				.model
				.menus
				.get(*menu)
				.map_or(&[], |menu| &menu.entries),
			Source::App => &self.inner.flat,
			Source::Context { id, .. } => self
				.inner
				.contexts
				.get(*id)
				.map_or(&[], |menu| &menu.entries),
		}
	}

	/// The entries panel `level` of `session` shows.
	pub fn entries_at(&self, session: &Session, level: usize) -> &[MenuEntry<Msg>] {
		let mut entries = self.root_entries(&session.source);
		for index in 0..level {
			let Some(Some(chosen)) = session.highlight.get(index) else {
				return &[];
			};
			match entries.get(*chosen) {
				Some(MenuEntry::Submenu(menu)) => entries = &menu.entries,
				_ => return &[],
			}
		}
		entries
	}

	// --- Opening ------------------------------------------------------------------------

	/// Sends `session` to the app and moves the focus into the open menu, so its keys reach it.
	pub(crate) fn open(&self, cx: &mut EventCx<'_, Msg>, session: Session) {
		// The layer is an overlay that takes the focus when the app's state shows it. A menu
		// that is open shows the letters by its own `by_keyboard`, so the Alt hint is done.
		self.inner.state.set_alt_hint(false);
		cx.emit(self.send(MenuEvent::Set(Some(session))));
		cx.request_repaint();
	}

	/// Closes the open menu and gives the focus back.
	pub(crate) fn close(&self, cx: &mut EventCx<'_, Msg>, session: &Session) {
		// Core gives the focus back to what had it when the layer goes.
		let _ = session;
		self.inner.state.set_alt_hint(false);
		cx.emit(self.send(MenuEvent::Set(None)));
		cx.request_repaint();
	}

	/// Opens the first menu from the keyboard (F10, a lone Alt): the bar's first menu when the bar
	/// is shown, the app menu when it is not. Returns whether there was a menu to open.
	pub(crate) fn open_first(&self, cx: &mut EventCx<'_, Msg>) -> bool {
		if self.inner.state.is_open() {
			return false;
		}
		let source = if self.inner.bar_visible && !self.inner.model.menus.is_empty() {
			Source::Bar { menu: 0 }
		} else if !self.inner.flat.is_empty() {
			Source::App
		} else {
			return false;
		};
		let first = first_selectable(self.root_entries(&source));
		self.open(
			cx,
			Session::new(source, None).highlighted(first).keyboard(true),
		);
		true
	}

	/// Opens the bar menu whose mnemonic is `letter` (Alt plus the letter).
	pub(crate) fn open_by_mnemonic(&self, cx: &mut EventCx<'_, Msg>, letter: char) -> bool {
		if !self.inner.bar_visible || self.inner.state.is_open() {
			return false;
		}
		let wanted = letter.to_lowercase().next().unwrap_or(letter);
		let found = self.inner.model.menus.iter().position(|menu| {
			menu.enabled && Mnemonic::parse(&menu.label.resolve()).letter() == Some(wanted)
		});
		let Some(menu) = found else {
			return false;
		};
		let source = Source::Bar { menu };
		let first = first_selectable(self.root_entries(&source));
		self.open(
			cx,
			Session::new(source, None).highlighted(first).keyboard(true),
		);
		true
	}

	// --- The keyboard -------------------------------------------------------------------

	/// What a key press does to the open menu.
	pub fn navigate(&self, session: &Session, key: &KeyEvent, rtl: bool) -> Navigation<Msg> {
		let mut next = session.clone();
		let level = session.level();
		let entries = self.entries_at(session, level);
		let current = session.current();
		let (forward, back) = if rtl {
			(Key::ArrowLeft, Key::ArrowRight)
		} else {
			(Key::ArrowRight, Key::ArrowLeft)
		};
		let mut handled = true;
		let mut activate = None;
		let mut typed = false;
		match &key.key {
			Key::ArrowDown => next.set_current(step(entries, current, true)),
			Key::ArrowUp => next.set_current(step(entries, current, false)),
			Key::Home => next.set_current(first_selectable(entries)),
			Key::End => next.set_current(last_selectable(entries)),
			k if *k == forward => match current.and_then(|index| entries.get(index)) {
				Some(MenuEntry::Submenu(_)) => next.open_submenu(self, true),
				_ => {
					if let (Source::Bar { menu }, 0) = (session.source, level) {
						next = self.bar_neighbour(session, menu, true);
					}
				}
			},
			k if *k == back => {
				if level > 0 {
					next.highlight.pop();
				} else if let Source::Bar { menu } = session.source {
					next = self.bar_neighbour(session, menu, false);
				}
			}
			Key::Enter | Key::Space if !key.repeat => {
				match current.and_then(|index| entries.get(index)) {
					Some(MenuEntry::Submenu(_)) => next.open_submenu(self, true),
					Some(MenuEntry::Item(item)) if item.enabled => {
						activate = Some(item.message.clone());
					}
					_ => {}
				}
			}
			Key::Escape => {
				if level > 0 {
					next.highlight.pop();
				} else {
					return Navigation {
						session: None,
						activate: None,
						handled: true,
					};
				}
			}
			Key::Tab => {
				return Navigation {
					session: None,
					activate: None,
					handled: true,
				};
			}
			Key::Character(character) if !key.modifiers.ctrl && !key.modifiers.logo => {
				let letter = key
					.text
					.as_deref()
					.filter(|text| !text.trim().is_empty())
					.or(Some(character.as_str()))
					.and_then(|text| text.chars().next())
					.filter(|letter| !letter.is_whitespace());
				match letter {
					Some(letter) => {
						typed = true;
						match self.mnemonic_or_find(&mut next, entries, current, letter) {
							Some(Choice::Activate(message)) => activate = Some(message),
							Some(Choice::Open) => next.open_submenu(self, true),
							None => {}
						}
					}
					None => handled = false,
				}
			}
			_ => handled = false,
		}
		if !typed {
			next.find.clear();
		}
		Navigation {
			session: Some(next),
			activate,
			handled,
		}
	}

	/// The session for the bar menu next to `menu`, wrapping, with its first entry highlighted.
	fn bar_neighbour(&self, session: &Session, menu: usize, forward: bool) -> Session {
		let menus = &self.inner.model.menus;
		let count = menus.len();
		if count == 0 {
			return session.clone();
		}
		let mut at = menu;
		for _ in 0..count {
			at = if forward {
				(at + 1) % count
			} else {
				(at + count - 1) % count
			};
			if menus[at].enabled {
				let source = Source::Bar { menu: at };
				let first = first_selectable(self.root_entries(&source));
				return Session::new(source, session.return_focus)
					.highlighted(first)
					.keyboard(session.by_keyboard);
			}
		}
		session.clone()
	}

	/// A typed letter: an entry whose mnemonic it is, or else the entry the typed prefix finds.
	fn mnemonic_or_find(
		&self,
		next: &mut Session,
		entries: &[MenuEntry<Msg>],
		current: Option<usize>,
		letter: char,
	) -> Option<Choice<Msg>> {
		let wanted = letter.to_lowercase().next().unwrap_or(letter);
		let matches: Vec<usize> = entries
			.iter()
			.enumerate()
			.filter(|(_, entry)| entry.selectable())
			.filter(|(_, entry)| {
				entry
					.label()
					.is_some_and(|label| Mnemonic::parse(&label.resolve()).letter() == Some(wanted))
			})
			.map(|(index, _)| index)
			.collect();
		if let [only] = matches[..] {
			next.set_current(Some(only));
			return Some(match &entries[only] {
				MenuEntry::Item(item) => Choice::Activate(item.message.clone()),
				_ => Choice::Open,
			});
		}
		if !matches.is_empty() {
			// Several share the letter: each press moves to the next, and Enter chooses.
			let after = current.and_then(|current| matches.iter().position(|m| *m == current));
			let target = matches[after.map_or(0, |at| (at + 1) % matches.len())];
			next.set_current(Some(target));
			return None;
		}
		let extended = format!("{}{}", next.find, letter);
		let found = find_prefix(entries, &extended, current)
			.map(|index| (index, extended.clone()))
			.or_else(|| {
				find_prefix(entries, &letter.to_string(), current)
					.map(|index| (index, letter.to_string()))
			});
		if let Some((index, prefix)) = found {
			next.set_current(Some(index));
			next.find = prefix;
		}
		None
	}
}

enum Choice<Msg> {
	Activate(Msg),
	Open,
}

/// What a key did to an open menu.
pub struct Navigation<Msg> {
	/// The session afterwards; `None` when the key closed the menu.
	pub session: Option<Session>,
	/// The message of the item the key chose, when it chose one.
	pub activate: Option<Msg>,
	/// Whether the menu used the key.
	pub handled: bool,
}

impl Session {
	pub(crate) fn set_current(&mut self, entry: Option<usize>) {
		if let Some(last) = self.highlight.last_mut() {
			*last = entry;
		}
	}

	/// Opens the submenu highlighted in the active panel, highlighting its first entry when
	/// `highlight_first` (the keyboard) and nothing when not (the pointer).
	pub(crate) fn open_submenu<Msg: Clone + 'static>(
		&mut self,
		menus: &Menus<Msg>,
		highlight_first: bool,
	) {
		let level = self.level();
		let Some(index) = self.current() else {
			return;
		};
		if let Some(MenuEntry::Submenu(menu)) = menus.entries_at(self, level).get(index)
			&& menu.enabled
		{
			let first = first_selectable(&menu.entries).filter(|_| highlight_first);
			self.highlight.push(first);
		}
	}
}

// --- Walking the entries --------------------------------------------------------------------

/// The first entry the keyboard can land on.
pub fn first_selectable<Msg>(entries: &[MenuEntry<Msg>]) -> Option<usize> {
	entries.iter().position(MenuEntry::selectable)
}

/// The last entry the keyboard can land on.
pub fn last_selectable<Msg>(entries: &[MenuEntry<Msg>]) -> Option<usize> {
	entries.iter().rposition(MenuEntry::selectable)
}

/// The selectable entry after (or before) `from`, wrapping round the ends and skipping separators
/// and disabled entries. With nothing highlighted, down finds the first and up the last.
pub fn step<Msg>(entries: &[MenuEntry<Msg>], from: Option<usize>, forward: bool) -> Option<usize> {
	let count = entries.len();
	if count == 0 {
		return None;
	}
	let Some(from) = from else {
		return if forward {
			first_selectable(entries)
		} else {
			last_selectable(entries)
		};
	};
	let mut at = from;
	for _ in 0..count {
		at = if forward {
			(at + 1) % count
		} else {
			(at + count - 1) % count
		};
		if entries[at].selectable() {
			return Some(at);
		}
	}
	Some(from).filter(|index| entries.get(*index).is_some_and(MenuEntry::selectable))
}

/// The selectable entry whose label starts with `prefix` (ignoring case and the `&` marker),
/// looking after `from` first and then from the top. The current entry counts when the prefix is
/// longer than one letter, so typing more of its name keeps it.
pub fn find_prefix<Msg>(
	entries: &[MenuEntry<Msg>],
	prefix: &str,
	from: Option<usize>,
) -> Option<usize> {
	let prefix = prefix.to_lowercase();
	let count = entries.len();
	let single = prefix.chars().count() == 1;
	let start = match from {
		Some(index) if single => index + 1,
		Some(index) => index,
		None => 0,
	};
	(0..count)
		.map(|offset| (start + offset) % count)
		.find(|index| {
			entries[*index].selectable()
				&& entries[*index].label().is_some_and(|label| {
					Mnemonic::parse(&label.resolve())
						.text
						.to_lowercase()
						.starts_with(&prefix)
				})
		})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn text(text: &str) -> UiText {
		UiText::data(text.to_string())
	}

	fn item(label: &str, enabled: bool) -> MenuEntry<u8> {
		MenuItem::new(text(label), 0).enabled(enabled).into()
	}

	#[test]
	fn a_menu_says_which_shortcuts_it_shows() {
		let save = Shortcut::ctrl('s');
		let open = Shortcut::ctrl('o');
		let print = Shortcut::ctrl('p');
		let entries: Vec<MenuEntry<u8>> = vec![
			MenuItem::new(text("Save"), 1).shortcut(save).into(),
			MenuEntry::Separator,
			MenuItem::new(text("Open"), 2).shortcut(open).into(),
			MenuEntry::Submenu(Menu::new(
				text("More"),
				[MenuItem::new(text("Print"), 3).shortcut(print).into()],
			)),
		];
		let model = MenuModel::new([Menu::new(text("File"), entries)]);
		assert_eq!(model.shown_shortcuts(), vec![save, open, print]);
		let plain = MenuItem::new(text("Save"), 1);
		assert_eq!(plain.shortcut_key(), None);
		assert_eq!(plain.shortcut(save).shortcut_key(), Some(save));

		// The app menu's own list adds its keys, once each, and context menus add none.
		let state = MenuState::new();
		let extra: Vec<MenuEntry<u8>> = vec![
			MenuItem::new(text("Quit"), 4)
				.shortcut(Shortcut::ctrl('q'))
				.into(),
			MenuItem::new(text("Save again"), 1).shortcut(save).into(),
		];
		let menus = Menus::new(model, &state, |_| 0)
			.app_entries(extra)
			.with_context_menu(Menu::new(
				text("Context"),
				[MenuItem::new(text("Copy"), 5)
					.shortcut(Shortcut::ctrl('c'))
					.into()],
			))
			.with_shortcuts(Shortcuts::new().bind(Shortcut::ctrl('z'), 6));
		assert_eq!(
			menus.shown_shortcuts(),
			vec![save, open, print, Shortcut::ctrl('q')]
		);
	}

	#[test]
	fn a_mnemonic_marks_one_letter() {
		let parsed = Mnemonic::parse("&Save as");
		assert_eq!(parsed.text, "Save as");
		assert_eq!(parsed.letter(), Some('s'));
		assert_eq!(parsed.mark, Some((0, 1)));
		let inside = Mnemonic::parse("Save &as");
		assert_eq!(inside.text, "Save as");
		assert_eq!(inside.mark, Some((5, 6)));
	}

	#[test]
	fn a_doubled_ampersand_is_literal_and_only_the_first_marker_counts() {
		let parsed = Mnemonic::parse("Fish && &Chips &Too");
		assert_eq!(parsed.text, "Fish & Chips Too");
		assert_eq!(parsed.letter(), Some('c'));
		assert_eq!(Mnemonic::parse("No marker").mark, None);
		assert_eq!(Mnemonic::parse("Trailing &").text, "Trailing ");
	}

	#[test]
	fn a_mnemonic_in_brackets_works_for_scripts_without_the_letter() {
		let parsed = Mnemonic::parse("ملف (&F)");
		assert_eq!(parsed.text, "ملف (F)");
		assert_eq!(parsed.letter(), Some('f'));
	}

	#[test]
	fn stepping_skips_separators_and_disabled_entries_and_wraps() {
		let entries: Vec<MenuEntry<u8>> = vec![
			item("One", true),
			MenuEntry::Separator,
			item("Two", false),
			item("Three", true),
		];
		assert_eq!(step(&entries, None, true), Some(0));
		assert_eq!(step(&entries, None, false), Some(3));
		assert_eq!(step(&entries, Some(0), true), Some(3));
		assert_eq!(step(&entries, Some(3), true), Some(0));
		assert_eq!(step(&entries, Some(0), false), Some(3));
		assert_eq!(first_selectable(&entries), Some(0));
		assert_eq!(last_selectable(&entries), Some(3));
	}

	#[test]
	fn a_menu_of_nothing_selectable_goes_nowhere() {
		let entries: Vec<MenuEntry<u8>> = vec![MenuEntry::Separator, item("Off", false)];
		assert_eq!(step(&entries, None, true), None);
		assert_eq!(step(&entries, Some(1), true), None);
	}

	#[test]
	fn the_flat_list_joins_menus_with_single_separators() {
		let model = MenuModel::new([
			Menu::new(
				text("File"),
				[
					item("New", true),
					MenuEntry::Separator,
					item("Quit", true),
					MenuEntry::Separator,
				],
			),
			Menu::new(text("Empty"), []),
			Menu::new(text("Edit"), [MenuEntry::Separator, item("Undo", true)]),
		]);
		let flat = model.flat();
		let kinds: Vec<&str> = flat
			.iter()
			.map(|entry| match entry {
				MenuEntry::Separator => "-",
				_ => "item",
			})
			.collect();
		assert_eq!(kinds, ["item", "-", "item", "-", "item"]);
	}

	#[test]
	fn typing_finds_by_prefix_and_repeating_a_letter_walks_on() {
		let entries: Vec<MenuEntry<u8>> = vec![
			item("Open", true),
			item("&Print", true),
			item("Paste", true),
		];
		assert_eq!(find_prefix(&entries, "p", None), Some(1));
		assert_eq!(find_prefix(&entries, "p", Some(1)), Some(2));
		assert_eq!(find_prefix(&entries, "pa", Some(1)), Some(2));
		assert_eq!(find_prefix(&entries, "pr", Some(2)), Some(1));
		assert_eq!(find_prefix(&entries, "z", None), None);
	}
}
