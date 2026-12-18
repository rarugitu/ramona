//! Reading: the shift register, DSKBYTR, DSKSYNC, DSKLEN and DMA.
//!
//! Each test names the passage it is derived from. "AHRM" is the Amiga
//! Hardware Reference Manual, third edition; its chapter 8, section "Floppy
//! Disk Controller", unless another place is given.

#[path = "floppy_common/mod.rs"]
mod common;

use common::*;
use ramona_core::floppy::{DMA_FIFO_WORDS, Disk, DiskDma};
use ramona_disk::mfm::{MfmTrack, decode_track};

/// A nominal track is 6,250 words. Like the operating system, the tests
/// read "slightly more than a full track ... to assure that all data gets
/// into the buffer" (RKM Devices, appendix C): one sector more (544 words)
/// and a little.
const TRACK_READ_WORDS: u16 = 6250 + 544 + 16;

/// Reads `words` words by DMA with WORDSYNC on the sync mark, the way the
/// manual describes it, and returns them.
fn read_synced(m: &mut Machine, words: u16) -> Vec<u16> {
    m.write_reg(DSKSYNC, SYNC);
    m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
    m.start_dma(0, words, false);
    assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS), "DSKBLK never came");
    m.stop_dma();
    m.memory[..usize::from(words)].to_vec()
}

/// The track that is under the head of DF0.
fn track_under_head(m: &Machine) -> MfmTrack {
    let drive = m.ctl.drive(0).unwrap();
    drive
        .disk()
        .unwrap()
        .track(drive.track_number())
        .unwrap()
        .clone()
}

// "It can DMA an entire track of raw MFM data into memory in a single disk
// revolution." "If the WORDSYNC bit is enabled in ADKCON, no data is
// transferred until a word is found in the input stream that matches the
// word in the DSKSYNC register." What arrives in memory must decode to the
// eleven sectors of the image.
#[test]
fn full_track_read_with_wordsync() {
    let image = synthetic_adf(100);
    for slots in [SLOTS_FIGURE, SLOTS_SPREAD] {
        for (cylinder, side) in [(0, 0), (0, 1), (1, 0), (40, 1), (79, 0), (79, 1)] {
            let mut m = Machine::with_disk(&image);
            m.slots = slots;
            m.enable_mfm();
            m.spin_up(0, cylinder, side);
            // Start somewhere on the track, not at the index.
            m.run(31_337 * (u64::from(cylinder) + 1));

            let words = read_synced(&mut m, TRACK_READ_WORDS);
            let track = 2 * usize::from(cylinder) + usize::from(side);
            let decoded = decode_track(&MfmTrack::from_words(&words)).unwrap();
            let data = decoded
                .track_data(track as u8)
                .unwrap_or_else(|| panic!("track {track}: not all sectors were read"));
            assert_eq!(&data[..], track_of(&image, track), "track {track}");

            // One slot, one word; the transfer took a bit more than a
            // revolution and not two.
            assert_eq!(m.words_moved, u64::from(TRACK_READ_WORDS));
            assert_eq!(m.pointer, usize::from(TRACK_READ_WORDS));
        }
    }
}

// "On read, DMA will start with the following word from the disk." A
// standard sector starts with two sync words (RKM Devices, appendix C), so
// the buffer starts with the second one, and then the track follows word
// for word. "During disk read DMA, the controller will resync every time
// the word match is found": the sync words of the later sectors are on word
// boundaries already and arrive as data.
#[test]
fn synced_read_starts_with_the_word_after_the_sync_word() {
    let image = synthetic_adf(101);
    let mut m = Machine::with_disk(&image);
    m.enable_mfm();
    m.spin_up(0, 3, 1);
    let track = track_under_head(&m);
    let sectors = decode_track(&track).unwrap().sectors;
    assert_eq!(sectors.len(), 11);

    // Wait until the head is in the middle of the data of a sector, far
    // from any sync word, so that it is beyond doubt which sync word comes
    // next.
    let position = |m: &Machine| m.ctl.drive(0).unwrap().bit_position();
    let target = sectors[4].bit_position + 4000;
    while position(&m) != target {
        m.run(1);
    }
    let words = read_synced(&mut m, 2000);

    let next_sector = sectors[5].bit_position;
    assert_eq!(words[0], SYNC, "the second sync word of the pair");
    assert_eq!(words, words_from(&track, next_sector + 16, 2000));
    // 2,000 words reach into the sector after that one: its two sync words
    // were stored like any other words.
    assert_eq!(&words[543..545], &[SYNC, SYNC]);
}

