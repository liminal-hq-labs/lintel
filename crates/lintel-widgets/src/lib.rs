// Widgets and window chrome: one module per widget.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Lintel's widgets and window chrome, one module per widget so the packages that build them
//! touch separate files.
//!
//! Modules for widgets still to come are registered as stubs, so the packages that build them
//! never meet in this file.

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
pub mod image_view;
pub mod label;
pub mod list;
pub(crate) mod lockup;
pub mod log_view;
pub mod marquee;
pub mod menu_bar;
pub mod menu_model;
pub mod menu_popup;
pub mod number_field;
pub mod picture;
pub mod popup_seam;
pub mod progress;
pub mod quick_actions;
pub mod radio;
pub mod ribbon;
pub mod scroll;
pub mod section;
pub mod segmented;
pub mod selection;
pub mod separator;
pub mod shortcuts;
pub mod sidebar;
pub mod slider;
pub mod split;
pub mod status_bar;
pub mod switch;
pub mod system_chrome;
pub mod tabs;
pub mod text_field;
pub mod tile_grid;
pub mod title_bar;
pub mod toast;
pub mod toolbar;
pub mod tooltip;
pub mod window_buttons;
pub mod window_menu;
