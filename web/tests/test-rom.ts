// A tiny ROM for the tests, made here, word by word. No Kickstart is used
// anywhere in this repository, and none could be: they are copyrighted.
//
// The image is 256 KB, the size of a Kickstart 1.3, and holds the two reset
// vectors and one small MC68000 program. Everything else is zero.
//
// # What the program does
//
// It turns the ROM overlay off and the power light on, and then goes round
// a loop that never ends. Each time round it
//
// - reads the joystick in port 2 (JOY1DAT, $DFF00C) and its fire button
//   (bit 7 of port A of CIA-A, $BFE001);
// - looks whether the keyboard has sent a byte (bit 3 of the interrupt
//   register of CIA-A, $BFED01); if so, it takes the byte from the serial
//   data register ($BFEC01) and answers with the handshake: the serial
//   line pulled low for longer than 85 microseconds (HRM Appendix G);
// - writes a colour made of all that to COLOR00 ($DFF180), the background.
//
// No bit-plane is switched on, so the whole picture has that colour:
//
//   red   = bit 0 joystick back xor right, bit 1 right,
//           bit 2 forward xor left, bit 3 left; all four inverted while
//           fire is pressed
//   green = the upper four bits of the byte the keyboard sent last
//   blue  = its lower four bits
//
// `testRomColour` works the same colour out, for the tests to compare.
//
// The second variant also puts a square wave of 16 samples into Chip memory
// and starts audio channel 0 on it, at 866 Hz and full volume.
//
// The third variant first writes to the disk in drive DF0, as a game's own
// save routine would: it turns the drive on, waits until it is ready, and
// writes one track's worth of the bit pattern 1010… by DMA. That is no
// track in the standard format, on purpose: the test needs a disk that
// was written to, not a file system. Only then does it go into the loop.
//
// The fourth variant writes a track in the standard format instead, as the
// operating system's own disk code would: eleven sectors with their headers
// and checksums, encoded by `tests/mfm.ts`. The words lie in the ROM, are
// copied to Chip memory and go out by DMA in the same way. The data of the
// sectors is `testTrackData`, so a test can look for it in a disk image.
//
// The fifth variant does something else altogether: it switches interlace on
// and shows green in every long field and red in every short one, so that
// the weaving of the two can be seen row by row.
//
// The sixth variant shows both ports at once: red stays the joystick in port
// 2, green is the same for a joystick in port 1 (JOY0DAT, $DFF00A, and bit 6
// of port A of CIA-A), and blue the lower four bits of the keyboard's byte.
//
// The seventh variant loads tracks from the disk in DF0 before anything
// else, as a game does: it waits for the motor, reads one whole track after
// the other by DMA with the sync word, finds the eleven sectors by their
// headers, and adds up the first longword of every sector. The background is
// plain blue meanwhile. Then the motor goes off and the program goes on as
// always, with the sum mixed into the colour (`loadedColour`): the picture
// says whether every sector arrived, and whether the machine works on.
//
// The eighth variant shows the lines of the second fire buttons: POTGOR
// ($DFF016) bit 14 for port 2 and bit 10 for port 1, low while pressed, after
// POTGO ($DFF034) has made them outputs and set them high (HRM chapter 8).
// Port 2 is green and port 1 is blue; pressed is dark.
//
// The ninth variant resets the chips over and over, so that no field of the
// picture ever ends.
//
// The tenth variant shows one empty bit-plane in a display window that begins
// and ends where the test says. The picture is plain blue.
//
// # The instructions
//
// Encoded by hand from the instruction formats of Motorola's "M68000
// Family Programmer's Reference Manual"; register addresses from the Amiga
// Hardware Reference Manual (HRM), Appendix B (custom chips) and Appendix F
// (the 8520s).

import { standardTrackWords, TRACK_DATA_BYTES } from './mfm.ts';

/** The size of the image: 256 KB. */
export const TEST_ROM_SIZE = 0x4_0000;
/** Where a ROM image begins in the machine's memory. */
const ROM_BASE = 0xf8_0000;
/** Where the program begins: right behind the two reset vectors. */
const ENTRY = 8;

/** Words of a program, with the two kinds of short branch it needs. */
class Program {
  readonly words: number[] = [];

  /** The offset of the next instruction from the start of the program, in bytes. */
  get here(): number {
    return this.words.length * 2;
  }