// Without WORDSYNC the words are cut wherever the count of bits stands, and
// "Using the DSKSYNC register ... will guarantee word alignment of the
// data" does not apply: the data is there, shifted by some number of bits.
#[test]
fn unsynced_read_holds_the_track_at_some_bit_offset() {
    let image = synthetic_adf(102);
    for delay in [0u64, 1, 12_345, 99_991, 400_003] {
        let mut m = Machine::with_disk(&image);
        m.enable_mfm();
        m.spin_up(0, 20, 0);
        m.run(delay);
        // DSKSYNC matches nothing on the track, and WORDSYNC is off.
        m.write_reg(DSKSYNC, 0xFFFF);
        m.start_dma(0, TRACK_READ_WORDS, false);
        assert!(m.run_until_dskblk(3 * REVOLUTION_CCKS));
        m.stop_dma();
        let words = m.memory[..usize::from(TRACK_READ_WORDS)].to_vec();

        // The decoder looks for the sectors at every bit position.
        let decoded = decode_track(&MfmTrack::from_words(&words)).unwrap();
        let data = decoded
            .track_data(40)
            .expect("all sectors, at a bit offset");
        assert_eq!(&data[..], track_of(&image, 40));

        // And the buffer is the bit stream of the track from one position
        // on, without a gap or a repetition.
        let track = track_under_head(&m);
        let starts: Vec<usize> = (0..track.bit_len())
            .filter(|&start| track.word(start) == words[0] && track.word(start + 16) == words[1])
            .filter(|&start| words_from(&track, start, words.len()) == words)
            .collect();
        assert_eq!(starts.len(), 1, "delay {delay}");
    }
}

// "The DSKSYNC bit in INTREQ is set when the input stream matches the
// DSKSYNC register. The DSKSYNC bit in INTREQ is independent of the
// WORDSYNC enable." A standard track has eleven sectors with two sync words
// each, and the sync word occurs nowhere else.
#[test]
fn dsksyn_once_per_sync_word() {
    let image = synthetic_adf(103);
    for wordsync in [false, true] {
        let mut m = Machine::with_disk(&image);
        m.write_reg(ADKCON, ADK_SET | ADK_FAST);
        if wordsync {
            m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
        }
        m.write_reg(DSKSYNC, SYNC);
        m.motor(0, true);
        let track = track_under_head(&m);
        let on_track = (0..track.bit_len())
            .filter(|&at| track.word(at) == SYNC)
            .count();
        assert_eq!(on_track, 22);

        // No DMA, DMACON off: the interrupt does not depend on them.
        m.run(REVOLUTION_CCKS);
        assert_eq!(m.dsksyn_count, 22);
        m.run(3 * REVOLUTION_CCKS);
        assert_eq!(m.dsksyn_count, 4 * 22);

        // Another sync word, another count: $AAAA is in the gap, at every
        // second bit position.
        m.write_reg(DSKSYNC, 0x5555);
        let on_track = (0..track.bit_len())
            .filter(|&at| track.word(at) == 0x5555)
            .count();
        assert!(on_track > 1000);
        let before = m.dsksyn_count;
        m.run(REVOLUTION_CCKS);
        // The revolution does not start on a cell boundary of the count, so
        // allow the one match that may straddle its ends.
        assert!((m.dsksyn_count - before).abs_diff(on_track as u64) <= 1);
    }
}

// "In read mode, data from the disk is placed into this register one byte
// at a time. As each byte is received into the register, the DSKBYT bit is
// set true. DSKBYT is cleared when the DSKBYTR register is read."
#[test]
fn dskbytr_delivers_the_bytes_of_the_stream_in_order() {
    let image = synthetic_adf(104);
    let mut m = Machine::with_disk(&image);
    m.write_reg(ADKCON, ADK_SET | ADK_FAST);
    m.motor(0, true);
    let track = track_under_head(&m);

    let mut bytes = Vec::new();
    let mut ready_at = Vec::new();
    while bytes.len() < 3000 {
        m.run(1);
        let value = m.ctl.read_register(DSKBYTR).unwrap();
        if value & 0x8000 != 0 {
            bytes.push(value as u8);
            ready_at.push(m.now);
            // The read cleared the flag; the byte stays.
            let again = m.ctl.read_register(DSKBYTR).unwrap();
            assert_eq!(again & 0x8000, 0);
            assert_eq!(again as u8, value as u8);
        }
    }
    // The disk started at the index mark and the count of bits at zero, so
    // the bytes are the bytes of the track from its first one.
    assert_eq!(bytes, &track.as_bytes()[..3000]);

    // A byte is eight bit cells of 2 microseconds: 56.75 colour clocks.
    for pair in ready_at.windows(2) {
        assert!(matches!(pair[1] - pair[0], 56 | 57));
    }
    let span = ready_at[2999] - ready_at[0];
    assert!(span.abs_diff(2999 * 8 * 709_379 / 100_000) <= 1);
}

