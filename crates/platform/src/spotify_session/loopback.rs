//! Read-only WASAPI loopback on the monitor's MTA thread. The normal source
//! is always a matching player's process tree. Default output is opt-in.
#![allow(unsafe_code)]

use super::analysis::{Analyzer, Block, RATE};
use model::studio::Spectrum;
use std::{
	mem::{ManuallyDrop, size_of},
	sync::{Arc, mpsc},
	time::{Duration, Instant},
};
use windows::{
	Win32::{
		Media::Audio::{
			AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT,
			AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
			AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
			AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
			AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
			DEVINTERFACE_AUDIO_RENDER, IActivateAudioInterfaceAsyncOperation,
			IActivateAudioInterfaceCompletionHandler,
			IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
			PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
			VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVE_FORMAT_PCM, WAVEFORMATEX,
		},
		System::{
			Com::{
				BLOB, StringFromGUID2,
				StructuredStorage::{
					PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
				},
			},
			Variant::VT_BLOB,
		},
	},
	core::{HRESULT, Interface, PCWSTR, Ref, implement},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
	Player { pid: u32, fast: bool },
	System,
}

// The activation operation retains its handler. Keep the process parameters
// alive with it even when this worker times out before Windows completes.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready {
	send: mpsc::Sender<()>,
	_player: Option<Arc<AUDIOCLIENT_ACTIVATION_PARAMS>>,
}
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
	fn ActivateCompleted(
		&self,
		_: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
	) -> windows::core::Result<()> {
		let _ = self.send.send(());
		Ok(())
	}
}

fn player_params(pid: u32) -> Arc<AUDIOCLIENT_ACTIVATION_PARAMS> {
	Arc::new(AUDIOCLIENT_ACTIVATION_PARAMS {
		ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
		Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
			ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
				TargetProcessId: pid,
				ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
			},
		},
	})
}

// VT_BLOB normally owns a CoTaskMem allocation. This blob borrows the
// callback's immutable Arc instead, as in screen/audio_windows.rs. Suppress
// Drop on the *outer* PROPVARIANT so PropVariantClear cannot free Rust memory.
fn player_variant(data: &Arc<AUDIOCLIENT_ACTIVATION_PARAMS>) -> ManuallyDrop<PROPVARIANT> {
	ManuallyDrop::new(PROPVARIANT {
		Anonymous: PROPVARIANT_0 {
			Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
				vt: VT_BLOB,
				Anonymous: PROPVARIANT_0_0_0 {
					blob: BLOB {
						cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
						pBlobData: Arc::as_ptr(data).cast_mut().cast(),
					},
				},
				..Default::default()
			}),
		},
	})
}

fn activate(source: Source) -> Option<IAudioClient> {
	let player = match source {
		Source::Player { pid, fast } => {
			if pid == 0 || !super::matches_player(fast, &crate::processes::image_path(pid)?) {
				return None;
			}
			Some(player_params(pid))
		}
		Source::System => None,
	};
	activate_device(player)
}

fn activate_device(player: Option<Arc<AUDIOCLIENT_ACTIVATION_PARAMS>>) -> Option<IAudioClient> {
	let mut guid = [0u16; 39];
	let device = if player.is_some() {
		VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK
	} else {
		// SAFETY: the GUID buffer includes the terminator and remains in scope
		// through ActivateAudioInterfaceAsync.
		if unsafe { StringFromGUID2(&DEVINTERFACE_AUDIO_RENDER, &mut guid) } == 0 {
			return None;
		}
		PCWSTR(guid.as_ptr())
	};
	let (send, recv) = mpsc::channel();
	let params = player.as_ref().map(player_variant);
	let ready: IActivateAudioInterfaceCompletionHandler = Ready {
		send,
		_player: player,
	}
	.into();
	// SAFETY: device and the input variant are valid for the call. The
	// referenced blob is pinned by the completion handler for all paths,
	// including failed activation and a completion after recv_timeout.
	let op = unsafe {
		ActivateAudioInterfaceAsync(
			device,
			&IAudioClient::IID,
			params.as_deref().map(std::ptr::from_ref),
			&ready,
		)
	}
	.ok()?;
	recv.recv_timeout(Duration::from_millis(450)).ok()?;
	let mut status = HRESULT::default();
	let mut object = None;
	// SAFETY: completion was signaled. Both out parameters are initialized
	// and accessed on the MTA thread that initiated this operation.
	unsafe { op.GetActivateResult(&mut status, &mut object) }.ok()?;
	status.ok().ok()?;
	object?.cast().ok()
}

