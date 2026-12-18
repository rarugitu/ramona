//! Interrupt controller tests, derived from the Amiga Hardware Reference
//! Manual, 3rd edition, chapter 7 "Interrupts" and the INTENA/INTREQ entries
//! of appendix A.

use ramona_core::paula::{INTF_INTEN, INTF_SETCLR, IrqSource, Paula, reg};

/// The table of appendix A under INTENA: bit number, name, level.
const TABLE: [(IrqSource, u8, u8); 14] = [
    (IrqSource::Exter, 13, 6),
    (IrqSource::DskSyn, 12, 5),
    (IrqSource::Rbf, 11, 5),
    (IrqSource::Aud3, 10, 4),
    (IrqSource::Aud2, 9, 4),
    (IrqSource::Aud1, 8, 4),
    (IrqSource::Aud0, 7, 4),
    (IrqSource::Blit, 6, 3),
    (IrqSource::VertB, 5, 3),
    (IrqSource::Coper, 4, 3),
    (IrqSource::Ports, 3, 2),
    (IrqSource::Soft, 2, 1),
    (IrqSource::DskBlk, 1, 1),
    (IrqSource::Tbe, 0, 1),
];

fn intena(paula: &Paula) -> u16 {
    paula.read_register(reg::INTENAR).unwrap()
}

fn intreq(paula: &Paula) -> u16 {
    paula.read_register(reg::INTREQR).unwrap()
}

#[test]
fn register_offsets_match_appendix_b() {
    assert_eq!(reg::INTENAR, 0x01C);
    assert_eq!(reg::INTREQR, 0x01E);
    assert_eq!(reg::INTENA, 0x09A);
    assert_eq!(reg::INTREQ, 0x09C);
}

#[test]
fn source_bits_and_levels_match_the_table() {
    for (source, bit, level) in TABLE {
        assert_eq!(source.bit(), bit, "{source:?}");
        assert_eq!(source.mask(), 1 << bit, "{source:?}");
        assert_eq!(source.level(), level, "{source:?}");
    }
    assert_eq!(IrqSource::ALL.len(), 14);
    for channel in 0..4 {
        assert_eq!(IrqSource::audio(channel).bit() as usize, 7 + channel);
    }
}

#[test]
fn reset_state_is_all_clear() {
    let paula = Paula::new();
    assert_eq!(intena(&paula), 0);
    assert_eq!(intreq(&paula), 0);
    assert_eq!(paula.ipl(), 0);
}

#[test]
fn intena_set_and_clear_convention() {
    let mut paula = Paula::new();
    // "place a 1 in the position you want to set and a 1 into position 15".
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x0021);
    assert_eq!(intena(&paula), 0x0021);
    // Positions with 0 are not affected.
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x4400);
    assert_eq!(intena(&paula), 0x4421);
    // Bit 15 clear: the selected bits are cleared, the others stay.
    paula.write_register(reg::INTENA, 0x0401);
    assert_eq!(intena(&paula), 0x4020);
    // A write selecting nothing changes nothing, whatever bit 15 is.
    paula.write_register(reg::INTENA, 0x0000);
    paula.write_register(reg::INTENA, INTF_SETCLR);
    assert_eq!(intena(&paula), 0x4020);
    // All fifteen bits exist; bit 15 itself is never read back.
    paula.write_register(reg::INTENA, 0xFFFF);
    assert_eq!(intena(&paula), 0x7FFF);
    paula.write_register(reg::INTENA, 0x7FFF);
    assert_eq!(intena(&paula), 0x0000);
}

#[test]
fn intreq_set_and_clear_convention() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTREQ, INTF_SETCLR | 0x0004);
    assert_eq!(intreq(&paula), 0x0004);
    paula.write_register(reg::INTREQ, INTF_SETCLR | 0x2800);
    assert_eq!(intreq(&paula), 0x2804);
    paula.write_register(reg::INTREQ, 0x0804);
    assert_eq!(intreq(&paula), 0x2000);
    // Bit 14 is "enable only, no request": it does not exist in INTREQ.
    paula.write_register(reg::INTREQ, 0xFFFF);
    assert_eq!(intreq(&paula), 0x3FFF);
    paula.write_register(reg::INTREQ, 0x7FFF);
    assert_eq!(intreq(&paula), 0x0000);
}

#[test]
fn request_bits_are_not_cleared_by_being_read_or_serviced() {
    let mut paula = Paula::new();
    paula.request_interrupt(IrqSource::VertB);
    assert_eq!(intreq(&paula), 0x0020);
    assert_eq!(intreq(&paula), 0x0020);
    paula.advance(1000);
    assert_eq!(intreq(&paula), 0x0020);
    paula.write_register(reg::INTREQ, 0x0020);
    assert_eq!(intreq(&paula), 0);
}

#[test]
fn every_source_gives_its_level_when_enabled() {
    for (source, _, level) in TABLE {
        let mut paula = Paula::new();
        paula.write_register(reg::INTENA, INTF_SETCLR | INTF_INTEN | source.mask());
        assert_eq!(paula.ipl(), 0, "{source:?} not requested yet");
        paula.request_interrupt(source);
        assert_eq!(intreq(&paula), source.mask(), "{source:?}");
        assert_eq!(paula.ipl(), level, "{source:?}");
        // The processor can force the same interrupt by writing INTREQ.
        let mut forced = Paula::new();
        forced.write_register(reg::INTENA, INTF_SETCLR | INTF_INTEN | source.mask());
        forced.write_register(reg::INTREQ, INTF_SETCLR | source.mask());
        assert_eq!(forced.ipl(), level, "{source:?} forced");
        // Clearing the request removes the level.
        paula.write_register(reg::INTREQ, source.mask());
        assert_eq!(paula.ipl(), 0, "{source:?} cleared");
    }
}

