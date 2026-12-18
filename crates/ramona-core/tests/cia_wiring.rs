//! The constants for the Amiga's wiring of its two 8520s, checked against
//! what the "Amiga Hardware Reference Manual", 3rd edition, says in other
//! places than the tables they were taken from.

use ramona_core::cia::wiring::{self, cia_a, cia_b};
use ramona_core::cia::{icr, reg};

#[test]
fn port_bits_of_cia_a_follow_the_address_map() {
    // "CIAA Address Map", register pra, bits 7 to 0:
    // /FIR1 /FIR0 /RDY /TK0 /WPRO /CHNG /LED OVL.
    let bits = [
        cia_a::PA_FIR1,
        cia_a::PA_FIR0,
        cia_a::PA_RDY,
        cia_a::PA_TK0,
        cia_a::PA_WPRO,
        cia_a::PA_CHNG,
        cia_a::PA_LED,
        cia_a::PA_OVL,
    ];
    assert_eq!(bits, [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01]);
}

#[test]
fn port_bits_of_cia_b_follow_the_address_map() {
    // "CIAB Address Map", register pra, bits 7 to 0:
    // /DTR /RTS /CD /CTS /DSR SEL POUT BUSY.
    let port_a = [
        cia_b::PA_DTR,
        cia_b::PA_RTS,
        cia_b::PA_CD,
        cia_b::PA_CTS,
        cia_b::PA_DSR,
        cia_b::PA_SEL,
        cia_b::PA_POUT,
        cia_b::PA_BUSY,
    ];
    assert_eq!(port_a, [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01]);
    // Register prb: /MTR /SEL3 /SEL2 /SEL1 /SEL0 /SIDE DIR /STEP.
    let port_b = [
        cia_b::PB_MTR,
        cia_b::PB_SEL3,
        cia_b::PB_SEL2,
        cia_b::PB_SEL1,
        cia_b::PB_SEL0,
        cia_b::PB_SIDE,
        cia_b::PB_DIR,
        cia_b::PB_STEP,
    ];
    assert_eq!(port_b, [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x01]);
}

#[test]
fn the_text_of_other_chapters_agrees_with_the_bits() {
    // Chapter 5, on the audio filter: "CIA A $BFE001 - Bit 1".
    assert_eq!(cia_a::PA_LED, 1 << 1);
    // Chapter 8, "Reading Digital Joystick Controllers": "The fire buttons
    // for ports 0 and 1 are connected to bits 6 and 7 of CIAAPRA".
    assert_eq!(cia_a::PA_FIR0, 1 << 6);
    assert_eq!(cia_a::PA_FIR1, 1 << 7);
    // Chapter 8, Table 8-5: PA5 DSKRDY*, PA4 DSKTRACK0*, PA3 DSKPROT*, PA2
    // DSKCHANGE*; PB7 DSKMOTOR*, PB6-PB3 DSKSEL3*-DSKSEL0*, PB2 DSKSIDE, PB1
    // DSKDIREC, PB0 DSKSTEP*.
    assert_eq!(cia_a::PA_RDY, 1 << 5);
    assert_eq!(cia_a::PA_TK0, 1 << 4);
    assert_eq!(cia_a::PA_WPRO, 1 << 3);
    assert_eq!(cia_a::PA_CHNG, 1 << 2);
    assert_eq!(cia_b::PB_MTR, 1 << 7);
    assert_eq!(cia_b::PB_SEL0, 1 << 3);
    assert_eq!(cia_b::PB_SIDE, 1 << 2);
    assert_eq!(cia_b::PB_DIR, 1 << 1);
    assert_eq!(cia_b::PB_STEP, 1 << 0);
    // "set to 0x03": the two outputs of CIA-A port A are LED and OVL.
    assert_eq!(cia_a::DDRA_SYSTEM, cia_a::PA_LED | cia_a::PA_OVL);
    assert_eq!(cia_b::DDRB_SYSTEM, 0xFF);
}