  put(...words: number[]): this {
    for (const word of words) {
      if (!Number.isInteger(word) || word < 0 || word > 0xffff) throw new Error(`not a word: ${word}`);
      this.words.push(word);
    }
    return this;
  }

  /**
   * A short conditional branch: the opcode byte (`0x60` BRA, `0x66` BNE,
   * `0x67` BEQ) and an 8-bit displacement, counted from the word after the
   * instruction.
   */
  branch(opcode: number, target: number): this {
    const displacement = target - (this.here + 2);
    if (displacement === 0 || displacement < -128 || displacement > 127) throw new Error('branch out of range');
    return this.put((opcode << 8) | (displacement & 0xff));
  }

  /** A forward branch whose target is not known yet; `land` fills it in. */
  branchForward(opcode: number): number {
    this.put(opcode << 8);
    return this.words.length - 1;
  }

  land(branch: number): this {
    const displacement = this.here - (branch * 2 + 2);
    if (displacement <= 0 || displacement > 127) throw new Error('branch out of range');
    this.words[branch] = (this.words[branch] as number) | displacement;
    return this;
  }
}

const BRA = 0x60;
const BNE = 0x66;
const BEQ = 0x67;

/** Where the third variant keeps the words it writes to the disk, in Chip memory. */
const DISK_BUFFER = 0x1_0000;
/** How many words it writes: a little more than the 6,350 a track holds, so that the whole track is covered. */
const DISK_WORDS = 6500;

/** Where the fourth variant keeps the words of its track, as an offset into the ROM. */
const TRACK_IN_ROM = 0x2000;
/**
 * How many null bytes it writes in front of the sectors and again behind
 * them. The whole write is longer than a track, so its end runs over its
 * beginning: it is the second gap that lands on the first, and every sector
 * stays whole.
 */
const TRACK_GAP_BYTES = 250;

/**
 * What the fourth variant writes into the eleven sectors of track 0: 5,632
 * bytes that no disk of the tests holds otherwise.
 */
export function testTrackData(): Uint8Array<ArrayBuffer> {
  const data = new Uint8Array(TRACK_DATA_BYTES);
  for (let index = 0; index < data.length; index += 1) data[index] = (index * 7 + (index >> 8) * 13 + 0x5a) & 0xff;
  return data;
}

/** The words the fourth variant writes: a standard track 0 with `testTrackData` in it. */
function standardTrack(): number[] {
  return standardTrackWords(testTrackData(), 0, TRACK_GAP_BYTES);
}

/**
 * Writes one track of drive DF0: `count` words, either the pattern $AAAA
 * or, with `fromRom`, words copied from the ROM. Registers: Amiga Hardware
 * Reference Manual, chapter 8 and Appendices B and F.
 */
