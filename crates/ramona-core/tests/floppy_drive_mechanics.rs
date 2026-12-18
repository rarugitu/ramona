//! The mechanism of the drives, seen through the lines of the drive cable.
//!
//! Each test names the passage it is derived from. "AHRM" is the Amiga
//! Hardware Reference Manual, third edition.

#[path = "floppy_common/mod.rs"]
mod common;

use common::*;
use ramona_core::floppy::{
    Disk, DiskController, DiskError, DriveKind, MAX_TRACK_BITS, NTSC_CCKS_PER_SECOND,
    SPIN_UP_MILLISECONDS,
};
use ramona_disk::mfm::MfmTrack;

/// A disk whose tracks all have the given lengths in turn.
fn disk_with_lengths(lengths: &[usize]) -> Disk {
    let tracks = (0..160)
        .map(|track| {
            let bits = lengths[track % lengths.len()];
            MfmTrack::new(vec![0x55; bits.div_ceil(8)], bits).unwrap()
        })
        .collect();
    Disk::from_tracks(tracks).unwrap()
}

// AHRM, appendix H: status lines are "pulled up to 5v", and only "a selected
// drive pulls" them low. Appendix E, pin 11: "Drive's change flop is set at
// power up".
#[test]
fn power_on_state() {
    let mut m = Machine::new();
    assert_eq!(
        m.status(),
        0xFF,
        "nothing is selected, nothing is pulled low"
    );
    let drive = m.ctl.drive(0).unwrap();
    assert!(!drive.motor_on());
    assert!(!drive.has_disk());
    assert_eq!(drive.cylinder(), 0);
    assert_eq!(drive.bit_position(), 0);
    assert!(drive.disk_changed());

    m.select(0);
    assert!(m.low(TK0), "the head is over cylinder 0");
    assert!(m.low(CHNG), "the change latch is set at power up");
    assert!(!m.low(WPRO), "no disk, so no write-protected disk");
    assert_eq!(m.status() & !0x3C, !0x3C, "the other bits read as 1");

    m.deselect_all();
    assert_eq!(m.status(), 0xFF);
}

// AHRM, chapter 8, table 8-5: "Each drive will latch the motor signal at
// the time its select signal turns on. The disk drive motor will stay in
// this state until the next time select turns on."
#[test]
fn motor_is_latched_only_when_select_turns_on() {
    let mut m = Machine::new();
    let on = |m: &Machine| m.ctl.drive(0).unwrap().motor_on();

    // The motor line alone does nothing.
    m.clear_bits(MOTOR);
    assert!(!on(&m));
    m.set_bits(MOTOR);

    // Select with the motor line off, then pull the motor line: too late.
    m.clear_bits(select_bit(0));
    m.clear_bits(MOTOR);
    assert!(!on(&m), "the motor line is not followed while selected");

    // Deselecting is not the active edge either.
    m.set_bits(select_bit(0));
    assert!(!on(&m));

    // Selecting again takes the line over.
    m.clear_bits(select_bit(0));
    assert!(on(&m));

    // Now the line can go away and the drive can be deselected: the motor
    // runs on.
    m.set_bits(MOTOR);
    assert!(on(&m));
    m.set_bits(select_bit(0));
    assert!(on(&m));
    m.run(10_000);
    assert!(on(&m));

    // The next time select turns on, the line is off.
    m.clear_bits(select_bit(0));
    assert!(!on(&m));
}

// AHRM, appendix H, MTRXD-: "the system can control all four motors using
// only one signal on the cable".
#[test]
fn four_motors_are_independent() {
    let mut m = Machine::four_drives();
    m.motor(1, true);
    m.motor(3, true);
    let motors = |m: &Machine| [0, 1, 2, 3].map(|unit| m.ctl.drive(unit).unwrap().motor_on());
    assert_eq!(motors(&m), [false, true, false, true]);
    m.motor(1, false);
    m.motor(0, true);
    assert_eq!(motors(&m), [true, false, false, true]);
}

