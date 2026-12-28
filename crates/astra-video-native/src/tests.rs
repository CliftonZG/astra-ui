use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use crate::{
    create_native_backend, AHardwareBufferDescriptor, AndroidBufferFormat, AvFoundationBackend,
    BackendCommand, BackendPreference, CoalescingCommandQueue, CoalescingFrameMailbox,
    CvPixelBufferFormat, DmaBufDescriptor, DmaBufGuard, DrmFourcc, DrmOverlayDescriptor,
    DxgiFormat, DxgiSurfaceDescriptor, GStreamerBackend, IoSurfaceDescriptor,
    LinuxVideoPipelineKind, MediaCodecBackend, MediaFoundationBackend, NativeSurfaceHandle,
    NativeVideoBackend, NativeVideoCapabilities, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, NativeVideoTarget, PlaybackState, SoftwareFallbackBackend, SurfaceKind,
    V4l2M2mConfig, VideoCodec, WebExternalImageDescriptor, WebVideoBackend, WebVideoMode,
};

fn wait_for_frame(
    backend: &mut dyn NativeVideoBackend,
    timeout: Duration,
) -> Option<NativeVideoFrame> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(frame) = backend.poll_frame() {
            return Some(frame);
        }
        thread::sleep(Duration::from_millis(2));
    }
    None
}

#[test]
fn capability_detection_matches_all_targets_and_host() {
    let detected = NativeVideoCapabilities::detect();
    assert!(detected.available_on_host);
    assert_eq!(detected.target, NativeVideoCapabilities::host_default_target());

    let cases = [
        (
            NativeVideoTarget::AppleAvFoundation,
            SurfaceKind::IOSurface,
            true,
            true,
            false,
            VideoCodec::Hevc,
        ),
        (
            NativeVideoTarget::WindowsMediaFoundation,
            SurfaceKind::DxgiSharedHandle,
            true,
            true,
            false,
            VideoCodec::H264,
        ),
        (
            NativeVideoTarget::LinuxGStreamer,
            SurfaceKind::DmaBuf,
            true,
            true,
            true,
            VideoCodec::Vp9,
        ),
        (
            NativeVideoTarget::LinuxV4l2M2m,
            SurfaceKind::DrmOverlay,
            true,
            true,
            true,
            VideoCodec::H264,
        ),
        (
            NativeVideoTarget::AndroidMediaCodec,
            SurfaceKind::AHardwareBuffer,
            true,
            true,
            false,
            VideoCodec::Av1,
        ),
        (
            NativeVideoTarget::WebVideo,
            SurfaceKind::WebVideoElement,
            true,
            true,
            false,
            VideoCodec::Vp9,
        ),
        (
            NativeVideoTarget::SoftwareFallback,
            SurfaceKind::SoftwareFallback,
            false,
            false,
            false,
            VideoCodec::SoftwareRgba,
        ),
    ];

    for (target, surface, hw, zero_copy, drm, codec) in cases {
        let caps = NativeVideoCapabilities::for_target(target);
        assert_eq!(caps.target, target);
        assert_eq!(caps.surface_kind, surface);
        assert_eq!(caps.hardware_decode, hw);
        assert_eq!(caps.zero_copy, zero_copy);
        assert_eq!(caps.supports_drm_overlay, drm);
        assert!(caps.supports_codec(codec));
    }
}

#[test]
fn mailbox_and_command_queue_coalesce_without_blocking() {
    let mailbox = CoalescingFrameMailbox::new();
    let make_frame = |seq: u64, pts_ms: u64| NativeVideoFrame {
        pts_ms,
        duration_ms: 16,
        width: 4,
        height: 4,
        sequence: seq,
        surface: NativeSurfaceHandle::IOSurface {
            io_surface_id: seq as u32,
            width: 4,
            height: 4,
            pixel_format: CvPixelBufferFormat::Nv12BiPlanar420v.os_type(),
        },
    };

    assert!(!mailbox.publish(make_frame(1, 0)));
    assert!(mailbox.publish(make_frame(2, 16)));
    assert!(mailbox.publish(make_frame(3, 32)));

    let taken = mailbox.take().expect("latest frame must be available");
    assert_eq!(taken.sequence, 3);
    assert_eq!(taken.pts_ms, 32);
    assert!(mailbox.take().is_none());
    assert_eq!(mailbox.published_count(), 3);
    assert_eq!(mailbox.consumed_count(), 1);
    assert_eq!(mailbox.dropped_count(), 2);

    let queue = CoalescingCommandQueue::new(8);
    queue.push(BackendCommand::SeekMs(100));
    queue.push(BackendCommand::SeekMs(250));
    queue.push(BackendCommand::SeekMs(400));
    queue.push(BackendCommand::SetVolume(0.2));
    queue.push(BackendCommand::SetVolume(0.75));
    let drained = queue.drain_now();
    assert_eq!(
        drained,
        vec![BackendCommand::SeekMs(400), BackendCommand::SetVolume(0.75)]
    );
}

