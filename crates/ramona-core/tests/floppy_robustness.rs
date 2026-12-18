//! Things that must hold whatever the machine and the user do: no panic,
//! the same result for one long step as for many short ones, disks that
//! come and go.

#[path = "floppy_common/mod.rs"]
mod common;

use common::*;
use ramona_core::floppy::{Disk, DiskController, DiskDma, DriveKind};
use ramona_disk::mfm::{MfmTrack, decode_track};

/// A disk of tracks of all sorts of lengths, some of them empty.
fn odd_disk(rng: &mut Rng) -> Disk {
    let tracks = (0..160)
        .map(|_| {
            let bits = match rng.below(6) {
                0 => 0,
                1 => 1 + rng.below(40) as usize,
                2 => 200_000,
                3 => 99_000 + rng.below(2_000) as usize,
                _ => 100_000,
            };
            MfmTrack::new(rng.bytes(bits.div_ceil(8)), bits).unwrap()
        })
        .collect();
    let mut disk = Disk::from_tracks(tracks).unwrap();
    disk.set_write_protected(rng.below(4) == 0);
    disk
}

/// One random thing that a machine or a user can do to the controller.
/// The same call on two equal controllers leaves them equal.
fn random_action(ctl: &mut DiskController, rng: &mut Rng, disks: &[Disk]) {
    match rng.below(100) {
        0..=29 => ctl.set_control_lines(rng.next() as u8),
        // Mostly with a motor running and DF0 selected, so that data flows.
        30..=39 => {
            ctl.set_control_lines(0xFF);
            ctl.set_control_lines(0x7F);
            ctl.set_control_lines(0x77 ^ (rng.below(8) as u8));
        }
        40..=49 => {
            let registers = [DSKLEN, DSKLEN, DSKLEN, DSKDAT, DSKSYNC, ADKCON, ADKCON];
            let offset = registers[rng.below(7) as usize];
            ctl.write_register(offset, rng.next() as u16);
        }
        50..=54 => ctl.write_register(rng.below(0x200) as u16, rng.next() as u16),
        55..=59 => {
            // A proper start of a transfer of some length.
            let value = 0x8000 | (rng.next() as u16 & 0x40FF);
            ctl.write_register(DSKLEN, value);
            ctl.write_register(DSKLEN, value);
        }
        60..=64 => ctl.set_dmacon(if rng.below(4) == 0 {
            rng.next() as u16
        } else {
            0x0210
        }),
        65..=69 => {
            let _ = ctl.read_register(rng.below(0x200) as u16);
            let _ = ctl.read_register(DSKBYTR);
        }
        70..=84 => match ctl.disk_dma_request() {
            Some(DiskDma::Read) => {
                ctl.disk_dma_read_word();
            }
            Some(DiskDma::Write) => ctl.disk_dma_write_word(rng.next() as u16),
            None => {}
        },
        85..=87 => {
            ctl.disk_dma_read_word();
            ctl.disk_dma_write_word(rng.next() as u16);
        }
        88..=90 => {
            let disk = disks[rng.below(disks.len() as u64) as usize].clone();
            let _ = ctl.insert_disk(rng.below(5) as usize, disk);
        }
        91..=92 => {
            ctl.eject_disk(rng.below(5) as usize);
        }
        93 => {
            let kind = if rng.below(2) == 0 {
                DriveKind::Standard35
            } else {
                DriveKind::NotConnected
            };
            ctl.connect_drive(rng.below(5) as usize, kind);
        }
        94 => ctl.reset(),
        95..=97 => {
            ctl.take_dskblk();
            ctl.take_dsksyn();
            ctl.take_index_pulse();
        }
        _ => {
            let _ = ctl.status_lines();
            let _ = ctl.adkconr_disk_bits();
            let _ = format!("{:?}", ctl.drive(rng.below(5) as usize));
        }
    }
}

// "random register writes, control-line changes and ticks for many
// iterations: no panic".
#[test]
fn random_use_does_not_panic() {
    for seed in 0..6 {
        let mut rng = Rng(300 + seed);
        let disks = [
            Disk::from_adf_bytes(&synthetic_adf(301)).unwrap(),
            Disk::unformatted(),
            odd_disk(&mut rng),
            odd_disk(&mut rng),
        ];
        let mut ctl = if seed % 2 == 0 {
            DiskController::new()
        } else {
            DiskController::with_clock(
                1_000_000 + rng.below(5_000_000) as u32,
                [DriveKind::Standard35; 4],
            )
            .unwrap()
        };
        for _ in 0..150_000 {
            random_action(&mut ctl, &mut rng, &disks);
            match rng.below(4) {
                0 => ctl.advance(rng.below(3000)),
                1 => ctl.advance(rng.below(40)),
                _ => {
                    for _ in 0..rng.below(60) {
                        ctl.tick();
                    }
                }
            }
            // What the controller shows stays within its bounds.
            if let Some(drive) = ctl.drive(0) {
                assert!(drive.cylinder() <= 79);
                assert!(drive.bit_position() < drive.track_bits());
                assert!(drive.track_number() < 160);
            }
            assert!(ctl.words_remaining() <= 0x3FFF);
            assert_eq!(ctl.status_lines() & !0x3C, !0x3C);
        }
    }
}