function writeTrack(p: Program, count: number, fromRom: number | null): void {
  // LEA $00010000,A3            the buffer in Chip memory
  p.put(0x47f9, DISK_BUFFER >>> 16, DISK_BUFFER & 0xffff);
  if (fromRom !== null) {
    // LEA $00F82000,A2          the words of the track in the ROM
    p.put(0x45f9, (ROM_BASE + fromRom) >>> 16, (ROM_BASE + fromRom) & 0xffff);
  }
  // MOVE.W #count,D0
  p.put(0x303c, count);
  const fill = p.here;
  if (fromRom === null) {
    // MOVE.W #$AAAA,(A3)+       the pattern: clock bits only
    p.put(0x36fc, 0xaaaa);
  } else {
    // MOVE.W (A2)+,(A3)+
    p.put(0x36da);
  }
  // SUBQ.W #1,D0
  p.put(0x5340);
  // BNE.S fill
  p.branch(BNE, fill);

  // LEA $BFD100,A2              port B of CIA-B: the drive control lines, all active low
  p.put(0x45f9, 0x00bf, 0xd100);
  // MOVE.B #$FF,$0200(A2)       its data direction ($BFD300): all outputs
  p.put(0x157c, 0x00ff, 0x0200);
  // MOVE.B #$FF,(A2)            every line high: nothing selected
  p.put(0x14bc, 0x00ff);
  // MOVE.B #$7F,(A2)            MTR (bit 7) low first: a drive takes the motor
  //                             line over at the moment it is selected
  p.put(0x14bc, 0x007f);
  // MOVE.B #$77,(A2)            SEL0 (bit 3) low as well: drive DF0, motor on.
  //                             SIDE (bit 2) stays high: the lower side.
  p.put(0x14bc, 0x0077);
  const notReady = p.here;
  // BTST #5,(A1)                RDY, bit 5 of port A of CIA-A: low when the motor is up to speed
  p.put(0x0811, 0x0005);
  // BNE.S notReady
  p.branch(BNE, notReady);
  // MOVE.L #7600,D0             7,600 turns of 18 clock periods: 19 ms for things to settle
  p.put(0x203c, 0x0000, 0x1db0);
  const settle = p.here;
  // SUBQ.L #1,D0
  p.put(0x5380);
  // BNE.S settle
  p.branch(BNE, settle);

  // MOVE.W #$4000,$0024(A0)     DSKLEN: write bit alone, DMA off
  p.put(0x317c, 0x4000, 0x0024);
  // MOVE.W #$7F00,$009E(A0)     ADKCON: clear the disk bits
  p.put(0x317c, 0x7f00, 0x009e);
  // MOVE.W #$9100,$009E(A0)     ADKCON: set MFMPREC and FAST, as for any Amiga disk
  p.put(0x317c, 0x9100, 0x009e);
  // MOVE.L #$00010000,$0020(A0) DSKPT: the buffer
  p.put(0x217c, DISK_BUFFER >>> 16, DISK_BUFFER & 0xffff, 0x0020);
  // MOVE.W #$0002,$009C(A0)     INTREQ: clear DSKBLK
  p.put(0x317c, 0x0002, 0x009c);
  // MOVE.W #$8210,$0096(A0)     DMACON: set, all DMA on, disk DMA
  p.put(0x317c, 0x8210, 0x0096);
  // MOVE.W #$C000+count,$0024(A0)  DSKLEN: DMA on, write, and the number of words.
  p.put(0x317c, 0xc000 | count, 0x0024);
  // MOVE.W #$C000+count,$0024(A0)  Written twice: only then does the transfer start.
  p.put(0x317c, 0xc000 | count, 0x0024);
  const busy = p.here;
  // BTST #1,$001F(A0)           DSKBLK, bit 1 of INTREQR ($DFF01E; its low byte is at $DFF01F):
  //                             set when the last word is out
  p.put(0x0828, 0x0001, 0x001f);
  // BEQ.S busy
  p.branch(BEQ, busy);
  // MOVE.W #$4000,$0024(A0)     DSKLEN: DMA off
  p.put(0x317c, 0x4000, 0x0024);
}

/** Where the seventh variant keeps a track, in Chip memory. */
const LOAD_BUFFER = 0x2_0000;
/** How many words it looks through for sectors: more than the 6,250 of a track at the nominal speed. */
const LOAD_SCAN = 6400;
/** How many words it reads: a sector that begins at the last place it looks at is still there as a whole. */
const LOAD_WORDS = LOAD_SCAN + 640;

/**
 * Reads the tracks on the lower side of cylinders 0 to `cylinders` - 1 of
 * the disk in DF0 and leaves the sum of the first longwords of their sectors
 * in D5, cut to twelve bits. Registers: Amiga Hardware Reference Manual,
 * chapter 8 and Appendices B and F. The layout of a sector: see `mfm.ts`.
 */
