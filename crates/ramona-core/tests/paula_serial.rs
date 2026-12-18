//! Serial port tests, derived from the Amiga Hardware Reference Manual, 3rd
//! edition, chapter 8 "Serial Interface" and the SERDAT, SERDATR and SERPER
//! entries of appendix A.
//!
//! Line levels are logic levels: 1 (`true`) is the idle state, a start bit
//! is 0.

use ramona_core::paula::{
    INTF_INTEN, INTF_SETCLR, IrqSource, Paula, SERDATR_OVRUN, SERDATR_RBF, SERDATR_RXD,
    SERDATR_TBE, SERDATR_TSRE, SERPER_LONG, reg,
};

fn serdatr(paula: &Paula) -> u16 {
    paula.read_register(reg::SERDATR).unwrap()
}

fn pending(paula: &Paula, source: IrqSource) -> bool {
    paula.read_register(reg::INTREQR).unwrap() & source.mask() != 0
}

fn acknowledge(paula: &mut Paula, source: IrqSource) {
    paula.write_register(reg::INTREQ, source.mask());
}

/// Clocks Paula `ticks` times and returns the TXD level after each tick.
fn txd_trace(paula: &mut Paula, ticks: usize) -> Vec<bool> {
    (0..ticks)
        .map(|_| {
            paula.tick();
            paula.serial_txd()
        })
        .collect()
}

/// The line levels of one character as the manual describes a frame: one
/// start bit (0), `data_bits` data bits least significant first, then
/// `stop_bits` stop bits (1); each level repeated for `bit_ticks` ticks.
fn frame(data: u16, data_bits: u32, stop_bits: u32, bit_ticks: usize) -> Vec<bool> {
    let mut bits = vec![false];
    bits.extend((0..data_bits).map(|bit| data >> bit & 1 != 0));
    bits.extend((0..stop_bits).map(|_| true));
    bits.iter()
        .flat_map(|level| std::iter::repeat_n(*level, bit_ticks))
        .collect()
}

/// Puts `levels` on RXD, one per tick.
fn drive_rxd(paula: &mut Paula, levels: &[bool]) {
    for level in levels {
        paula.set_serial_rxd(*level);
        paula.tick();
    }
}

#[test]
fn register_offsets_match_appendix_b() {
    assert_eq!(reg::SERDATR, 0x018);
    assert_eq!(reg::SERDAT, 0x030);
    assert_eq!(reg::SERPER, 0x032);
}

#[test]
fn idle_state_after_reset() {
    let mut paula = Paula::new();
    // Transmit buffer and shift register empty, RXD and TXD idle.
    assert_eq!(serdatr(&paula), SERDATR_TBE | SERDATR_TSRE | SERDATR_RXD);
    assert!(paula.serial_txd());
    assert!(txd_trace(&mut paula, 1000).iter().all(|level| *level));
    assert!(!pending(&paula, IrqSource::Tbe));
    assert!(!pending(&paula, IrqSource::Rbf));
    assert_eq!(paula.serial_take_transmitted(), None);
}