// "multi-tick advance equals repeated tick()": two controllers get the same
// actions at the same times; one is ticked, the other advanced. They must
// stay equal in every bit of their state, pending signals included.
#[test]
fn advance_equals_repeated_ticks() {
    for seed in 0..4 {
        let mut rng = Rng(400 + seed);
        let disks = [
            Disk::from_adf_bytes(&synthetic_adf(401)).unwrap(),
            odd_disk(&mut rng),
        ];
        let mut ticked =
            DiskController::with_clock(PAL_CLOCK as u32, [DriveKind::Standard35; 4]).unwrap();
        ticked.insert_disk(0, disks[0].clone()).unwrap();
        ticked.insert_disk(1, disks[1].clone()).unwrap();
        ticked.set_control_lines(0x7F);
        ticked.set_control_lines(0x67);
        let mut advanced = ticked.clone();

        for round in 0..30_000 {
            // The same action on both, from the same random numbers.
            let state = rng.0;
            random_action(&mut ticked, &mut rng, &disks);
            rng.0 = state;
            random_action(&mut advanced, &mut rng, &disks);

            let ccks = match rng.below(5) {
                0 => rng.below(5000),
                1 => 0,
                _ => rng.below(30),
            };
            for _ in 0..ccks {
                ticked.tick();
            }
            advanced.advance(ccks);

            // The cheap parts of the state every time ...
            assert_eq!(
                ticked.status_lines(),
                advanced.status_lines(),
                "round {round}"
            );
            assert_eq!(
                ticked.disk_dma_request(),
                advanced.disk_dma_request(),
                "round {round}"
            );
            assert_eq!(ticked.words_remaining(), advanced.words_remaining());
            for unit in 0..4 {
                let (a, b) = (ticked.drive(unit).unwrap(), advanced.drive(unit).unwrap());
                assert_eq!(a.bit_position(), b.bit_position(), "round {round}");
                assert_eq!(a.is_ready(), b.is_ready(), "round {round}");
            }
            // ... and everything, the disks with all their bit cells
            // included, now and then.
            if round % 500 == 0 {
                assert!(ticked == advanced, "round {round}");
            }
        }
        assert!(ticked == advanced);
        // The signals that were pending are the same too.
        assert_eq!(ticked.take_dskblk(), advanced.take_dskblk());
        assert_eq!(ticked.take_dsksyn(), advanced.take_dsksyn());
        assert_eq!(ticked.take_index_pulse(), advanced.take_index_pulse());
    }
}

// A long stretch of a plain read, advanced from slot to slot as a scheduler
// would do it, gives the same memory as the tick-by-tick run.
#[test]
fn advance_from_slot_to_slot_reads_the_same_track() {
    let image = synthetic_adf(402);
    let mut by_tick = Machine::with_disk(&image);
    by_tick.enable_mfm();
    by_tick.spin_up(0, 12, 1);
    by_tick.write_reg(DSKSYNC, SYNC);
    by_tick.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
    let mut by_advance = by_tick.ctl.clone();
    assert_eq!(by_tick.hpos, by_tick.now as u32 % LINE_CCKS);

    by_tick.start_dma(0, 7000, false);
    for value in [0x4000, 0x8000 | 7000, 0x8000 | 7000] {
        by_advance.write_register(DSKLEN, value);
    }
    let start = by_tick.now;
    assert!(by_tick.run_until_dskblk(3 * REVOLUTION_CCKS));
    let duration = by_tick.now - start;

    // The other controller: jump to each slot, serve it, jump on.
    let mut memory = Vec::new();
    let mut now = start;
    let mut raised_at = None;
    while now < start + duration {
        // The next colour clock whose beam position is a slot. The machine
        // ticks first and serves the slot of the old position after that.
        let mut step = 1;
        while !SLOTS_FIGURE.contains(&(((now + step - 1) % u64::from(LINE_CCKS)) as u32)) {
            step += 1;
        }
        by_advance.advance(step);
        now += step;
        if by_advance.disk_dma_request() == Some(DiskDma::Read) {
            memory.push(by_advance.disk_dma_read_word());
        }
        if by_advance.take_dskblk() {
            raised_at = Some(now);
        }
    }
    assert_eq!(memory, &by_tick.memory[..7000]);
    assert_eq!(raised_at, by_tick.dskblk_at);
}