#[test]
fn software_fallback_worker_lifecycle_play_pause_seek_and_stop() {
    let mut backend = SoftwareFallbackBackend::new();
    assert_eq!(backend.target(), NativeVideoTarget::SoftwareFallback);
    assert_eq!(backend.surface_kind(), SurfaceKind::SoftwareFallback);
    assert_eq!(backend.play(), Err(NativeVideoError::NotOpen));
    assert_eq!(backend.pause(), Err(NativeVideoError::NotOpen));
    assert_eq!(backend.seek_ms(10), Err(NativeVideoError::NotOpen));

    assert!(matches!(
        backend.open(NativeVideoSource::FilePath(PathBuf::new())),
        Err(NativeVideoError::InvalidSource(_))
    ));
    assert!(matches!(
        backend.open(NativeVideoSource::Url("   ".to_string())),
        Err(NativeVideoError::InvalidSource(_))
    ));

    backend
        .open(NativeVideoSource::Procedural {
            width: 32,
            height: 16,
            fps: 100,
            duration_ms: 500,
        })
        .expect("open procedural source");
    backend.set_volume(1.5).expect("clamp volume");
    backend.set_muted(true).expect("set muted");
    backend.set_looping(true).expect("set looping");

    backend.play().expect("start playback");
    let first = wait_for_frame(&mut backend, Duration::from_millis(300))
        .expect("worker thread should emit frame");
    assert_eq!(first.width, 32);
    assert_eq!(first.height, 16);
    match &first.surface {
        NativeSurfaceHandle::SoftwareRgba {
            width,
            height,
            stride,
            pixels,
        } => {
            assert_eq!(*width, 32);
            assert_eq!(*height, 16);
            assert_eq!(*stride, 128);
            assert_eq!(pixels.len(), 32 * 16 * 4);
        }
        other => panic!("expected SoftwareRgba surface, got {other:?}"),
    }

    backend.pause().expect("pause playback");
    thread::sleep(Duration::from_millis(25));
    let _ = backend.poll_frame();
    thread::sleep(Duration::from_millis(30));
    assert!(
        backend.poll_frame().is_none(),
        "paused backend must not emit additional frames"
    );

    backend.seek_ms(220).expect("seek while paused");
    let sought = wait_for_frame(&mut backend, Duration::from_millis(300))
        .expect("seek should emit frame at requested position");
    assert_eq!(sought.pts_ms, 220);

    let snap = backend.snapshot();
    assert_eq!(snap.state, PlaybackState::Paused);
    assert_eq!(snap.volume, 1.0);
    assert!(snap.muted);
    assert!(snap.looping);

    backend.stop().expect("stop playback");
    assert_eq!(backend.snapshot().state, PlaybackState::Idle);
}

#[test]
fn software_fallback_coalesces_drops_and_reaches_end_of_stream() {
    let mut backend = SoftwareFallbackBackend::new();
    backend
        .open(NativeVideoSource::Procedural {
            width: 16,
            height: 8,
            fps: 250,
            duration_ms: 60,
        })
        .expect("open short high-fps stream");
    backend.play().expect("play");

    // Do not poll immediately so the worker overwrites unread frames and reaches EOS.
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        if backend.snapshot().state == PlaybackState::Ended {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }

    let snap = backend.snapshot();
    assert_eq!(snap.state, PlaybackState::Ended);
    assert!(snap.frames_decoded >= 2, "expected multiple frames decoded");
    assert!(
        snap.frames_dropped >= 1,
        "expected slow consumer frames to coalesce/drop instead of queuing"
    );
    let latest = backend.poll_frame().expect("single latest frame remains");
    assert!(backend.poll_frame().is_none());
    assert!(latest.pts_ms <= 60);
}