// AHRM, chapter 8, table 8-5: "The drive will pull this line low when the
// motor is known to be rotating at full speed", and software waits "one
// half second (500ms), or for the DSKRDY* line to go low". Appendix H: the
// line "indicates the selected disk is installed and rotating at speed".
// The half second itself is the choice of the model.
#[test]
fn ready_comes_after_the_spin_up_time() {
    let image = synthetic_adf(1);
    let mut m = Machine::with_disk(&image);
    let spin_up = (PAL_CLOCK * u64::from(SPIN_UP_MILLISECONDS)).div_ceil(1000);
    assert_eq!(spin_up, 1_773_448);

    m.motor(0, true);
    assert!(!m.low(RDY));
    m.run(spin_up - 1);
    assert!(!m.low(RDY), "one colour clock too early");
    m.run(1);
    assert!(m.low(RDY));
    assert!(m.ctl.drive(0).unwrap().is_ready());

    // A drive that is not selected does not pull the line.
    m.deselect_all();
    assert!(!m.low(RDY));
    m.select(0);
    assert!(m.low(RDY));

    // Motor off: not ready, at once.
    m.motor(0, false);
    assert!(!m.ctl.drive(0).unwrap().is_ready());
    assert!(!m.low(RDY));

    // Motor on again: the time starts again.
    m.motor(0, true);
    m.run(spin_up - 1);
    assert!(!m.low(RDY));
    m.run(1);
    assert!(m.low(RDY));
}

// AHRM, appendix E, pin 1: "If motor on, indicates disk installed and up to
// speed."
#[test]
fn an_empty_drive_never_becomes_ready() {
    let mut m = Machine::new();
    m.motor(0, true);
    m.run(2 * PAL_CLOCK);
    assert!(!m.low(RDY));
    m.insert(0, &synthetic_adf(2));
    assert!(m.low(RDY), "the motor has long been up to speed");
}

// AHRM, chapter 8, table 8-5: DSKDIREC "Zero implies seek towards the
// center spindle. Track zero is at the outside of the disk." DSKTRACK0:
// "All new drives must refuse to step outward in this condition."
#[test]
fn stepping_in_and_out_between_the_stops() {
    let mut m = Machine::new();
    m.select(0);
    let cylinder = |m: &Machine| m.ctl.drive(0).unwrap().cylinder();

    // Outward at cylinder 0: refused.
    m.step(true);
    assert_eq!(cylinder(&m), 0);
    assert!(m.low(TK0));

    // Inward, one cylinder per pulse.
    for expected in 1..=79 {
        m.step(false);
        assert_eq!(cylinder(&m), expected);
        assert!(!m.low(TK0), "TK0 is high away from cylinder 0");
    }

    // The disk has 80 cylinders (AHRM, chapter 1; RKM Devices, appendix C).
    // What the drive does beyond the last one is a choice of the model: it
    // stays.
    for _ in 0..5 {
        m.step(false);
        assert_eq!(cylinder(&m), 79);
    }

    // And all the way back.
    for expected in (0..79).rev() {
        assert!(!m.low(TK0));
        m.step(true);
        assert_eq!(cylinder(&m), expected);
    }
    assert!(m.low(TK0));
    m.step(true);
    assert_eq!(cylinder(&m), 0);
}

// AHRM, appendix H, STEPB-: "Pulsed to step the selected drive's head."
#[test]
fn only_a_selected_drive_steps() {
    let mut m = Machine::four_drives();
    m.deselect_all();
    m.step(false);
    for unit in 0..4 {
        assert_eq!(m.ctl.drive(unit).unwrap().cylinder(), 0);
    }
    m.select(2);
    m.step(false);
    m.step(false);
    let cylinders = [0, 1, 2, 3].map(|unit| m.ctl.drive(unit).unwrap().cylinder());
    assert_eq!(cylinders, [0, 0, 2, 0]);

    // Abacus, section 9.4.2: "It is possible to address several drives
    // simultaneously and to move the heads of both drives at the same
    // time."
    m.deselect_all();
    m.clear_bits(select_bit(1) | select_bit(3));
    m.step(false);
    let cylinders = [0, 1, 2, 3].map(|unit| m.ctl.drive(unit).unwrap().cylinder());
    assert_eq!(cylinders, [0, 1, 2, 1]);
}

