// The tasks page's job: a keyed blocking job that reports steps and can be cancelled.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The background job of the tasks page.
//!
//! One keyed blocking job: [`start`](Job::start) runs [`STEPS`] steps on a pool thread, each
//! reported through the task's emitter. Starting it again replaces the one that runs (latest wins),
//! and [`cancel`](Job::cancel) aborts it through its handle. Neither needs a generation counter: a
//! replaced or cancelled job never delivers a message, so the page never shows a stale step.

use std::sync::Arc;
use std::time::Duration;

use lintel_core::exec::TaskHandle;
use lintel_core::task::Task;

use crate::app::Msg;

/// How many steps the job takes.
pub const STEPS: usize = 20;

/// How long a step takes unless a test sets another pace.
const STEP_TIME: Duration = Duration::from_millis(120);

/// Called by the job before each step, on its thread, with the step's number (1 to [`STEPS`]).
pub type Pace = Arc<dyn Fn(usize) + Send + Sync>;

/// Where the job is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Phase {
	/// Never started.
	Idle,
	/// Running.
	Running,
	/// All the steps ran.
	Done,
	/// Cancelled before it finished.
	Cancelled,
}

/// The job's state on the page.
pub struct Job {
	/// Where the job is.
	pub phase: Phase,
	/// How far it has got, from 0 to 1.
	pub fraction: f32,
	/// How many times it was started.
	pub runs: u64,
	handle: Option<TaskHandle>,
	pace: Pace,
}

impl Job {
	/// A job that has not run, with a step taking about a tenth of a second.
	pub fn new() -> Job {
		Job {
			phase: Phase::Idle,
			fraction: 0.0,
			runs: 0,
			handle: None,
			pace: Arc::new(|_| std::thread::sleep(STEP_TIME)),
		}
	}

	/// Sets what the job does before each step; tests use it to hold the job at a step.
	pub fn set_pace(&mut self, pace: impl Fn(usize) + Send + Sync + 'static) {
		self.pace = Arc::new(pace);
	}

	/// Starts the job, replacing the one that runs.
	pub fn start(&mut self) -> Task<Msg> {
		self.runs += 1;
		self.phase = Phase::Running;
		self.fraction = 0.0;
		let pace = Arc::clone(&self.pace);
		let (task, handle) = Task::blocking_stream(move |emitter, token| {
			for step in 1..=STEPS {
				pace(step);
				if token.is_cancelled() {
					return;
				}
				if !emitter.send(Msg::JobStep(step as f32 / STEPS as f32)) {
					return;
				}
			}
			emitter.send(Msg::JobDone);
		})
		.keyed("gallery-job")
		.label("gallery job")
		.with_handle();
		self.handle = Some(handle);
		task
	}

	/// Stops the job. Nothing it sent and had not yet been shown is shown.
	pub fn cancel(&mut self) {
		if let Some(handle) = self.handle.take() {
			handle.abort();
		}
		if self.phase == Phase::Running {
			self.phase = Phase::Cancelled;
		}
	}

	/// The job got this far.
	pub fn step(&mut self, fraction: f32) {
		self.fraction = fraction;
	}

	/// The job finished.
	pub fn finish(&mut self) {
		self.fraction = 1.0;
		self.phase = Phase::Done;
		self.handle = None;
	}
}

impl Default for Job {
	fn default() -> Self {
		Job::new()
	}
}