// Table 8-7: bit 12 "WORDEQUAL Indicates the DISKSYNC register equals the
// disk input stream. This bit is true only while the input stream matches
// the sync register (as little as two microseconds)."
#[test]
fn wordequal_only_while_the_stream_matches() {
    let image = synthetic_adf(105);
    let mut m = Machine::with_disk(&image);
    m.write_reg(ADKCON, ADK_SET | ADK_FAST);
    m.write_reg(DSKSYNC, SYNC);
    m.motor(0, true);

    // Colour clocks with the bit set, in runs.
    let mut runs = Vec::new();
    let mut run = 0u64;
    for _ in 0..REVOLUTION_CCKS {
        m.run(1);
        if m.ctl.read_register(DSKBYTR).unwrap() & 0x1000 != 0 {
            run += 1;
        } else if run > 0 {
            runs.push(run);
            run = 0;
        }
    }
    assert_eq!(runs.len(), 22, "once per sync word");
    // One bit cell: 7 or 8 colour clocks.
    assert!(runs.iter().all(|&ccks| ccks == 7 || ccks == 8), "{runs:?}");
}

// "The hardware requires a special sequence in order to start DMA to the
// disk ... the DMAEN bit in the DSKLEN register must be turned on twice in
// order to actually enable the disk DMA hardware."
#[test]
fn dma_starts_only_with_the_second_write_of_dsklen() {
    let image = synthetic_adf(106);
    let mut m = Machine::with_disk(&image);
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    let dmaon = |m: &mut Machine| m.ctl.read_register(DSKBYTR).unwrap() & 0x4000 != 0;

    m.write_reg(DSKLEN, 0x4000);
    m.write_reg(DSKLEN, 0x8000 | 100);
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.words_moved, 0, "one write does not start DMA");
    assert_eq!(m.ctl.disk_dma_request(), None);
    assert!(!dmaon(&mut m));
    assert_eq!(m.dskblk_count, 0);

    // Step 2 of the manual in between: the next write is a first one again.
    m.write_reg(DSKLEN, 0x4000);
    m.write_reg(DSKLEN, 0x8000 | 100);
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.words_moved, 0);
    assert!(!dmaon(&mut m));

    // The second write in a row starts it.
    m.write_reg(DSKLEN, 0x8000 | 100);
    assert!(dmaon(&mut m));
    assert!(m.run_until_dskblk(REVOLUTION_CCKS));
    assert_eq!(m.words_moved, 100);

    // "set the DSKLEN register back to $4000".
    m.write_reg(DSKLEN, 0x4000);
    assert!(!dmaon(&mut m));
    m.run(REVOLUTION_CCKS);
    assert_eq!(m.words_moved, 100);
}

// "As each data word is transferred, the length value is decremented ...
// When the length value counts down to 0, the transfer stops." Appendix A,
// DSKDAT: "when the DMA data is finished (length=0) it causes a disk block
// interrupt."
#[test]
fn dskblk_after_exactly_the_requested_number_of_words() {
    let image = synthetic_adf(107);
    for words in [1u16, 2, 3, 4, 7, 100, 1000] {
        let mut m = Machine::with_disk(&image);
        m.enable_mfm();
        m.spin_up(0, 5, 0);
        m.memory.fill(0xDEAD);
        m.write_reg(DSKSYNC, SYNC);
        m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
        m.start_dma(0, words, false);
        assert_eq!(m.ctl.words_remaining(), words);

        // Colour clock by colour clock: the interrupt comes with the last
        // word and not before.
        let mut moved_at_dskblk = None;
        for _ in 0..REVOLUTION_CCKS {
            m.tick();
            if m.dskblk_count == 1 && moved_at_dskblk.is_none() {
                moved_at_dskblk = Some(m.words_moved);
            }
            assert_eq!(
                m.dskblk_count,
                u64::from(m.words_moved == u64::from(words)),
                "{words} words: DSKBLK belongs to the last word"
            );
        }
        assert_eq!(moved_at_dskblk, Some(u64::from(words)));
        assert_eq!(
            m.words_moved,
            u64::from(words),
            "nothing after the last word"
        );
        assert_eq!(m.dskblk_count, 1, "one interrupt per transfer");
        assert_eq!(m.ctl.words_remaining(), 0);
        assert_eq!(m.ctl.disk_dma_request(), None);
        assert_eq!(
            m.memory[usize::from(words)],
            0xDEAD,
            "memory beyond the buffer"
        );
        assert!(
            m.memory[..usize::from(words)]
                .iter()
                .any(|&word| word != 0xDEAD)
        );
    }
}

