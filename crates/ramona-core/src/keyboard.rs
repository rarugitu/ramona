//! The Amiga keyboard, as the computer sees it.
//!
//! An Amiga keyboard has its own processor. It scans the keys and sends one
//! byte per key press or release to the computer over two wires, KCLK and
//! KDAT. [`Keyboard`] models that processor from the outside: the levels it
//! drives on the two wires, how it reacts to the level the computer drives on
//! KDAT, and when. It does not know what is at the other end of the wires.
//! In the computer KDAT goes to the SP pin and KCLK to the CNT pin of the
//! 8520 that the system calls CIA-A (HRM 8, "The Keyboard"); connecting the
//! two models is the machine's job.
//!
//! # Sources
//!
//! - **HRM G**: Commodore-Amiga, "Amiga Hardware Reference Manual", 3rd
//!   edition, Appendix G, "Keyboard Interface" (book pages 357 to 364). This
//!   is the primary source, and the section headings quoted in the comments
//!   below are the headings of that appendix.
//! - **HRM 8**: the same manual, chapter 8, "Interface Hardware", section
//!   "The Keyboard" (book pages 251 to 254). It gives the size of the
//!   type-ahead buffer, which Appendix G does not.
//!
//! The text was read from an OCR copy. The timing diagrams and the numbers
//! used here were checked against scans of the printed pages (book pages 358,
//! 359 and 361); the key tables are discussed in the `keys` submodule.
//!
//! # The wires
//!
//! "Both signals are open-collector; there are pullup resistors in both the
//! keyboard (inside the keyboard microprocessor) and the computer" (HRM G).
//! A wire is high unless somebody pulls it low. [`Keyboard::kdat`] and
//! [`Keyboard::kclk`] are the levels the keyboard drives: `false` while it
//! pulls the wire low, `true` while it lets go. "KCLK is unidirectional and
//! always driven by the keyboard; KDAT is driven by both the keyboard and the
//! computer": the machine tells the keyboard what the computer drives on KDAT
//! with [`Keyboard::set_kdat_from_computer`]. The level on the KDAT wire
//! itself is the AND of the two.
//!
//! When the machine passes the levels on to the 8520, it has to give it the
//! level of KDAT before the rising edge of KCLK, because that edge is what
//! makes the chip take the bit. While it sends, the keyboard never changes
//! both of its outputs in the same colour clock. It may do so at the start
//! and at the end of a hard reset, when the computer is in reset as well.
//!
//! # The protocol in short
//!
//! All of this is HRM G, "Keyboard Communications", unless noted.
//!
//! - A byte is sent as eight bits. For each bit the keyboard sets KDAT, about
//!   20 microseconds later pulls KCLK low for about 20 microseconds, and
//!   keeps KDAT for about 20 more microseconds after KCLK has gone high. The
//!   computer takes the bit on the rising edge of KCLK (HRM 8, "How the
//!   keyboard data is received"). After the eighth bit the keyboard lets go
//!   of KDAT.
//! - "The KDAT line is active low": a 1 is a low level.
//! - "All codes transmitted to the computer are rotated one bit before
//!   transmission. The transmitted order is therefore 6-5-4-3-2-1-0-7."
//! - The computer answers each byte with a handshake: it pulls KDAT low, for
//!   at least 85 microseconds if it wants to work with every keyboard. The
//!   keyboard sends nothing further before the handshake.
//! - If no handshake comes within 143 milliseconds, the keyboard assumes that
//!   the computer is out of step by some bits. It sends single 1 bits, one
//!   every 143 milliseconds, until a handshake comes, then the code `$F9`,
//!   then the byte that was lost ("Out-of-Sync Condition").
//! - After power-on the keyboard synchronises in the same way, then reports
//!   the keys that are held down between the codes `$FD` and `$FE`
//!   ("Power-Up Sequence").
//!
//! # Time
//!
//! The unit of time is the colour clock of the machine: 3,546,895 Hz on a PAL
//! machine, about 0.2819 microseconds. [`Keyboard::advance`] takes a number
//! of colour clocks, and [`Keyboard::cycles_until_event`] returns one. The
//! manual gives all times in microseconds, milliseconds or seconds and calls
//! the short ones approximate ("about 20 microseconds"); each is converted
//! once, when the keyboard is created, by [`ticks_from_microseconds`], which
//! rounds to the nearest colour clock. The results for a PAL machine are in
//! [`Timing`]. A real keyboard runs from its own oscillator, not from the
//! computer's clock, so the two are not in a fixed phase on a real machine;
//! here they are, which makes the model deterministic.
//!
//! Inputs ([`Keyboard::set_kdat_from_computer`], [`Keyboard::key_down`],
//! [`Keyboard::key_up`]) take effect at once, between two ticks. After
//! `advance(n)` the outputs are the levels at the end of the n-th tick.
//!
//! # Power-on state
//!
//! [`Keyboard::new`] returns the keyboard at the moment its power comes on:
//! no key held, type-ahead buffer empty, Caps Lock LED off, reset output not
//! asserted, the computer's side of KDAT taken as high. It is not in step
//! with the computer and starts the power-up sequence at once: with
//! [`SELF_TEST_MICROSECONDS`] at zero, KDAT is already low for the first
//! synchronising bit.
//!
//! # What is not modelled
//!
//! - **A failing self-test.** The self-test always passes, so the code `$FC`
//!   is never sent and the Caps Lock LED never blinks an error.
//! - **Phantom keys.** HRM 8, "Limitations of the keyboard", describes how
//!   the key matrix confuses certain combinations of three keys and says that
//!   from the Amiga 500 on the controller holds such keys back. Here every
//!   key is independent of every other.
//!
//! # What the manual does not determine
//!
//! Every choice made here without support in the text is marked with an
//! `UNDOCUMENTED:` comment at the constant or at the place in the code that
//! implements it. Each one is the simplest behaviour consistent with the
//! text, and each is meant to be settled later by a test program on a real
//! machine.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

mod keys;

pub use keys::{KEY_TABLE, KeyInfo, RawKey, raw_key_from_code};

/// The colour clock of a PAL machine in hertz: the unit of time of
/// [`Keyboard::new`].
pub const PAL_COLOUR_CLOCK_HZ: u32 = 3_546_895;

/// The colour clock of an NTSC machine in hertz, for
/// [`Keyboard::with_config`].
pub const NTSC_COLOUR_CLOCK_HZ: u32 = 3_579_545;

/// Bit 7 of a transmitted key code: 0 for a key that went down, 1 for a key
/// that went up (HRM G, "Keycodes").
pub const KEY_UP_FLAG: u8 = 0x80;

/// "Reset warning. Ctrl-Amiga-Amiga has been hit - computer will be reset in
/// 10 seconds" (HRM G, "Special Codes"). Only sent with
/// [`ResetStyle::Warning`].
pub const CODE_RESET_WARNING: u8 = 0x78;

