//! The whole chain on one machine with no external network:
//! `station-playout` -> Unix socket -> `station-transmitter` -> RTMP ->
//! `ffmpeg -listen` standing in for the ingest on 127.0.0.1.

pub mod common;

use std::time::{Duration, Instant};

use common::*;

#[test]
fn without_a_key_the_transmitter_runs_dry_and_sends_nothing() {
    let dir = workdir("dry-run");
    let mut tx = transmitter(&dir, &["--config", repo_root().to_str().unwrap()]);
    wait_for_socket(&dir, &mut tx);

    let mut play = playout(&dir, &["--fast", "--duration-seconds", "3"]);
    assert!(
        play.wait(Duration::from_secs(60)).success(),
        "{}",
        play.log_text()
    );
    wait_for("stream counted", Duration::from_secs(10), || {
        health(&dir)["video_frames"] == 90
    });

    tx.signal(libc::SIGTERM);
    assert!(tx.wait(Duration::from_secs(10)).success());
    let log = tx.log_text();
    assert!(
        log.contains("DRY RUN") && log.contains("NOTHING WILL BE TRANSMITTED"),
        "{log}"
    );

    let health = health(&dir);
    assert_eq!(health["mode"], "dry-run");
    assert_eq!(health["state"], "stopped");
    assert_eq!(health["video_frames"], 90);
    assert_eq!(health["keyframes"], 2);
    assert!(health["audio_frames"].as_u64().unwrap() >= 138);
    assert_eq!(health["bytes_sent"], 0);
    assert_eq!(health["tags_sent"], 0);
    assert_eq!(health["connect_attempts"], 0);
    assert_eq!(health["streams_rejected"], 0);
    assert!(health["key_fingerprint"].is_null() && health["ingest_host"].is_null());
    assert!(
        !dir.join("state/run/transmit.sock").exists(),
        "socket is removed on exit"
    );
    println!(
        "dry run: {} bytes received, {} video frames, 0 bytes sent",
        health["bytes_received"], health["video_frames"]
    );
}

#[test]
fn start_up_refuses_unsafe_keys_plaintext_ingests_and_foreign_socket_paths() {
    let dir = workdir("refusals");
    let port = free_port();
    let run = |args: &[&str]| {
        let mut tx = transmitter(&dir, args);
        let status = tx.wait(Duration::from_secs(10));
        (status, tx.log_text())
    };

    // Key readable by group/others.
    let plain = local_config(&dir, "rtmp", port);
    let plain = plain.to_str().unwrap();
    for mode in [0o644, 0o640, 0o604] {
        let key = write_key(&dir, mode);
        let (status, log) = run(&[
            "--config",
            plain,
            "--stream-key-file",
            key.to_str().unwrap(),
            "--allow-insecure-local",
        ]);
        assert_eq!(status.code(), Some(1), "mode {mode:o}: {log}");
        assert!(
            log.contains("must not be accessible to group or others"),
            "{log}"
        );
        assert!(!log.contains(TEST_KEY));
    }

    // A named key file that does not exist is an error, not a dry run.
    let (status, log) = run(&[
        "--config",
        plain,
        "--stream-key-file",
        dir.join("nope").to_str().unwrap(),
    ]);
    assert_eq!(status.code(), Some(1));
    assert!(
        log.contains("does not exist") && !log.contains("DRY RUN"),
        "{log}"
    );

    // The key as an argument is refused and not echoed.
    let (status, log) = run(&["--stream-key", TEST_KEY]);
    assert_eq!(status.code(), Some(2));
    assert!(!log.contains(TEST_KEY), "{log}");

    // Plain RTMP without the test flag, even to loopback.
    let key = write_key(&dir, 0o600);
    let key = key.to_str().unwrap();
    let (status, log) = run(&["--config", plain, "--stream-key-file", key]);
    assert_eq!(status.code(), Some(1));
    assert!(log.contains("unencrypted transport is refused"), "{log}");

    // An ingest id that is not in the allow-list (here: a URL).
    let (status, log) = run(&[
        "--config",
        plain,
        "--stream-key-file",
        key,
        "--allow-insecure-local",
        "--ingest",
        "rtmp://127.0.0.1/app",
    ]);
    assert_eq!(status.code(), Some(1));
    assert!(log.contains("not in the allow-list"), "{log}");

    // Something that is not a socket where the socket should go.
    std::fs::create_dir_all(dir.join("state/run")).unwrap();
    std::fs::write(dir.join("state/run/transmit.sock"), b"not a socket").unwrap();
    let (status, log) = run(&["--config", plain, "--dry-run"]);
    assert_eq!(status.code(), Some(1));
    assert!(
        log.contains("is not a socket; refusing to replace it"),
        "{log}"
    );
    assert_eq!(
        std::fs::read(dir.join("state/run/transmit.sock")).unwrap(),
        b"not a socket"
    );
    std::fs::remove_file(dir.join("state/run/transmit.sock")).unwrap();

    // The emergency stop flag prevents starting at all (exit 0: not a failure
    // the service manager should retry).
    std::fs::create_dir_all(dir.join("state/control")).unwrap();
    std::fs::write(dir.join("state/control/stop"), b"").unwrap();
    let (status, log) = run(&[
        "--config",
        plain,
        "--stream-key-file",
        key,
        "--allow-insecure-local",
    ]);
    assert_eq!(status.code(), Some(0));
    assert!(log.contains("not starting"), "{log}");
    assert!(!dir.join("state/run/transmit.sock").exists());
}