#[test]
fn a_source_that_is_not_enabled_requests_no_level() {
    for (source, _, _) in TABLE {
        let mut paula = Paula::new();
        // Master enable and every enable except this source's.
        paula.write_register(reg::INTENA, INTF_SETCLR | 0x7FFF);
        paula.write_register(reg::INTENA, source.mask());
        paula.request_interrupt(source);
        assert_eq!(
            intreq(&paula),
            source.mask(),
            "the request is still visible"
        );
        assert_eq!(paula.ipl(), 0, "{source:?}");
    }
}

#[test]
fn master_enable_masks_everything() {
    let mut paula = Paula::new();
    // All fourteen enables, but not INTEN.
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x3FFF);
    for (source, _, _) in TABLE {
        paula.request_interrupt(source);
    }
    assert_eq!(intreq(&paula), 0x3FFF);
    assert_eq!(paula.ipl(), 0);
    // "This is the master interrupt enable bit."
    paula.write_register(reg::INTENA, INTF_SETCLR | INTF_INTEN);
    assert_eq!(paula.ipl(), 6);
    paula.write_register(reg::INTENA, INTF_INTEN);
    assert_eq!(paula.ipl(), 0);
    // "It creates no interrupt request."
    assert_eq!(intreq(&paula) & INTF_INTEN, 0);
}

#[test]
fn highest_level_wins_among_simultaneous_requests() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x7FFF);
    for (source, _, _) in TABLE {
        paula.request_interrupt(source);
    }
    // Clear the sources from the highest level down and watch the level
    // drop: 6, 5, 4, 3, 2, 1, 0.
    let mut expected: Vec<u8> = Vec::new();
    let mut seen: Vec<u8> = Vec::new();
    for (index, (source, _, _)) in TABLE.iter().enumerate() {
        seen.push(paula.ipl());
        expected.push(TABLE[index].2);
        paula.write_register(reg::INTREQ, source.mask());
    }
    assert_eq!(seen, expected);
    assert_eq!(paula.ipl(), 0);
}

#[test]
fn a_lower_request_does_not_hide_a_higher_one_and_the_reverse() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x7FFF);
    paula.request_interrupt(IrqSource::Tbe);
    assert_eq!(paula.ipl(), 1);
    paula.request_interrupt(IrqSource::VertB);
    assert_eq!(paula.ipl(), 3);
    paula.request_interrupt(IrqSource::Ports);
    assert_eq!(paula.ipl(), 3);
    paula.request_interrupt(IrqSource::Rbf);
    assert_eq!(paula.ipl(), 5);
    // Disabling the level 5 source uncovers level 3 again.
    paula.write_register(reg::INTENA, IrqSource::Rbf.mask());
    assert_eq!(paula.ipl(), 3);
}

#[test]
fn ports_and_exter_follow_their_lines() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x7FFF);

    // "Bit 3, PORTS, becomes a 1 when the system line called INT2* becomes a
    // logic 0. Bit 3 causes a level 2 interrupt."
    paula.set_ports_line(true);
    assert_eq!(intreq(&paula), 0x0008);
    assert_eq!(paula.ipl(), 2);

    // "Bit 13, EXTER, becomes a 1 when the system line called INT6* becomes
    // a logic 0. Bit 13 generates a level 6 interrupt."
    paula.set_exter_line(true);
    assert_eq!(intreq(&paula), 0x2008);
    assert_eq!(paula.ipl(), 6);

    // Releasing a line does not acknowledge the request: like every request
    // bit it "must be reset when desired by writing to this address".
    paula.set_exter_line(false);
    paula.set_ports_line(false);
    assert_eq!(intreq(&paula), 0x2008);
    paula.write_register(reg::INTREQ, 0x2008);
    assert_eq!(intreq(&paula), 0);
    assert_eq!(paula.ipl(), 0);
}

/// Model choice, marked UNDOCUMENTED in the code: the two lines are levels,
/// so a request cleared while its line is still asserted is set again.
#[test]
fn model_choice_lines_are_level_sensitive() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x7FFF);
    paula.set_ports_line(true);
    paula.write_register(reg::INTREQ, 0x0008);
    assert_eq!(intreq(&paula), 0x0008);
    assert_eq!(paula.ipl(), 2);
    // Once the CIA has released the line, the clear sticks.
    paula.set_ports_line(false);
    paula.write_register(reg::INTREQ, 0x0008);
    assert_eq!(intreq(&paula), 0);

    paula.set_exter_line(true);
    paula.write_register(reg::INTREQ, 0x2000);
    assert_eq!(intreq(&paula), 0x2000);
    paula.set_exter_line(false);
    paula.write_register(reg::INTREQ, 0x2000);
    assert_eq!(intreq(&paula), 0);
}

#[test]
fn reset_clears_registers_but_not_an_asserted_line() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTENA, INTF_SETCLR | 0x7FFF);
    paula.request_interrupt(IrqSource::Blit);
    paula.set_exter_line(true);
    paula.reset();
    assert_eq!(intena(&paula), 0);
    // The line is an input; it is still low, so its request bit is set.
    assert_eq!(intreq(&paula), 0x2000);
    assert_eq!(paula.ipl(), 0);
    assert!(paula.interrupts().exter_line());
    assert!(!paula.interrupts().ports_line());
}
