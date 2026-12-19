// The local executor: futures and streams polled on the UI thread, jobs queued on pools.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The local executor.
//!
//! Each runtime owns one [`Exec`]: a slab of futures and streams, a ready queue that wakers feed,
//! the keys of replaceable tasks and the scope that aborts everything when the window closes. It
//! is polled from [`Runtime::pump`](crate::runtime::Runtime::pump), on the UI thread, never from
//! inside `update`.

use std::any::Any;
use std::collections::VecDeque;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use futures_core::Stream;

use super::pool::{Job, JobQueue, Pool};
use super::shared::{GroupInner, TaskShared, panic_text};
use super::timer::{Sleep, Timers};
use super::tracker::{Busy, Count};
use super::{
	Ambient, AsyncAction, CancelToken, Emitter, Kind, Replace, TaskFailure, TaskKey, WakeFn,
	enter_ambient, enter_job, lock, submit_to,
};
use crate::proxy::Proxy;

/// How many items one poll takes from a stream before it lets the others have a turn.
const STREAM_BURST: usize = 64;

/// A poll longer than this is written to standard error in debug builds, with the task's label.
const SLOW_POLL: Duration = Duration::from_millis(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TaskId {
	index: u32,
	generation: u32,
}

#[derive(Default)]
struct Ready {
	queue: Mutex<VecDeque<TaskId>>,
}

/// The waker of one task: puts its id on the ready queue once, and wakes the event loop.
struct TaskWaker {
	id: TaskId,
	queued: AtomicBool,
	ready: Arc<Ready>,
	wake: WakeFn,
}

impl Wake for TaskWaker {
	fn wake(self: Arc<Self>) {
		self.wake_by_ref();
	}

	fn wake_by_ref(self: &Arc<Self>) {
		if !self.queued.swap(true, Ordering::SeqCst) {
			lock(&self.ready.queue).push_back(self.id);
			(self.wake)();
		}
	}
}

/// What a task polls: a future or a stream of some message type. The executor does not know the
/// type; a body pushes its messages onto the `Vec<Msg>` it is handed as `out`.
trait Body {
	fn poll(&mut self, cx: &mut Context<'_>, out: &mut dyn Any) -> Step;
}

struct FutureBody<Msg>(Option<Pin<Box<dyn Future<Output = Msg> + Send>>>);

impl<Msg: 'static> Body for FutureBody<Msg> {
	fn poll(&mut self, cx: &mut Context<'_>, out: &mut dyn Any) -> Step {
		let Some(future) = self.0.as_mut() else {
			return Step::Done;
		};
		match future.as_mut().poll(cx) {
			Poll::Ready(message) => {
				self.0 = None;
				if let Some(out) = out.downcast_mut::<Vec<Msg>>() {
					out.push(message);
				}
				Step::Done
			}
			Poll::Pending => Step::Pending,
		}
	}
}

struct StreamBody<Msg>(Pin<Box<dyn Stream<Item = Msg> + Send>>);

impl<Msg: 'static> Body for StreamBody<Msg> {
	fn poll(&mut self, cx: &mut Context<'_>, out: &mut dyn Any) -> Step {
		let Some(out) = out.downcast_mut::<Vec<Msg>>() else {
			return Step::Done;
		};
		for _ in 0..STREAM_BURST {
			match self.0.as_mut().poll_next(cx) {
				Poll::Ready(Some(message)) => out.push(message),
				Poll::Ready(None) => return Step::Done,
				Poll::Pending => return Step::Pending,
			}
		}
		Step::Yield
	}
}

struct Local {
	shared: Arc<TaskShared>,
	body: Box<dyn Body>,
	tracked: bool,
	/// Whether the task has been polled once; an untracked task counts as work until it has.
	polled: bool,
	label: &'static str,
	key: Option<TaskKey>,
	waker: Waker,
	state: Arc<TaskWaker>,
}

struct Slot {
	generation: u32,
	task: Option<Local>,
}

enum Step {
	Pending,
	/// The task has more to give; poll it again soon.
	Yield,
	Done,
}

/// The keys of replaceable tasks and the task each one names, held weakly so a delivered task is
/// forgotten. Not generic: every message type shares this code.
#[derive(Default)]
struct Keys {
	known: Vec<(TaskKey, Weak<TaskShared>)>,
}