#[test]
fn ten_seconds_reach_a_loopback_ingest_intact() {
    let dir = workdir("loopback");
    let port = free_port();
    let received = dir.join("received.flv");
    let mut ingest = fake_ingest(port, TEST_KEY, &received, &dir.join("ingest.log"));

    let config = local_config(&dir, "rtmp", port);
    let key = write_key(&dir, 0o600);
    let mut tx = transmitter(
        &dir,
        &[
            "--config",
            config.to_str().unwrap(),
            "--stream-key-file",
            key.to_str().unwrap(),
            "--allow-insecure-local",
        ],
    );
    wait_for_socket(&dir, &mut tx);

    let mut play = playout(&dir, &["--fast", "--duration-seconds", "10"]);
    assert!(
        play.wait(Duration::from_secs(120)).success(),
        "{}",
        play.log_text()
    );
    // The publisher closing ends the fake ingest's input; it then finishes its file.
    ingest.wait(Duration::from_secs(20));
    // The health file is rewritten once a second; wait for the final figures.
    wait_for("final health", Duration::from_secs(10), || {
        health(&dir)["video_frames"] == 300
    });
    let after = health(&dir);
    tx.signal(libc::SIGTERM);
    assert!(tx.wait(Duration::from_secs(10)).success());

    let (video, audio, duration) = check_received(&received);
    assert_eq!(video, 300, "every video frame arrived");
    assert!((468..=470).contains(&audio), "{audio} audio frames");
    assert!((duration - 10.0).abs() < 0.05, "{duration} s");
    let keyframes: Vec<usize> = packets(&received)
        .iter()
        .filter(|p| p.video)
        .enumerate()
        .filter(|(_, p)| p.key)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(keyframes, [0, 60, 120, 180, 240]);
    assert_eq!(
        decode_errors(&received),
        "",
        "the received stream decodes cleanly"
    );

    assert_eq!(after["mode"], "live");
    assert_eq!(after["sessions"], 1);
    assert_eq!(after["reconnect_count"], 0);
    assert_eq!(after["video_frames"], 300);
    assert_eq!(after["tags_discarded"], 0);
    assert!(after["bytes_sent"].as_u64().unwrap() > 5_000_000);
    assert!(after["last_error_class"].is_null());
    assert_eq!(after["tls"], false);

    // The key is in exactly one place: the file it was read from.
    let fingerprint = after["key_fingerprint"].as_str().unwrap();
    assert_eq!(fingerprint.len(), 8);
    for (name, text) in [
        ("transmitter log", tx.log_text()),
        ("playout log", play.log_text()),
        ("health file", after.to_string()),
        (
            "transmitter arguments",
            format!(
                "{:?}",
                ["--config", config.to_str().unwrap(), key.to_str().unwrap()]
            ),
        ),
    ] {
        assert!(!text.contains(TEST_KEY), "{name} contains the stream key");
    }
    assert!(
        tx.log_text().contains(fingerprint),
        "the log identifies the key by fingerprint only"
    );
    assert!(
        tx.log_text().contains("INSECURE TEST MODE"),
        "plaintext mode announces itself"
    );
    println!(
        "loopback: received {video} video + {audio} audio packets, {duration:.3} s, keyframes at {keyframes:?}; \
         transmitter sent {} bytes in {} tags",
        after["bytes_sent"], after["tags_sent"]
    );
}

