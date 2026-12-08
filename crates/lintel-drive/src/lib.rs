// The drive interface: an opt-in, local-only remote control for a Lintel app.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The drive interface: a way for an agent or a test to look at a Lintel app and use it.
//!
//! - [`protocol`]: the wire types (`lintel-drive/1`), JSON-RPC shaped, every method typed.
//! - [`tree`]: the AccessKit tree converted for clients, with paths, visibility and selectors.
//! - [`actions`] and [`schema`]: the actions an app registers, and the schema subset that checks their parameters.
//! - [`query`] and [`assert`]: the query language and its checks, pure functions over a tree.
//! - [`batch`]: typed steps run in one call.
//! - [`dispatch`]: runs one request against a [`DriveTarget`].
//! - [`shot`]: screenshots drawn from the display list.
//! - [`log`]: the bounded log and frame rings.
//! - [`server`]: the local socket, token and session file.
//!
//! The crate has no UI and no window. It runs on the thread that owns the app's windows; the
//! server thread only parses and forwards. See `docs/drive.md`.

pub mod actions;
pub mod assert;
pub mod batch;
pub mod dispatch;
pub mod log;
pub mod protocol;
pub mod query;
pub mod schema;
pub mod server;
pub mod shot;
pub mod target;
pub mod tree;

pub use actions::{ActionInfo, ActionRegistry, DriveActions};
pub use dispatch::{Driver, SessionInfo};
pub use protocol::{DriveError, ErrorCode, Request};
pub use serde_json::Value;
pub use target::{Counters, Drawing, DriveTarget};