// AHRM, chapter 8, figure 8-8 (page 243): the times of a step are measured
// from the rising edge of the pulse, and the direction has to be valid
// around that edge.
#[test]
fn the_head_moves_at_the_end_of_the_pulse() {
    let mut m = Machine::new();
    m.select(0);
    let cylinder = |m: &Machine| m.ctl.drive(0).unwrap().cylinder();

    m.clear_bits(DIRECTION);
    m.clear_bits(STEP);
    assert_eq!(cylinder(&m), 0, "the pulse has only begun");
    m.set_bits(STEP);
    assert_eq!(cylinder(&m), 1);

    // A level is not a pulse.
    m.run(1000);
    assert_eq!(cylinder(&m), 1);
    m.set_bits(STEP);
    assert_eq!(cylinder(&m), 1);

    // A pulse that the drive does not see the end of does not step it.
    m.clear_bits(STEP);
    m.deselect_all();
    m.set_bits(STEP);
    assert_eq!(cylinder(&m), 1);
}

// AHRM, chapter 8, table 8-5, DSKCHANGE*: "The signal goes low whenever a
// disk is removed. It remains low until a disk is inserted AND a step pulse
// is received." Appendix H, CHNG-: "the latch will not reset if there is no
// diskette installed."
#[test]
fn disk_change_latch() {
    let image = synthetic_adf(3);
    let mut m = Machine::new();
    m.select(0);
    assert!(m.low(CHNG), "set at power up");

    // Stepping an empty drive does not clear it.
    m.step(false);
    assert!(m.low(CHNG));

    // Inserting a disk does not clear it.
    m.insert(0, &image);
    assert!(m.low(CHNG));
    m.run(1000);
    assert!(m.low(CHNG));

    // A step pulse to a drive that is not selected does not clear it.
    m.deselect_all();
    m.step(false);
    m.select(0);
    assert!(m.low(CHNG));

    // A step pulse to the selected drive with a disk in it does.
    m.step(true);
    assert!(!m.low(CHNG));
    assert!(!m.ctl.drive(0).unwrap().disk_changed());

    // Removing the disk sets it again, at once.
    assert!(m.ctl.eject_disk(0).is_some());
    assert!(m.low(CHNG));
    m.step(false);
    assert!(m.low(CHNG));

    // Swapping one disk for another in one go counts as a removal.
    m.insert(0, &image);
    m.step(true);
    assert!(!m.low(CHNG));
    m.insert(0, &image);
    assert!(m.low(CHNG));
}

// The manual asks for a pulse that "is received"; that a pulse which the
// drive refuses at cylinder 0 counts as well is a choice of the model.
#[test]
fn a_refused_step_still_clears_the_change_latch() {
    let mut m = Machine::with_disk(&synthetic_adf(4));
    m.select(0);
    assert!(m.low(CHNG));
    m.step(true);
    assert_eq!(m.ctl.drive(0).unwrap().cylinder(), 0);
    assert!(!m.low(CHNG));
}

// AHRM, appendix H, WPRO-: "A selected drive pulls this signal low whenever
// it has a write-protected diskette installed."
#[test]
fn write_protect_line() {
    let mut m = Machine::with_disk(&synthetic_adf(5));
    m.select(0);
    assert!(!m.low(WPRO));
    m.ctl.disk_mut(0).unwrap().set_write_protected(true);
    assert!(m.low(WPRO));
    m.deselect_all();
    assert!(!m.low(WPRO), "not selected");
    m.select(0);
    m.ctl.disk_mut(0).unwrap().set_write_protected(false);
    assert!(!m.low(WPRO));

    let mut protected = Disk::from_adf_bytes(&synthetic_adf(5)).unwrap();
    protected.set_write_protected(true);
    m.ctl.insert_disk(0, protected).unwrap();
    assert!(m.low(WPRO));
    m.ctl.eject_disk(0);
    assert!(!m.low(WPRO));
}

