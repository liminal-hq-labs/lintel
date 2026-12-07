// Tests of the GPU backend against the CPU backend.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of the GPU backend. They need an adapter; where there is none they say so and pass,
//! unless `LINTEL_GPU_REQUIRED=1` (CI's parity job), when a missing adapter fails them.

use lintel_scene::paint::rgba8;
use lintel_scene::{DisplayList, Rect, Shape};

use super::adapter::{AdapterPolicy, find_named};
use super::{GpuBackend, RecoveringBackend};
use crate::backend::{Backend, BackendKind, RenderError, Target};

fn backend() -> Option<GpuBackend> {
	match GpuBackend::new(AdapterPolicy::Any) {
		Ok(backend) => Some(backend),
		Err(reason) => {
			assert!(
				std::env::var("LINTEL_GPU_REQUIRED").as_deref() != Ok("1"),
				"a GPU was required but there is none: {reason}"
			);
			eprintln!("skipped: no GPU adapter ({reason})");
			None
		}
	}
}

fn list() -> DisplayList {
	let mut list = DisplayList::new();
	list.fill(
		Rect::new(0.0, 0.0, 64.0, 32.0),
		rgba8(0x12, 0x17, 0x41, 255),
	);
	list.fill(
		Shape::rounded(Rect::new(8.0, 8.0, 40.0, 24.0), 4.0),
		rgba8(0xe8, 0x99, 0x30, 255),
	);
	list
}

fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
	let at = ((y * width + x) * 4) as usize;
	[rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

#[test]
fn a_fill_is_drawn_and_read_back() {
	let Some(mut gpu) = backend() else { return };
	assert_eq!(gpu.kind(), BackendKind::Gpu);
	assert!(gpu.read_frame().is_err(), "nothing was drawn yet");
	gpu.render(&list(), Target::from_logical(64.0, 32.0, 2.0))
		.unwrap();
	let frame = gpu.read_frame().unwrap();
	assert_eq!((frame.width, frame.height), (128, 64));
	assert_eq!(pixel(&frame.rgba, 128, 2, 2), [0x12, 0x17, 0x41, 255]);
	assert_eq!(pixel(&frame.rgba, 128, 40, 30), [0xe8, 0x99, 0x30, 255]);
}

#[test]
fn an_empty_or_oversized_target_is_refused() {
	let Some(mut gpu) = backend() else { return };
	let empty = Target {
		width: 0,
		height: 10,
		scale: 1.0,
		origin: [0.0, 0.0],
	};
	assert!(matches!(
		gpu.render(&list(), empty),
		Err(RenderError::BadTarget { .. })
	));
	let huge = Target {
		width: 1_000_000,
		height: 10,
		scale: 1.0,
		origin: [0.0, 0.0],
	};
	assert!(matches!(
		gpu.render(&list(), huge),
		Err(RenderError::BadTarget { .. })
	));
}

#[test]
fn a_bad_adapter_name_is_an_error_and_not_a_panic() {
	let result = find_named(AdapterPolicy::Any, Some("no such adapter, truly"));
	let reason = result.err().expect("no adapter has that name");
	assert!(reason.contains("no such adapter"), "{reason}");
}

#[test]
fn a_lost_device_falls_back_to_the_cpu_and_redraws() {
	let Some(gpu) = backend() else { return };
	let mut backend = RecoveringBackend::new(gpu);
	let target = Target::from_logical(64.0, 32.0, 1.0);
	backend.render(&list(), target).unwrap();
	assert_eq!(backend.kind(), BackendKind::Gpu);

	backend.gpu_mut().unwrap().simulate_device_loss();
	backend.render(&list(), target).unwrap();

	assert_eq!(backend.kind(), BackendKind::Cpu);
	assert!(backend.fallen_back().is_some());
	assert!(backend.describe().starts_with("CPU"));
	let frame = backend.read_frame().unwrap();
	assert_eq!(pixel(&frame.rgba, 64, 2, 2), [0x12, 0x17, 0x41, 255]);
	assert_eq!(pixel(&frame.rgba, 64, 20, 16), [0xe8, 0x99, 0x30, 255]);
}

#[test]
fn a_lost_gpu_backend_alone_refuses_to_draw() {
	let Some(mut gpu) = backend() else { return };
	gpu.simulate_device_loss();
	assert!(gpu.device_lost());
	assert!(matches!(
		gpu.render(&list(), Target::from_logical(8.0, 8.0, 1.0)),
		Err(RenderError::Failed(_))
	));
}

fn picture() -> lintel_scene::image::Image {
	let mut pixels = Vec::new();
	for index in 0..16_u32 {
		pixels.extend_from_slice(&[(index * 16) as u8, 90, 200 - (index * 8) as u8, 255]);
	}
	lintel_scene::image::Image::new(4, 4, pixels).unwrap()
}

fn with_picture() -> DisplayList {
	let mut list = list();
	list.push(lintel_scene::Item::Image {
		image: picture(),
		dest: Rect::new(4.0, 4.0, 28.0, 28.0),
		filter: lintel_scene::image::ImageFilter::Smooth,
	});
	list
}

#[test]
fn an_image_that_comes_back_after_a_frame_without_it_is_drawn_again() {
	let Some(mut gpu) = backend() else { return };
	let with = with_picture();
	let target = Target::from_logical(64.0, 32.0, 1.0);
	gpu.render(&with, target).unwrap();
	let first = gpu.read_frame().unwrap();
	// Frames in between that do not use the image, at another size and scale.
	gpu.render(&list(), Target::from_logical(64.0, 32.0, 2.0))
		.unwrap();
	gpu.render(&list(), target).unwrap();
	gpu.render(&with, target).unwrap();
	let again = gpu.read_frame().unwrap();
	assert_eq!(
		pixel(&first.rgba, 64, 10, 10),
		pixel(&again.rgba, 64, 10, 10),
		"the same list must give the same frame (first {:?})",
		pixel(&first.rgba, 64, 10, 10)
	);
	gpu.render(&with, Target::from_logical(64.0, 32.0, 2.0))
		.unwrap();
	let scaled = gpu.read_frame().unwrap();
	assert_ne!(pixel(&scaled.rgba, 128, 20, 20), [0x12, 0x17, 0x41, 255]);
}
