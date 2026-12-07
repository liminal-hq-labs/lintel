// Widgets and window chrome: one module per widget.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Lintel's widgets and window chrome, one module per widget so the packages that build them
//! touch separate files.
//!
//! A stub: the modules below are registered and empty.

pub mod about;
pub mod app_menu;
pub mod badge;
pub mod button;
pub mod card;
pub mod checkbox;
pub mod context_menu;
pub(crate) mod control;
pub mod dialog;
pub mod dropdown;
pub mod file_picker;
pub mod filter;
pub mod heading;
pub mod label;
pub mod list;
pub(crate) mod lockup;
pub mod log_view;
pub mod menu_bar;
pub mod menu_model;
pub mod menu_popup;
pub mod picture;
pub mod popup_seam;
pub mod progress;
pub mod radio;
pub mod ribbon;
pub mod scroll;
pub mod segmented;
pub mod selection;
pub mod separator;
pub mod shortcuts;
pub mod sidebar;
pub mod status_bar;
pub mod switch;
pub mod system_chrome;
pub mod tabs;
pub mod text_field;
pub mod title_bar;
pub mod toast;
pub mod tooltip;
pub mod window_buttons;
pub mod window_menu;
