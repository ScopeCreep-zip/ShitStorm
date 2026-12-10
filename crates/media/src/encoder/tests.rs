//! Supervisor behaviour against the fake encoder.

use super::testing::*;
use super::*;

fn quick() -> SupervisorConfig {
    SupervisorConfig {
        backoff_initial: Duration::from_millis(1),
        backoff_max: Duration::from_millis(4),
        stall_timeout: Some(Duration::from_millis(50)),
        ..SupervisorConfig::default()
    }
}

#[test]
fn stalled_encoder_fills_the_queue_and_drops_are_counted() {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let config = SupervisorConfig {
        stall_timeout: None,
        ..quick()
    };
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        config,
        Arc::clone(&counters),
    );

    // Healthy: everything offered is written.
    for tick in 0..10 {
        assert!(queue.send_blocking(frame(tick, false)));
    }
    wait_for("ten frames", || recorder.frame_count() == 10);

    // Stall the encoder. One frame is taken by the supervisor and blocks
    // inside write; three more fit in the queue; the rest are refused.
    recorder.stall(true);
    assert!(queue.offer(frame(10, false)));
    // Wait until the supervisor has picked that frame up and is stuck.
    wait_for("supervisor inside write", || {
        recorder.writes_entered.load(Ordering::Relaxed) == 11
    });
    let mut accepted = 0;
    let mut dropped = 0;
    for tick in 11..41 {
        if queue.offer(frame(tick, false)) {
            accepted += 1;
        } else {
            dropped += 1;
        }
    }
    assert_eq!(accepted, 3, "queue holds exactly three frames");
    assert_eq!(dropped, 27);
    assert_eq!(
        recorder.frame_count(),
        10,
        "nothing was written while stalled"
    );

    // Recovery: the stuck frame and the three queued ones are written, in order.
    recorder.stall(false);
    wait_for("queue drained", || recorder.frame_count() == 14);
    let written: Vec<u8> = recorder
        .frames
        .lock()
        .unwrap()
        .iter()
        .map(|f| f.1)
        .collect();
    assert_eq!(&written[10..], &[10, 11, 12, 13]);
    assert!(queue.offer(frame(41, false)));
    supervisor.finish(queue, Duration::from_secs(2)).unwrap();
    // The 27 dropped ticks are filled with the last picture and silence, so
    // the encoded timeline stays the clock's.
    assert_eq!(recorder.frame_count(), 42);
    assert_eq!(counters.frames_filled.load(Ordering::Relaxed), 27);
    let ticks: Vec<u64> = recorder.ticks.lock().unwrap().iter().map(|t| t.1).collect();
    assert_eq!(ticks, (0..42).collect::<Vec<_>>());
    let frames = recorder.frames.lock().unwrap();
    assert!(frames[14..41].iter().all(|f| f.1 == 13 && f.2 == 0.0));
    drop(frames);
    assert_eq!(recorder.finishes.load(Ordering::Relaxed), 1);
}

#[test]
fn a_gap_past_the_fill_bound_ends_the_epoch_and_starts_a_new_one() {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let config = SupervisorConfig {
        queue_frames: 64,
        ..quick()
    };
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        config,
        Arc::clone(&counters),
    );
    // A 5-tick gap is filled; a 27-tick gap is under the 30-frame bound but
    // would take the window past 30 fills, so it starts epoch 2; a backwards
    // tick starts epoch 3.
    for tick in [0, 1, 7, 8, 36, 37, 20] {
        assert!(queue.offer(frame(tick, false)));
    }
    supervisor.finish(queue, Duration::from_secs(2)).unwrap();
    let ticks = recorder.ticks.lock().unwrap().clone();
    let expected: Vec<(u64, u64)> = (0..9)
        .map(|t| (1, t))
        .chain([(2, 36), (2, 37), (3, 20)])
        .collect();
    assert_eq!(ticks, expected);
    assert_eq!(counters.frames_filled.load(Ordering::Relaxed), 5);
    assert_eq!(counters.timeline_epochs.load(Ordering::Relaxed), 2);
    assert_eq!(recorder.finishes.load(Ordering::Relaxed), 3);
}

#[test]
fn frames_the_queue_dropped_are_filled_without_ending_the_epoch() {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let config = SupervisorConfig {
        queue_frames: 64,
        ..quick()
    };
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        config,
        Arc::clone(&counters),
    );
    // The clock never stepped: every missing tick was refused by a full
    // queue (a slow encoder). Over the fill bound in total, still one epoch.
    for (tick, dropped) in [(0, 0), (1, 0), (12, 10), (13, 0), (40, 26), (41, 0)] {
        let mut f = frame(tick, false);
        f.queue_dropped = dropped;
        assert!(queue.offer(f));
    }
    // A clock skip on top of queue drops is still bounded: 2 dropped plus
    // 40 skipped is past the bound and starts epoch 2.
    let mut skipped = frame(84, false);
    skipped.queue_dropped = 2;
    assert!(queue.offer(skipped));
    supervisor.finish(queue, Duration::from_secs(2)).unwrap();
    let ticks = recorder.ticks.lock().unwrap().clone();
    let expected: Vec<(u64, u64)> = (0..42).map(|t| (1, t)).chain([(2, 84)]).collect();
    assert_eq!(ticks, expected);
    assert_eq!(counters.frames_filled.load(Ordering::Relaxed), 36);
    assert_eq!(counters.timeline_epochs.load(Ordering::Relaxed), 1);
}