/// "To form a typical data sequence, such as one start bit, eight data
/// bits, and one stop bit", SERDAT holds the data with a 1 above it. "One
/// start bit is automatically generated before the first data bit (bit 0)
/// is sent." Data is "moved out of the shift register, one bit during each
/// time interval, starting with the least significant bit". With SERPER = N
/// a bit lasts N + 1 colour clocks.
#[test]
fn transmit_one_character_tick_by_tick() {
    const BIT: usize = 10;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);

    // 'A' = $41 with one stop bit.
    paula.write_register(reg::SERDAT, 0x0141);
    // The buffer is full and the transmitter is no longer idle.
    assert_eq!(serdatr(&paula) & (SERDATR_TBE | SERDATR_TSRE), 0);
    assert!(!pending(&paula, IrqSource::Tbe));
    assert!(
        paula.serial_txd(),
        "nothing on the line before the first tick"
    );

    // The first tick moves the word to the shift register: "When the
    // transfer to the serial shift register has been completed, SERDAT can
    // accept new data; the TBE interrupt signals this fact."
    let mut trace = Vec::new();
    for tick in 1..=130usize {
        paula.tick();
        trace.push(paula.serial_txd());
        assert!(pending(&paula, IrqSource::Tbe), "tick {tick}");
        assert_ne!(serdatr(&paula) & SERDATR_TBE, 0, "tick {tick}");
        // "When this bit is a 1, the output shift register has completed
        // its task, all data has been transmitted": ten bit times.
        let idle = tick > 10 * BIT;
        assert_eq!(serdatr(&paula) & SERDATR_TSRE != 0, idle, "tick {tick}");
        // The whole-word hook reports the word once, when it is complete.
        let done = paula.serial_take_transmitted();
        assert_eq!(
            done,
            (tick == 10 * BIT + 1).then_some(0x0141),
            "tick {tick}"
        );
    }

    // Start bit, $41 least significant bit first, stop bit, then idle.
    let mut expected = frame(0x41, 8, 1, BIT);
    assert_eq!(expected.len(), 100);
    expected.extend([true; 30]);
    assert_eq!(trace, expected);
}

/// "Thus SERPER=(3,579,545/baud)-1 ... the proper SERPER value for 9600
/// baud on an NTSC machine is (3,579,545/9600)-1=371": a bit lasts 372
/// colour clocks.
#[test]
fn bit_length_is_serper_plus_one() {
    for serper in [0u16, 1, 371, 0x7FFF] {
        let bit = usize::from(serper) + 1;
        let mut paula = Paula::new();
        paula.write_register(reg::SERPER, serper);
        // A single 1 bit: a start bit, then that bit.
        paula.write_register(reg::SERDAT, 0x0001);
        let trace = txd_trace(&mut paula, 2 * bit + 5);
        let mut expected = vec![false; bit];
        expected.extend(vec![true; bit + 5]);
        assert_eq!(trace, expected, "SERPER = {serper}");
        assert_ne!(serdatr(&paula) & SERDATR_TSRE, 0);
    }
}

/// "The length of the data word is set by the position of the stop bit."
/// "Any number or combination of data and stop bits may be specified this
/// way": the word is shifted "until all 1 bits have been shifted out".
#[test]
fn word_length_follows_the_stop_bits() {
    const BIT: usize = 4;
    let cases: [(u16, Vec<bool>); 4] = [
        // Seven data bits, two stop bits.
        (0x0180 | 0x55, frame(0x55, 7, 2, BIT)),
        // Nine data bits, one stop bit.
        (0x0200 | 0x1A5, frame(0x1A5, 9, 1, BIT)),
        // Eight data bits of zero: only the stop bit is a 1.
        (0x0100, frame(0x00, 8, 1, BIT)),
        // All sixteen bits.
        (0xFFFE, frame(0x7FFE, 15, 1, BIT)),
    ];
    for (word, mut expected) in cases {
        let mut paula = Paula::new();
        paula.write_register(reg::SERPER, BIT as u16 - 1);
        paula.write_register(reg::SERDAT, word);
        let frame_ticks = expected.len();
        expected.extend([true; 20]);
        assert_eq!(
            txd_trace(&mut paula, frame_ticks + 20),
            expected,
            "{word:#06X}"
        );
        assert_eq!(paula.serial_take_transmitted(), Some(word));
    }
}