function loadTracks(p: Program, cylinders: number): void {
  const decode = (at: number): void => {
    // MOVE.L at(A3),D0            the odd bits
    p.put(0x202b, at);
    // ANDI.L #$55555555,D0
    p.put(0x0280, 0x5555, 0x5555);
    // ADD.L D0,D0                 one place to the left
    p.put(0xd080);
    // MOVE.L at+size(A3),D2       the even bits; a header longword has them 4 bytes on, the data 512
    p.put(0x242b, at + (at === 0 ? 4 : 512));
    // ANDI.L #$55555555,D2
    p.put(0x0282, 0x5555, 0x5555);
    // OR.L D2,D0
    p.put(0x8082);
  };

  // MOVE.W #$000F,$0180(A0)     COLOR00: blue while it loads
  p.put(0x317c, 0x000f, 0x0180);
  // LEA $BFD100,A2              port B of CIA-B: the drive control lines, all active low
  p.put(0x45f9, 0x00bf, 0xd100);
  // MOVE.B #$FF,$0200(A2)       its data direction ($BFD300): all outputs
  p.put(0x157c, 0x00ff, 0x0200);
  // MOVE.B #$FF,(A2)            nothing selected
  p.put(0x14bc, 0x00ff);
  // MOVE.B #$7D,(A2)            MTR (bit 7) low first, and DIR (bit 1) low: steps go inwards
  p.put(0x14bc, 0x007d);
  // MOVE.B #$75,(A2)            SEL0 (bit 3) low as well: drive DF0, motor on, lower side
  p.put(0x14bc, 0x0075);
  const notReady = p.here;
  // BTST #5,(A1)                RDY: low when the motor is up to speed
  p.put(0x0811, 0x0005);
  // BNE.S notReady
  p.branch(BNE, notReady);
  // MOVEQ #0,D5                 the sum
  p.put(0x7a00);
  // MOVEQ #cylinders,D7
  p.put(0x7e00 | cylinders);

  const read = p.here;
  // MOVE.W #$4000,$0024(A0)     DSKLEN: DMA off
  p.put(0x317c, 0x4000, 0x0024);
  // MOVE.W #$7F00,$009E(A0)     ADKCON: clear the disk bits
  p.put(0x317c, 0x7f00, 0x009e);
  // MOVE.W #$9500,$009E(A0)     ADKCON: set MFMPREC, WORDSYNC and FAST
  p.put(0x317c, 0x9500, 0x009e);
  // MOVE.W #$4489,$007E(A0)     DSKSYNC
  p.put(0x317c, 0x4489, 0x007e);
  // MOVE.L #LOAD_BUFFER,$0020(A0)  DSKPT
  p.put(0x217c, LOAD_BUFFER >>> 16, LOAD_BUFFER & 0xffff, 0x0020);
  // MOVE.W #$0002,$009C(A0)     INTREQ: clear DSKBLK
  p.put(0x317c, 0x0002, 0x009c);
  // MOVE.W #$8210,$0096(A0)     DMACON: set, all DMA on, disk DMA
  p.put(0x317c, 0x8210, 0x0096);
  // MOVE.W #$8000+words,$0024(A0)  DSKLEN, written twice: only then does the transfer start
  p.put(0x317c, 0x8000 | LOAD_WORDS, 0x0024);
  p.put(0x317c, 0x8000 | LOAD_WORDS, 0x0024);
  const busy = p.here;
  // BTST #1,$001F(A0)           DSKBLK: set when the last word is in memory
  p.put(0x0828, 0x0001, 0x001f);
  // BEQ.S busy
  p.branch(BEQ, busy);
  // MOVE.W #$4000,$0024(A0)     DSKLEN: DMA off
  p.put(0x317c, 0x4000, 0x0024);

  // LEA LOAD_BUFFER,A3
  p.put(0x47f9, LOAD_BUFFER >>> 16, LOAD_BUFFER & 0xffff);
  // MOVEQ #0,D6                 a bit for every sector that was found
  p.put(0x7c00);
  // MOVEQ #0,D4                 their sum
  p.put(0x7800);
  // MOVE.W #LOAD_SCAN,D1
  p.put(0x323c, LOAD_SCAN);
  const scan = p.here;
  // CMPI.W #$4489,(A3)+         a sync word?
  p.put(0x0c5b, 0x4489);
  // BNE.S next
  const noSync = p.branchForward(BNE);
  // CMPI.W #$4489,(A3)          the first of two: the header is behind the second
  p.put(0x0c53, 0x4489);
  // BEQ.S next
  const second = p.branchForward(BEQ);
  decode(0);
  // LSR.W #8,D0                 format, track, sector, gap: the sector
  p.put(0xe048);
  // BSET D0,D6                  found before?
  p.put(0x01c6);
  // BNE.S next
  const known = p.branchForward(BNE);
  // Behind the header of 4 words: 16 of label, 4 and 4 of checksums; then the data.
  decode(56);
  // ADD.L D0,D4
  p.put(0xd880);
  p.land(noSync);
  p.land(second);
  p.land(known);
  // SUBQ.W #1,D1
  p.put(0x5341);
  // BNE.S scan
  p.branch(BNE, scan);
  // CMPI.W #$07FF,D6            all eleven? Otherwise the track is read again.
  p.put(0x0c46, 0x07ff);
  // BNE.W read
  p.put(0x6600, (read - (p.here + 2)) & 0xffff);
  // ADD.L D4,D5
  p.put(0xda84);

  // SUBQ.W #1,D7
  p.put(0x5347);
  // BEQ.S done
  const done = p.branchForward(BEQ);
  // MOVE.B #$74,(A2)            STEP (bit 0) low and high again: the next cylinder
  p.put(0x14bc, 0x0074);
  // MOVE.B #$75,(A2)
  p.put(0x14bc, 0x0075);
  // MOVE.L #7600,D0             7,600 turns of 18 clock periods: 19 ms for the head to settle
  p.put(0x203c, 0x0000, 0x1db0);
  const settle = p.here;
  // SUBQ.L #1,D0
  p.put(0x5380);
  // BNE.S settle
  p.branch(BNE, settle);
  // BRA.W read
  p.put(0x6000, (read - (p.here + 2)) & 0xffff);
  p.land(done);
  // MOVE.B #$FF,(A2)            nothing selected, MTR high
  p.put(0x14bc, 0x00ff);
  // MOVE.B #$F7,(A2)            DF0 selected: it takes the motor line over, off
  p.put(0x14bc, 0x00f7);
  // MOVE.B #$FF,(A2)
  p.put(0x14bc, 0x00ff);
  // ANDI.L #$00000FFF,D5
  p.put(0x0285, 0x0000, 0x0fff);
}