/// "Last key code bad, next code is the same code retransmitted (used when
/// keyboard and main unit get out of sync)" (HRM G, "Special Codes").
pub const CODE_LOST_SYNC: u8 = 0xF9;

/// "Keyboard output buffer overflow" (HRM G, "Special Codes").
pub const CODE_BUFFER_OVERFLOW: u8 = 0xFA;

/// "Keyboard selftest failed" (HRM G, "Special Codes"). Never sent by this
/// model, whose self-test always passes.
pub const CODE_SELF_TEST_FAILED: u8 = 0xFC;

/// "Initiate power-up key stream (keys pressed at powerup)" (HRM G, "Special
/// Codes").
pub const CODE_INITIATE_POWER_UP_STREAM: u8 = 0xFD;

/// "Terminate power-up key stream" (HRM G, "Special Codes").
pub const CODE_TERMINATE_POWER_UP_STREAM: u8 = 0xFE;

/// The number of key codes the keyboard can hold while the computer is not
/// taking them: "the keyboard microprocessor holds keys in a 10 keycode
/// type-ahead buffer" (HRM 8, "How the keyboard data is received").
///
/// UNDOCUMENTED: whether the code that is being transmitted counts as one of
/// the ten. Here it does: a code stays in the buffer until the computer has
/// acknowledged it, because it may have to be sent again.
pub const TYPE_AHEAD_CAPACITY: usize = 10;

/// How long the keyboard holds a data bit on KDAT before it pulls KCLK low:
/// "The keyboard processor sets the KDAT line about 20 microseconds before it
/// pulls KCLK low" (HRM G, "Keyboard Communications").
pub const DATA_SETUP_MICROSECONDS: u32 = 20;

/// How long KCLK stays low for each bit: "KCLK stays low for about 20
/// microseconds, then goes high again" (HRM G, "Keyboard Communications").
pub const CLOCK_LOW_MICROSECONDS: u32 = 20;

/// How long the keyboard keeps a data bit on KDAT after KCLK has gone high:
/// "The processor waits another 20 microseconds before changing KDAT" (HRM G,
/// "Keyboard Communications").
pub const CLOCK_HIGH_MICROSECONDS: u32 = 20;

/// How long the keyboard waits for a handshake, counted from the rising edge
/// of the last clock pulse: "If the handshake pulse does not arrive within
/// 143 ms of the last clock of the transmission, the keyboard will assume
/// that the computer is still waiting for the rest of the transmission and is
/// therefore out of sync" (HRM G, "Out-of-Sync Condition").
pub const HANDSHAKE_TIMEOUT_MICROSECONDS: u32 = 143_000;

/// How long the computer should hold KDAT low for a handshake: "Software MUST
/// pulse the line low for 85 microseconds to ensure compatibility with all
/// keyboard models" (HRM G, "Keyboard Communications"). The keyboard model
/// does not use this value: like the "hardware latch" the manual mentions, it
/// notices a pulse of any length. It is here for the computer's side and for
/// tests.
pub const COMPUTER_HANDSHAKE_MICROSECONDS: u32 = 85;

/// How long the reset output stays asserted at the least: "The keyboard Hard
/// Resets the Amiga by pulling KCLK low and starting a 500 millisecond timer"
/// (HRM G, "Hard Reset").
pub const HARD_RESET_MICROSECONDS: u32 = 500_000;

/// How long the computer may take to pull KDAT low after the second reset
/// warning code: "On the second reset warning code the Amiga must drive KDAT
/// low within 250 milliseconds, else the keyboard goes directly to Hard
/// Reset" (HRM G, "Reset Warning"). Only used with [`ResetStyle::Warning`].
pub const RESET_WARNING_ANSWER_MICROSECONDS: u32 = 250_000;

/// How long the computer may keep KDAT low after the second reset warning
/// code: "the Amiga has 10 full seconds to do emergency processing. [...] If
/// the Amiga fails to pull KDAT high within 10 seconds, Hard Reset is
/// asserted anyway" (HRM G, "Reset Warning"). Only used with
/// [`ResetStyle::Warning`].
pub const RESET_WARNING_GRACE_MICROSECONDS: u32 = 10_000_000;

/// The time from power-on, or from the end of a hard reset, to the first
/// synchronising bit.
///
/// UNDOCUMENTED: "The first thing the keyboard does on power-up is to perform
/// a self-test. This involves a ROM checksum test, simple RAM test, and
/// watchdog timer test" (HRM G, "Power-Up Sequence"). The manual does not say
/// how long that takes. Here it takes no time.
pub const SELF_TEST_MICROSECONDS: u32 = 0;

/// How long a keyboard that wants to send a reset warning waits for the
/// computer to let go of KDAT before it gives up and resets the computer at
/// once. Only used with [`ResetStyle::Warning`].
///
/// UNDOCUMENTED: the manual does not consider a computer that holds KDAT low
/// when Ctrl-Amiga-Amiga is pressed. A keyboard that waited without limit
/// could not reset a computer that has crashed in that state, so the wait is
/// limited, and the limit chosen is the one the manual gives for a handshake.
pub const RESET_WARNING_LINE_FREE_MICROSECONDS: u32 = HANDSHAKE_TIMEOUT_MICROSECONDS;

/// Converts a time in microseconds to colour clocks of a machine whose colour
/// clock runs at `colour_clock_hz`, rounded to the nearest colour clock
/// (halves round up). A result too large for a `u32` becomes `u32::MAX`.
///
/// For a PAL machine: 20 microseconds are 70.94 colour clocks and become 71;
/// 143 milliseconds are 507,205.99 and become 507,206.
pub const fn ticks_from_microseconds(microseconds: u32, colour_clock_hz: u32) -> u32 {
    let ticks = (microseconds as u64 * colour_clock_hz as u64 + 500_000) / 1_000_000;
    if ticks > u32::MAX as u64 {
        u32::MAX
    } else {
        ticks as u32
    }
}

/// The times the keyboard works with, in colour clocks.
///
/// Each field is the constant of the same name in microseconds, converted by
/// [`ticks_from_microseconds`]. The values in the field descriptions are
/// those of a PAL machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// [`DATA_SETUP_MICROSECONDS`]: 71.
    pub data_setup: u32,
    /// [`CLOCK_LOW_MICROSECONDS`]: 71.
    pub clock_low: u32,
    /// [`CLOCK_HIGH_MICROSECONDS`]: 71.
    pub clock_high: u32,
    /// [`HANDSHAKE_TIMEOUT_MICROSECONDS`]: 507,206.
    pub handshake_timeout: u32,
    /// [`HARD_RESET_MICROSECONDS`]: 1,773,448.
    pub hard_reset: u32,
    /// [`RESET_WARNING_ANSWER_MICROSECONDS`]: 886,724.
    pub reset_warning_answer: u32,
    /// [`RESET_WARNING_GRACE_MICROSECONDS`]: 35,468,950.
    pub reset_warning_grace: u32,
    /// [`RESET_WARNING_LINE_FREE_MICROSECONDS`]: 507,206.
    pub reset_warning_line_free: u32,
    /// [`SELF_TEST_MICROSECONDS`]: 0.
    pub self_test: u32,
}

