//! # Wayland
//!
//! **Note:** Windows don't appear on Wayland until you draw/present to them.
//!
//! By default, Winit loads system libraries using `dlopen`. This can be
//! disabled by disabling the `"wayland-dlopen"` cargo feature.
//!
//! ## Client-side decorations
//!
//! Winit provides client-side decorations by default, but the behaviour can
//! be controlled with the following feature flags:
//!
//! * `wayland-csd-adwaita` (default).
//! * `wayland-csd-adwaita-crossfont`.
//! * `wayland-csd-adwaita-notitle`.

use std::ffi::c_void;
use std::ptr::NonNull;

use crate::event_loop::{ActiveEventLoop, EventLoop, EventLoopBuilder};
use crate::monitor::MonitorHandle;
use crate::window::{Window, WindowAttributes};

pub use crate::window::Theme;

/// Additional methods on [`ActiveEventLoop`] that are specific to Wayland.
pub trait ActiveEventLoopExtWayland {
    /// True if the [`ActiveEventLoop`] uses Wayland.
    fn is_wayland(&self) -> bool;
}

impl ActiveEventLoopExtWayland for ActiveEventLoop {
    #[inline]
    fn is_wayland(&self) -> bool {
        self.p.is_wayland()
    }
}

/// Additional methods on [`EventLoop`] that are specific to Wayland.
pub trait EventLoopExtWayland {
    /// True if the [`EventLoop`] uses Wayland.
    fn is_wayland(&self) -> bool;
}

impl<T: 'static> EventLoopExtWayland for EventLoop<T> {
    #[inline]
    fn is_wayland(&self) -> bool {
        self.event_loop.is_wayland()
    }
}

/// Additional methods on [`EventLoopBuilder`] that are specific to Wayland.
pub trait EventLoopBuilderExtWayland {
    /// Force using Wayland.
    fn with_wayland(&mut self) -> &mut Self;

    /// Whether to allow the event loop to be created off of the main thread.
    ///
    /// By default, the window is only allowed to be created on the main
    /// thread, to make platform compatibility easier.
    fn with_any_thread(&mut self, any_thread: bool) -> &mut Self;
}

impl<T> EventLoopBuilderExtWayland for EventLoopBuilder<T> {
    #[inline]
    fn with_wayland(&mut self) -> &mut Self {
        self.platform_specific.forced_backend = Some(crate::platform_impl::Backend::Wayland);
        self
    }

    #[inline]
    fn with_any_thread(&mut self, any_thread: bool) -> &mut Self {
        self.platform_specific.any_thread = any_thread;
        self
    }
}

/// Additional methods on [`Window`] that are specific to Wayland.
///
/// [`Window`]: crate::window::Window
pub trait WindowExtWayland {
    /// Lintel patch. Sets the transparent margin, in logical pixels on each side, in which the
    /// client draws its own shadow. The surface keeps the margin, the xdg window geometry is the
    /// surface less the margin, and sizes from the compositor (geometry sizes) get it added. It is
    /// not in effect while the window is maximised, fullscreen or tiled.
    fn set_shadow_margin(&self, margin: u32);

    /// Lintel patch. The shadow margin in effect now, in logical pixels on each side.
    fn shadow_margin(&self) -> u32;

    /// Lintel patch. Whether the compositor says the window is tiled.
    fn is_tiled(&self) -> bool;

    /// Returns `xdg_toplevel` of the window or [`None`] if the window is X11 window.
    fn xdg_toplevel(&self) -> Option<NonNull<c_void>>;

    /// Lintel patch. The window's `xdg_surface`, which a popup names as its parent, or [`None`]
    /// for an X11 window.
    fn xdg_surface(&self) -> Option<NonNull<c_void>>;

    /// Lintel patch. Declares `surface` (a `wl_surface` the client made itself) to be a popup of
    /// this window, so that keyboard focus moving to it and back (an `xdg_popup` grab) is not a
    /// focus change of the window: winit sends no `Focused` event for it, and keys typed while the
    /// popup has the focus reach this window as its own.
    fn add_popup_surface(&self, surface: NonNull<c_void>);

    /// Lintel patch. Undoes [`add_popup_surface`](WindowExtWayland::add_popup_surface).
    fn remove_popup_surface(&self, surface: NonNull<c_void>);
}

impl WindowExtWayland for Window {
    #[inline]
    fn set_shadow_margin(&self, margin: u32) {
        #[allow(clippy::single_match)]
        match &self.window {
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.set_shadow_margin(margin),
            #[cfg(x11_platform)]
            _ => (),
        }
    }

    #[inline]
    fn shadow_margin(&self) -> u32 {
        match &self.window {
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.shadow_margin(),
            #[cfg(x11_platform)]
            _ => 0,
        }
    }

    #[inline]
    fn is_tiled(&self) -> bool {
        match &self.window {
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.is_tiled(),
            #[cfg(x11_platform)]
            _ => false,
        }
    }

    #[inline]
    fn xdg_toplevel(&self) -> Option<NonNull<c_void>> {
        #[allow(clippy::single_match)]
        match &self.window {
            #[cfg(x11_platform)]
            crate::platform_impl::Window::X(_) => None,
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.xdg_toplevel(),
        }
    }

    #[inline]
    fn xdg_surface(&self) -> Option<NonNull<c_void>> {
        #[allow(clippy::single_match)]
        match &self.window {
            #[cfg(x11_platform)]
            crate::platform_impl::Window::X(_) => None,
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.xdg_surface(),
        }
    }

    #[inline]
    fn add_popup_surface(&self, surface: NonNull<c_void>) {
        #[allow(clippy::single_match)]
        match &self.window {
            #[cfg(x11_platform)]
            crate::platform_impl::Window::X(_) => (),
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.add_popup_surface(surface),
        }
    }

    #[inline]
    fn remove_popup_surface(&self, surface: NonNull<c_void>) {
        #[allow(clippy::single_match)]
        match &self.window {
            #[cfg(x11_platform)]
            crate::platform_impl::Window::X(_) => (),
            #[cfg(wayland_platform)]
            crate::platform_impl::Window::Wayland(window) => window.remove_popup_surface(surface),
        }
    }
}

/// Additional methods on [`WindowAttributes`] that are specific to Wayland.
pub trait WindowAttributesExtWayland {
    /// Build window with the given name.
    ///
    /// The `general` name sets an application ID, which should match the `.desktop`
    /// file distributed with your program. The `instance` is a `no-op`.
    ///
    /// For details about application ID conventions, see the
    /// [Desktop Entry Spec](https://specifications.freedesktop.org/desktop-entry-spec/desktop-entry-spec-latest.html#desktop-file-id)
    fn with_name(self, general: impl Into<String>, instance: impl Into<String>) -> Self;
}

impl WindowAttributesExtWayland for WindowAttributes {
    #[inline]
    fn with_name(mut self, general: impl Into<String>, instance: impl Into<String>) -> Self {
        self.platform_specific.name =
            Some(crate::platform_impl::ApplicationName::new(general.into(), instance.into()));
        self
    }
}

/// Additional methods on `MonitorHandle` that are specific to Wayland.
pub trait MonitorHandleExtWayland {
    /// Returns the inner identifier of the monitor.
    fn native_id(&self) -> u32;
}

impl MonitorHandleExtWayland for MonitorHandle {
    #[inline]
    fn native_id(&self) -> u32 {
        self.inner.native_identifier()
    }
}