/** What the seventh variant makes of a disk image: the sum it mixes into the colour. */
export function loadedSum(image: Uint8Array, cylinders: number): number {
  const view = new DataView(image.buffer, image.byteOffset, image.byteLength);
  let sum = 0;
  for (let cylinder = 0; cylinder < cylinders; cylinder += 1) {
    for (let sector = 0; sector < 11; sector += 1) sum = (sum + view.getUint32((2 * cylinder * 11 + sector) * 512)) >>> 0;
  }
  return sum & 0xfff;
}

/** The colour of the seventh variant while it loads. */
export const LOADING_COLOUR = [0, 0, 255] as const;

/** The colour of the seventh variant when it has loaded. */
export function loadedColour(image: Uint8Array, cylinders: number, input: TestRomInput = {}): [number, number, number] {
  const sum = loadedSum(image, cylinders);
  const [red, green, blue] = testRomColour(input);
  return [red ^ ((sum >> 8) * 17), green ^ (((sum >> 4) & 0xf) * 17), blue ^ ((sum & 0xf) * 17)];
}

function program(withSound: boolean, diskWrite: 'pattern' | 'standard' | null, bothPorts: boolean, diskLoad: number): number[] {
  const p = new Program();

  // LEA $DFF000,A0            the custom chip registers
  p.put(0x41f9, 0x00df, 0xf000);
  // LEA $BFE001,A1            port A of CIA-A; its other registers are $100 apart
  p.put(0x43f9, 0x00bf, 0xe001);
  // MOVE.B #$03,$0200(A1)     data direction of port A: bits 1 and 0 are outputs
  p.put(0x137c, 0x0003, 0x0200);
  // MOVE.B #$00,(A1)          OVL low: Chip memory is at address 0 now.
  //                           LED low: the power light is bright.
  p.put(0x12bc, 0x0000);

  if (withSound) {
    // A square wave in Chip memory at $1000: eight samples of +127, eight of -128.
    // MOVE.L #$7F7F7F7F,$00001000
    p.put(0x23fc, 0x7f7f, 0x7f7f, 0x0000, 0x1000);
    // MOVE.L #$7F7F7F7F,$00001004
    p.put(0x23fc, 0x7f7f, 0x7f7f, 0x0000, 0x1004);
    // MOVE.L #$80808080,$00001008
    p.put(0x23fc, 0x8080, 0x8080, 0x0000, 0x1008);
    // MOVE.L #$80808080,$0000100C
    p.put(0x23fc, 0x8080, 0x8080, 0x0000, 0x100c);
    // MOVE.L #$00001000,$00A0(A0)   AUD0LC: where the waveform is
    p.put(0x217c, 0x0000, 0x1000, 0x00a0);
    // MOVE.W #8,$00A4(A0)           AUD0LEN: its length in words
    p.put(0x317c, 0x0008, 0x00a4);
    // MOVE.W #256,$00A6(A0)         AUD0PER: 256 colour clocks per sample,
    //                               3,546,895 / 256 / 16 = 866 Hz
    p.put(0x317c, 0x0100, 0x00a6);
    // MOVE.W #64,$00A8(A0)          AUD0VOL: full volume
    p.put(0x317c, 0x0040, 0x00a8);
    // MOVE.W #$8201,$0096(A0)       DMACON: set, all DMA on, audio channel 0
    p.put(0x317c, 0x8201, 0x0096);
  }

  if (diskLoad > 0) loadTracks(p, diskLoad);
  if (diskWrite === 'pattern') writeTrack(p, DISK_WORDS, null);
  if (diskWrite === 'standard') writeTrack(p, standardTrack().length, TRACK_IN_ROM);

  // MOVEQ #0,D2               D2: the byte the keyboard sent last
  p.put(0x7400);

  const loop = p.here;
  // MOVE.W $000C(A0),D0       JOY1DAT: bit 9 left, bit 8 forward xor left,
  //                           bit 1 right, bit 0 back xor right (HRM chapter 8)
  p.put(0x3028, 0x000c);
  // MOVE.W D0,D1
  p.put(0x3200);
  // LSR.W #6,D1               bits 9 and 8 come down to bits 3 and 2
  p.put(0xec49);
  // ANDI.W #$000C,D1
  p.put(0x0241, 0x000c);
  // ANDI.W #$0003,D0
  p.put(0x0240, 0x0003);
  // OR.W D1,D0                D0: the four joystick bits
  p.put(0x8041);
  // BTST #7,(A1)              the fire button of port 2: low while pressed
  p.put(0x0811, 0x0007);
  // BNE.S noFire
  const noFire = p.branchForward(BNE);
  // EORI.W #$000F,D0          fire inverts the four bits
  p.put(0x0a40, 0x000f);
  p.land(noFire);
  // LSL.W #8,D0               they become the red part of the colour
  p.put(0xe148);

  // MOVE.B $0D00(A1),D3       the interrupt register of CIA-A ($BFED01); reading clears it
  p.put(0x1629, 0x0d00);
  // BTST #3,D3                SP: the serial port has received a byte
  p.put(0x0803, 0x0003);
  // BEQ.S noKey
  const noKey = p.branchForward(BEQ);
  // MOVE.B $0C00(A1),D2       the serial data register ($BFEC01): the byte from the keyboard
  p.put(0x1429, 0x0c00);
  // ORI.B #$40,$0E00(A1)      control register A ($BFEE01): serial port to output,
  //                           which pulls the line low: the handshake begins
  p.put(0x0029, 0x0040, 0x0e00);
  // MOVE.W #120,D6            120 turns of 14 clock periods: 237 microseconds
  p.put(0x3c3c, 0x0078);
  const wait = p.here;
  // SUBQ.W #1,D6
  p.put(0x5346);
  // BNE.S wait
  p.branch(BNE, wait);
  // ANDI.B #$BF,$0E00(A1)     serial port to input again: the line is released
  p.put(0x0229, 0x00bf, 0x0e00);
  p.land(noKey);

  if (bothPorts) {
    // MOVE.W $000A(A0),D3     JOY0DAT: port 1, with the same bits as JOY1DAT
    p.put(0x3628, 0x000a);
    // MOVE.W D3,D4
    p.put(0x3803);
    // LSR.W #6,D4
    p.put(0xec4c);
    // ANDI.W #$000C,D4
    p.put(0x0244, 0x000c);
    // ANDI.W #$0003,D3
    p.put(0x0243, 0x0003);
    // OR.W D4,D3              D3: the four joystick bits of port 1
    p.put(0x8644);
    // BTST #6,(A1)            the fire button of port 1: low while pressed
    p.put(0x0811, 0x0006);
    // BNE.S noFire1
    const noFire1 = p.branchForward(BNE);
    // EORI.W #$000F,D3
    p.put(0x0a43, 0x000f);
    p.land(noFire1);
    // LSL.W #4,D3             they become the green part of the colour
    p.put(0xe94b);
  }
  // MOVE.B D2,D0              the keyboard's byte becomes green and blue
  p.put(0x1002);
  if (bothPorts) {
    // ANDI.W #$0F0F,D0        or, with both ports, blue only
    p.put(0x0240, 0x0f0f);
    // OR.W D3,D0
    p.put(0x8043);
  }
  if (diskLoad > 0) {
    // EOR.W D5,D0             the sum of what was loaded
    p.put(0xbb40);
  }
  // MOVE.W D0,$0180(A0)       COLOR00
  p.put(0x3140, 0x0180);
  // BRA.S loop
  p.branch(BRA, loop);

  return p.words;
}