impl Timing {
    /// The times for a machine whose colour clock runs at `colour_clock_hz`.
    ///
    /// Every time but the self-test is at least one colour clock, whatever
    /// the frequency, so that the keyboard always makes progress.
    pub const fn for_colour_clock(colour_clock_hz: u32) -> Timing {
        const fn at_least_one(microseconds: u32, hz: u32) -> u32 {
            let ticks = ticks_from_microseconds(microseconds, hz);
            if ticks == 0 { 1 } else { ticks }
        }
        let hz = colour_clock_hz;
        Timing {
            data_setup: at_least_one(DATA_SETUP_MICROSECONDS, hz),
            clock_low: at_least_one(CLOCK_LOW_MICROSECONDS, hz),
            clock_high: at_least_one(CLOCK_HIGH_MICROSECONDS, hz),
            handshake_timeout: at_least_one(HANDSHAKE_TIMEOUT_MICROSECONDS, hz),
            hard_reset: at_least_one(HARD_RESET_MICROSECONDS, hz),
            reset_warning_answer: at_least_one(RESET_WARNING_ANSWER_MICROSECONDS, hz),
            reset_warning_grace: at_least_one(RESET_WARNING_GRACE_MICROSECONDS, hz),
            reset_warning_line_free: at_least_one(RESET_WARNING_LINE_FREE_MICROSECONDS, hz),
            self_test: ticks_from_microseconds(SELF_TEST_MICROSECONDS, hz),
        }
    }
}

/// What the keyboard does when Ctrl and both Amiga keys are held down.
///
/// The manual describes one procedure, in two sections, and says of each to
/// which keyboards it applies:
///
/// - "Reset Warning": "This feature is available on some A1000 and A2000
///   keyboards. You cannot rely on this feature for all Amigas."
/// - "Hard Reset": "Hard Reset happens after Reset Warning. Valid for all
///   keyboards except the Amiga 500."
///
/// It does not say what the Amiga 500 does instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetStyle {
    /// The Amiga 500. The keyboard resets the computer as soon as the three
    /// keys are down: [`Keyboard::reset_asserted`] becomes true, stays true
    /// for 500 milliseconds and for as long as the three keys are held, and
    /// then the keyboard starts again as after power-on.
    ///
    /// UNDOCUMENTED: all of this, because the manual excludes the Amiga 500
    /// from both sections. The choices: no reset warning is sent (the manual
    /// offers it only for "some A1000 and A2000 keyboards"); a transmission
    /// in progress is abandoned at once; the timing is that of "Hard Reset";
    /// and KCLK is not pulled low, the reset being a signal of its own
    /// (the "Hard Reset" section, which resets through KCLK, is the one that
    /// is not valid for the Amiga 500).
    A500,
    /// Keyboards with the reset warning, as "Reset Warning" and "Hard Reset"
    /// describe it: the keyboard sends the code `$78` twice, gives the
    /// computer up to ten seconds, and then pulls KCLK low for at least 500
    /// milliseconds. [`Keyboard::reset_asserted`] is true while it does: on
    /// such a machine "circuitry on the Amiga motherboard detects the 500
    /// millisecond KCLK pulse".
    ///
    /// The steps and the choices made where the manual is silent are
    /// described at [`Keyboard::key_down`].
    Warning,
}

/// What the keyboard is doing at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The self-test after power-on. Timed.
    SelfTest,
    /// Nothing is being sent. Both lines are released.
    Idle,
    /// A bit is on KDAT, KCLK is still high. Timed.
    DataSetup,
    /// KCLK is low. Timed.
    ClockLow,
    /// KCLK is high again, the bit is still on KDAT. Timed.
    ClockHigh,
    /// All bits are out, KDAT is released, the keyboard waits for the
    /// handshake. Timed.
    AwaitHandshake,
    /// A reset warning code is due, but the computer holds KDAT low. Timed.
    WarningAwaitLineFree,
    /// The second reset warning code is out; the computer must pull KDAT
    /// low. Timed.
    WarningAwaitLow,
    /// The computer has pulled KDAT low after the second reset warning code;
    /// the keyboard waits for it to let go. Timed.
    WarningAwaitHigh,
    /// The reset output is asserted and its minimum time is running. Timed.
    HardReset,
    /// The reset output is asserted, the minimum time is over, and the three
    /// reset keys are still held.
    HardResetHeld,
}

/// What the bits on the wire belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    /// Nothing is on the wire.
    None,
    /// A single 1 bit, sent to get in step with the computer.
    SyncBit,
    /// The code `$F9`.
    LostSync,
    /// The code `$FD`.
    InitiateStream,
    /// A key of the power-up key stream.
    StreamKey,
    /// The code `$FE`.
    TerminateStream,
    /// The code at the front of the type-ahead buffer.
    Buffered,
    /// The first reset warning code.
    FirstWarning,
    /// The second reset warning code.
    SecondWarning,
}

/// How far the power-up sequence has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartUp {
    /// Not yet in step with the computer.
    Synchronising,
    /// In step; `$FD` is to be sent.
    Initiate,
    /// The keys in `stream_keys` are to be sent.
    Keys,
    /// `$FE` is to be sent.
    Terminate,
    /// The sequence is over.
    Done,
}

/// How far a reset warning has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Warning {
    /// No reset warning is in progress.
    Off,
    /// The first `$78` is to be sent, or is on the wire.
    First,
    /// The second `$78` is to be sent, or is on the wire, or has been sent.
    Second,
}

/// The keyboard of an Amiga: its controller, seen from the computer.
///
/// See the [module documentation](self) for the protocol, the unit of time
/// and the power-on state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyboard {
    /// The times, in colour clocks. Never changes after construction.
    timing: Timing,
    /// Never changes after construction.
    reset_style: ResetStyle,
    phase: Phase,
    /// Colour clocks until the current phase ends by itself. Zero in the
    /// phases that are not timed.
    timer: u32,
    frame: Frame,
    /// The bits still to be put on KDAT, the next one in bit 7.
    shift: u8,
    /// The number of bits of the frame whose clock pulse has not ended yet.
    bits_left: u8,
    /// The level the keyboard drives on KDAT.
    kdat_out: bool,
    /// The level the keyboard drives on KCLK.
    kclk_out: bool,
    /// The level the computer drives on KDAT.
    kdat_in: bool,
    /// The computer has pulled KDAT low since the last clock pulse of the
    /// frame.
    handshake: bool,
    start_up: StartUp,
    /// The keys still to be reported in the power-up key stream, one bit per
    /// raw key code.
    stream_keys: u128,
    warning: Warning,
    /// The code `$F9` is to be sent before anything else.
    lost_sync: bool,
    /// The keys that are held down, one bit per raw key code.
    held: u128,
    /// The type-ahead buffer, the oldest code first. One element more than
    /// [`TYPE_AHEAD_CAPACITY`], for the overflow code.
    buffer: [u8; TYPE_AHEAD_CAPACITY + 1],
    /// The number of codes in `buffer`.
    buffered: u8,
    /// `buffer` contains the overflow code.
    overflow_queued: bool,
    caps_lock_led: bool,
    reset_asserted: bool,
}