/// "Data from this buffer is moved into a serial shift register for output
/// transmission whenever it is empty." A word written while another is on
/// the line waits in the buffer, follows the stop bit without a gap, and
/// TSRE "will become a 1 after both the word currently in the shift
/// register and the word placed into SERDAT have been transmitted."
#[test]
fn second_word_follows_the_first_without_a_gap() {
    const BIT: usize = 8;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    paula.write_register(reg::SERDAT, 0x0100 | 0xC3);

    let mut trace = Vec::new();
    let mut tbe_ticks = Vec::new();
    for tick in 1..=(20 * BIT + 10) {
        paula.tick();
        trace.push(paula.serial_txd());
        if pending(&paula, IrqSource::Tbe) {
            tbe_ticks.push(tick);
            acknowledge(&mut paula, IrqSource::Tbe);
            if tbe_ticks.len() == 1 {
                // The handler of the first TBE interrupt writes the second
                // word while the first is on the line.
                paula.write_register(reg::SERDAT, 0x0100 | 0x5A);
                assert_eq!(serdatr(&paula) & SERDATR_TBE, 0);
            }
        }
        let idle = tick > 20 * BIT;
        assert_eq!(serdatr(&paula) & SERDATR_TSRE != 0, idle, "tick {tick}");
    }
    let mut expected = frame(0xC3, 8, 1, BIT);
    expected.extend(frame(0x5A, 8, 1, BIT));
    expected.extend([true; 10]);
    assert_eq!(trace, expected);
    // TBE when each word moves to the shift register: at the first tick and
    // at the tick that ends the first word's stop bit.
    assert_eq!(tbe_ticks, [1, 10 * BIT + 1]);
}

/// "If this register is written with all zeros, no data transmission is
/// initiated."
#[test]
fn all_zero_word_starts_no_transmission() {
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, 3);
    paula.write_register(reg::SERDAT, 0x0000);
    assert!(txd_trace(&mut paula, 200).iter().all(|level| *level));
    assert_eq!(paula.serial_take_transmitted(), None);
    // The transmitter still works afterwards.
    paula.write_register(reg::SERDAT, 0x0001);
    assert_eq!(
        txd_trace(&mut paula, 8),
        [false, false, false, false, true, true, true, true]
    );
}

/// ADKCON bit 11, UARTBRK: "Forces a UART break (clears TXD) if true."
#[test]
fn uartbrk_forces_txd_low() {
    let mut paula = Paula::new();
    assert!(paula.serial_txd());
    paula.write_register(reg::ADKCON, 0x8000 | 0x0800);
    assert!(!paula.serial_txd());
    assert!(txd_trace(&mut paula, 50).iter().all(|level| !*level));
    paula.write_register(reg::ADKCON, 0x0800);
    assert!(paula.serial_txd());
}

/// TBE is a level 1 interrupt, RBF a level 5 interrupt (chapter 7).
#[test]
fn serial_interrupt_levels() {
    let mut paula = Paula::new();
    paula.write_register(reg::INTENA, INTF_SETCLR | INTF_INTEN | 0x0801);
    paula.write_register(reg::SERPER, 1);
    paula.write_register(reg::SERDAT, 0x0101);
    assert_eq!(paula.ipl(), 0);
    paula.tick();
    assert_eq!(paula.ipl(), 1);
    paula.serial_receive_word(0x55);
    assert_eq!(paula.ipl(), 5);
    acknowledge(&mut paula, IrqSource::Rbf);
    assert_eq!(paula.ipl(), 1);
    acknowledge(&mut paula, IrqSource::Tbe);
    assert_eq!(paula.ipl(), 0);
}

