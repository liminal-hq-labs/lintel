// What a task shares between the UI thread, its worker and its owners: the abort flag and the handles.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The state a running task shares, and the types that hold it: [`TaskHandle`], [`AbortOnDrop`],
//! [`TaskGroup`], [`CancelToken`], [`TaskKey`] and [`TaskFailure`].

use std::any::Any;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use super::lock;
use super::pool::Removal;

/// Everything about one task that more than one thread looks at.
pub(crate) struct TaskShared {
	cancelled: AtomicBool,
	finished: AtomicBool,
	tracked: AtomicBool,
	label: Mutex<&'static str>,
	/// Where a blocking job waits in its pool's queue, to move it.
	queued: Mutex<Option<Arc<Removal>>>,
	/// Runs once when the task is aborted: takes a queued job off its pool and wakes the runtime.
	on_abort: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl TaskShared {
	pub(crate) fn new() -> Arc<TaskShared> {
		Arc::new(TaskShared {
			cancelled: AtomicBool::new(false),
			finished: AtomicBool::new(false),
			tracked: AtomicBool::new(true),
			label: Mutex::new("task"),
			queued: Mutex::new(None),
			on_abort: Mutex::new(None),
		})
	}

	/// Cancels the task: nothing it produced and nothing it produces is delivered.
	pub(crate) fn abort(&self) {
		if self.cancelled.swap(true, Ordering::SeqCst) {
			return;
		}
		let hook = lock(&self.on_abort).take();
		if let Some(hook) = hook {
			hook();
		}
	}

	pub(crate) fn is_cancelled(&self) -> bool {
		self.cancelled.load(Ordering::SeqCst)
	}

	pub(crate) fn finish(&self) {
		self.finished.store(true, Ordering::SeqCst);
	}

	pub(crate) fn is_finished(&self) -> bool {
		self.finished.load(Ordering::SeqCst)
	}

	/// Whether the task is still going: not finished and not aborted.
	pub(crate) fn is_live(&self) -> bool {
		!self.is_finished() && !self.is_cancelled()
	}

	pub(crate) fn flag(&self) -> &AtomicBool {
		&self.cancelled
	}

	pub(crate) fn set_tracked(&self, tracked: bool) {
		self.tracked.store(tracked, Ordering::SeqCst);
	}

	pub(crate) fn is_tracked(&self) -> bool {
		self.tracked.load(Ordering::SeqCst)
	}

	pub(crate) fn set_label(&self, label: &'static str) {
		*lock(&self.label) = label;
	}

	pub(crate) fn label(&self) -> &'static str {
		*lock(&self.label)
	}

	pub(crate) fn set_removal(&self, removal: Arc<Removal>) {
		*lock(&self.queued) = Some(removal);
	}

	/// Moves the job to `priority` if it still waits in its queue; whether it did.
	pub(crate) fn reprioritise(&self, priority: u8) -> bool {
		let removal = lock(&self.queued).clone();
		removal.is_some_and(|removal| removal.reprioritise(priority))
	}

	/// Installs what an abort does; if the task is already aborted it runs at once.
	pub(crate) fn set_on_abort(&self, hook: impl FnOnce() + Send + 'static) {
		*lock(&self.on_abort) = Some(Box::new(hook));
		if self.is_cancelled() {
			let hook = lock(&self.on_abort).take();
			if let Some(hook) = hook {
				hook();
			}
		}
	}
}

/// What a blocking job checks. Set when its task is aborted, replaced, in a dropped group or its
/// window closes.
#[derive(Clone)]
pub struct CancelToken {
	shared: Arc<TaskShared>,
}

impl CancelToken {
	pub(crate) fn from_shared(shared: Arc<TaskShared>) -> CancelToken {
		CancelToken { shared }
	}

	/// A token that nothing has cancelled yet, for work that is not a task of any runtime.
	pub fn new() -> CancelToken {
		CancelToken::from_shared(TaskShared::new())
	}

	/// Cancels the token.
	pub fn cancel(&self) {
		self.shared.abort();
	}

	/// Whether the task was aborted, replaced or its window closed.
	pub fn is_cancelled(&self) -> bool {
		self.shared.is_cancelled()
	}

	/// For code that takes a flag, such as an imaging routine's `Cancel::Flag`.
	pub fn flag(&self) -> &AtomicBool {
		self.shared.flag()
	}
}

impl Default for CancelToken {
	fn default() -> Self {
		CancelToken::new()
	}
}

impl fmt::Debug for CancelToken {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "CancelToken(cancelled: {})", self.is_cancelled())
	}
}

/// A handle to one task, from [`Task::with_handle`](crate::task::Task::with_handle). Dropping a
/// handle does nothing: the task runs on.
#[derive(Clone)]
pub struct TaskHandle {
	shared: Arc<TaskShared>,
}

impl TaskHandle {
	pub(crate) fn new(shared: Arc<TaskShared>) -> TaskHandle {
		TaskHandle { shared }
	}