impl Default for Keyboard {
    fn default() -> Self {
        Keyboard::new()
    }
}

impl Keyboard {
    /// A keyboard of an Amiga 500 at power-on, on a PAL machine: time is
    /// counted in colour clocks of [`PAL_COLOUR_CLOCK_HZ`].
    ///
    /// The power-on state is described in the [module documentation](self).
    pub fn new() -> Keyboard {
        Keyboard::with_config(PAL_COLOUR_CLOCK_HZ, ResetStyle::A500)
    }

    /// A keyboard at power-on, for a machine whose colour clock runs at
    /// `colour_clock_hz`, with the given behaviour on Ctrl-Amiga-Amiga.
    pub fn with_config(colour_clock_hz: u32, reset_style: ResetStyle) -> Keyboard {
        let mut keyboard = Keyboard::unpowered(
            Timing::for_colour_clock(colour_clock_hz),
            reset_style,
            0,
            true,
        );
        keyboard.settle();
        keyboard
    }

    /// The state at the very start of the power-up sequence. `held` and
    /// `kdat_in` are facts about the outside world and are taken over.
    fn unpowered(timing: Timing, reset_style: ResetStyle, held: u128, kdat_in: bool) -> Keyboard {
        Keyboard {
            timing,
            reset_style,
            phase: Phase::SelfTest,
            timer: timing.self_test,
            frame: Frame::None,
            shift: 0,
            bits_left: 0,
            kdat_out: true,
            kclk_out: true,
            kdat_in,
            handshake: false,
            start_up: StartUp::Synchronising,
            stream_keys: 0,
            warning: Warning::Off,
            lost_sync: false,
            held,
            buffer: [0; TYPE_AHEAD_CAPACITY + 1],
            buffered: 0,
            overflow_queued: false,
            caps_lock_led: false,
            reset_asserted: false,
        }
    }

    /// Switches the keyboard's power off and on again.
    ///
    /// The keyboard starts its power-up sequence from the beginning, as
    /// [`Keyboard::new`] does. Two things survive, because they are not part
    /// of the keyboard's memory: the keys that are held down, which the
    /// power-up key stream will report, and the level the computer drives on
    /// KDAT. The machine calls this when the emulated computer is switched
    /// off and on, since the keyboard takes its power from the computer.
    pub fn power_on(&mut self) {
        *self = Keyboard::unpowered(self.timing, self.reset_style, self.held, self.kdat_in);
        self.settle();
    }

    /// The times this keyboard works with, in colour clocks.
    pub fn timing(&self) -> Timing {
        self.timing
    }

    /// What this keyboard does on Ctrl-Amiga-Amiga.
    pub fn reset_style(&self) -> ResetStyle {
        self.reset_style
    }

    // ----- The wires -----

    /// The level the keyboard drives on KDAT: `false` while it pulls the wire
    /// low, `true` while it lets go.
    ///
    /// "The KDAT line is active low; that is, a high level (+5V) is
    /// interpreted as 0, and a low level (0V) is interpreted as 1" (HRM G,
    /// "Keyboard Communications").
    pub fn kdat(&self) -> bool {
        self.kdat_out
    }

    /// The level the keyboard drives on KCLK: `false` during a clock pulse,
    /// `true` otherwise. The computer takes the data bit on the change from
    /// `false` to `true`.
    ///
    /// With [`ResetStyle::Warning`], KCLK is also low for the whole of a hard
    /// reset.
    pub fn kclk(&self) -> bool {
        self.kclk_out
    }

    /// Tells the keyboard which level the computer drives on KDAT: `false`
    /// while the computer pulls the wire low. In the machine this is the SP
    /// output of CIA-A.
    ///
    /// Pulling the wire low after a byte has been sent is the handshake.
    /// "The handshake detection on the keyboard end will typically use a
    /// hardware latch. The keyboard must be able to detect pulses greater
    /// than or equal to 1 microsecond" (HRM G, "Keyboard Communications"):
    /// the model notices a pulse of any length, even one that ends before the
    /// next call of [`Keyboard::advance`].
    ///
    /// UNDOCUMENTED: from when on a handshake counts, and whether the latch
    /// reacts to an edge or to a level. Here the keyboard looks at the level,
    /// from the rising edge of the eighth clock pulse on, which is the moment
    /// "the computer has received the eighth bit". So a computer that already
    /// holds KDAT low at that moment has given its handshake, and so has one
    /// that pulls it low during the 20 microseconds in which the keyboard
    /// still holds the last bit. What the computer does with KDAT at any
    /// other time is ignored.
    ///
    /// UNDOCUMENTED: what the keyboard does when the handshake has come but
    /// the computer keeps KDAT low. "Before the transmission starts, both
    /// KCLK and KDAT are high" (HRM G, "Keyboard Communications"), so here
    /// the keyboard does not start the next byte until the computer has let
    /// go, however long that takes, and then starts it at once. The single
    /// bits sent to get in step do not wait for that: a keyboard that is out
    /// of step cannot know what the computer is doing.
    pub fn set_kdat_from_computer(&mut self, level: bool) {
        self.kdat_in = level;
        if !level && self.listening_for_handshake() {
            self.handshake = true;
        }
        self.settle();
    }

    /// Whether the keyboard is resetting the computer.
    ///
    /// Becomes true when the user has pressed Ctrl and both Amiga keys (with
    /// [`ResetStyle::Warning`]: when the reset warning is over). It stays
    /// true for at least [`HARD_RESET_MICROSECONDS`] and until at least one
    /// of the three keys has been released: "When one or more of the keys is
    /// released and 500 milliseconds have passed, the keyboard will release
    /// KCLK. 500 milliseconds is the minimum time KCLK must be held low. The
    /// maximum KCLK time depends on how long the user holds the three reset
    /// keys down" (HRM G, "Hard Reset"). The machine holds the computer in
    /// reset while this is true. When it becomes false again the keyboard has
    /// started its power-up sequence from the beginning: "After releasing
    /// KCLK, the keyboard jumps to its start-up code (internal RESET). This
    /// will initialize the keyboard in the same way as cold power-on. NOTE:
    /// The keyboard must resend the powerup key stream!"
    pub fn reset_asserted(&self) -> bool {
        self.reset_asserted
    }

    /// Whether the LED in the Caps Lock key is lit.
    pub fn caps_lock_led(&self) -> bool {
        self.caps_lock_led
    }

    // ----- The keys -----