/** The colours of the fifth variant, as red, green and blue. */
export const LONG_FIELD_COLOUR = [0, 255, 0] as const;
export const SHORT_FIELD_COLOUR = [255, 0, 0] as const;

/** The fifth variant: an interlaced picture whose two fields have different colours. */
function interlaceProgram(): number[] {
  const p = new Program();
  // LEA $DFF000,A0            the custom chip registers
  p.put(0x41f9, 0x00df, 0xf000);
  // MOVE.W #$0204,$0100(A0)   BPLCON0: COLOR, and LACE (bit 2; HRM Appendix B). No bit-planes.
  p.put(0x317c, 0x0204, 0x0100);
  const loop = p.here;
  // MOVE.W $0004(A0),D0       VPOSR: bit 15 is LOF, set in a long field. The
  //                           move sets the N flag from it.
  p.put(0x3028, 0x0004);
  // BMI.S long
  const long = p.branchForward(0x6b);
  // MOVE.W #$0F00,$0180(A0)   COLOR00: red
  p.put(0x317c, 0x0f00, 0x0180);
  // BRA.S loop
  p.branch(BRA, loop);
  p.land(long);
  // MOVE.W #$00F0,$0180(A0)   COLOR00: green
  p.put(0x317c, 0x00f0, 0x0180);
  // BRA.S loop
  p.branch(BRA, loop);
  return p.words;
}

