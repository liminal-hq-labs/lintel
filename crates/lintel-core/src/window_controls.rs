// The `WindowControls` trait the title bar uses to drive its host window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `WindowControls` trait: the contract between the title bar and its host window. Its
//! methods mirror the shared chrome's TypeScript adapter.

/// What the title bar asks of its host window.
pub trait WindowControls {
	/// Minimises the window.
	fn minimise(&mut self);
	/// Maximises the window, or restores it when it is already maximised.
	fn toggle_maximise(&mut self);
	/// Closes the window.
	fn close(&mut self);
	/// Starts dragging the window with the pointer.
	fn start_dragging(&mut self);
	/// Whether the window is maximised.
	fn is_maximised(&self) -> bool;
}