struct Stream {
	capture: IAudioCaptureClient,
	client: IAudioClient,
	analysis: Analyzer,
}
impl Drop for Stream {
	fn drop(&mut self) {
		// SAFETY: this thread owns the started client and has no outstanding buffers.
		let _ = unsafe { self.client.Stop() };
	}
}
impl Stream {
	fn open(source: Source) -> Option<Self> {
		let client = activate(source)?;
		let format = WAVEFORMATEX {
			wFormatTag: WAVE_FORMAT_PCM as u16,
			nChannels: 2,
			nSamplesPerSec: RATE,
			nAvgBytesPerSec: RATE * 4,
			nBlockAlign: 4,
			wBitsPerSample: 16,
			cbSize: 0,
		};
		// SAFETY: fixed PCM format, shared loopback only. The Windows mixer
		// converts to stereo 16-bit PCM. If unsupported we stay on scalar peaks.
		unsafe {
			client
				.Initialize(
					AUDCLNT_SHAREMODE_SHARED,
					AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
					1_200_000,
					0,
					&format,
					None,
				)
				.ok()?;
			let capture = client.GetService::<IAudioCaptureClient>().ok()?;
			client.Start().ok()?;
			Some(Self {
				client,
				capture,
				analysis: Analyzer::default(),
			})
		}
	}

	fn sample(&mut self) -> Option<(f32, Spectrum)> {
		let mut block = Block::default();
		// SAFETY: WASAPI owns the packet through ReleaseBuffer. Decode bytes
		// directly, avoiding alignment requirements and retaining no samples.
		unsafe {
			for _ in 0..32 {
				if self.capture.GetNextPacketSize().ok()? == 0 {
					break;
				}
				let mut data = std::ptr::null_mut();
				let (mut frames, mut flags) = (0, 0);
				self.capture
					.GetBuffer(&mut data, &mut frames, &mut flags, None, None)
					.ok()?;
				if frames == 0 {
					break;
				}
				let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
				let invalid = frames > RATE || (!silent && data.is_null());
				if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
					self.analysis.reset();
					block = Block::default();
				}
				if silent {
					// Discard filter history but preserve brief transients from
					// preceding packets consumed during this same visual frame.
					self.analysis.reset();
				} else if !invalid {
					let pcm = std::slice::from_raw_parts(data, frames as usize * 4);
					self.analysis.consume(pcm, &mut block);
				}
				self.capture.ReleaseBuffer(frames).ok()?;
				if invalid {
					return None;
				}
			}
		}
		Some(block.levels())
	}
}

#[derive(Default)]
pub(super) struct Monitor {
	source: Option<Source>,
	stream: Option<Stream>,
	retry: Option<Instant>,
}
impl Monitor {
	pub(super) fn sample(&mut self, source: Option<Source>) -> Option<(f32, Spectrum)> {
		if self.source != source {
			self.stream = None;
			self.source = source;
			self.retry = None;
		}
		let source = source?;
		if self.retry.is_some_and(|at| Instant::now() < at) {
			return None;
		}
		if self.stream.is_none() {
			self.stream = Stream::open(source);
		}
		let result = self.stream.as_mut().and_then(Stream::sample);
		if result.is_none() {
			// Lost devices, unsupported Windows builds and protected content
			// must never cause a switch from player to system capture.
			self.stream = None;
			self.retry = Some(Instant::now() + Duration::from_secs(15));
		}
		result
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[cfg(windows)]
	#[test]
	#[ignore = "requires Windows audio activation"]
	fn process_activation_returns_without_starting_capture() {
		let _apartment = super::super::Apartment::enter().expect("Windows MTA");
		// Exercise the native call and cleanup, never Initialize or Start.
		let client = activate_device(Some(player_params(std::process::id())));
		match client {
			Some(_) => println!("WASAPI process activation returned an IAudioClient"),
			None => println!("WASAPI process activation unavailable, graceful fallback"),
		}
	}

	#[test]
	fn borrowed_blob_survives_worker_timeout_and_is_released_with_callback() {
		let player = player_params(47);
		let weak = Arc::downgrade(&player);
		let late_callback = {
			let variant = player_variant(&player);
			assert_eq!(variant.vt(), VT_BLOB);
			// SAFETY: the discriminant is VT_BLOB and the Arc is still alive.
			let blob = unsafe { variant.Anonymous.Anonymous.Anonymous.blob };
			assert_eq!(
				blob.cbSize as usize,
				size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>()
			);
			assert_eq!(blob.pBlobData, Arc::as_ptr(&player).cast_mut().cast());
			let (send, recv) = mpsc::channel();
			let ready: IActivateAudioInterfaceCompletionHandler = Ready {
				send,
				_player: Some(player),
			}
			.into();
			drop(recv);
			ready.clone()
		};
		// The local variant, receiver and worker's callback reference are gone.
		let owner = weak
			.upgrade()
			.expect("the operation still owns the process data");
		assert_eq!(
			owner.ActivationType,
			AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK
		);
		// SAFETY: process loopback selects the ProcessLoopbackParams union field.
		let args = unsafe { owner.Anonymous.ProcessLoopbackParams };
		assert_eq!(args.TargetProcessId, 47);
		assert_eq!(
			args.ProcessLoopbackMode,
			PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
		);
		drop(owner);
		drop(late_callback);
		assert!(weak.upgrade().is_none());
	}
}