// AHRM, appendix H, SIDEB-: "low for side 1, high for side 0". Abacus,
// section 8.1: "Block = 2*11*Cylinder + 11*Side + Sector", so the track is
// 2 * cylinder + side.
#[test]
fn side_line_picks_the_track() {
    let mut m = Machine::new();
    m.select(0);
    let track = |m: &Machine| m.ctl.drive(0).unwrap().track_number();
    assert_eq!(track(&m), 0);
    m.clear_bits(SIDE);
    assert_eq!(track(&m), 1);
    m.seek(0, 40);
    assert_eq!(track(&m), 81);
    m.set_bits(SIDE);
    assert_eq!(track(&m), 80);
    m.seek(0, 79);
    m.clear_bits(SIDE);
    assert_eq!(track(&m), 159);
}

// AHRM, chapter 8: "The built-in disk controller in the system can handle
// up to four MFM-type devices."
#[test]
fn four_drives_keep_their_own_state() {
    let mut m = Machine::four_drives();
    m.insert(1, &synthetic_adf(6));
    let mut protected = Disk::from_adf_bytes(&synthetic_adf(7)).unwrap();
    protected.set_write_protected(true);
    m.ctl.insert_disk(3, protected).unwrap();

    m.select(0);
    m.seek(0, 10);
    m.select(1);
    m.seek(1, 20);
    m.select(3);
    m.seek(3, 5);
    m.seek(3, 0);
    m.motor(1, true);
    m.run(2_000_000);

    let d = |unit: usize| m.ctl.drive(unit).unwrap();
    assert_eq!(
        [
            d(0).cylinder(),
            d(1).cylinder(),
            d(2).cylinder(),
            d(3).cylinder()
        ],
        [10, 20, 0, 0]
    );
    assert_eq!(
        [
            d(0).has_disk(),
            d(1).has_disk(),
            d(2).has_disk(),
            d(3).has_disk()
        ],
        [false, true, false, true]
    );
    assert!(
        d(1).bit_position() != 0 && d(3).bit_position() == 0,
        "only drive 1 turns"
    );

    // Each drive alone on the status lines. Selecting a drive makes it
    // take over the motor line, so the line is set to what the drive has.
    let mut seen = [0u8; 4];
    for (unit, lines) in seen.iter_mut().enumerate() {
        m.motor(unit, unit == 1);
        *lines = !m.status() & 0x3C;
    }
    // Drive 0: no disk (CHNG), not at cylinder 0. Selecting it with the
    // motor off also shows an identification bit on RDY, which is not
    // looked at here.
    assert_eq!(seen[0] & !RDY, CHNG);
    // Drive 1: disk in, stepped, motor on and ready.
    assert_eq!(seen[1], RDY);
    // Drive 2: untouched.
    assert_eq!(seen[2] & !RDY, TK0 | CHNG);
    // Drive 3: protected disk, stepped, back at cylinder 0.
    assert_eq!(seen[3] & !RDY, TK0 | WPRO);

    // Abacus, section 9.4.1: with several drives addressed, a line is low
    // when one of them pulls it.
    m.deselect_all();
    m.clear_bits(select_bit(1) | select_bit(3));
    assert_eq!(!m.status() & 0x3C & !RDY, TK0 | WPRO);
}