// Table 8-7, bit 14 DMAON: "Indicates when DMA is actually enabled. All the
// various DMA bits must be true. This means the DMAEN bit in DSKLEN, and
// the DSKEN & DMAEN bits in DMACON." Bit 13: "The disk write bit (in
// DSKLEN) is enabled."
#[test]
fn dmacon_gates_the_transfer_and_dskbytr_shows_it() {
    let image = synthetic_adf(108);
    let mut m = Machine::with_disk(&image);
    m.write_reg(ADKCON, ADK_SET | ADK_FAST);
    m.spin_up(0, 0, 0);
    let flags = |m: &mut Machine| m.ctl.read_register(DSKBYTR).unwrap() & 0x6000;

    m.start_dma(0, 50, false);
    for dmacon in [0x0000, 0x0200, 0x0010, 0x7DEF & !0x0210] {
        m.ctl.set_dmacon(dmacon);
        assert_eq!(flags(&mut m), 0, "DMACON {dmacon:04X}");
        m.run(50_000);
        assert_eq!(m.words_moved, 0, "DMACON {dmacon:04X}");
        assert_eq!(m.ctl.disk_dma_request(), None);
    }
    m.ctl.set_dmacon(0x0210);
    assert_eq!(flags(&mut m), 0x4000);
    assert!(m.run_until_dskblk(REVOLUTION_CCKS));
    assert_eq!(m.words_moved, 50);

    // DISKWRITE mirrors the WRITE bit, with or without DMAEN.
    m.write_reg(DSKLEN, 0x4000);
    assert_eq!(flags(&mut m), 0x2000);
    m.write_reg(DSKLEN, 0x0000);
    assert_eq!(flags(&mut m), 0x0000);
}

// "Bit 15 of this register allows independent setting or clearing of any
// bit or bits. If bit 15 is a one on a write, any ones in positions 0-14
// will set the corresponding bit. If bit 15 is a zero, any ones will clear
// the corresponding bit." Table 8-8 gives the disk bits: 14, 13, 12, 10, 9
// and 8.
#[test]
fn adkcon_set_and_clear() {
    let mut m = Machine::new();
    assert_eq!(m.ctl.adkconr_disk_bits(), 0);
    m.write_reg(ADKCON, 0xFFFF);
    assert_eq!(
        m.ctl.adkconr_disk_bits(),
        0x7700,
        "audio and UART bits are not the disk's"
    );
    m.write_reg(ADKCON, 0x0400 | 0x00FF);
    assert_eq!(m.ctl.adkconr_disk_bits(), 0x7300);
    m.write_reg(ADKCON, 0x8000);
    assert_eq!(m.ctl.adkconr_disk_bits(), 0x7300, "no ones, no change");
    m.write_reg(ADKCON, 0x7FFF);
    assert_eq!(m.ctl.adkconr_disk_bits(), 0);
    m.write_reg(ADKCON, 0x8000 | 0x2100);
    assert_eq!(m.ctl.adkconr_disk_bits(), 0x2100);

    // Registers of other parts of the chips are not the controller's.
    assert_eq!(m.ctl.read_register(0x010), None);
    assert_eq!(m.ctl.read_register(DSKLEN), None, "write-only");
    assert_eq!(m.ctl.read_register(DSKSYNC), None, "write-only");
    assert!(m.ctl.read_register(DSKBYTR).is_some());
    assert!(m.ctl.read_register(DSKDATR).is_some());
}