    /// Whether `key` is held down, as far as the keyboard has been told.
    pub fn is_key_down(&self, key: RawKey) -> bool {
        self.held & mask(key) != 0
    }

    /// The user pushes `key` down.
    ///
    /// A key that is already down is ignored, so the host's automatic key
    /// repeat does no harm. (The Amiga repeats keys in the computer, not in
    /// the keyboard.)
    ///
    /// **Ordinary keys.** The key's raw key code goes into the type-ahead
    /// buffer and is sent when its turn comes. If the buffer already holds
    /// [`TYPE_AHEAD_CAPACITY`] codes, the event is lost and the keyboard
    /// reports that with [`CODE_BUFFER_OVERFLOW`].
    ///
    /// UNDOCUMENTED: the manual names the overflow code and says nothing
    /// else about it. Here the code is put behind the ten buffered codes, in
    /// the place of the first event that was lost, and at most one overflow
    /// code waits in the buffer at any time: events lost while it waits are
    /// lost without a second report.
    ///
    /// **Caps Lock.** "This key is different from all the others in that it
    /// generates a keycode only when it is pushed down, never when it is
    /// released. However, the up/down bit is still used. When pushing the
    /// Caps Lock key turns on the Caps Lock LED, the up/down bit will be 0;
    /// when pushing Caps Lock shuts off the LED, the up/down bit will be 1"
    /// (HRM G, "Caps Lock Key").
    ///
    /// UNDOCUMENTED: if the code of a Caps Lock press is lost to a full
    /// buffer, the LED does not change either, so that the LED and the
    /// computer's idea of it stay the same.
    ///
    /// **Before the keyboard is in step with the computer** (from power-on to
    /// the first handshake) nothing is put into the buffer. The keyboard only
    /// notes which keys are down; those that still are when the handshake
    /// comes are reported in the power-up key stream. From that moment on
    /// events go into the buffer and are sent after the stream.
    ///
    /// UNDOCUMENTED: the manual does not say what happens to key events
    /// during the power-up sequence. Two consequences of the choice made
    /// here: a Caps Lock key that is down at power-on is reported in the
    /// stream like any other key, as "down", although the LED stays off; and
    /// a Caps Lock press while the stream is being sent lights the LED only
    /// until the end of the stream, where "the Caps Lock LED is shut off".
    ///
    /// **Ctrl and both Amiga keys.** When this press completes the
    /// combination, its key code is not sent. With [`ResetStyle::A500`] the
    /// keyboard resets the computer at once: see
    /// [`Keyboard::reset_asserted`]. With [`ResetStyle::Warning`] it goes
    /// through the steps of HRM G, "Reset Warning":
    ///
    /// 1. "The keyboard responds to this input by syncing up any pending
    ///    transmit operations." A byte that is on the wire is finished and
    ///    its handshake awaited.
    /// 2. It sends [`CODE_RESET_WARNING`]. "The Amiga must handshake to the
    ///    first code like any normal keystroke, else the keyboard goes
    ///    directly to Hard Reset."
    /// 3. It sends [`CODE_RESET_WARNING`] again. "On the second reset warning
    ///    code the Amiga must drive KDAT low within 250 milliseconds, else
    ///    the keyboard goes directly to Hard Reset."
    /// 4. "If all the tests are passed, the Amiga has 10 full seconds to do
    ///    emergency processing. When the Amiga pulls KDAT high again, the
    ///    keyboard finally asserts hard reset. If the Amiga fails to pull
    ///    KDAT high within 10 seconds, Hard Reset is asserted anyway."
    ///
    /// UNDOCUMENTED, all for [`ResetStyle::Warning`]: the codes that wait in
    /// the type-ahead buffer are not sent first, only the byte on the wire is
    /// finished. If that byte gets no handshake in time, the keyboard goes to
    /// hard reset. If the keyboard is not in step with the computer when the
    /// keys are pressed (during the power-up synchronisation, or while it
    /// recovers from a missed handshake), it goes to hard reset at once: a
    /// computer that does not answer cannot be warned. The 250 milliseconds
    /// count from the rising edge of the last clock pulse, and the ten
    /// seconds from the moment the computer pulls KDAT low. Releasing the
    /// keys during the warning does not call it off. Key events during the
    /// warning are not put into the buffer. See also
    /// [`RESET_WARNING_LINE_FREE_MICROSECONDS`].
    ///
    /// UNDOCUMENTED, for both styles: the combination works at any time,
    /// also during the power-up sequence, and it is the press that completes
    /// it that counts. Keys that are still held when the keyboard starts
    /// again do not reset the computer a second time.
    pub fn key_down(&mut self, key: RawKey) {
        let bit = mask(key);
        if self.held & bit != 0 {
            return;
        }
        self.held |= bit;
        if bit & RESET_KEYS != 0 && self.reset_keys_held() && !self.resetting() {
            self.begin_reset();
        } else if self.accepts_key_events() {
            if key == RawKey::CapsLock {
                let lit = !self.caps_lock_led;
                let flag = if lit { 0 } else { KEY_UP_FLAG };
                if self.enqueue(key.code() | flag) {
                    self.caps_lock_led = lit;
                }
            } else {
                self.enqueue(key.code());
            }
        }
        self.settle();
    }

    /// The user lets go of `key`.
    ///
    /// A key that is not down is ignored. Otherwise the key's raw key code
    /// plus [`KEY_UP_FLAG`] goes into the type-ahead buffer, under the same
    /// conditions as for [`Keyboard::key_down`]. Caps Lock sends nothing when
    /// it is released (HRM G, "Caps Lock Key").
    ///
    /// Letting go of Ctrl or of an Amiga key ends a hard reset whose 500
    /// milliseconds are over: see [`Keyboard::reset_asserted`].
    pub fn key_up(&mut self, key: RawKey) {
        let bit = mask(key);
        if self.held & bit == 0 {
            return;
        }
        self.held &= !bit;
        if key != RawKey::CapsLock && self.accepts_key_events() {
            self.enqueue(key.code() | KEY_UP_FLAG);
        }
        self.settle();
    }

    // ----- Time -----

    /// Lets `colour_clocks` colour clocks pass.
    ///
    /// The result is the same whether the time passes in one call or in
    /// many.
    pub fn advance(&mut self, colour_clocks: u32) {
        let mut left = colour_clocks;
        while left > 0 && self.timed() {
            let step = left.min(self.timer);
            self.timer -= step;
            left -= step;
            self.settle();
        }
    }

    /// The number of colour clocks until the keyboard next does something by
    /// itself, or `None` if it will do nothing until an input changes.
    ///
    /// The outputs ([`Keyboard::kdat`], [`Keyboard::kclk`],
    /// [`Keyboard::reset_asserted`], [`Keyboard::caps_lock_led`]) do not
    /// change during an [`advance`](Keyboard::advance) by fewer colour clocks
    /// than this, so the machine may skip that far in one step. Not every
    /// event changes an output. The value is never zero.
    pub fn cycles_until_event(&self) -> Option<u32> {
        if self.timed() { Some(self.timer) } else { None }
    }