// "Inserting and ejecting a disk at any time (the UI swaps disks while the
// machine runs)": "disk swap mid-read does not panic".
#[test]
fn disk_swap_in_the_middle_of_a_read() {
    let first = synthetic_adf(403);
    let second = synthetic_adf(404);
    let mut m = Machine::with_disk(&first);
    m.enable_mfm();
    m.spin_up(0, 30, 0);
    m.write_reg(DSKSYNC, SYNC);
    m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
    m.start_dma(0, 6810, false);
    while m.words_moved < 2000 {
        m.tick();
    }

    // The disk is pulled out while the transfer runs: the drive has
    // nothing to read, and says so.
    let pulled = m.ctl.eject_disk(0).unwrap();
    assert!(!pulled.has_dirty_tracks());
    assert!(m.low(CHNG));
    assert!(!m.low(RDY));
    let moved = m.words_moved;
    m.run(REVOLUTION_CCKS);
    assert!(
        m.words_moved <= moved + 3,
        "only what was already in the queue"
    );
    assert_eq!(m.dskblk_count, 0);

    // Another disk goes in: the transfer runs on to its end with the bits
    // of the new disk.
    m.insert(0, &second);
    assert!(m.low(RDY));
    assert!(m.low(CHNG), "until a step pulse arrives");
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS));
    assert_eq!(m.words_moved, 6810);
    m.stop_dma();

    // And again without a pause between the two disks, in the middle of a
    // word.
    m.start_dma(0, 6810, false);
    while m.words_moved < 6810 + 1234 {
        m.tick();
    }
    m.run(3);
    m.insert(0, &first);
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS));
    m.stop_dma();

    // What software does on a disk change: a step, and a fresh read. It
    // gets the disk that is in the drive now.
    m.step(false);
    m.step(true);
    assert!(!m.low(CHNG));
    m.start_dma(0, 6810, false);
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS));
    m.stop_dma();
    let read = decode_track(&MfmTrack::from_words(&m.memory[..6810])).unwrap();
    assert!(read.track_data(60).unwrap()[..] == *track_of(&first, 60));
}

// A swap in the middle of a write: the old disk leaves with what had
// reached it, the new one takes the rest, and neither is damaged beyond the
// track under the head.
#[test]
fn disk_swap_in_the_middle_of_a_write() {
    let first = synthetic_adf(405);
    let mut m = Machine::with_disk(&first);
    m.enable_mfm();
    m.spin_up(0, 8, 0);
    m.memory[..7000].fill(0x4444);
    m.start_dma(0, 6251, true);
    while m.words_moved < 3000 {
        m.tick();
    }
    let old = m.ctl.insert_disk(0, Disk::unformatted()).unwrap().unwrap();
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS));
    m.stop_dma();
    let new = m.ctl.eject_disk(0).unwrap();

    assert_eq!(old.dirty_tracks().collect::<Vec<_>>(), [16]);
    assert_eq!(new.dirty_tracks().collect::<Vec<_>>(), [16]);
    let ones = |disk: &Disk| {
        let track = disk.track(16).unwrap();
        (0..track.bit_len()).filter(|&at| track.bit(at)).count()
    };
    // $4444 has four ones in 16 cells. About 3,000 words went to the first
    // disk and the remaining 3,251 or so to the second.
    let on_new = ones(&new);
    assert!((12_900..=13_100).contains(&on_new), "{on_new}");
    let untouched = Disk::from_adf_bytes(&first).unwrap();
    for track in (0..160).filter(|&track| track != 16) {
        assert_eq!(old.track(track), untouched.track(track));
    }
    assert_ne!(old.track(16), untouched.track(16));
}

// "when no motor is running it should cost almost nothing": at least it
// must change nothing, whatever else is switched on.
#[test]
fn time_changes_nothing_while_no_motor_runs() {
    let mut m = Machine::with_disk(&synthetic_adf(406));
    m.enable_mfm();
    m.select(0);
    m.write_reg(DSKSYNC, 0);
    m.start_dma(0, 100, false);
    let before = m.ctl.clone();
    for _ in 0..1_000_000 {
        m.ctl.tick();
    }
    m.ctl.advance(u64::MAX);
    assert!(m.ctl == before);
    assert_eq!(m.ctl.disk_dma_request(), None);
}

// "State: Clone, Debug": a clone is equal and independent, and the debug
// text does not print two megabytes of bit cells.
#[test]
fn clone_and_debug() {
    let mut m = Machine::with_disk(&synthetic_adf(407));
    m.enable_mfm();
    m.spin_up(0, 1, 0);
    let copy = m.ctl.clone();
    assert!(copy == m.ctl);
    m.run(10);
    assert!(copy != m.ctl);
    let mut copy = copy;
    for _ in 0..10 {
        copy.tick();
    }
    assert!(copy == m.ctl, "the same ticks lead to the same state");

    let text = format!("{:?}", m.ctl);
    assert!(text.contains("DiskController") && text.contains("Drive") && text.contains("Disk"));
    assert!(text.len() < 10_000, "{} characters", text.len());
}