// The protocol of the DMA slots: a request, then exactly one word.
#[test]
fn dma_calls_without_a_request_change_nothing() {
    let image = synthetic_adf(109);
    let mut m = Machine::with_disk(&image);
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    let before = m.ctl.clone();
    assert_eq!(m.ctl.disk_dma_request(), None);
    m.ctl.disk_dma_read_word();
    m.ctl.disk_dma_write_word(0x1234);
    assert_eq!(m.ctl, before);

    // A read transfer never asks for a word from memory, and the other way
    // round.
    m.write_reg(DSKSYNC, SYNC);
    m.start_dma(0, 500, false);
    for _ in 0..200_000 {
        m.ctl.tick();
        assert_ne!(m.ctl.disk_dma_request(), Some(DiskDma::Write));
    }
    assert_eq!(m.ctl.disk_dma_request(), Some(DiskDma::Read));
    let waiting = m.ctl.clone();
    m.ctl.disk_dma_write_word(0x1234);
    assert_eq!(m.ctl, waiting);
}

// ---------------------------------------------------------------------------
// Behaviour that no manual determines. These tests pin down what the model
// chose, so that a change of a choice shows up; they are not derived from a
// source.
// ---------------------------------------------------------------------------

// Chosen: with WORDSYNC set, a match restarts the count of bits also
// outside a DMA transfer, so DSKBYTR delivers the bytes after a sync word
// aligned to it.
#[test]
fn chosen_wordsync_aligns_dskbytr() {
    let image = synthetic_adf(110);
    let mut m = Machine::with_disk(&image);
    m.write_reg(ADKCON, ADK_SET | ADK_FAST);
    m.motor(0, true);
    // Three bit cells in, the count of bits is out of step with the track
    // for good.
    m.run(25);
    m.ctl.reset();
    m.port = 0xFF;
    m.dsksyn_count = 0;
    m.write_reg(ADKCON, ADK_SET | ADK_FAST | ADK_WORDSYNC);
    m.write_reg(DSKSYNC, SYNC);
    m.motor(0, true);
    let track = track_under_head(&m);
    let first_sector = decode_track(&track).unwrap().sectors[0].bit_position;

    while m.dsksyn_count == 0 {
        m.run(1);
    }
    m.ctl.read_register(DSKBYTR);
    let mut bytes = Vec::new();
    while bytes.len() < 64 {
        m.run(1);
        let value = m.ctl.read_register(DSKBYTR).unwrap();
        if value & 0x8000 != 0 {
            bytes.push(value as u8);
        }
    }
    let mut expected = [0; 64];
    track.read_bytes(first_sector + 16, &mut expected);
    assert_eq!(bytes, expected);
    assert_eq!(&bytes[..2], &[0x44, 0x89]);
}

// Chosen: the queue in front of the DMA slots holds DMA_FIFO_WORDS words,
// and a word that finds it full is lost.
#[test]
fn chosen_queue_overflow_loses_the_newest_words() {
    let image = synthetic_adf(111);
    let mut m = Machine::with_disk(&image);
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    let track = track_under_head(&m);
    let sectors = decode_track(&track).unwrap().sectors;
    let position = |m: &Machine| m.ctl.drive(0).unwrap().bit_position();
    while position(&m) != sectors[2].bit_position + 4000 {
        m.run(1);
    }
    m.write_reg(DSKSYNC, SYNC);
    m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);
    m.start_dma(0, 100, false);

    // Nobody serves the slots for 20 words' time after the sync word.
    while m.ctl.disk_dma_request().is_none() {
        m.ctl.tick();
    }
    m.ctl.advance(20 * 16 * 709_379 / 100_000);
    let mut queued = Vec::new();
    while m.ctl.disk_dma_request() == Some(DiskDma::Read) {
        queued.push(m.ctl.disk_dma_read_word());
    }
    assert_eq!(queued.len(), DMA_FIFO_WORDS);
    assert_eq!(
        queued,
        words_from(&track, sectors[3].bit_position + 16, DMA_FIFO_WORDS)
    );
    assert_eq!(m.ctl.words_remaining(), 100 - DMA_FIFO_WORDS as u16);
}

// Chosen: at the slow bit rate (FAST clear, "four microseconds per bit") a
// bit is two bit cells of the track, and it is 1 if either cell is.
#[test]
fn chosen_slow_rate_reads_two_cells_per_bit() {
    let data = Rng(112).bytes(6250);
    let mut cells = vec![0u8; 12_500];
    for bit in 0..50_000 {
        if data[bit / 8] >> (7 - bit % 8) & 1 != 0 {
            // Alternately in the first and in the second cell of the pair.
            let cell = 2 * bit + bit % 2;
            cells[cell / 8] |= 0x80 >> (cell % 8);
        }
    }
    let tracks = (0..160)
        .map(|_| MfmTrack::from_bytes(cells.clone()))
        .collect();
    let mut m = Machine::new();
    m.ctl
        .insert_disk(0, Disk::from_tracks(tracks).unwrap())
        .unwrap();
    // FAST is clear after reset.
    assert_eq!(m.ctl.adkconr_disk_bits() & ADK_FAST, 0);
    m.motor(0, true);

    let mut bytes = Vec::new();
    let mut ready_at = Vec::new();
    while bytes.len() < 2000 {
        m.run(1);
        let value = m.ctl.read_register(DSKBYTR).unwrap();
        if value & 0x8000 != 0 {
            bytes.push(value as u8);
            ready_at.push(m.now);
        }
    }
    assert_eq!(bytes, &data[..2000]);
    // A byte takes 32 microseconds: 113.5 colour clocks.
    assert!(
        ready_at
            .windows(2)
            .all(|pair| matches!(pair[1] - pair[0], 113 | 114))
    );
}