    // ----- The state machine -----

    /// Whether the current phase ends by itself after `timer` colour clocks.
    fn timed(&self) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::HardResetHeld)
    }

    /// Whether a low level from the computer on KDAT counts as an answer
    /// now: from the rising edge of the last clock pulse of a frame until the
    /// answer has been dealt with.
    fn listening_for_handshake(&self) -> bool {
        match self.phase {
            Phase::ClockHigh => self.bits_left == 0,
            Phase::AwaitHandshake | Phase::WarningAwaitLow => true,
            _ => false,
        }
    }

    fn reset_keys_held(&self) -> bool {
        self.held & RESET_KEYS == RESET_KEYS
    }

    /// Whether a reset warning or a hard reset is in progress.
    fn resetting(&self) -> bool {
        self.warning != Warning::Off
            || matches!(self.phase, Phase::HardReset | Phase::HardResetHeld)
    }

    /// Whether key events go into the type-ahead buffer.
    fn accepts_key_events(&self) -> bool {
        self.start_up != StartUp::Synchronising && !self.resetting()
    }

    /// Does everything that is due at the present moment. After this, a
    /// timed phase has a timer above zero.
    fn settle(&mut self) {
        while self.step() {}
    }

    /// Does one thing that is due at the present moment. Returns whether
    /// there was one.
    fn step(&mut self) -> bool {
        match self.phase {
            Phase::Idle => return self.start_next_frame(),
            Phase::HardResetHeld => {
                if self.reset_keys_held() {
                    return false;
                }
                // HRM G, "Hard Reset": "After releasing KCLK, the keyboard
                // jumps to its start-up code".
                self.power_on_in_place();
            }
            Phase::AwaitHandshake if self.handshake => self.frame_acknowledged(),
            Phase::WarningAwaitLow if self.handshake => {
                // UNDOCUMENTED: the ten seconds count from here.
                self.phase = Phase::WarningAwaitHigh;
                self.timer = self.timing.reset_warning_grace;
            }
            Phase::WarningAwaitHigh if self.kdat_in => self.enter_hard_reset(),
            Phase::WarningAwaitLineFree if self.kdat_in => {
                self.phase = Phase::Idle;
                self.timer = 0;
            }
            _ if self.timer == 0 => self.phase_timed_out(),
            _ => return false,
        }
        true
    }

    /// The timer of a timed phase has run out.
    fn phase_timed_out(&mut self) {
        match self.phase {
            Phase::SelfTest => self.start_sync_bit(),
            Phase::DataSetup => {
                self.kclk_out = false;
                self.phase = Phase::ClockLow;
                self.timer = self.timing.clock_low;
            }
            Phase::ClockLow => {
                self.kclk_out = true;
                self.bits_left -= 1;
                self.phase = Phase::ClockHigh;
                self.timer = self.timing.clock_high;
                if self.bits_left == 0 {
                    // The computer has the last bit now. From here on a low
                    // level from the computer is its answer; a level that is
                    // low already counts (see `set_kdat_from_computer`).
                    self.handshake = !self.kdat_in;
                }
            }
            Phase::ClockHigh if self.bits_left > 0 => self.put_next_bit(),
            Phase::ClockHigh => {
                // HRM G, "Keyboard Communications": "After the end of the
                // last KCLK pulse, the keyboard pulls KDAT high again."
                self.kdat_out = true;
                // The waiting times count from the rising edge of the last
                // clock pulse, which is `clock_high` ago.
                let (phase, limit) = if self.frame == Frame::SecondWarning {
                    (Phase::WarningAwaitLow, self.timing.reset_warning_answer)
                } else {
                    (Phase::AwaitHandshake, self.timing.handshake_timeout)
                };
                self.phase = phase;
                self.timer = limit.saturating_sub(self.timing.clock_high);
            }
            Phase::AwaitHandshake => {
                if self.warning != Warning::Off {
                    // HRM G, "Reset Warning": "The Amiga must handshake to
                    // the first code like any normal keystroke, else the
                    // keyboard goes directly to Hard Reset."
                    // UNDOCUMENTED: the same holds for the byte that was on
                    // the wire when the keys were pressed.
                    self.enter_hard_reset();
                } else {
                    // HRM G, "Out-of-Sync Condition": "In this mode, the
                    // keyboard clocks out a 1 and waits for a handshake
                    // pulse. If none arrives within 143 ms, it clocks out
                    // another 1 and waits again."
                    self.start_sync_bit();
                }
            }
            Phase::WarningAwaitLineFree | Phase::WarningAwaitLow | Phase::WarningAwaitHigh => {
                self.enter_hard_reset();
            }
            Phase::HardReset => {
                // The minimum time is over. `step` ends the reset as soon as
                // one of the three keys is up.
                self.phase = Phase::HardResetHeld;
            }
            Phase::Idle | Phase::HardResetHeld => {}
        }
    }

    /// In the idle phase: puts the first bit of the next byte on the wire, if
    /// there is a byte to send and the computer lets the keyboard. Returns
    /// whether the phase changed.
    fn start_next_frame(&mut self) -> bool {
        let Some((frame, code)) = self.next_frame() else {
            return false;
        };
        if !self.kdat_in {
            // "Before the transmission starts, both KCLK and KDAT are high."
            if self.warning == Warning::Off {
                return false;
            }
            // See RESET_WARNING_LINE_FREE_MICROSECONDS.
            self.phase = Phase::WarningAwaitLineFree;
            self.timer = self.timing.reset_warning_line_free;
            return true;
        }
        self.frame = frame;
        // HRM G, "Keyboard Communications": "All codes transmitted to the
        // computer are rotated one bit before transmission. The transmitted
        // order is therefore 6-5-4-3-2-1-0-7."
        self.shift = code.rotate_left(1);
        self.bits_left = 8;
        self.put_next_bit();
        true
    }

    /// The byte the keyboard would send next, and what it is.
    fn next_frame(&self) -> Option<(Frame, u8)> {
        if self.warning == Warning::First {
            return Some((Frame::FirstWarning, CODE_RESET_WARNING));
        }
        if self.warning == Warning::Second {
            return Some((Frame::SecondWarning, CODE_RESET_WARNING));
        }
        if self.lost_sync {
            // HRM G, "Out-of-Sync Condition": "It does this by transmitting
            // a lost sync code (value $F9 = 11111001) to the computer. Then
            // it retransmits the code that had been garbled." The code that
            // was garbled is whatever the lines below select: nothing has
            // been taken off any list since it was sent.
            return Some((Frame::LostSync, CODE_LOST_SYNC));
        }
        match self.start_up {
            StartUp::Synchronising => None,
            StartUp::Initiate => Some((Frame::InitiateStream, CODE_INITIATE_POWER_UP_STREAM)),
            // UNDOCUMENTED: the order of the keys in the power-up key
            // stream. Here they are sent in ascending order of their codes.
            StartUp::Keys => Some((Frame::StreamKey, self.stream_keys.trailing_zeros() as u8)),
            StartUp::Terminate => Some((Frame::TerminateStream, CODE_TERMINATE_POWER_UP_STREAM)),
            StartUp::Done if self.buffered > 0 => Some((Frame::Buffered, self.buffer[0])),
            StartUp::Done => None,
        }
    }

    /// Puts the next bit of `shift` on KDAT.
    fn put_next_bit(&mut self) {
        // "The KDAT line is active low": a 1 is a low level.
        self.kdat_out = self.shift & 0x80 == 0;
        self.shift <<= 1;
        self.phase = Phase::DataSetup;
        self.timer = self.timing.data_setup;
    }

    /// Starts a single 1 bit, to get in step with the computer.
    fn start_sync_bit(&mut self) {
        self.frame = Frame::SyncBit;
        self.shift = 0x80;
        self.bits_left = 1;
        self.put_next_bit();
    }

    /// The computer has answered the frame on the wire.
    fn frame_acknowledged(&mut self) {
        match self.frame {
            Frame::SyncBit => {
                if self.start_up == StartUp::Synchronising {
                    // HRM G, "Power-Up Sequence": "Warning: The keyboard
                    // must not transmit a lost sync code after
                    // re-synchronizing due to a power-up or restart; only
                    // after re-synchronizing due to a handshake time-out."
                    //
                    // "If the self-test succeeds, then the keyboard will
                    // proceed to transmit any keys that are currently down."
                    // The keys that are down now are the ones reported.
                    self.stream_keys = self.held;
                    self.start_up = StartUp::Initiate;
                } else {
                    self.lost_sync = true;
                }
            }
            Frame::LostSync => self.lost_sync = false,
            Frame::InitiateStream => self.advance_stream(),
            Frame::StreamKey => {
                // Take the key just sent, the lowest, off the list.
                self.stream_keys &= self.stream_keys - 1;
                self.advance_stream();
            }
            Frame::TerminateStream => {
                // HRM G, "Power-Up Sequence": "Finally, the Caps Lock LED is
                // shut off. This marks the end of the start-up sequence, and
                // normal processing commences."
                self.caps_lock_led = false;
                self.start_up = StartUp::Done;
            }
            Frame::Buffered => self.dequeue(),
            Frame::FirstWarning => self.warning = Warning::Second,
            // The second warning code is not followed by a handshake but by
            // the phases `WarningAwaitLow` and `WarningAwaitHigh`.
            Frame::SecondWarning | Frame::None => {}
        }
        self.frame = Frame::None;
        self.handshake = false;
        self.phase = Phase::Idle;
        self.timer = 0;
    }

    /// After `$FD` or a key of the power-up key stream: what comes next.
    fn advance_stream(&mut self) {
        self.start_up = if self.stream_keys == 0 {
            StartUp::Terminate
        } else {
            StartUp::Keys
        };
    }

    /// Ctrl and both Amiga keys have just come to be held together.
    fn begin_reset(&mut self) {
        // Not in step with the computer: the self-test is running, or the
        // keyboard is clocking out single bits.
        let out_of_step = self.phase == Phase::SelfTest || self.frame == Frame::SyncBit;
        if self.reset_style == ResetStyle::A500 || out_of_step {
            self.enter_hard_reset();
        } else {
            // A byte on the wire is finished first; `next_frame` then
            // selects the warning code before anything else.
            self.warning = Warning::First;
        }
    }

    /// HRM G, "Hard Reset": "The keyboard Hard Resets the Amiga by pulling
    /// KCLK low and starting a 500 millisecond timer."
    fn enter_hard_reset(&mut self) {
        self.warning = Warning::Off;
        self.frame = Frame::None;
        self.shift = 0;
        self.bits_left = 0;
        self.handshake = false;
        self.kdat_out = true;
        // The KCLK pulse is "valid for all keyboards except the Amiga 500":
        // see `ResetStyle::A500`.
        self.kclk_out = self.reset_style == ResetStyle::A500;
        self.reset_asserted = true;
        self.phase = Phase::HardReset;
        self.timer = self.timing.hard_reset;
    }

    /// Starts the power-up sequence from the beginning, without a `settle`
    /// of its own: for use inside `step`.
    fn power_on_in_place(&mut self) {
        *self = Keyboard::unpowered(self.timing, self.reset_style, self.held, self.kdat_in);
    }

    // ----- The type-ahead buffer -----

    /// Puts `code` into the type-ahead buffer. Returns whether there was
    /// room. If there was not, the overflow code is put behind the buffered
    /// codes, unless one is there already.
    fn enqueue(&mut self, code: u8) -> bool {
        let buffered = usize::from(self.buffered);
        let key_codes = buffered - usize::from(self.overflow_queued);
        if key_codes < TYPE_AHEAD_CAPACITY {
            self.buffer[buffered] = code;
            self.buffered += 1;
            true
        } else {
            if !self.overflow_queued {
                self.buffer[buffered] = CODE_BUFFER_OVERFLOW;
                self.buffered += 1;
                self.overflow_queued = true;
            }
            false
        }
    }

    /// Takes the oldest code out of the type-ahead buffer.
    fn dequeue(&mut self) {
        let buffered = usize::from(self.buffered);
        if buffered == 0 {
            return;
        }
        // No key code equals the overflow code: key codes with the key-up
        // flag end at $E7.
        if self.buffer[0] == CODE_BUFFER_OVERFLOW {
            self.overflow_queued = false;
        }
        self.buffer.copy_within(1..buffered, 0);
        self.buffer[buffered - 1] = 0;
        self.buffered -= 1;
    }
}