#[test]
fn ingest_drop_is_survived_and_the_new_session_starts_on_a_keyframe() {
    let dir = workdir("reconnect");
    let port = free_port();
    let first = dir.join("received-1.flv");
    let second = dir.join("received-2.flv");
    let mut ingest1 = fake_ingest(port, TEST_KEY, &first, &dir.join("ingest-1.log"));

    let config = local_config(&dir, "rtmp", port);
    let key = write_key(&dir, 0o600);
    let mut tx = transmitter(
        &dir,
        &[
            "--config",
            config.to_str().unwrap(),
            "--stream-key-file",
            key.to_str().unwrap(),
            "--allow-insecure-local",
        ],
    );
    wait_for_socket(&dir, &mut tx);

    // Real time this time: an outage only means something against a clock.
    let mut play = playout(&dir, &["--duration-seconds", "20"]);
    wait_for(
        "first session to carry media",
        Duration::from_secs(30),
        || {
            dir.join("state/run/transmitter-health.json").exists()
                && health(&dir)["tags_sent"].as_u64().unwrap() > 200
        },
    );

    // The ingest dies mid-stream.
    ingest1.signal(libc::SIGKILL);
    ingest1.wait(Duration::from_secs(5));
    let outage_began = Instant::now();
    wait_for("transmitter to notice", Duration::from_secs(10), || {
        health(&dir)["reconnect_count"] == 1
    });
    assert_eq!(health(&dir)["connected"], false);

    // A new one appears on the same address.
    let mut ingest2 = fake_ingest(port, TEST_KEY, &second, &dir.join("ingest-2.log"));
    wait_for("second session live", Duration::from_secs(20), || {
        health(&dir)["state"] == "live"
    });
    let resumed_after = outage_began.elapsed();

    assert!(
        play.wait(Duration::from_secs(60)).success(),
        "{}",
        play.log_text()
    );
    ingest2.wait(Duration::from_secs(20));
    let since_outage = outage_began.elapsed().as_secs_f64();
    wait_for("final health", Duration::from_secs(10), || {
        health(&dir)["playout_connected"] == false
    });
    let after = health(&dir);
    tx.signal(libc::SIGTERM);
    assert!(tx.wait(Duration::from_secs(10)).success());

    // Session two is a clean stream of its own: starts on a keyframe at time
    // zero, timestamps increase, decodes without complaint.
    let (video, audio, duration) = check_received(&second);
    assert!(video >= 90, "second session carried only {video} frames");
    assert!(audio > 0);
    assert_eq!(
        decode_errors(&second),
        "",
        "the resumed stream decodes cleanly"
    );
    // No backlog was replayed: it cannot hold more media than the time since
    // the outage began (and holds less, by the outage itself).
    assert!(
        duration < since_outage,
        "{duration} s of media in {since_outage} s"
    );
    // Keyframe cadence is intact inside the new session.
    let keys: Vec<usize> = packets(&second)
        .iter()
        .filter(|p| p.video)
        .enumerate()
        .filter(|(_, p)| p.key)
        .map(|(i, _)| i)
        .collect();
    assert!(
        keys.iter().enumerate().all(|(n, index)| *index == n * 60),
        "{keys:?}"
    );

    assert_eq!(after["sessions"], 2);
    assert_eq!(after["reconnect_count"], 1);
    assert!(
        after["tags_discarded"].as_u64().unwrap() > 0,
        "media during the outage was discarded"
    );
    assert!(after["connect_attempts"].as_u64().unwrap() >= 2);
    let log = tx.log_text();
    assert!(log.contains("ingest session lost"), "{log}");
    assert_eq!(
        log.matches("session starts at a keyframe").count(),
        2,
        "{log}"
    );
    assert!(!log.contains(TEST_KEY));

    // Playout never noticed: it does not depend on the ingest.
    let play_log = play.log_text();
    let last = play_log
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .expect("final stats line");
    let stats: serde_json::Value = serde_json::from_str(last).unwrap();
    // An outage reaching playout would back the socket up into the sink
    // (overflows) or the encoder (discards, restarts, a new epoch). A frame
    // the encoder queue refuses under machine load is filled on the same
    // timeline and is not the ingest's doing, so `frames_dropped` is not
    // asserted here.
    let s = &stats["stats"];
    assert_eq!(s["ticks"], 600, "{last}");
    assert_eq!(s["ticks_skipped"], 0, "{last}");
    assert_eq!(s["sink_overflows"], 0, "{last}");
    assert_eq!(s["frames_discarded_encoder_down"], 0, "{last}");
    assert_eq!(s["encoder_restarts"], 0, "{last}");
    assert_eq!(s["media_epoch"], 1, "{last}");
    println!(
        "reconnect: session 2 live {:.1} s after the ingest was killed; it carried {video} video + {audio} audio \
         packets ({duration:.2} s) starting on a keyframe; {} tags discarded during the outage; last error class {}",
        resumed_after.as_secs_f64(),
        after["tags_discarded"],
        after["last_error_class"]
    );
}