// Chosen: with MSBSYNC set, a byte does not begin with a 0 bit; zeros where
// a byte should begin are passed over. "In one common form of GCR
// recording, each data byte always has the most significant bit set to a 1.
// MSBSYNC, when a 1, tells the disk controller to look for this sync bit on
// every disk byte."
#[test]
fn chosen_msbsync_starts_every_byte_at_a_one() {
    let mut rng = Rng(113);
    let data: Vec<u8> = (0..5000).map(|_| 0x80 | rng.next() as u8).collect();
    // Each byte is followed by none to three zero bits.
    let mut cells = vec![0u8; 8000];
    let mut at = 0;
    for &byte in &data {
        for bit in (0..8).rev() {
            if byte >> bit & 1 != 0 {
                cells[at / 8] |= 0x80 >> (at % 8);
            }
            at += 1;
        }
        at += rng.below(4) as usize;
    }
    let track = MfmTrack::new(cells, at).unwrap();
    let tracks = (0..160).map(|_| track.clone()).collect();
    let mut m = Machine::new();
    m.ctl
        .insert_disk(0, Disk::from_tracks(tracks).unwrap())
        .unwrap();
    m.write_reg(ADKCON, ADK_SET | ADK_FAST | ADK_MSBSYNC);
    m.motor(0, true);

    let mut bytes = Vec::new();
    // Two revolutions: the sequence comes round again.
    for _ in 0..2 * REVOLUTION_CCKS {
        m.run(1);
        let value = m.ctl.read_register(DSKBYTR).unwrap();
        if value & 0x8000 != 0 {
            bytes.push(value as u8);
        }
    }
    let twice: Vec<u8> = data.iter().chain(&data).copied().collect();
    assert!(
        bytes.len() >= 9990 && bytes.len() <= 10_000,
        "{}",
        bytes.len()
    );
    assert_eq!(bytes, &twice[..bytes.len()]);
}

// Chosen: the data buffer is a register that the processor can write
// through DSKDAT and read through DSKDATR; a DMA transfer puts each word
// into it.
#[test]
fn chosen_dskdat_is_readable_through_dskdatr() {
    let image = synthetic_adf(114);
    let mut m = Machine::with_disk(&image);
    assert_eq!(m.ctl.read_register(DSKDATR), Some(0));
    m.write_reg(DSKDAT, 0xBEEF);
    assert_eq!(m.ctl.read_register(DSKDATR), Some(0xBEEF));

    m.enable_mfm();
    m.spin_up(0, 0, 0);
    let words = read_synced(&mut m, 10);
    assert_eq!(m.ctl.read_register(DSKDATR), Some(words[9]));
}

// Chosen: a transfer of length 0 moves nothing and raises nothing, and a
// further write of DSKLEN with DMAEN starts the transfer anew.
#[test]
fn chosen_dsklen_corner_cases() {
    let image = synthetic_adf(115);
    let mut m = Machine::with_disk(&image);
    m.enable_mfm();
    m.spin_up(0, 0, 0);
    m.write_reg(DSKSYNC, SYNC);
    m.write_reg(ADKCON, ADK_SET | ADK_WORDSYNC);

    m.start_dma(0, 0, false);
    m.run(REVOLUTION_CCKS);
    assert_eq!((m.words_moved, m.dskblk_count), (0, 0));

    m.start_dma(0, 300, false);
    while m.words_moved < 50 {
        m.run(1);
    }
    let so_far = m.words_moved;
    m.write_reg(DSKLEN, 0x8000 | 20);
    assert_eq!(m.ctl.words_remaining(), 20);
    assert!(m.run_until_dskblk(REVOLUTION_CCKS));
    assert_eq!(m.words_moved, so_far + 20);
}