// AHRM, appendix E, pin 22: "Index is a pulse generated once per disk
// revolution". At 300 revolutions per minute a revolution is 200 ms, which
// is 3,546,895 / 5 = 709,379 colour clocks, exactly.
#[test]
fn index_pulse_once_per_revolution() {
    let mut m = Machine::with_disk(&synthetic_adf(8));
    m.motor(0, true);
    m.run(5 * REVOLUTION_CCKS + 10);
    assert_eq!(m.index_at.len(), 5);
    for pair in m.index_at.windows(2) {
        assert_eq!(pair[1] - pair[0], REVOLUTION_CCKS);
    }
    assert_eq!(REVOLUTION_CCKS, 709_379);
    // The first pulse ends the first revolution.
    assert_eq!(m.index_at[0], REVOLUTION_CCKS);
}

// AHRM, appendix H, INDEX-: "A selected drive pulses this signal low once
// for each revolution of its motor."
#[test]
fn index_pulse_needs_selection_and_a_running_motor() {
    let mut m = Machine::with_disk(&synthetic_adf(9));
    m.select(0);
    m.run(2 * REVOLUTION_CCKS);
    assert!(m.index_at.is_empty(), "the motor is off");

    m.motor(0, true);
    m.deselect_all();
    m.run(2 * REVOLUTION_CCKS);
    assert!(m.index_at.is_empty(), "the drive is not selected");

    m.select(0);
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.index_at.len(), 1);
}

// The position of the head follows from the time alone: a nominal track of
// 100,000 bit cells passes in 709,379 colour clocks, so after t colour
// clocks floor(t * 100,000 / 709,379) cells have passed.
#[test]
fn bit_position_is_exact_over_a_long_run() {
    let mut m = Machine::with_disk(&synthetic_adf(10));
    m.motor(0, true);
    let position = |m: &Machine| m.ctl.drive(0).unwrap().bit_position() as u64;
    let expected = |t: u64| (u128::from(t) * 100_000 / 709_379 % 100_000) as u64;

    // Tick by tick through the first cells: 7.09379 colour clocks each.
    let mut t = 0;
    for _ in 0..1000 {
        m.ctl.tick();
        t += 1;
        assert_eq!(position(&m), expected(t), "after {t} colour clocks");
    }

    // In strides of odd sizes, for two minutes of machine time: 600
    // revolutions, 60 million bit cells.
    let mut rng = Rng(11);
    while t < 120 * PAL_CLOCK {
        let stride = rng.below(5_000_000) + 1;
        m.ctl.advance(stride);
        t += stride;
        assert_eq!(position(&m), expected(t), "after {t} colour clocks");
    }

    // After a whole number of revolutions the head is where it was: not
    // only the cell, the fraction of a cell too, so the whole drive is in
    // the state it was in.
    let before = m.ctl.drive(0).unwrap().clone();
    m.ctl.advance(123 * REVOLUTION_CCKS);
    assert_eq!(m.ctl.drive(0).unwrap(), &before);
    assert!(m.ctl.take_index_pulse());
}

// The same arithmetic on an NTSC machine: 3,579,545 / 5 = 715,909 colour
// clocks per revolution (AHRM, chapter 2).
#[test]
fn revolution_on_an_ntsc_clock() {
    let ctl = DiskController::with_clock(
        NTSC_CCKS_PER_SECOND,
        [
            DriveKind::Standard35,
            DriveKind::NotConnected,
            DriveKind::NotConnected,
            DriveKind::NotConnected,
        ],
    )
    .unwrap();
    let mut m = Machine::with(ctl);
    m.insert(0, &synthetic_adf(12));
    m.motor(0, true);
    m.run(2 * 715_909 + 1);
    assert_eq!(m.index_at, [715_909, 2 * 715_909]);
}

#[test]
fn clocks_outside_the_supported_range_are_refused() {
    let drives = [DriveKind::Standard35; 4];
    assert!(DiskController::with_clock(0, drives).is_none());
    assert!(DiskController::with_clock(999_999, drives).is_none());
    assert!(DiskController::with_clock(1_000_000, drives).is_some());
    assert!(DiskController::with_clock(u32::MAX, drives).is_none());
}