/// "The receive circuitry expects to see one start bit, eight or nine data
/// bits, and at least one stop bit." "When the proper number of bit times
/// have elapsed, the contents of this register are transferred to the
/// serial data read register (SERDATR) ... and you are signaled that there
/// is data ready for you." With eight data bits the data is in bits 7-0 and
/// bit 8 is the stop bit.
#[test]
fn receive_eight_bits() {
    const BIT: usize = 10;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    drive_rxd(&mut paula, &[true; 25]);
    assert!(!pending(&paula, IrqSource::Rbf));

    // Tick by tick, to see when the receive buffer fills: not before the
    // stop bit has begun (nine bit times after the start), and by its end.
    let levels = frame(0x41, 8, 1, BIT);
    let mut full_at = None;
    for (index, level) in levels.iter().enumerate() {
        paula.set_serial_rxd(*level);
        // Bit 11 is the pin itself.
        assert_eq!(serdatr(&paula) & SERDATR_RXD != 0, *level);
        paula.tick();
        if full_at.is_none() && pending(&paula, IrqSource::Rbf) {
            full_at = Some(index + 1);
        }
    }
    let full_at = full_at.expect("receive buffer full within the frame");
    assert!(full_at > 9 * BIT && full_at <= 10 * BIT, "tick {full_at}");

    let value = serdatr(&paula);
    assert_eq!(value & 0x01FF, 0x0141, "data and the stop bit above it");
    assert_ne!(value & SERDATR_RBF, 0, "RBF mirrors INTREQ bit 11");
    assert_eq!(value & SERDATR_OVRUN, 0);
    // Reading does not acknowledge: "you must reset the INTF_RBF bit in
    // INTREQ".
    assert_ne!(serdatr(&paula) & SERDATR_RBF, 0);
    acknowledge(&mut paula, IrqSource::Rbf);
    assert_eq!(serdatr(&paula) & SERDATR_RBF, 0);
    // The data stays readable.
    assert_eq!(serdatr(&paula) & 0x01FF, 0x0141);
}

/// Every byte value arrives as sent, also directly one after the other.
#[test]
fn receive_all_byte_values_back_to_back() {
    const BIT: usize = 5;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    drive_rxd(&mut paula, &[true; 12]);
    for data in 0..=255u16 {
        drive_rxd(&mut paula, &frame(data, 8, 1, BIT));
        assert!(pending(&paula, IrqSource::Rbf), "data {data:#04X}");
        assert_eq!(serdatr(&paula) & 0x01FF, 0x0100 | data);
        assert_eq!(serdatr(&paula) & SERDATR_OVRUN, 0);
        acknowledge(&mut paula, IrqSource::Rbf);
    }
}

/// SERPER bit 15, LONG: "Bit 15 is a 1 if you chose nine data bits for the
/// receive-register full signal". Then bit 8 is the "9th data bit" and bit
/// 9 the stop bit.
#[test]
fn receive_nine_bits() {
    const BIT: usize = 6;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, SERPER_LONG | (BIT as u16 - 1));
    drive_rxd(&mut paula, &[true; 10]);
    for data in [0x000u16, 0x1FF, 0x155, 0x0AA, 0x100, 0x0FF] {
        drive_rxd(&mut paula, &frame(data, 9, 1, BIT));
        assert!(pending(&paula, IrqSource::Rbf), "data {data:#05X}");
        assert_eq!(serdatr(&paula) & 0x03FF, 0x0200 | data, "data {data:#05X}");
        acknowledge(&mut paula, IrqSource::Rbf);
    }
}

/// In nine-bit mode the buffer is not full after eight data bits and a stop
/// bit: it waits for the ninth data bit and the stop bit after it.
#[test]
fn nine_bit_mode_takes_one_more_bit_time() {
    const BIT: usize = 10;
    for (long, bit_times) in [(false, 10usize), (true, 11)] {
        let mut paula = Paula::new();
        let mode = if long { SERPER_LONG } else { 0 };
        paula.write_register(reg::SERPER, mode | (BIT as u16 - 1));
        drive_rxd(&mut paula, &[true; 7]);
        let mut levels = frame(0x00, 8, 1, BIT);
        levels.extend([true; 3 * BIT]);
        let mut full_at = None;
        for (index, level) in levels.iter().enumerate() {
            paula.set_serial_rxd(*level);
            paula.tick();
            if full_at.is_none() && pending(&paula, IrqSource::Rbf) {
                full_at = Some(index + 1);
            }
        }
        let full_at = full_at.unwrap();
        // Within the last expected bit time.
        assert!(
            full_at > (bit_times - 1) * BIT && full_at <= bit_times * BIT,
            "LONG = {long}: tick {full_at}"
        );
    }
}

