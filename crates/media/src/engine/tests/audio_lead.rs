//! The audio source runs ahead of air, so a stalled or CPU-starved mixer
//! leaves no tick silent.

use super::*;

/// The sound of every tick, consecutive and none silent.
fn assert_continuous_sound(rig: &Rig, first_frame: f32) {
    let stats = rig.counters.snapshot();
    assert_eq!(stats.audio_underruns, 0);
    for (tick, value) in rig.sounds().iter().enumerate() {
        let expected = first_frame + f32::from(u16::try_from(tick).unwrap()) + 1.0;
        assert_eq!(value.to_bits(), expected.to_bits(), "tick {tick}");
    }
}

#[test]
fn a_mixer_held_off_for_several_periods_leaves_no_tick_silent() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, None);
    let handle = rig.start();
    // Three stalls of five periods each, a second apart, as a CPU taken
    // by synthesis or decoding does to the audio thread.
    for _ in 0..3 {
        let at = stats::get(&rig.counters.ticks);
        wait_for("a second on air", || {
            stats::get(&rig.counters.ticks) >= at + 20
        });
        rig.audio_stalls.store(1, Ordering::Relaxed);
    }
    let at = stats::get(&rig.counters.ticks);
    wait_for("recovered", || stats::get(&rig.counters.ticks) >= at + 20);
    rig.shutdown.store(true, Ordering::Relaxed);
    rig.join(handle).unwrap();
    assert_eq!(
        rig.audio_stalls.load(Ordering::Relaxed),
        0,
        "every stall happened"
    );
    assert_continuous_sound(&rig, 0.0);
}

#[test]
fn every_core_busy_leaves_no_tick_silent() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, None);
    let handle = rig.start();
    let busy = Arc::new(AtomicBool::new(true));
    let cores = thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let load: Vec<_> = (0..cores * 2)
        .map(|_| {
            let busy = Arc::clone(&busy);
            thread::spawn(move || {
                let mut x = 0u64;
                while busy.load(Ordering::Relaxed) {
                    x = std::hint::black_box(x.wrapping_mul(6_364_136_223_846_793_005) + 1);
                }
            })
        })
        .collect();
    let at = stats::get(&rig.counters.ticks);
    wait_for("three seconds under load", || {
        stats::get(&rig.counters.ticks) >= at + 60
    });
    busy.store(false, Ordering::Relaxed);
    for t in load {
        t.join().unwrap();
    }
    rig.shutdown.store(true, Ordering::Relaxed);
    rig.join(handle).unwrap();
    assert_continuous_sound(&rig, 0.0);
}