// A track of any length takes one revolution, and a head that comes over a
// track of another length keeps its place on the circumference.
#[test]
fn position_is_carried_in_proportion_between_tracks() {
    // Tracks 0 and 1 (cylinder 0) have 100,000 cells, tracks 2 and 3
    // (cylinder 1) have 50,000, and so on in turn.
    let disk = disk_with_lengths(&[100_000, 100_000, 50_000, 50_000, 120_001, 120_001]);
    let mut m = Machine::new();
    m.ctl.insert_disk(0, disk).unwrap();
    m.motor(0, true);
    let drive = |m: &Machine| m.ctl.drive(0).unwrap().clone();

    // A quarter of a revolution and a bit.
    m.run(REVOLUTION_CCKS / 4 + 12_345);
    let at = drive(&m).bit_position();
    assert_eq!(drive(&m).track_bits(), 100_000);

    // Same length: nothing moves.
    m.side(1);
    assert_eq!(drive(&m).bit_position(), at);
    m.side(0);

    // Half the length: half the cell number.
    m.step(false);
    assert_eq!(drive(&m).track_bits(), 50_000);
    assert_eq!(drive(&m).bit_position(), at / 2);

    // The revolution still takes 709,379 colour clocks: the index pulses
    // keep their rhythm through the change of track.
    m.run(REVOLUTION_CCKS);
    m.step(false);
    assert_eq!(drive(&m).track_bits(), 120_001);
    m.run(2 * REVOLUTION_CCKS);
    assert_eq!(m.index_at.len(), 3);
    assert_eq!(m.index_at[0], REVOLUTION_CCKS);
    for pair in m.index_at.windows(2) {
        assert_eq!(pair[1] - pair[0], REVOLUTION_CCKS);
    }

    // Taking the disk out does not stop the motor or move the index mark.
    m.ctl.eject_disk(0);
    assert_eq!(drive(&m).track_bits(), 100_000);
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.index_at.len(), 4);
    assert_eq!(m.index_at[3] - m.index_at[2], REVOLUTION_CCKS);
}

// AHRM, appendix H, "Device I.D.": the nine steps, then "Convert the 32
// values of RDY- into a two 16-bit word. The most significant bit is the
// first value". Appendix E: "The serial input data is active low and must
// therefore be inverted", "$0000 0000 - no drive present. $FFFF FFFF -
// Amiga standard 3.25 diskette."
fn read_identification(m: &mut Machine, unit: usize) -> u32 {
    let select = select_bit(unit);
    m.deselect_all();
    m.clear_bits(MOTOR); // 1. Drive MTRXD- low
    m.clear_bits(select); // 2. Drive SELxB- low
    m.set_bits(select); // 3. Drive SELxB- high
    m.set_bits(MOTOR); // 4. Drive MTRXD- high
    m.clear_bits(select); // 5. Drive SELxB- low
    m.set_bits(select); // 6. Drive SELxB- high
    let mut id = 0;
    for _ in 0..32 {
        m.clear_bits(select); // 7. Drive SELxB- low
        id = id << 1 | u32::from(m.low(RDY)); // 8. Read and save state of RDY
        m.set_bits(select); // 9. Drive SELxB- high
    }
    id
}

#[test]
fn identification_tells_a_drive_from_no_drive() {
    let mut m = Machine::new();
    assert_eq!(read_identification(&mut m, 0), 0xFFFF_FFFF);
    assert_eq!(read_identification(&mut m, 1), 0x0000_0000);
    assert_eq!(read_identification(&mut m, 2), 0x0000_0000);
    assert_eq!(read_identification(&mut m, 3), 0x0000_0000);

    m.ctl.connect_drive(2, DriveKind::Standard35);
    assert_eq!(read_identification(&mut m, 2), 0xFFFF_FFFF);
    assert_eq!(
        read_identification(&mut m, 2),
        0xFFFF_FFFF,
        "it can be read again"
    );
    m.ctl.connect_drive(2, DriveKind::NotConnected);
    assert_eq!(read_identification(&mut m, 2), 0x0000_0000);
    assert_eq!(DriveKind::Standard35.identification(), 0xFFFF_FFFF);
    assert_eq!(DriveKind::NotConnected.identification(), 0);

    // The procedure leaves the motor off.
    assert!(!m.ctl.drive(0).unwrap().motor_on());
}