/// A stop bit that is 0 on the line shows as 0 in the stop bit position.
#[test]
fn stop_bit_is_reported_as_received() {
    const BIT: usize = 8;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    drive_rxd(&mut paula, &[true; 9]);
    // Eight data bits of $FF, then 0 where the stop bit should be.
    let mut levels = frame(0xFF, 8, 0, BIT);
    levels.extend([false; BIT]);
    drive_rxd(&mut paula, &levels);
    assert!(pending(&paula, IrqSource::Rbf));
    assert_eq!(serdatr(&paula) & 0x01FF, 0x00FF);
}

/// "After receiving the receiver-full interrupt, you will have up to one
/// full character-receive time ... to accept the data and clear the
/// interrupt. If the interrupt is not cleared in time, the OVERRUN bit is
/// set." OVRUN is "reset by resetting bit 11 of INTREQ".
#[test]
fn overrun_and_its_clearing_rule() {
    const BIT: usize = 6;
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    drive_rxd(&mut paula, &[true; 10]);

    drive_rxd(&mut paula, &frame(0x11, 8, 1, BIT));
    assert_eq!(serdatr(&paula) & SERDATR_OVRUN, 0);
    assert_eq!(serdatr(&paula) & 0x01FF, 0x0111);

    // A second character arrives; the first was never acknowledged.
    drive_rxd(&mut paula, &frame(0x22, 8, 1, BIT));
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
    assert_ne!(serdatr(&paula) & SERDATR_RBF, 0);

    // Reading SERDATR does not clear it, nor does clearing other bits.
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
    paula.write_register(reg::INTREQ, 0x7FFF & !IrqSource::Rbf.mask());
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
    // Setting RBF does not clear it either.
    paula.write_register(reg::INTREQ, INTF_SETCLR | IrqSource::Rbf.mask());
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
    // Resetting RBF does.
    acknowledge(&mut paula, IrqSource::Rbf);
    assert_eq!(serdatr(&paula) & (SERDATR_OVRUN | SERDATR_RBF), 0);

    // Acknowledged in time: no overrun.
    drive_rxd(&mut paula, &frame(0x33, 8, 1, BIT));
    assert_eq!(serdatr(&paula) & SERDATR_OVRUN, 0);
    acknowledge(&mut paula, IrqSource::Rbf);
    drive_rxd(&mut paula, &frame(0x44, 8, 1, BIT));
    assert_eq!(serdatr(&paula) & SERDATR_OVRUN, 0);
    assert_eq!(serdatr(&paula) & 0x01FF, 0x0144);
}

/// TXD wired to RXD: what is sent is received, at several rates, and the
/// transmitter and the receiver run at the same time.
#[test]
fn loopback() {
    for serper in [0u16, 1, 2, 7, 30, 371] {
        let bit = u32::from(serper) + 1;
        let mut paula = Paula::new();
        paula.write_register(reg::SERPER, serper);
        let message = [0x00u16, 0xFF, 0x55, 0xAA, 0x01, 0x80, 0x7E];
        let mut received = Vec::new();
        let mut next = 0;
        paula.write_register(reg::SERDAT, 0x0100 | message[next]);
        next += 1;
        for _ in 0..(message.len() as u32 + 2) * 10 * bit {
            paula.set_serial_rxd(paula.serial_txd());
            paula.tick();
            if pending(&paula, IrqSource::Tbe) {
                acknowledge(&mut paula, IrqSource::Tbe);
                if next < message.len() {
                    paula.write_register(reg::SERDAT, 0x0100 | message[next]);
                    next += 1;
                }
            }
            if pending(&paula, IrqSource::Rbf) {
                let value = serdatr(&paula);
                assert_eq!(value & SERDATR_OVRUN, 0);
                assert_ne!(value & 0x0100, 0, "stop bit");
                received.push(value & 0x00FF);
                acknowledge(&mut paula, IrqSource::Rbf);
            }
        }
        assert_eq!(received, message, "SERPER = {serper}");
    }
}