/** The eighth variant: the lines of the second fire buttons. */
function secondFireProgram(): number[] {
  const p = new Program();
  // LEA $DFF000,A0
  p.put(0x41f9, 0x00df, 0xf000);
  // MOVE.W #$FF00,$0034(A0)   POTGO: all four lines are outputs, and high
  p.put(0x317c, 0xff00, 0x0034);
  const loop = p.here;
  // MOVE.W $0016(A0),D0       POTGOR
  p.put(0x3028, 0x0016);
  // LSR.W #8,D0               bits 14 and 10 come down to bits 6 and 2
  p.put(0xe048);
  // ANDI.W #$0044,D0
  p.put(0x0240, 0x0044);
  // MOVE.W D0,$0180(A0)       COLOR00
  p.put(0x3140, 0x0180);
  // BRA.S loop
  p.branch(BRA, loop);
  return p.words;
}

/** The colour of the eighth variant. */
export function secondFireColour(port1: boolean, port2: boolean): [number, number, number] {
  return [0, port2 ? 0 : 4 * 17, port1 ? 0 : 4 * 17];
}

/** The ninth variant: RESET ($4E70) in an endless loop. */
function resetProgram(): number[] {
  const p = new Program();
  const loop = p.here;
  p.put(0x4e70);
  p.branch(BRA, loop);
  return p.words;
}

/** The colour of the tenth variant. */
export const WINDOW_COLOUR = [0, 0, 255] as const;

/** The tenth variant: a display window of `lines` lines from raster line `first` on. */
function windowProgram(first: number, lines: number): number[] {
  const p = new Program();
  // LEA $DFF000,A0
  p.put(0x41f9, 0x00df, 0xf000);
  // DIWSTOP has no ninth bit: it is the opposite of bit 7 of the line (HRM
  // chapter 3), so the window has to end from line 128 to line 383.
  const stop = (first + lines) & 0xff;
  for (const [register, value] of [
    [0x08e, (first << 8) | 0x81], // DIWSTRT
    [0x090, (stop << 8) | 0xc1], // DIWSTOP
    [0x092, 0x0038], // DDFSTRT
    [0x094, 0x00d0], // DDFSTOP
    [0x100, 0x1200], // BPLCON0: one bit-plane, COLOR
    [0x180, 0x000f], // COLOR00: blue
    [0x182, 0x000f], // COLOR01: the same
    [0x096, 0x8300], // DMACON: DMAEN, BPLEN
  ] as const) {
    // MOVE.W #value,register(A0)
    p.put(0x317c, value, register);
  }
  // BRA.S to itself
  p.branch(BRA, p.here);
  return p.words;
}

