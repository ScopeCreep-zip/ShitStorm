use super::*;
use station_flv::{Event, Parser, TagKind};
use std::io::Read;
use std::os::unix::net::UnixListener;

fn video(ts: u32, keyframe: bool, len: usize) -> Tag {
    let mut data = vec![if keyframe { 0x17 } else { 0x27 }, 1, 0, 0, 0];
    data.resize(5 + len, 0);
    Tag {
        kind: TagKind::Video,
        timestamp_ms: ts,
        data,
    }
}

fn avc_config() -> Tag {
    Tag {
        kind: TagKind::Video,
        timestamp_ms: 0,
        data: vec![0x17, 0, 0, 0, 0, 1, 100, 0, 40],
    }
}

fn aac_config() -> Tag {
    Tag {
        kind: TagKind::Audio,
        timestamp_ms: 0,
        data: vec![0xAF, 0, 0x11, 0x90],
    }
}

fn audio(ts: u32) -> Tag {
    Tag {
        kind: TagKind::Audio,
        timestamp_ms: ts,
        data: vec![0xAF, 1, 9, 9],
    }
}

fn socket_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("st-sink-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("t.sock")
}

fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

/// Read one connection to its end and parse it as a complete FLV stream.
fn read_stream(listener: &UnixListener) -> Vec<Tag> {
    let (mut conn, _) = listener.accept().unwrap();
    let mut bytes = Vec::new();
    conn.read_to_end(&mut bytes).unwrap();
    let mut parser = Parser::new();
    parser.push(&bytes);
    let mut tags = Vec::new();
    let mut saw_header = false;
    while let Some(event) = parser.next_event().unwrap() {
        match event {
            Event::Header(_) => saw_header = true,
            Event::Tag(tag) => tags.push(tag),
        }
    }
    parser.finish().unwrap();
    assert!(saw_header);
    tags
}

#[test]
fn monitors_keyframe_cadence_and_bitrate() {
    let counters = Arc::new(Counters::default());
    let mut set = SinkSet::new(Vec::new(), Arc::clone(&counters), 3);
    set.begin_epoch(1);
    set.tag(&avc_config());
    // GOPs of 3, 3, then a short one of 2.
    for (i, key) in [true, false, false, true, false, false, true, false, true]
        .into_iter()
        .enumerate()
    {
        set.tag(&video(u32::try_from(i).unwrap() * 33, key, 1000));
        set.tag(&audio(u32::try_from(i).unwrap() * 33));
    }
    let stats = counters.snapshot();
    assert_eq!(stats.encoded_video_frames, 9);
    assert_eq!(stats.encoded_keyframes, 4);
    assert_eq!(stats.encoded_audio_frames, 9);
    assert_eq!(stats.keyframe_interval_frames, 2);
    assert_eq!(stats.keyframe_interval_violations, 1);
    // Last full GOP: 2 video + 2 audio tags over 66 ms.
    let bytes = 2 * video(0, true, 1000).encoded_len() + 2 * audio(0).encoded_len();
    assert_eq!(stats.encoded_kbps_last_gop, bytes as u64 * 8 / 66);
}