/// The hooks for a host that only handles whole characters.
#[test]
fn whole_word_hooks() {
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, 3);

    // Receive: the word appears at once, with its stop bit.
    paula.serial_receive_word(0x41);
    assert!(pending(&paula, IrqSource::Rbf));
    assert_eq!(serdatr(&paula) & 0x03FF, 0x0141);
    assert_eq!(serdatr(&paula) & SERDATR_OVRUN, 0);
    // Not acknowledged before the next one: overrun.
    paula.serial_receive_word(0x42);
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
    acknowledge(&mut paula, IrqSource::Rbf);
    paula.serial_receive_word(0x2FF);
    assert_eq!(serdatr(&paula) & 0x03FF, 0x01FF, "eight bits: masked");
    assert_eq!(serdatr(&paula) & SERDATR_OVRUN, 0);
    acknowledge(&mut paula, IrqSource::Rbf);
    // Nine bits with LONG.
    paula.write_register(reg::SERPER, SERPER_LONG | 3);
    paula.serial_receive_word(0x1A5);
    assert_eq!(serdatr(&paula) & 0x03FF, 0x03A5);

    // Transmit: each word is reported once, when its last stop bit ends.
    paula.write_register(reg::SERDAT, 0x0300 | 0x12);
    assert_eq!(paula.serial_take_transmitted(), None);
    paula.advance(4 * 11);
    assert_eq!(paula.serial_take_transmitted(), None);
    paula.advance(1);
    assert_eq!(paula.serial_take_transmitted(), Some(0x0312));
    assert_eq!(paula.serial_take_transmitted(), None);
}

/// Model choices, marked UNDOCUMENTED in the code. They are collected here
/// so that they are easy to find when a test program settles them.
#[test]
fn model_choices() {
    const BIT: usize = 10;

    // The receiver samples in the middle of each bit: the buffer fills half
    // a bit time into the stop bit.
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    drive_rxd(&mut paula, &[true; 3]);
    let levels = frame(0x41, 8, 1, BIT);
    let before_sample = 9 * BIT + BIT / 2;
    drive_rxd(&mut paula, &levels[..before_sample]);
    assert!(!pending(&paula, IrqSource::Rbf));
    drive_rxd(&mut paula, &levels[before_sample..before_sample + 1]);
    assert!(pending(&paula, IrqSource::Rbf));

    // With eight data bits, bit 9 of SERDATR reads 0.
    assert_eq!(serdatr(&paula) & 0x0200, 0);

    // On an overrun the new word replaces the old one.
    drive_rxd(&mut paula, &levels[before_sample + 1..]);
    drive_rxd(&mut paula, &frame(0x99, 8, 1, BIT));
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
    assert_eq!(serdatr(&paula) & 0x01FF, 0x0199);

    // A word of all zeros empties the buffer and sets TBE, although nothing
    // is sent.
    let mut paula = Paula::new();
    paula.write_register(reg::SERDAT, 0);
    assert_eq!(serdatr(&paula) & (SERDATR_TBE | SERDATR_TSRE), 0);
    paula.tick();
    assert!(pending(&paula, IrqSource::Tbe));
    assert_eq!(
        serdatr(&paula) & (SERDATR_TBE | SERDATR_TSRE),
        SERDATR_TBE | SERDATR_TSRE
    );

    // A line held at 0 (a break) delivers zero words with a 0 stop bit, one
    // after the other.
    let mut paula = Paula::new();
    paula.write_register(reg::SERPER, BIT as u16 - 1);
    drive_rxd(&mut paula, &[false; 10 * BIT]);
    assert!(pending(&paula, IrqSource::Rbf));
    assert_eq!(serdatr(&paula) & 0x03FF, 0);
    assert_eq!(serdatr(&paula) & SERDATR_RXD, 0);
    drive_rxd(&mut paula, &[false; 10 * BIT]);
    assert_ne!(serdatr(&paula) & SERDATR_OVRUN, 0);
}