	/// Moves the task's blocking job to `priority` (lower runs first) while it still waits in its
	/// pool's queue; whether it did. A started job, a finished one and a task that is not a
	/// blocking job return `false` and are left alone.
	pub fn set_priority(&self, priority: u8) -> bool {
		self.shared.reprioritise(priority)
	}

	/// Cancels the task. A future is dropped at its next poll opportunity, a queued job never runs,
	/// a running job sees its [`CancelToken`], and nothing the task sends afterwards (or sent and
	/// has not been delivered yet) reaches `update`.
	pub fn abort(&self) {
		self.shared.abort();
	}

	/// Whether the task ended, by completing, by an abort or by a panic.
	pub fn is_finished(&self) -> bool {
		self.shared.is_finished() || self.shared.is_cancelled()
	}

	/// A guard that aborts the task when dropped: keep it in the model beside what the task is for.
	pub fn abort_on_drop(self) -> AbortOnDrop {
		AbortOnDrop { handle: self }
	}
}

impl fmt::Debug for TaskHandle {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "TaskHandle(finished: {})", self.is_finished())
	}
}

/// Aborts its task when dropped.
#[derive(Debug)]
pub struct AbortOnDrop {
	handle: TaskHandle,
}

impl AbortOnDrop {
	/// The handle the guard holds.
	pub fn handle(&self) -> &TaskHandle {
		&self.handle
	}
}

impl Drop for AbortOnDrop {
	fn drop(&mut self) {
		self.handle.abort();
	}
}

/// The tasks of a group, kept weakly so a finished task costs nothing.
pub(crate) struct GroupInner {
	members: Mutex<Members>,
}

struct Members {
	list: Vec<Weak<TaskShared>>,
	prune_at: usize,
}

/// How many members a group holds before it first forgets the ones that ended.
const PRUNE_FLOOR: usize = 64;

impl GroupInner {
	pub(crate) fn new() -> Arc<GroupInner> {
		Arc::new(GroupInner {
			members: Mutex::new(Members {
				list: Vec::new(),
				prune_at: PRUNE_FLOOR,
			}),
		})
	}

	pub(crate) fn add(&self, shared: &Arc<TaskShared>) {
		let mut members = lock(&self.members);
		if members.list.len() >= members.prune_at {
			members
				.list
				.retain(|member| member.upgrade().is_some_and(|member| member.is_live()));
			members.prune_at = (members.list.len() * 2).max(PRUNE_FLOOR);
		}
		members.list.push(Arc::downgrade(shared));
	}

	pub(crate) fn abort_all(&self) {
		let list = std::mem::take(&mut lock(&self.members).list);
		for member in list {
			if let Some(member) = member.upgrade() {
				member.abort();
			}
		}
	}

	/// The tasks of the group that are still going.
	pub(crate) fn live(&self) -> Vec<Arc<TaskShared>> {
		lock(&self.members)
			.list
			.iter()
			.filter_map(Weak::upgrade)
			.filter(|member| member.is_live())
			.collect()
	}
}

/// Every task started `.in_group(&group)`; dropping the group aborts them all.
pub struct TaskGroup {
	inner: Arc<GroupInner>,
}

impl TaskGroup {
	/// An empty group.
	pub fn new() -> TaskGroup {
		TaskGroup {
			inner: GroupInner::new(),
		}
	}

	pub(crate) fn inner(&self) -> &Arc<GroupInner> {
		&self.inner
	}

	/// Aborts every task in the group now. The group stays usable.
	pub fn abort_all(&self) {
		self.inner.abort_all();
	}
}

impl Default for TaskGroup {
	fn default() -> Self {
		TaskGroup::new()
	}
}

impl Drop for TaskGroup {
	fn drop(&mut self) {
		self.inner.abort_all();
	}
}

impl fmt::Debug for TaskGroup {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("TaskGroup")
	}
}

/// Names a task for keyed replacement: `"detect"` or `("render", 7)`. Keys are per runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TaskKey {
	name: &'static str,
	id: u64,
}

impl From<&'static str> for TaskKey {
	fn from(name: &'static str) -> TaskKey {
		TaskKey { name, id: 0 }
	}
}

impl From<(&'static str, u64)> for TaskKey {
	fn from((name, id): (&'static str, u64)) -> TaskKey {
		TaskKey { name, id }
	}
}

/// A task that panicked, as [`App::task_failed`](crate::app::App::task_failed) hears of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskFailure {
	/// The task's label (`"task"` when it has none).
	pub label: &'static str,
	/// The panic's text.
	pub message: String,
}

/// The text of a panic payload.
pub(crate) fn panic_text(payload: &(dyn Any + Send)) -> String {
	if let Some(text) = payload.downcast_ref::<&str>() {
		(*text).to_string()
	} else if let Some(text) = payload.downcast_ref::<String>() {
		text.clone()
	} else {
		"a panic with no text".to_string()
	}
}