// A place without a drive pulls no line and does nothing.
#[test]
fn a_missing_drive_is_inert() {
    let mut m = Machine::new();
    m.motor(1, true);
    m.step(false);
    assert_eq!(m.status(), 0xFF);
    let drive = m.ctl.drive(1).unwrap();
    assert!(!drive.is_connected());
    assert!(!drive.motor_on());
    assert_eq!(drive.cylinder(), 0);
    m.run(REVOLUTION_CCKS + 1);
    assert!(m.index_at.is_empty());
    assert!(m.ctl.drive(4).is_none());
    assert!(m.ctl.insert_disk(4, Disk::unformatted()).is_err());
    assert!(m.ctl.eject_disk(4).is_none());
}

// AHRM, chapter 8, table 8-5: "All drive motors turn off after system
// reset." Appendix H, DRESB-: drives respond "by shutting off their motor
// flip-flops".
#[test]
fn reset_stops_the_motors_and_leaves_the_mechanism() {
    let mut m = Machine::four_drives();
    m.insert(0, &synthetic_adf(13));
    m.select(0);
    m.seek(0, 33);
    m.motor(0, true);
    m.motor(2, true);
    m.run(100_000);
    let position = m.ctl.drive(0).unwrap().bit_position();
    assert!(position > 0);

    m.ctl.reset();
    for unit in 0..4 {
        let drive = m.ctl.drive(unit).unwrap();
        assert!(!drive.motor_on());
        assert!(!drive.is_selected());
    }
    let drive = m.ctl.drive(0).unwrap();
    assert_eq!(drive.cylinder(), 33);
    assert!(drive.has_disk());
    assert!(!drive.disk_changed(), "the seek had cleared the latch");
    assert_eq!(
        drive.bit_position(),
        position,
        "the disk stands where it stopped"
    );
    assert_eq!(m.status(), 0xFF);
    assert_eq!(m.ctl.control_lines().0, 0xFF);

    // Time changes nothing now.
    let stopped = m.ctl.clone();
    m.ctl.advance(10 * REVOLUTION_CCKS);
    for _ in 0..1000 {
        m.ctl.tick();
    }
    assert_eq!(m.ctl, stopped);
}

#[test]
fn a_disk_has_160_tracks_of_bounded_length() {
    let track = || MfmTrack::from_bytes(vec![0; 12_500]);
    assert_eq!(
        Disk::from_tracks((0..159).map(|_| track()).collect()).unwrap_err(),
        DiskError::TrackCount { tracks: 159 }
    );
    let mut tracks: Vec<MfmTrack> = (0..160).map(|_| track()).collect();
    tracks[7] = MfmTrack::new(vec![0; MAX_TRACK_BITS / 8 + 1], MAX_TRACK_BITS + 1).unwrap();
    assert_eq!(
        Disk::from_tracks(tracks).unwrap_err(),
        DiskError::TrackTooLong {
            track: 7,
            bits: MAX_TRACK_BITS + 1
        }
    );
    assert!(Disk::from_adf_bytes(&[0; 100]).is_none());

    // The longest track and an empty one both turn without trouble.
    let mut tracks: Vec<MfmTrack> = (0..160).map(|_| track()).collect();
    tracks[0] = MfmTrack::from_bytes(vec![0xAA; MAX_TRACK_BITS / 8]);
    tracks[2] = MfmTrack::default();
    let mut m = Machine::new();
    m.ctl
        .insert_disk(0, Disk::from_tracks(tracks).unwrap())
        .unwrap();
    m.motor(0, true);
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.index_at, [REVOLUTION_CCKS]);
    m.step(false);
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.index_at, [REVOLUTION_CCKS, 2 * REVOLUTION_CCKS]);
}