impl Keys {
	/// Applies the key's rule to a task about to start; whether the task may start. A later task
	/// aborts whatever the key held, finished or not (a result not yet delivered is stale too); a
	/// first-wins task is refused while the key's task is live.
	#[inline(never)]
	fn admit(&mut self, key: TaskKey, replace: Replace, shared: &Arc<TaskShared>) -> bool {
		self.known.retain(|(_, known)| known.strong_count() > 0);
		let at = self.known.iter().position(|(known, _)| *known == key);
		let held = at.and_then(|at| self.known[at].1.upgrade());
		match replace {
			Replace::First if held.as_ref().is_some_and(|held| held.is_live()) => {
				shared.abort();
				return false;
			}
			Replace::Latest => {
				if let Some(held) = &held {
					held.abort();
				}
			}
			Replace::First => {}
		}
		match at {
			Some(at) => self.known[at].1 = Arc::downgrade(shared),
			None => self.known.push((key, Arc::downgrade(shared))),
		}
		true
	}

	/// The task the key names, if it is still live.
	fn live(&mut self, key: TaskKey) -> Option<Arc<TaskShared>> {
		self.known
			.iter()
			.find(|(known, _)| *known == key)
			.and_then(|(_, held)| held.upgrade())
			.filter(|held| held.is_live())
	}

	/// Forgets the key if it still names `shared`.
	#[inline(never)]
	fn release(&mut self, key: TaskKey, shared: &Arc<TaskShared>) {
		self.known.retain(|(known, held)| {
			!(*known == key
				&& held
					.upgrade()
					.is_some_and(|held| Arc::ptr_eq(&held, shared)))
		});
	}
}

/// What the callbacks of [`Exec::poll_round`] are told about.
pub(crate) type Deliver<'a> = &'a mut dyn FnMut(&Arc<TaskShared>, &mut dyn Any);
/// Told of a task that panicked in a poll.
pub(crate) type Failed<'a> = &'a mut dyn FnMut(&Arc<TaskShared>, TaskFailure);

/// The executor of one runtime. Not generic: the message type only appears in the bodies it polls
/// and in the closures [`start`] builds, so every window shares this code.
pub(crate) struct Exec {
	tracker: Arc<super::Tracker>,
	wake: WakeFn,
	slots: Vec<Slot>,
	free: Vec<u32>,
	ready: Arc<Ready>,
	keys: Keys,
	scope: Arc<GroupInner>,
	inline: Option<Arc<JobQueue>>,
	timers: Arc<Timers>,
}

impl Exec {
	pub(crate) fn new(tracker: Arc<super::Tracker>, wake: WakeFn) -> Exec {
		Exec {
			tracker,
			wake,
			slots: Vec::new(),
			free: Vec::new(),
			ready: Arc::new(Ready::default()),
			keys: Keys::default(),
			scope: GroupInner::new(),
			inline: None,
			timers: Timers::new(),
		}
	}

	/// The runtime's clock and the timers waiting on it.
	pub(crate) fn timers(&self) -> &Arc<Timers> {
		&self.timers
	}

	/// Pool jobs wait on a queue the caller drains by hand (the test harness's inline mode).
	pub(crate) fn set_inline(&mut self, inline: bool) {
		self.inline = inline.then(JobQueue::new);
	}

	/// Runs the next queued inline job on this thread; whether there was one.
	pub(crate) fn run_inline_job(&self) -> bool {
		let Some(queue) = &self.inline else {
			return false;
		};
		let Some(job) = queue.pop() else {
			return false;
		};
		let _ambient = enter_ambient(self.ambient());
		job();
		true
	}

	fn ambient(&self) -> Ambient {
		Ambient {
			tracker: Arc::clone(&self.tracker),
			timers: Arc::clone(&self.timers),
			inline: self.inline.clone(),
		}
	}