#[test]
fn stop_flag_disconnects_both_services_and_keeps_them_stopped() {
    let dir = workdir("stop");
    let port = free_port();
    let received = dir.join("received.flv");
    let mut ingest = fake_ingest(port, TEST_KEY, &received, &dir.join("ingest.log"));
    let config = local_config(&dir, "rtmp", port);
    let key = write_key(&dir, 0o600);
    let tx_args = [
        "--config",
        config.to_str().unwrap(),
        "--stream-key-file",
        key.to_str().unwrap(),
        "--allow-insecure-local",
    ];
    let mut tx = transmitter(&dir, &tx_args);
    wait_for_socket(&dir, &mut tx);
    let mut play = playout(&dir, &[]); // no duration: runs until stopped
    wait_for("live", Duration::from_secs(30), || {
        dir.join("state/run/transmitter-health.json").exists()
            && health(&dir)["tags_sent"].as_u64().unwrap() > 100
    });

    std::fs::create_dir_all(dir.join("state/control")).unwrap();
    std::fs::write(dir.join("state/control/stop"), b"").unwrap();
    let asked = Instant::now();
    assert!(
        play.wait(Duration::from_secs(10)).success(),
        "{}",
        play.log_text()
    );
    assert!(
        tx.wait(Duration::from_secs(10)).success(),
        "{}",
        tx.log_text()
    );
    let took = asked.elapsed();
    ingest.wait(Duration::from_secs(10));

    assert!(play.log_text().contains("stop flag set by the operator"));
    assert!(tx.log_text().contains("staying stopped"));
    let health = health(&dir);
    assert_eq!(health["state"], "stopped");
    assert_eq!(health["connected"], false);
    let playout_health: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("state/playout/health.json")).unwrap())
            .unwrap();
    assert_eq!(playout_health["state"], "stopped");
    assert_eq!(playout_health["stop_requested"], true);

    // Neither comes back while the flag is there.
    let mut again = transmitter(&dir, &tx_args);
    assert_eq!(again.wait(Duration::from_secs(10)).code(), Some(0));
    assert!(again.log_text().contains("not starting"));
    let mut again = playout(&dir, &["--duration-seconds", "1"]);
    assert_eq!(again.wait(Duration::from_secs(10)).code(), Some(0));
    assert!(again.log_text().contains("not starting"));

    // What was sent before the stop is a valid stream.
    let (video, _, _) = check_received(&received);
    assert!(video > 30);
    println!(
        "stop: both services exited {:.1} s after the flag appeared; {video} frames had been delivered",
        took.as_secs_f64()
    );
}