#[test]
fn addresses_named_in_the_manual_select_the_registers_it_names() {
    assert_eq!(cia_a::ADDRESS, 0xBFE001);
    assert_eq!(cia_b::ADDRESS, 0xBFD000);
    // "CIAA Address Map" and "CIAB Address Map", first and last rows.
    assert_eq!(wiring::register_select(0xBFE001), reg::PRA);
    assert_eq!(wiring::register_select(0xBFEF01), reg::CRB);
    assert_eq!(wiring::register_select(0xBFD000), reg::PRA);
    assert_eq!(wiring::register_select(0xBFDF00), reg::CRB);
    // Chapter 8: "CIAADDRA ($BFE201)", "CIABPRB ($BFD100)".
    assert_eq!(wiring::register_select(0xBFE201), reg::DDRA);
    assert_eq!(wiring::register_select(0xBFD100), reg::PRB);
    // "CIAA serial data register (connected to keyboard)" at BFEC01.
    assert_eq!(wiring::register_select(0xBFEC01), reg::SDR);
    // Chapter 8, Table 8-5: "Disk index pulse ($BFDD00, bit 4)": the FLAG
    // bit of the interrupt control register of CIA-B.
    assert_eq!(wiring::register_select(0xBFDD00), reg::ICR);
    assert_eq!(icr::FLG, 1 << 4);
    // Every register of both chips, by the pattern $BFEr01 and $BFDr00.
    for register in 0..16u32 {
        assert_eq!(
            u32::from(wiring::register_select(cia_a::ADDRESS + (register << 8))),
            register
        );
        assert_eq!(
            u32::from(wiring::register_select(cia_b::ADDRESS + (register << 8))),
            register
        );
    }
}

#[test]
fn only_address_bits_11_to_8_select_the_register() {
    // "All other bits are don't cares."
    for address in (0..=0x00FF_FFFFu32).step_by(0x1357) {
        assert_eq!(
            u32::from(wiring::register_select(address)),
            (address >> 8) & 0xF
        );
    }
}

#[test]
fn the_chips_sit_where_the_select_lines_put_them() {
    // "The system hardware selects the CIAs when the upper three address
    // bits are 101. Furthermore, CIAA is selected when A12 is low, A13
    // high; CIAB is selected when A12 is high, A13 low." And: "CIAA
    // communicates on data bits 7-0, CIAB communicates on data bits 15-8",
    // which are the odd and the even addresses.
    for (address, a13, a12, odd) in [
        (cia_a::ADDRESS, true, false, true),
        (cia_b::ADDRESS, false, true, false),
    ] {
        assert_eq!(address >> 21, 0b101);
        assert_eq!(address & (1 << 13) != 0, a13);
        assert_eq!(address & (1 << 12) != 0, a12);
        assert_eq!(address & 1 != 0, odd);
    }
}

#[test]
fn interrupt_lines_follow_the_manual() {
    // "CIAA can generate interrupt INT2", "CIAB can generate INT6";
    // chapter 7: bit 3 PORTS is level 2, bit 13 EXTER is level 6.
    assert_eq!((cia_a::INTERRUPT_LEVEL, cia_a::INTREQ_BIT), (2, 3));
    assert_eq!((cia_b::INTERRUPT_LEVEL, cia_b::INTREQ_BIT), (6, 13));
}

#[test]
fn the_e_clock_matches_the_figures_of_the_manuals_example() {
    // "The two 16 bit timers on the 8520 chips each count down at 1/10 the
    // CPU clock, or 0.715909 MHz. That works out to 1.3968255 microseconds
    // per count. Under PAL the countdown is slightly slower, 0.709379 MHz."
    let microseconds = 1_000_000.0 / f64::from(wiring::E_CLOCK_HZ_NTSC);
    assert!((microseconds - 1.396_825_5).abs() < 0.000_000_1);
    assert_eq!(wiring::E_CLOCK_HZ_PAL, 709_379);
    // "To wait 1/100 second would require waiting 10,000 microseconds. The
    // timer register would be set to (10,000 / 1.3968255 = 7159)." And for
    // 3 milliseconds: 2148.
    assert_eq!((10_000.0 / microseconds).round(), 7159.0);
    assert_eq!((3_000.0 / microseconds).round(), 2148.0);
    // "The base Amiga crystal frequencies are: NTSC 28.63636 MHz, PAL
    // 28.37516 MHz": the E clock figures are one fortieth of these.
    assert_eq!(28_636_360 / 40, wiring::E_CLOCK_HZ_NTSC);
    assert_eq!(28_375_160 / 40, wiring::E_CLOCK_HZ_PAL);
}
