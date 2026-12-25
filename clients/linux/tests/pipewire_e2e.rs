//! Real PipeWire, no desktop. The companion script creates a private server.
#![cfg(all(target_os = "linux", feature = "pipewire"))]

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use freefall_linux::{pixels, portal::Stream, portal_dbus::FrameSource, pw::PipeWireFrames};

#[test]
#[ignore = "requires the private server in clients/linux/scripts/pipewire_e2e.py"]
fn private_video_stream() {
    let runtime = std::env::var_os("PIPEWIRE_RUNTIME_DIR").unwrap();
    let node = std::env::var("FREEFALL_TEST_NODE").unwrap().parse().unwrap();
    let socket = UnixStream::connect(Path::new(&runtime).join("freefall-test")).unwrap();
    let stream = Stream {
        node,
        ..Default::default()
    };
    let source = PipeWireFrames::start(OwnedFd::from(socket).into(), &stream, false).unwrap();
    let read = || {
        let f = source.wait_frame(Duration::from_secs(3)).unwrap();
        assert_eq!([f.width, f.height], [320, 240]);
        pixels::to_rgb(&f.data, f.width, f.height, f.stride, f.format).unwrap()
    };
    let first = read();
    assert!(first.iter().any(|&v| v != 0));
    let start = Instant::now();
    while read() == first {
        assert!(start.elapsed() < Duration::from_secs(2), "stale video frame");
        std::thread::sleep(Duration::from_millis(30));
    }

    // Unlink, then relink the same source. A pause clears old pixels but
    // must not turn into a terminal stream error.
    let signal = |name| std::fs::write(Path::new(&runtime).join(name), []).unwrap();
    let wait_until_empty = || {
        let start = Instant::now();
        while source.wait_frame(Duration::ZERO).is_ok() {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "last frame remained available"
            );
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(source.wait_frame(Duration::from_millis(100)).is_err());
    };
    signal("pause-video");
    wait_until_empty();
    signal("resume-video");
    assert!(read().iter().any(|&v| v != 0));

    // The harness stops either the video source alone or the entire server.
    signal("stop-video");
    wait_until_empty();
}