#[test]
fn planned_rotation_restarts_the_encoder_and_opens_a_new_ingest_session() {
    let dir = workdir("rotation");
    let port = free_port();
    let first = dir.join("received-1.flv");
    let second = dir.join("received-2.flv");
    let mut ingest1 = fake_ingest(port, TEST_KEY, &first, &dir.join("ingest-1.log"));
    let config = local_config(&dir, "rtmp", port);
    let key = write_key(&dir, 0o600);
    let mut tx = transmitter(
        &dir,
        &[
            "--config",
            config.to_str().unwrap(),
            "--stream-key-file",
            key.to_str().unwrap(),
            "--allow-insecure-local",
        ],
    );
    wait_for_socket(&dir, &mut tx);

    // Programme position three seconds before a block boundary; rotation due
    // after two seconds, so it happens at the boundary: frame 90 of the run.
    let boundary = (1_800_000_000u64 / 600 + 1) * 600;
    let start = (boundary - 3).to_string();
    let mut play = playout(
        &dir,
        &[
            "--start-unix",
            &start,
            "--rotation-seconds",
            "2",
            "--duration-seconds",
            "14",
        ],
    );

    // Session one ends when playout closes the stream at the rotation.
    ingest1.wait(Duration::from_secs(30));
    let mut ingest2 = fake_ingest(port, TEST_KEY, &second, &dir.join("ingest-2.log"));
    assert!(
        play.wait(Duration::from_secs(60)).success(),
        "{}",
        play.log_text()
    );
    ingest2.wait(Duration::from_secs(20));
    wait_for("final health", Duration::from_secs(10), || {
        health(&dir)["playout_connected"] == false
    });
    let after = health(&dir);
    tx.signal(libc::SIGTERM);
    assert!(tx.wait(Duration::from_secs(10)).success());

    let play_log = play.log_text();
    let last = play_log
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .expect("final stats line");
    let stats: serde_json::Value = serde_json::from_str(last).unwrap();
    let s = &stats["stats"];
    assert_eq!(s["planned_rotations"], 1, "{play_log}");
    assert_eq!(s["encoder_restarts"], 0, "a rotation is not a failure");
    assert_eq!(s["media_epoch"], 2);
    assert_eq!(s["ticks"], 420);
    assert!(
        play_log.contains("planned session rotation after 90 frames in epoch 1"),
        "{play_log}"
    );

    // Session one holds the old block's last three seconds, completely.
    let (video1, _, _) = check_received(&first);
    assert_eq!(video1, 90, "everything before the rotation was delivered");
    // Session two is a new stream from the new encoder.
    let (video2, audio2, duration2) = check_received(&second);
    assert!(video2 >= 120, "{video2}");
    assert!(audio2 > 0);
    assert_eq!(decode_errors(&second), "");

    assert_eq!(
        after["streams_accepted"], 2,
        "a new stream from playout for the new epoch"
    );
    assert_eq!(after["sessions"], 2);
    assert_eq!(
        after["reconnect_count"], 0,
        "ending a stream is not a lost session"
    );
    println!(
        "rotation: epoch 1 delivered {video1} frames to session 1; after the block-boundary rotation session 2 \
         received {video2} video + {audio2} audio packets ({duration2:.2} s); frames dropped at the queue during \
         the encoder swap: {}",
        s["frames_dropped"]
    );
}