#[test]
fn file_sink_writes_a_parseable_stream_and_splits_epochs() {
    let dir = socket_path("file").parent().unwrap().to_path_buf();
    let path = dir.join("out.flv");
    let counters = Arc::new(Counters::default());
    let mut set = SinkSet::new(vec![Box::new(FileSink::new(&path))], counters, 60);
    for epoch in 1..=2 {
        set.begin_epoch(epoch);
        set.header(Header {
            has_audio: true,
            has_video: true,
        });
        set.tag(&avc_config());
        set.tag(&video(0, true, 10));
        set.end_epoch();
    }
    set.close();
    for file in [path, dir.join("out.epoch2.flv")] {
        let bytes = std::fs::read(&file).unwrap();
        let mut parser = Parser::new();
        parser.push(&bytes);
        let mut events = 0;
        while parser.next_event().unwrap().is_some() {
            events += 1;
        }
        parser.finish().unwrap();
        assert_eq!(events, 3, "{}", file.display());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn file_sink_hands_each_tag_over_before_the_epoch_ends() {
    // A reader of a pipe or growing file must see every tag as it is
    // written, not when a buffer fills.
    let dir = socket_path("file-live").parent().unwrap().to_path_buf();
    let path = dir.join("live.flv");
    let mut sink = FileSink::new(&path);
    sink.begin_epoch(1);
    sink.header(Header {
        has_audio: true,
        has_video: true,
    });
    sink.tag(&video(0, true, 10));
    let on_disk = std::fs::metadata(&path).unwrap().len();
    let expected = header_bytes(true, true).len() + video(0, true, 10).encoded_len();
    assert_eq!(on_disk, expected as u64, "header and first tag visible");
    sink.close();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_connection_starts_with_configuration_and_a_keyframe() {
    let path = socket_path("start");
    let counters = Arc::new(Counters::default());
    let mut sink = SocketSink::new(SocketSinkConfig::new(&path), Arc::clone(&counters));

    // Nobody is listening yet: media is discarded, configuration is kept.
    sink.begin_epoch(1);
    sink.header(Header {
        has_audio: true,
        has_video: true,
    });
    sink.tag(&avc_config());
    sink.tag(&aac_config());
    sink.tag(&video(0, true, 100));
    sink.tag(&video(33, false, 100));
    assert_eq!(stats::get(&counters.sink_dropped_tags), 2);

    // The transmitter appears mid-GOP.
    let listener = UnixListener::bind(&path).unwrap();
    wait_for("connect", || stats::get(&counters.sink_connected) == 1);
    sink.tag(&video(67, false, 100)); // not a keyframe: discarded
    sink.tag(&audio(70)); // discarded too
    sink.tag(&video(2000, true, 100));
    sink.tag(&audio(2010));
    sink.tag(&video(2033, false, 100));
    sink.close();

    let tags = read_stream(&listener);
    assert_eq!(
        tags,
        [
            avc_config(),
            aac_config(),
            video(2000, true, 100),
            audio(2010),
            video(2033, false, 100)
        ]
    );
    assert_eq!(stats::get(&counters.sink_dropped_tags), 4);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_stalled_transmitter_costs_the_backlog_not_the_clock() {
    let path = socket_path("stall");
    let listener = UnixListener::bind(&path).unwrap();
    let counters = Arc::new(Counters::default());
    let mut config = SocketSinkConfig::new(&path);
    config.write_timeout = Duration::from_secs(30);
    let mut sink = SocketSink::new(config, Arc::clone(&counters));
    wait_for("connect", || stats::get(&counters.sink_connected) == 1);
    // Accept but do not read: the socket buffer fills, then the queue.
    let (mut conn, _) = listener.accept().unwrap();

    sink.begin_epoch(1);
    sink.header(Header {
        has_audio: true,
        has_video: true,
    });
    sink.tag(&avc_config());
    let began = Instant::now();
    let mut ts = 0;
    // Ten seconds of 4.8 Mb/s-ish media, pushed without pause.
    for frame in 0..300u32 {
        sink.tag(&video(ts, frame % 60 == 0, 20_000));
        ts += 33;
    }
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "tag() must never block on the transmitter"
    );
    let stats = counters.snapshot();
    assert!(stats.sink_overflows >= 1, "{stats:?}");
    assert!(stats.sink_dropped_tags > 100, "{stats:?}");

    // The reader wakes up. What it gets is still a valid FLV stream that
    // only ever resumes on keyframes, with nothing older than the cap.
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        conn.read_to_end(&mut bytes).unwrap();
        bytes
    });
    sink.tag(&video(ts, true, 500));
    sink.close();
    let bytes = reader.join().unwrap();
    let mut parser = Parser::new();
    parser.push(&bytes);
    let mut stamps = Vec::new();
    let mut previous_frame_ts = None;
    while let Some(event) = parser.next_event().unwrap() {
        if let Event::Tag(tag) = event
            && tag.is_video_frame()
        {
            if let Some(previous) = previous_frame_ts
                && tag.timestamp_ms != previous + 33
            {
                assert!(
                    tag.is_video_keyframe(),
                    "resumed at {} on a non-keyframe",
                    tag.timestamp_ms
                );
            }
            previous_frame_ts = Some(tag.timestamp_ms);
            stamps.push(tag.timestamp_ms);
        }
    }
    parser.finish().unwrap();
    assert_eq!(*stamps.last().unwrap(), ts);
    assert!(stamps.len() < 300);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn transmitter_restart_and_encoder_restart_each_make_a_fresh_stream() {
    let path = socket_path("restart");
    let listener = UnixListener::bind(&path).unwrap();
    let counters = Arc::new(Counters::default());
    let mut sink = SocketSink::new(SocketSinkConfig::new(&path), Arc::clone(&counters));
    wait_for("connect", || stats::get(&counters.sink_connected) == 1);

    sink.begin_epoch(1);
    sink.header(Header {
        has_audio: true,
        has_video: true,
    });
    sink.tag(&avc_config());
    sink.tag(&aac_config());
    sink.tag(&video(0, true, 10));
    wait_for("first tag written", || stats::get(&counters.sink_bytes) > 0);

    // The transmitter goes away and comes back.
    {
        let (conn, _) = listener.accept().unwrap();
        drop(conn);
    }
    // Writes fail from here on; the sink notices on a later tag.
    let mut ts = 33;
    while stats::get(&counters.sink_connects) < 2 {
        sink.tag(&video(ts, false, 10));
        ts += 33;
        thread::sleep(Duration::from_millis(5));
        assert!(ts < 33 * 2000, "never reconnected");
    }
    wait_for("reconnected", || stats::get(&counters.sink_connected) == 1);
    let before = stats::get(&counters.sink_bytes);
    sink.tag(&video(ts, false, 10)); // still mid-GOP: discarded
    sink.tag(&video(6000, true, 10));

    // Then the encoder restarts: a third connection with a new timeline.
    let second = thread::spawn({
        let listener = listener.try_clone().unwrap();
        move || read_stream(&listener)
    });
    // Preamble (13 + 24 + 19 bytes) and the 30-byte keyframe tag.
    wait_for("second stream delivered", || {
        stats::get(&counters.sink_bytes) == before + 86
    });
    sink.begin_epoch(2);
    let second = second.join().unwrap();
    assert_eq!(second, [avc_config(), aac_config(), video(6000, true, 10)]);

    sink.header(Header {
        has_audio: true,
        has_video: true,
    });
    sink.tag(&avc_config());
    sink.tag(&aac_config());
    wait_for("third connection", || {
        stats::get(&counters.sink_connects) == 3
    });
    wait_for("connected", || stats::get(&counters.sink_connected) == 1);
    sink.tag(&video(0, true, 20));
    sink.tag(&video(33, false, 20));
    sink.close();
    let third = read_stream(&listener);
    assert_eq!(
        third,
        [
            avc_config(),
            aac_config(),
            video(0, true, 20),
            video(33, false, 20)
        ]
    );
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