export interface TestRomOptions {
  /** Show a display window that begins at raster line `first` and has `lines` lines. Nothing else of the program runs then. */
  window?: { first: number; lines: number };
  /** Reset the chips over and over: no field ever ends. Nothing else of the program runs then. */
  resets?: boolean;
  /** Show the second fire buttons of both ports. Nothing else of the program runs then. */
  secondFire?: boolean;
  /** Load this many cylinders of the disk in DF0 before anything else, 1 to 80. The machine waits for a disk to be there. */
  diskLoad?: number;
  /** Show an interlaced picture: green long fields, red short ones. Nothing else of the program runs then. */
  interlace?: boolean;
  /** Play a square wave on audio channel 0. */
  sound?: boolean;
  /**
   * Write a track of the disk in DF0 before anything else: `true` for a
   * track that is in no standard format, `'standard'` for a standard track
   * that holds `testTrackData`. The machine waits for a disk to be there.
   */
  diskWrite?: boolean | 'standard';
  /** Show the joystick in port 1 as well, in green. */
  bothPorts?: boolean;
}

/** The test ROM: 256 KB. */
export function testRom(options: TestRomOptions = {}): Uint8Array<ArrayBuffer> {
  const rom = new Uint8Array(TEST_ROM_SIZE);
  const view = new DataView(rom.buffer);
  // The reset vectors (MC68000: vector 0 is the initial stack pointer,
  // vector 1 the initial program counter). The stack is never used; it
  // points into slow memory, which is there whatever the overlay does.
  view.setUint32(0, 0x00c1_0000);
  view.setUint32(4, ROM_BASE + ENTRY);
  const diskWrite = options.diskWrite === 'standard' ? 'standard' : options.diskWrite === true ? 'pattern' : null;
  const words =
    options.window !== undefined
      ? windowProgram(options.window.first, options.window.lines)
      : options.interlace === true
        ? interlaceProgram()
        : options.secondFire === true
          ? secondFireProgram()
          : options.resets === true
            ? resetProgram()
            : program(options.sound === true, diskWrite, options.bothPorts === true, options.diskLoad ?? 0);
  if (ENTRY + 2 * words.length > TRACK_IN_ROM) throw new Error('the program runs into the words of the track');
  words.forEach((word, index) => view.setUint16(ENTRY + 2 * index, word));
  if (diskWrite === 'standard') standardTrack().forEach((word, index) => view.setUint16(TRACK_IN_ROM + 2 * index, word));
  return rom;
}

/** What the joystick in port 2 does. */
export interface TestRomInput {
  up?: boolean;
  down?: boolean;
  left?: boolean;
  right?: boolean;
  fire?: boolean;
  /**
   * The raw key code the keyboard sent last, with bit 7 set for a key that
   * went up. Left out: nothing since the keyboard's power-up sequence,
   * which ends with $FE (HRM Appendix G).
   */
  lastKey?: number;
}

/** The byte that arrives in the serial data register for a key code: rotated left by one bit and inverted (HRM Appendix G). */
export function keyboardByte(code: number): number {
  const rotated = ((code << 1) | (code >> 7)) & 0xff;
  return ~rotated & 0xff;
}

/** The four bits the program makes of a joystick, see the top of this file. */
function stickBits(input: TestRomInput): number {
  const right = input.right === true;
  const left = input.left === true;
  let bits =
    (Number((input.down === true) !== right) << 0) |
    (Number(right) << 1) |
    (Number((input.up === true) !== left) << 2) |
    (Number(left) << 3);
  if (input.fire === true) bits ^= 0xf;
  return bits;
}

/**
 * The colour the test ROM shows for an input, as the red, green and blue of
 * a pixel on the screen. A component of the machine's 12-bit colour is
 * widened to 8 bits by multiplying with 17.
 */
export function testRomColour(input: TestRomInput = {}): [number, number, number] {
  const byte = keyboardByte(input.lastKey ?? 0xfe);
  return [stickBits(input) * 17, (byte >> 4) * 17, (byte & 0xf) * 17];
}

/** The colour of the variant that shows both ports: what the joysticks in port 1 and port 2 do. */
export function bothPortsColour(port1: TestRomInput, port2: TestRomInput & { lastKey?: number } = {}): [number, number, number] {
  return [stickBits(port2) * 17, stickBits(port1) * 17, (keyboardByte(port2.lastKey ?? 0xfe) & 0xf) * 17];
}