#[test]
fn watchdog_aborts_a_hung_encoder_and_a_new_epoch_starts() {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        quick(),
        Arc::clone(&counters),
    );
    let monitor = supervisor.monitor();
    assert!(queue.send_blocking(frame(0, false)));
    wait_for("first frame", || recorder.frame_count() == 1);
    assert!(!monitor.check_stall());

    recorder.stall(true);
    assert!(queue.send_blocking(frame(1, false)));
    wait_for("watchdog fires", || monitor.check_stall());
    recorder.stall(false);
    wait_for("restart counted", || {
        stats::get(&counters.encoder_restarts) == 1
    });

    // After the backoff the next frame starts epoch 2.
    thread::sleep(Duration::from_millis(10));
    assert!(queue.send_blocking(frame(2, false)));
    wait_for("frame in new epoch", || recorder.frame_count() == 2);
    assert_eq!(recorder.frames.lock().unwrap()[1].0, 2);
    assert_eq!(stats::get(&counters.media_epoch), 2);
    supervisor.finish(queue, Duration::from_secs(2)).unwrap();
}

#[test]
fn crashing_encoder_restarts_with_new_epochs_then_exhausts_the_budget() {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let config = SupervisorConfig {
        restart_budget: 3,
        ..quick()
    };
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        config,
        Arc::clone(&counters),
    );

    recorder.fail_writes.store(true, Ordering::Relaxed);
    let mut tick = 0;
    while supervisor.fatal().is_none() {
        assert!(tick < 5_000, "budget never exhausted");
        queue.send_blocking(frame(tick, false));
        tick += 1;
        thread::sleep(Duration::from_millis(1));
    }
    // Budget 3 means the fourth failure inside the window is fatal.
    assert_eq!(stats::get(&counters.encoder_restarts), 4);
    assert_eq!(recorder.starts.load(Ordering::Relaxed), 4);
    assert_eq!(stats::get(&counters.media_epoch), 4);
    assert!(
        stats::get(&counters.frames_discarded_encoder_down) > 0,
        "frames during backoff are discarded"
    );
    let message = supervisor.fatal().unwrap();
    assert!(message.contains("restart budget exhausted"), "{message}");

    // Once fatal, no further encoder is started but the queue still drains.
    for extra in 0..10 {
        assert!(queue.send_blocking(frame(extra, false)));
    }
    let err = supervisor
        .finish(queue, Duration::from_secs(2))
        .unwrap_err();
    assert!(err.contains("restart budget exhausted"));
    assert_eq!(recorder.starts.load(Ordering::Relaxed), 4);
}

#[test]
fn start_failures_count_against_the_budget_too() {
    let recorder = Arc::new(Recorder::default());
    recorder.fail_starts.store(true, Ordering::Relaxed);
    let counters = Arc::new(Counters::default());
    let config = SupervisorConfig {
        restart_budget: 1,
        ..quick()
    };
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        config,
        counters,
    );
    let mut tick = 0;
    while supervisor.fatal().is_none() {
        assert!(tick < 5_000);
        queue.send_blocking(frame(tick, false));
        tick += 1;
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(recorder.starts.load(Ordering::Relaxed), 2);
    assert!(supervisor.fatal().unwrap().contains("failed to start"));
    assert!(supervisor.finish(queue, Duration::from_secs(2)).is_err());
}

#[test]
fn rotation_waits_for_a_block_boundary() {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let config = SupervisorConfig {
        rotation_frames: Some(5),
        ..quick()
    };
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        config,
        Arc::clone(&counters),
    );
    // Block boundaries at ticks 0, 4, 8, 12. The rotation falls due after
    // five frames (ticks 0..=4), so it happens at tick 8, not 4 or 5.
    for tick in 0..14 {
        assert!(queue.send_blocking(frame(tick, tick % 4 == 0)));
    }
    supervisor.finish(queue, Duration::from_secs(2)).unwrap();
    let frames = recorder.frames.lock().unwrap();
    let epochs: Vec<u64> = frames.iter().map(|f| f.0).collect();
    assert_eq!(epochs, [1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2]);
    assert_eq!(stats::get(&counters.planned_rotations), 1);
    assert_eq!(
        stats::get(&counters.encoder_restarts),
        0,
        "a rotation is not a failure"
    );
    // The old encoder was flushed, not killed; so was the last one.
    assert_eq!(recorder.finishes.load(Ordering::Relaxed), 2);
}

#[test]
fn restart_policy_backs_off_caps_and_forgives() {
    let config = SupervisorConfig {
        restart_budget: 5,
        restart_window: Duration::from_secs(300),
        backoff_initial: Duration::from_millis(500),
        backoff_max: Duration::from_secs(30),
        healthy_after: Duration::from_secs(60),
        ..SupervisorConfig::default()
    };
    let mut policy = RestartPolicy::new(&config);
    let t0 = Instant::now();
    let short = Duration::from_secs(1);
    let delays: Vec<u128> = (0..5)
        .map(|i| {
            policy
                .failure(t0 + Duration::from_secs(i), short)
                .unwrap()
                .as_millis()
        })
        .collect();
    assert_eq!(delays, [500, 1000, 2000, 4000, 8000]);
    // Sixth failure within five minutes: budget of five is spent.
    assert_eq!(policy.failure(t0 + Duration::from_secs(10), short), Err(6));

    // Spread out, the same failures never trip the budget, the delay caps
    // at the maximum, and a long healthy run resets it.
    let mut policy = RestartPolicy::new(&config);
    let mut last = Duration::ZERO;
    for i in 0..20u64 {
        last = policy
            .failure(t0 + Duration::from_secs(i * 100), short)
            .unwrap();
    }
    assert_eq!(last, Duration::from_secs(30));
    let after_healthy = policy
        .failure(t0 + Duration::from_secs(20 * 100), Duration::from_secs(61))
        .unwrap();
    assert_eq!(after_healthy, Duration::from_millis(500));
}