	/// Starts a task: replaces or refuses it by key, then queues its first poll or its job.
	pub(crate) fn start<Msg: Send + 'static>(
		&mut self,
		action: AsyncAction<Msg>,
		proxy: &Proxy<Msg>,
	) {
		let AsyncAction {
			kind,
			shared,
			key,
			priority,
			pool,
			tracked,
			label,
		} = action;
		if !self.admit(&shared, key, tracked, label) {
			return;
		}
		let key = key.map(|(key, _)| key);
		match kind {
			Kind::Future(future) => {
				self.park(
					shared,
					Box::new(FutureBody(Some(future))),
					tracked,
					label,
					key,
				);
			}
			Kind::Stream(stream) => {
				self.park(shared, Box::new(StreamBody(stream)), tracked, label, key);
			}
			Kind::After(delay, make) => {
				let sleep = Sleep::until(self.timers.now().saturating_add(delay));
				let future = Box::pin(async move {
					sleep.await;
					make()
				});
				self.park(
					shared,
					Box::new(FutureBody(Some(future))),
					tracked,
					label,
					key,
				);
			}
			Kind::Blocking(work) => {
				let token = CancelToken::from_shared(Arc::clone(&shared));
				let proxy = proxy.clone();
				let task = Arc::clone(&shared);
				let run = move || match catch_unwind(AssertUnwindSafe(|| work(&token))) {
					Ok(Some(message)) => {
						proxy.send_from(&task, message);
					}
					Ok(None) => {}
					Err(payload) => proxy.fail(&task, label, panic_text(&*payload)),
				};
				self.queue_job(shared, pool, priority, tracked, Box::new(run));
			}
			Kind::BlockingStream(work) => {
				let token = CancelToken::from_shared(Arc::clone(&shared));
				let proxy = proxy.clone();
				let task = Arc::clone(&shared);
				let run = move || {
					let emitter = Emitter::new(proxy.clone(), Arc::clone(&task));
					if let Err(payload) = catch_unwind(AssertUnwindSafe(|| work(&emitter, &token)))
					{
						proxy.fail(&task, label, panic_text(&*payload));
					}
				};
				self.queue_job(shared, pool, priority, tracked, Box::new(run));
			}
		}
	}

	/// Aborts the live task the key names, if any.
	pub(crate) fn cancel(&mut self, key: TaskKey) {
		if let Some(held) = self.keys.live(key) {
			held.abort();
		}
	}

	/// Moves the queued job the key names to `priority`; whether it was still queued.
	pub(crate) fn reprioritise(&mut self, key: TaskKey, priority: u8) -> bool {
		self.keys
			.live(key)
			.is_some_and(|held| held.reprioritise(priority))
	}

	/// Applies the key and records the task in the scope; whether it may start.
	#[inline(never)]
	fn admit(
		&mut self,
		shared: &Arc<TaskShared>,
		key: Option<(TaskKey, Replace)>,
		tracked: bool,
		label: &'static str,
	) -> bool {
		if shared.is_cancelled() {
			return false;
		}
		if let Some((key, replace)) = key
			&& !self.keys.admit(key, replace, shared)
		{
			return false;
		}
		shared.set_tracked(tracked);
		shared.set_label(label);
		self.scope.add(shared);
		true
	}

	#[inline(never)]
	fn queue_job(
		&mut self,
		shared: Arc<TaskShared>,
		pool: Option<Pool>,
		priority: u8,
		tracked: bool,
		run: Job,
	) {
		let busy = tracked.then(|| Busy::new(Arc::clone(&self.tracker) as Arc<dyn Count>));
		let tracker = tracked.then(|| Arc::clone(&self.tracker));
		let task = Arc::clone(&shared);
		let job = Box::new(move || {
			let _busy = busy;
			if task.is_cancelled() {
				return;
			}
			{
				let _job = enter_job(tracker);
				run();
			}
			task.finish();
		});
		let removal = Arc::new(submit_to(
			self.inline.as_ref(),
			pool.as_ref(),
			priority,
			job,
		));
		shared.set_removal(Arc::clone(&removal));
		let wake = Arc::clone(&self.wake);
		shared.set_on_abort(move || {
			removal.remove();
			wake();
		});
	}

	#[inline(never)]
	fn park(
		&mut self,
		shared: Arc<TaskShared>,
		body: Box<dyn Body>,
		tracked: bool,
		label: &'static str,
		key: Option<TaskKey>,
	) {
		let index = match self.free.pop() {
			Some(index) => index,
			None => {
				self.slots.push(Slot {
					generation: 0,
					task: None,
				});
				(self.slots.len() - 1) as u32
			}
		};
		let id = TaskId {
			index,
			generation: self.slots[index as usize].generation,
		};
		let state = Arc::new(TaskWaker {
			id,
			// Queued from the start: the first poll comes after the update that returned the task.
			queued: AtomicBool::new(true),
			ready: Arc::clone(&self.ready),
			wake: Arc::clone(&self.wake),
		});
		let wake = Arc::clone(&self.wake);
		shared.set_on_abort(move || wake());
		self.slots[index as usize].task = Some(Local {
			shared,
			body,
			tracked,
			polled: false,
			label,
			key,
			waker: Waker::from(Arc::clone(&state)),
			state,
		});
		lock(&self.ready.queue).push_back(id);
		(self.wake)();
	}

	fn local(&self, id: TaskId) -> Option<&Local> {
		let slot = self.slots.get(id.index as usize)?;
		if slot.generation != id.generation {
			return None;
		}
		slot.task.as_ref()
	}

	fn remove(&mut self, id: TaskId) {
		let Some(slot) = self.slots.get_mut(id.index as usize) else {
			return;
		};
		if slot.generation != id.generation {
			return;
		}
		let Some(local) = slot.task.take() else {
			return;
		};
		slot.generation = slot.generation.wrapping_add(1);
		self.free.push(id.index);
		if let Some(key) = local.key {
			self.keys.release(key, &local.shared);
		}
		local.shared.finish();
		drop(local);
	}

	/// Drops every task that was aborted.
	fn sweep(&mut self) {
		let cancelled: Vec<TaskId> = self
			.slots
			.iter()
			.enumerate()
			.filter_map(|(index, slot)| {
				let task = slot.task.as_ref()?;
				task.shared.is_cancelled().then_some(TaskId {
					index: index as u32,
					generation: slot.generation,
				})
			})
			.collect();
		for id in cancelled {
			self.remove(id);
		}
	}

	/// Whether a task is waiting for its next poll.
	pub(crate) fn has_ready(&self) -> bool {
		!lock(&self.ready.queue).is_empty()
	}

	/// Whether anything counts as work: a tracked task woken and not yet polled, a task that has
	/// not been polled once, a blocking job, or a producer holding a guard.
	pub(crate) fn has_work(&mut self) -> bool {
		self.sweep();
		let waiting = lock(&self.ready.queue).iter().any(|id| {
			self.local(*id)
				.is_some_and(|local| local.shared.is_live() && (local.tracked || !local.polled))
		});
		waiting || self.tracker.busy_total() > 0
	}

	/// The labels of the tracked tasks still going.
	pub(crate) fn running(&self) -> Vec<&'static str> {
		self.scope
			.live()
			.iter()
			.filter(|shared| shared.is_tracked())
			.map(|shared| shared.label())
			.collect()
	}

	/// Polls every task that was woken, once. `out` is the `Vec<Msg>` the bodies push onto; after
	/// each poll `deliver` takes what was pushed (with the task that made it), and `failed` hears of
	/// a panic.
	#[inline(never)]
	pub(crate) fn poll_round(
		&mut self,
		out: &mut dyn Any,
		deliver: Deliver<'_>,
		failed: Failed<'_>,
	) {
		self.sweep();
		let ids: Vec<TaskId> = lock(&self.ready.queue).drain(..).collect();
		if ids.is_empty() {
			return;
		}
		let _ambient = enter_ambient(self.ambient());
		for id in ids {
			let Some(slot) = self.slots.get_mut(id.index as usize) else {
				continue;
			};
			if slot.generation != id.generation {
				continue;
			}
			let Some(local) = slot.task.as_mut() else {
				continue;
			};
			local.state.queued.store(false, Ordering::SeqCst);
			if local.shared.is_cancelled() {
				self.remove(id);
				continue;
			}
			local.polled = true;
			let began = Instant::now();
			let shared = Arc::clone(&local.shared);
			let label = local.label;
			let waker = local.waker.clone();
			let mut cx = Context::from_waker(&waker);
			let outcome = catch_unwind(AssertUnwindSafe(|| local.body.poll(&mut cx, out)));
			if cfg!(debug_assertions) && began.elapsed() > SLOW_POLL {
				eprintln!(
					"lintel: the task {label:?} held the UI thread for {:?} in one poll; \
					 move CPU work to Task::blocking",
					began.elapsed()
				);
			}
			deliver(&shared, out);
			match outcome {
				Ok(Step::Pending) => {}
				Ok(Step::Yield) => {
					if let Some(local) = self.slots[id.index as usize].task.as_ref()
						&& !local.state.queued.swap(true, Ordering::SeqCst)
					{
						lock(&self.ready.queue).push_back(id);
					}
				}
				Ok(Step::Done) => self.remove(id),
				Err(payload) => {
					failed(
						&shared,
						TaskFailure {
							label,
							message: panic_text(&*payload),
						},
					);
					self.remove(id);
				}
			}
		}
	}
}

impl Drop for Exec {
	fn drop(&mut self) {
		// The window is closing: every task sees its token set, queued jobs never run.
		self.scope.abort_all();
	}
}