/// The three keys that reset the computer when held together: "The user
/// initiates Reset Warning by simultaneously pressing the Ctrl key and the two
/// Amiga keys" (HRM G, "Reset Warning").
const RESET_KEYS: u128 = mask(RawKey::Control) | mask(RawKey::AmigaLeft) | mask(RawKey::AmigaRight);

/// The bit of `key` in a set of keys.
const fn mask(key: RawKey) -> u128 {
    1 << key.code()
}

// ----- A saved state -----

impl Keyboard {
    /// Writes the keyboard into a saved state: its lines, the frame it is
    /// sending, the keys that are down and the codes that wait.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            // The timing and the way of resetting follow from the
            // configuration.
            timing: _,
            reset_style: _,
            phase,
            timer,
            frame,
            shift,
            bits_left,
            kdat_out,
            kclk_out,
            kdat_in,
            handshake,
            start_up,
            stream_keys,
            warning,
            lost_sync,
            held,
            buffer,
            buffered,
            overflow_queued,
            caps_lock_led,
            reset_asserted,
        } = self;
        w.u8(match phase {
            Phase::SelfTest => 0,
            Phase::Idle => 1,
            Phase::DataSetup => 2,
            Phase::ClockLow => 3,
            Phase::ClockHigh => 4,
            Phase::AwaitHandshake => 5,
            Phase::WarningAwaitLineFree => 6,
            Phase::WarningAwaitLow => 7,
            Phase::WarningAwaitHigh => 8,
            Phase::HardReset => 9,
            Phase::HardResetHeld => 10,
        });
        w.u32(*timer);
        w.u8(match frame {
            Frame::None => 0,
            Frame::SyncBit => 1,
            Frame::LostSync => 2,
            Frame::InitiateStream => 3,
            Frame::StreamKey => 4,
            Frame::TerminateStream => 5,
            Frame::Buffered => 6,
            Frame::FirstWarning => 7,
            Frame::SecondWarning => 8,
        });
        w.u8(*shift);
        w.u8(*bits_left);
        w.bools(&[*kdat_out, *kclk_out, *kdat_in, *handshake]);
        w.u8(match start_up {
            StartUp::Synchronising => 0,
            StartUp::Initiate => 1,
            StartUp::Keys => 2,
            StartUp::Terminate => 3,
            StartUp::Done => 4,
        });
        w.u128(*stream_keys);
        w.u8(match warning {
            Warning::Off => 0,
            Warning::First => 1,
            Warning::Second => 2,
        });
        w.bool(*lost_sync);
        w.u128(*held);
        w.u8s(buffer);
        w.u8(*buffered);
        w.bools(&[*overflow_queued, *caps_lock_led, *reset_asserted]);
    }

    /// Reads the keyboard from a saved state.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            timing: _,
            reset_style,
            phase,
            timer,
            frame,
            shift,
            bits_left,
            kdat_out,
            kclk_out,
            kdat_in,
            handshake,
            start_up,
            stream_keys,
            warning,
            lost_sync,
            held,
            buffer,
            buffered,
            overflow_queued,
            caps_lock_led,
            reset_asserted,
        } = self;
        *phase = match r.u8()? {
            0 => Phase::SelfTest,
            1 => Phase::Idle,
            2 => Phase::DataSetup,
            3 => Phase::ClockLow,
            4 => Phase::ClockHigh,
            5 => Phase::AwaitHandshake,
            6 => Phase::WarningAwaitLineFree,
            7 => Phase::WarningAwaitLow,
            8 => Phase::WarningAwaitHigh,
            9 => Phase::HardReset,
            10 => Phase::HardResetHeld,
            _ => return Err(StateError::Damaged("the keyboard is in no known phase")),
        };
        *timer = r.u32()?;
        *frame = match r.u8()? {
            0 => Frame::None,
            1 => Frame::SyncBit,
            2 => Frame::LostSync,
            3 => Frame::InitiateStream,
            4 => Frame::StreamKey,
            5 => Frame::TerminateStream,
            6 => Frame::Buffered,
            7 => Frame::FirstWarning,
            8 => Frame::SecondWarning,
            _ => return Err(StateError::Damaged("the keyboard sends no known frame")),
        };
        *shift = r.u8()?;
        *bits_left = r.u8()?;
        // A bit that is on the data line, or whose clock pulse is low, is
        // still to be counted off.
        let bit_in_progress = matches!(*phase, Phase::DataSetup | Phase::ClockLow);
        ensure(
            *bits_left <= 8 && (!bit_in_progress || *bits_left > 0),
            "the keyboard sends a bit that no frame has",
        )?;
        *kdat_out = r.bool()?;
        *kclk_out = r.bool()?;
        *kdat_in = r.bool()?;
        *handshake = r.bool()?;
        *start_up = match r.u8()? {
            0 => StartUp::Synchronising,
            1 => StartUp::Initiate,
            2 => StartUp::Keys,
            3 => StartUp::Terminate,
            4 => StartUp::Done,
            _ => {
                return Err(StateError::Damaged(
                    "the keyboard is at no known point of its start",
                ));
            }
        };
        *stream_keys = r.u128()?;
        // While keys of the power-up stream are sent, there is one to send.
        ensure(
            *stream_keys != 0 || (*start_up != StartUp::Keys && *frame != Frame::StreamKey),
            "the keyboard reports keys held at power-up and has none",
        )?;
        *warning = match r.u8()? {
            0 => Warning::Off,
            1 => Warning::First,
            2 => Warning::Second,
            _ => return Err(StateError::Damaged("the keyboard gives no known warning")),
        };
        *lost_sync = r.bool()?;
        *held = r.u128()?;
        r.u8s(buffer)?;
        *buffered = r.u8()?;
        *overflow_queued = r.bool()?;
        // The buffer holds ten key codes and one overflow code; the
        // overflow code is in it exactly while it is noted as queued, and
        // the places behind the codes are empty.
        let filled = usize::from(*buffered);
        ensure(
            filled <= TYPE_AHEAD_CAPACITY + usize::from(*overflow_queued),
            "the keyboard buffer is over-full",
        )?;
        let overflows = buffer[..filled]
            .iter()
            .filter(|code| **code == CODE_BUFFER_OVERFLOW)
            .count();
        ensure(
            overflows == usize::from(*overflow_queued),
            "the keyboard buffer and its overflow note disagree",
        )?;
        ensure(
            buffer[filled..].iter().all(|code| *code == 0),
            "the keyboard buffer holds codes behind its end",
        )?;
        *caps_lock_led = r.bool()?;
        *reset_asserted = r.bool()?;
        // Three lines follow from the phase. What the state says of them
        // does not count: a line that nobody will release would hold the
        // computer for ever. (The level of a data bit is known only from the
        // state. It ends with the bit.)
        let hard_reset = matches!(*phase, Phase::HardReset | Phase::HardResetHeld);
        *reset_asserted = hard_reset;
        *kclk_out = *phase != Phase::ClockLow && (!hard_reset || *reset_style == ResetStyle::A500);
        *kdat_out |= !matches!(
            *phase,
            Phase::DataSetup | Phase::ClockLow | Phase::ClockHigh
        );
        // No phase lasts longer than the longest time the keyboard knows.
        let Timing {
            data_setup,
            clock_low,
            clock_high,
            handshake_timeout,
            hard_reset,
            reset_warning_answer,
            reset_warning_grace,
            reset_warning_line_free,
            self_test,
        } = self.timing;
        let longest = [
            data_setup,
            clock_low,
            clock_high,
            handshake_timeout,
            hard_reset,
            reset_warning_answer,
            reset_warning_grace,
            reset_warning_line_free,
            self_test,
        ]
        .into_iter()
        .fold(0, u32::max);
        ensure(
            self.timer <= longest,
            "the keyboard waits longer than it ever does",
        )?;
        // The keyboard does what is due as soon as it is due: between two
        // calls nothing is left to do, and a timed phase has time left.
        // The machine relies on it when it skips the time in which the
        // keyboard does nothing.
        ensure(
            !self.clone().step(),
            "the keyboard has not done what is due",
        )?;
        Ok(())
    }
}