#[test]
fn os_native_backend_surface_contracts_work_cross_platform() {
    let mut apple = AvFoundationBackend::new();
    apple
        .open(NativeVideoSource::Url("https://example.com/a.mp4".into()))
        .expect("apple open");
    apple.play().expect("apple play");
    apple
        .submit_io_surface(
            33,
            16,
            IoSurfaceDescriptor {
                io_surface_id: 42,
                width: 1920,
                height: 1080,
                pixel_format: CvPixelBufferFormat::Nv12BiPlanar420v,
            },
        )
        .expect("submit IOSurface");
    let frame = apple.poll_frame().expect("apple frame");
    assert_eq!(frame.surface.kind(), SurfaceKind::IOSurface);
    assert!(!apple.drain_commands().is_empty());

    let mut win = MediaFoundationBackend::new();
    win.set_d3d11_device_luid(0xDEAD_BEEF);
    assert_eq!(win.d3d11_device_luid(), Some(0xDEAD_BEEF));
    win.submit_dxgi_surface(
        16,
        16,
        DxgiSurfaceDescriptor {
            shared_handle: 0x1234,
            width: 1280,
            height: 720,
            format: DxgiFormat::Nv12,
        },
    )
    .expect("submit DXGI");
    assert_eq!(
        win.poll_frame().expect("win frame").surface.kind(),
        SurfaceKind::DxgiSharedHandle
    );

    let mut linux = GStreamerBackend::new();
    assert_eq!(linux.pipeline_kind(), LinuxVideoPipelineKind::GStreamer);
    let guard = DmaBufGuard::borrowed(7);
    assert_eq!(guard.raw_fd(), 7);
    linux
        .submit_dma_buf(
            0,
            33,
            DmaBufDescriptor {
                fd: guard.raw_fd(),
                width: 1920,
                height: 1080,
                fourcc: DrmFourcc::Nv12,
                modifier: 0,
                stride: 1920,
            },
        )
        .expect("submit DMA-BUF");
    assert_eq!(
        linux.poll_frame().expect("linux frame").surface.kind(),
        SurfaceKind::DmaBuf
    );

    let mut v4l2 = GStreamerBackend::new_v4l2_m2m(V4l2M2mConfig::default());
    assert_eq!(v4l2.target(), NativeVideoTarget::LinuxV4l2M2m);
    assert_eq!(v4l2.surface_kind(), SurfaceKind::DrmOverlay);
    v4l2.submit_drm_overlay(
        0,
        33,
        DrmOverlayDescriptor {
            plane_id: 31,
            crtc_id: 40,
            fb_id: 99,
            width: 800,
            height: 480,
        },
    )
    .expect("submit DRM overlay");
    assert_eq!(
        v4l2.poll_frame().expect("overlay frame").surface.kind(),
        SurfaceKind::DrmOverlay
    );

    let mut android = MediaCodecBackend::new();
    android.jni_bridge_mut().attach(0xABCD);
    assert!(android.jni_bridge().is_attached());
    android
        .submit_hardware_buffer(
            66,
            33,
            AHardwareBufferDescriptor {
                buffer_ptr: 0x1000,
                width: 1080,
                height: 1920,
                format: AndroidBufferFormat::YCbCr420_888,
            },
        )
        .expect("submit AHardwareBuffer");
    assert_eq!(android.jni_bridge().frames_signaled, 1);
    assert_eq!(
        android.poll_frame().expect("android frame").surface.kind(),
        SurfaceKind::AHardwareBuffer
    );

    let mut web = WebVideoBackend::with_mode(WebVideoMode::WebCodecsVideoFrame);
    assert_eq!(web.mode(), WebVideoMode::WebCodecsVideoFrame);
    web.submit_external_image(
        100,
        16,
        WebExternalImageDescriptor {
            element_id: 5,
            width: 640,
            height: 360,
            flip_y: false,
        },
    )
    .expect("submit WebVideoElement");
    assert_eq!(
        web.poll_frame().expect("web frame").surface.kind(),
        SurfaceKind::WebVideoElement
    );
}

#[test]
fn factory_selects_expected_backend_and_rejects_unavailable_forced_target() {
    let sw = create_native_backend(BackendPreference::SoftwareOnly)
        .expect("software fallback always succeeds");
    assert_eq!(sw.target(), NativeVideoTarget::SoftwareFallback);

    let forced_sw =
        create_native_backend(BackendPreference::ForceTarget(NativeVideoTarget::SoftwareFallback))
            .expect("forced software fallback succeeds");
    assert_eq!(forced_sw.target(), NativeVideoTarget::SoftwareFallback);

    let auto = create_native_backend(BackendPreference::Auto).expect("auto backend succeeds");
    assert_eq!(auto.target(), NativeVideoCapabilities::host_default_target());

    // Pick a target guaranteed not to match the current host OS.
    let unavailable = if cfg!(target_arch = "wasm32") {
        NativeVideoTarget::AppleAvFoundation
    } else {
        NativeVideoTarget::WebVideo
    };
    let err = match create_native_backend(BackendPreference::ForceTarget(unavailable)) {
        Ok(_) => panic!("forcing unavailable target {unavailable:?} must fail"),
        Err(err) => err,
    };
    assert!(matches!(
        err,
        NativeVideoError::UnsupportedTarget { requested, .. } if requested == unavailable
    ));
}
