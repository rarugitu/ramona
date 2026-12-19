//! The four audio channels.
//!
//! Source: Amiga Hardware Reference Manual, 3rd edition (AHRM), chapter 5
//! "Audio Hardware", above all its last section "The Audio State Machine",
//! and the AUDxDAT, AUDxLCH/LCL, AUDxLEN, AUDxPER, AUDxVOL and ADKCON
//! entries of appendix A.
//!
//! # How much of this comes from the manual
//!
//! The manual describes the channel logic three times: in the prose of "The
//! Audio State Machine", in the list of signal names that follows it, and in
//! Figure 5-8, the state diagram (page 166). The transitions and their
//! actions below are those of Figure 5-8, read from a scan of the printed
//! page; the section "Figure 5-8, transition by transition" lists them as
//! printed. Where the figure leaves something open, or is at odds with the
//! prose or with itself, the code says so in a comment that starts with
//! `UNDOCUMENTED (Figure 5-8)`.
//!
//! # Time base
//!
//! "The machine has eight states and is clocked at the clock constant rate":
//! 3,579,545 ticks per second on NTSC, 3,546,895 on PAL. One call of
//! [`Audio::tick`] is one such tick (one colour clock, CCK). Periods are in
//! these ticks.
//!
//! # The state machine
//!
//! States are named by the manual with three bits. Five are used:
//!
//! | Bits | [`AudioState`] | Meaning                                              |
//! |------|----------------|------------------------------------------------------|
//! | 000  | `Idle`         | nothing is played, the output holds its last value   |
//! | 001  | `DmaStart`     | DMA was turned on, waiting for the word to discard   |
//! | 101  | `DmaWait`      | waiting for the first real data word                 |
//! | 010  | `High`         | main loop, the upper byte of the word is output      |
//! | 011  | `Low`          | main loop, the lower byte of the word is output      |
//!
//! "Three of the states are basically unused and just transfer back to the
//! idle (000) state." No transition leads into them and no register sets the
//! state, so they cannot be reached and are not represented.
//!
//! Each channel has, in the manual's words:
//!
//! * a **holding latch** "written to by AUDxDAT", loaded by the signal
//!   AUDxDAT, the "audio data load signal", whether the word comes from the
//!   processor or from DMA;
//! * an **output buffer**, loaded from the holding latch (signals `pbufld1`
//!   and `pbufld2`), whose two bytes go to the digital-to-analog converter;
//! * a **period counter**, reloaded from the latch written through AUDxPER
//!   (`percntrld`), counted down once per tick (`percount`), finished when
//!   its value is 1 (`perfin`);
//! * a **length counter**, reloaded from the latch written through AUDxLEN
//!   (`lencntrld`), counted down once per data word (`lencount`), finished
//!   when its value is 1 (`lenfin`);
//! * a DMA request `AUDxDR` and a restart request `AUDxDSR` to Agnus, and an
//!   interrupt request `AUDxIR`; it sees `AUDxON` (its DMA enable) and
//!   `AUDxIP` (its bit in INTREQ).
//!
//! ## Figure 5-8, transition by transition
//!
//! In the figure, "parentheses ( ) indicate cause of state transition" and
//! "brackets [ ] indicate action on condition". A bar over a name, written
//! here as `/NAME`, means "not".
//!
//! | From | Cause in the figure              | To  | Actions in the figure |
//! |------|----------------------------------|-----|-----------------------|
//! | 000  | (stays)                          | 000 | `percntrld` |
//! | 000  | `AUDxON`                         | 001 | `lencntrld`, `AUDxDR`, `dmasen`, `percntrld` |
//! | 000  | `AUDxDAT · /AUDxON · /AUDxIP`    | 010 | `volcntrld`, `percntrld`, `pbufld1`, `AUDxIR` |
//! | 001  | `/AUDxON`                        | 000 | |
//! | 001  | `AUDxON · AUDxDAT`               | 101 | `AUDxIR`, `lencount if /lenfin` |
//! | 101  | `/AUDxON`                        | 000 | |
//! | 101  | `AUDxON · AUDxDAT`               | 010 | `volcntrld`, `percntrld`, `pbufld1`, `AUDxDR if napnav` |
//! | 010  | (stays)                          | 010 | `percount`; `penhi` |
//! | 010  | (none printed)                   | 011 | `pbufld2 if AUDxAP`, `AUDxDR if AUDxAP & AUDxON`, `percntrld`; `AUDxIR if intreq2 occurred & AUDxON & AUDxAP`; `AUDxIR if AUDxAP & AUDxON` (see note 3) |
//! | 011  | (stays)                          | 011 | `percount`; `/penhi` |
//! | 011  | `perfin · (AUDxON + /AUDxIP)`    | 010 | `pbufld1`, `AUDxDR if AUDxON & napnav`, `percntrld`; `AUDxIR if intreq2 occurred & AUDxON & napnav`; `AUDxIR if napnav & /AUDxON` |
//! | 011  | `perfin · /(AUDxON + /AUDxIP)`   | 000 | |
//! | 010, 011 | (in either state)            |     | `lencntrld if lenfin & AUDxON & AUDxDAT`; `lencount if /lenfin & AUDxON & AUDxDAT`; `intreq2 if lenfin & AUDxON & AUDxDAT` |
//! | 100, 110, 111 | (always)                | 000 | |
//!
//! A note in the figure, attached to `dmasen` on the transition 000 to 001,
//! says: "Except for this case, dmasen is true only when LENFIN=1. Also,
//! AUDxDSR=AUDxDR · dmasen".
//!
//! `napnav` is "/AUDxAV * /AUDxAP + AUDxAV": the channel is not attached, or
//! attached for volume. It is the "condition for normal DMA and interrupt
//! requests".
//!
//! Notes on reading the figure:
//!
//! 1. The transition 010 to 011 has no cause printed. The prose gives it:
//!    "Transitions such as 010-011-010 occur whenever the period counter
//!    counts down to one", that is, `perfin`.
//! 2. On the transition 011 to 010 the scan reads "pbufld" without a digit,
//!    and on 010 to 011 it reads "pubfld2". The signal list has only
//!    `pbufld1` and `pbufld2`, and defines `pbufld2` as "like pbufld1, but
//!    only during 010-011 with attach period", so these are `pbufld1` and
//!    `pbufld2`.
//! 3. The second `AUDxIR` line of the transition 010 to 011 is printed
//!    without a bar over AUDxON. Taken as printed it would make the first
//!    line pointless (an interrupt on every such transition with DMA on,
//!    whether or not `intreq2` occurred) and would leave an interrupt-driven
//!    period modulator without interrupts. The matching line of the
//!    transition 011 to 010 has the bar: "AUDxIR if napnav & /AUDxON". This
//!    module reads the line as "AUDxIR if AUDxAP & /AUDxON". UNDOCUMENTED
//!    (Figure 5-8): this is a reading against the printed figure.
//! 4. The figure shows `AUDxDR` on the transitions 000 to 001 and 101 to 010
//!    and in the main loop, but not on 001 to 101. The prose says: "State
//!    101 is entered as soon as this word arrives; a request for the next
//!    data word has already gone out." Without a second request the channel
//!    would wait in 101 for ever, so one is raised here when the first word
//!    arrives. UNDOCUMENTED (Figure 5-8): where exactly it comes from.
//!
//! ## How the figure is carried out here
//!
//! Transitions whose cause is a level or the period counter happen in
//! [`Audio::tick`]. Transitions whose cause contains `AUDxDAT` happen at
//! once in [`Audio::load_data`], which is called for a processor write to
//! the register AUDxDAT and for a word delivered by DMA alike.
//!
//! What the prose adds to the figure:
//!
//! * Interrupt-driven operation: "transfer to the main loop (states 010 and
//!   011) occurs immediately after data is written by the processor. In the
//!   010 state the upper byte is output, and in the 011 state the lower byte
//!   is output. Transitions such as 010-011-010 occur whenever the period
//!   counter counts down to one. The period counter is reloaded at these
//!   transitions. As long as the interrupt is cleared by the processor in
//!   time, the machine remains in the main loop. Otherwise, it enters the
//!   idle state. Interrupts are generated on every word transition
//!   (011-010)."
//! * DMA-driven operation: "transition to the 001 state occurs and DMA
//!   requests are sent to Agnus as soon as DMA is turned on. Because of
//!   pipelining in Agnus, the first data word must be thrown away. State 101
//!   is entered as soon as this word arrives; a request for the next data
//!   word has already gone out. When the data arrives, state 010 is entered
//!   and the main loop continues until the DMA is turned off. The length
//!   counter counts down once with each word that comes in. When it
//!   finishes, a DMA restart request goes to Agnus along with the regular
//!   DMA request. This tells Agnus to reset the pointer to the beginning of
//!   the table of data. Also, the length counter is reloaded and an
//!   interrupt request goes out soon after the length counter finishes
//!   (counts to one). The request goes out just as the last word of the
//!   waveform starts its output."
//! * Attach: "In attach volume, requests occur as they do in normal
//!   operation (on the 011-010 transition). In attach period, a set of
//!   requests occurs on the 010-011 transition. When both attach period and
//!   attach volume are high, requests occur on both transitions."
//!
//! Consequences worth spelling out:
//!
//! * A processor write to AUDxDAT starts an idle channel only if its DMA is
//!   off and its interrupt request is not pending. With the request still
//!   pending, the write only loads the holding latch.
//! * The length counter is loaded when DMA is turned on (000 to 001). The
//!   discarded word is counted (001 to 101), the first word of the waveform
//!   is not (101 to 010), and from then on every word that arrives while DMA
//!   is on is counted. A waveform therefore has exactly AUDxLEN words: the
//!   restart request goes with the request for its last word.
//! * Words written by the processor while DMA is off are not counted.
//!
//! ## Timing that follows from the figure
//!
//! * Every byte is output for exactly P ticks, where P is the period latch
//!   at the moment the byte starts: the counter is loaded with P and the
//!   next transition is the tick that finds it at 1.
//! * A period of 0 gives 65,536 ticks, because the 16-bit counter wraps
//!   before it reaches 1. A length of 0 gives 65,536 words in the same way.
//!   (UNDOCUMENTED: the manual gives 65535 as the maximum period and says
//!   nothing about 0. This is what counters that finish at 1 do.)
//! * The manual's lower bound for the period (124 NTSC, 123 PAL) is not
//!   enforced. It appears by itself: at a word boundary the output buffer is
//!   loaded from the holding latch whether or not a new word has arrived, so
//!   with a period too short for the one DMA slot per line "the previous
//!   sample will be reused" (chapter 5) and "the two samples in the buffer
//!   register will be repeated" (state machine section).
//! * Below that bound a second effect of the simple request latch shows.
//!   The restart request is raised whenever a word boundary finds `lenfin`
//!   true. If a boundary falls between the slot that fetched the last word
//!   and that word's arrival, `lenfin` is still true and the restart
//!   request is raised a second time, so the pointer is reloaded twice and
//!   the first word of the waveform is fetched twice. With periods of at
//!   least 121 and one slot per line this cannot happen. (UNDOCUMENTED: the
//!   manual does not describe the pointer at such periods.)
//! * Turning DMA off does not stop a channel in the main loop at once. It
//!   plays on as an interrupt-driven channel and goes idle at a word
//!   boundary at which its interrupt request is still pending. This is the
//!   manual's "If the channel is disabled for a very short time (less than
//!   two sampling periods) it may stay on and thus continue from where it
//!   left off."
//!
//! # The DMA protocol
//!
//! The channel never reads memory. Agnus owns the audio pointers and does
//! the reads; here that side is [`AudioPointers`], which the scheduler owns.
//! The only coupling is the pair of request flags of each channel.
//!
//! For one channel, cycle by cycle:
//!
//! 1. The channel raises AUDxDR, alone or together with AUDxDSR, on the
//!    transitions listed above. The flags stay raised until taken.
//! 2. Once per raster line, at the point where Agnus samples the requests
//!    for that channel's slot, the scheduler calls
//!    [`Audio::take_dma_request`]. It returns `None` if nothing is requested
//!    or the channel's DMA is off; otherwise it returns the request and
//!    lowers the flags.
//! 3. The scheduler passes the request to [`AudioPointers::serve`], which
//!    returns the address to read and updates the pointer: after an ordinary
//!    request the pointer advances by one word; after a request with
//!    `reload` it is loaded from the location register AUDxLC.
//! 4. The scheduler reads the word at that address from chip memory and
//!    calls [`Audio::load_data`] with it at the tick at which the data
//!    reaches Paula ("the data comes back about 14 clock cycles later").
//!
//! From this and the transition table, for a waveform of N words w0..w(N-1)
//! with DMA turned on while the channel is idle:
//!
//! * the first slot is served with `reload`: the word read from the old
//!   pointer is discarded by the channel, and the pointer becomes AUDxLC;
//! * the interrupt is requested when that discarded word arrives, which is
//!   "immediately after the audio DMA channel has read the location and
//!   length registers and stored their values in the back-up registers"
//!   (chapter 5, "Joining Tones");
//! * the second slot delivers w0 and the output starts;
//! * the request for the last word, w(N-1), carries `reload`, so the
//!   pointer is back at AUDxLC for the word after it. AUDxLC is therefore
//!   sampled in the slot that fetches the last word, and AUDxLEN when the
//!   last word arrives (at the start: when DMA is turned on);
//! * the interrupt is requested at the word boundary at which w(N-1) starts
//!   its output. A handler that then writes AUDxLC and AUDxLEN changes the
//!   waveform after the next one, which lets it "keep one step ahead".
//!
//! # Attach modes (modulation)
//!
//! ADKCON bits 3-0 attach channels 3-0 as volume modulators, bits 7-4 as
//! period modulators, each of "the next higher-numbered channel". An
//! attached channel "ceases to produce sound"; its data words go, whole, to
//! the volume or period latch of the next channel:
//!
//! * a word that starts the 010 state goes to the next channel's volume
//!   latch if the channel is attached for volume;
//! * a word that starts the 011 state goes to the next channel's period
//!   latch if the channel is attached for period.
//!
//! With both attached, words alternate, volume first (Table 5-4, and
//! appendix A: "First word xxxxxxxx V6-V0, Second word P15-P0"), and one
//! word is used per period instead of one per two periods. Channel 3
//! attached modulates nothing and is only silenced.
//!
//! # Output
//!
//! Each channel presents a signed 8-bit sample and a volume of 0 to 64.
//! "Channels 1 and 2 are connected to the left-side stereo output jack.
//! Channels 0 and 3 are connected to the right-side output jack" (chapter 5,
//! "Deciding Which Channel to Use"). [`Audio::output`] is the sum of sample
//! times volume on each side, without filtering. [`AudioSum`] integrates it
//! over time for a host that wants one output sample per N ticks.
//!
//! # Reset state
//!
//! All channels idle, every latch and counter zero, the converters at 0, no
//! request pending, the accumulated output empty. The DMA enables are an
//! input from Agnus; a machine reset clears them there, so they are cleared
//! here too.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

use super::interrupts::{Interrupts, IrqSource};

/// Number of audio channels.
pub const AUDIO_CHANNELS: usize = 4;

/// Highest volume: bit 6 of AUDxVOL "forces volume to max".
pub const AUDIO_MAX_VOLUME: u8 = 64;

/// The state of one channel's state machine. The names in the manual are
/// three bits, given with each variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AudioState {
    /// 000: idle. The converter holds its last value.
    #[default]
    Idle,
    /// 001: DMA was turned on; waiting for the first word, which is
    /// discarded.
    DmaStart,
    /// 101: waiting for the first word of the waveform.
    DmaWait,
    /// 010: main loop, upper byte of the word.
    High,
    /// 011: main loop, lower byte of the word.
    Low,
}

/// A DMA request of one channel, as taken by the scheduler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioDmaRequest {
    /// The restart request AUDxDSR came with the data request: after this
    /// read, the pointer is loaded from the location register.
    pub reload: bool,
}

/// One channel.
#[derive(Clone, Debug, PartialEq, Default)]
struct Channel {
    state: AudioState,
    /// The latch written through AUDxLEN.
    len_latch: u16,
    /// The length counter. Finished when 1.
    len_counter: u16,
    /// The latch written through AUDxPER, or by the channel below in attach
    /// period mode.
    per_latch: u16,
    /// The period counter. Finished when 1.
    per_counter: u16,
    /// The latch written through AUDxVOL, bits 6-0, or by the channel below
    /// in attach volume mode.
    vol_latch: u8,
    /// The holding latch loaded by AUDxDAT.
    dat_latch: u16,
    /// The output buffer.
    buffer: u16,
    /// The byte at the digital-to-analog converter.
    dac: i8,
    /// "Prepare for interrupt request."
    intreq2: bool,
    /// AUDxDR is raised and not yet taken by the scheduler.
    dma_request: bool,
    /// AUDxDSR is raised with it.
    dma_reload: bool,
}

impl Channel {
    const fn new() -> Self {
        Self {
            state: AudioState::Idle,
            len_latch: 0,
            len_counter: 0,
            per_latch: 0,
            per_counter: 0,
            vol_latch: 0,
            dat_latch: 0,
            buffer: 0,
            dac: 0,
            intreq2: false,
            dma_request: false,
            dma_reload: false,
        }
    }

    /// The volume 0 to 64 that the latch selects: "Bits 6,5,4,3,2,1,0
    /// specify 65 linear volume levels"; bit 6 "forces volume to max",
    /// bits 5-0 set "one of 64 levels" (appendix A, AUDxVOL).
    const fn volume(&self) -> u8 {
        if self.vol_latch & 0x40 != 0 {
            AUDIO_MAX_VOLUME
        } else {
            self.vol_latch & 0x3F
        }
    }

    /// Raises AUDxDR, and AUDxDSR with it if `lenfin` is true now. Figure
    /// 5-8: "AUDxDSR=AUDxDR · dmasen", and apart from the transition 000 to
    /// 001 "dmasen is true only when LENFIN=1".
    fn raise_dma_request(&mut self) {
        self.dma_request = true;
        if self.len_counter == 1 {
            self.dma_reload = true;
        }
    }

    /// One data word came in while the channel is in the main loop with DMA
    /// on. Figure 5-8, states 010 and 011: "lencntrld if lenfin & AUDxON &
    /// AUDxDAT", "lencount if /lenfin & AUDxON & AUDxDAT", "intreq2 if
    /// lenfin & AUDxON & AUDxDAT".
    fn count_word(&mut self) {
        if self.len_counter == 1 {
            self.len_counter = self.len_latch;
            self.intreq2 = true;
        } else {
            self.len_counter = self.len_counter.wrapping_sub(1);
        }
    }

    /// Leaves for the idle state. The converter keeps its value: "The last
    /// value remains as an output of the digital-to-analog converter."
    fn go_idle(&mut self) {
        self.state = AudioState::Idle;
        self.intreq2 = false;
        self.dma_request = false;
        self.dma_reload = false;
    }

    /// How many ticks from now the next tick that does more than count the
    /// period down is. 1 means the very next tick.
    fn ticks_until_event(&self, dma_on: bool) -> u32 {
        match self.state {
            AudioState::Idle => {
                if dma_on {
                    1
                } else {
                    u32::MAX
                }
            }
            AudioState::DmaStart | AudioState::DmaWait => {
                if dma_on {
                    u32::MAX
                } else {
                    1
                }
            }
            // A counter at 0 wraps to 65535 and needs 65536 ticks to be
            // found at 1.
            AudioState::High | AudioState::Low => match self.per_counter {
                0 => 0x1_0000,
                count => u32::from(count),
            },
        }
    }
}

/// The running sum of the stereo output over a number of ticks. See
/// [`Audio::take_sum`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct AudioSum {
    /// Sum over the ticks of the left output (channels 1 and 2).
    pub left: i64,
    /// Sum over the ticks of the right output (channels 0 and 3).
    pub right: i64,
    /// Number of ticks summed.
    pub ticks: u64,
}

impl AudioSum {
    /// The mean output over the interval as (left, right), each in the range
    /// of [`Audio::output`], rounded toward zero. (0, 0) for an empty
    /// interval.
    ///
    /// A host that works in floating point can divide `left` and `right` by
    /// `ticks` itself and lose nothing.
    pub fn average(&self) -> (i16, i16) {
        if self.ticks == 0 {
            return (0, 0);
        }
        let ticks = self.ticks as i64;
        ((self.left / ticks) as i16, (self.right / ticks) as i16)
    }
}

/// The four audio channels. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    channels: [Channel; AUDIO_CHANNELS],
    /// AUDxON for channels 3-0 in bits 3-0, master enable already applied.
    dma: u8,
    /// Output integrated since the last [`Audio::take_sum`].
    sum: AudioSum,
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

impl Audio {
    /// The power-on state.
    pub const fn new() -> Self {
        Self {
            channels: [
                Channel::new(),
                Channel::new(),
                Channel::new(),
                Channel::new(),
            ],
            dma: 0,
            sum: AudioSum {
                left: 0,
                right: 0,
                ticks: 0,
            },
        }
    }

    /// Resets to the power-on state.
    ///
    // UNDOCUMENTED: the manual gives no reset state for the audio channels.
    // Chosen: everything zero and idle.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Sets the DMA enables: bit x is AUDxON, that is, AUDxEN of DMACON with
    /// the master enable DMAEN already applied ("When both DMAEN and AUDxEN
    /// are set, the DMA will start for channel x"). Bits 7-4 are ignored.
    ///
    /// The state machines see the new value on the next tick.
    pub fn set_dma(&mut self, enables: u8) {
        self.dma = enables & 0x0F;
    }

    /// The DMA enables as last set.
    pub const fn dma(&self) -> u8 {
        self.dma
    }

    const fn dma_on(&self, channel: usize) -> bool {
        self.dma & (1 << channel) != 0
    }

    /// Writes AUDxLEN: the length of the waveform in words. It is copied to
    /// the length counter when DMA starts and each time the counter
    /// finishes.
    pub fn write_len(&mut self, channel: usize, value: u16) {
        self.channels[channel].len_latch = value;
    }

    /// Writes AUDxPER: ticks per sample byte. It is copied to the period
    /// counter at the start of each byte.
    pub fn write_per(&mut self, channel: usize, value: u16) {
        self.channels[channel].per_latch = value;
    }

    /// Writes AUDxVOL. Bits 15-7 are not used.
    ///
    // UNDOCUMENTED (Figure 5-8): how the volume reaches the output. The
    // signal list has `volcntrld`, "reload volume counter from back-up
    // latch", and the figure shows it only on the two transitions that enter
    // the main loop (000 to 010 and 101 to 010). That cannot be the only
    // moment at which the latch has an effect: a volume modulator writes the
    // latch of a channel that is playing and never leaves the main loop.
    // Appendix A describes the levels as pulse trains ("63 1s, one 0"), so
    // the counter presumably shapes pulses of a fixed cycle; the manual does
    // not describe that cycle. Chosen: the pulses are not modelled, the
    // output is sample times volume, and the volume latch acts at once.
    pub fn write_vol(&mut self, channel: usize, value: u16) {
        self.channels[channel].vol_latch = (value & 0x7F) as u8;
    }

    /// The signal AUDxDAT: loads a data word into the holding latch of
    /// `channel`. Called for a processor write to the register AUDxDAT and
    /// for a word delivered by DMA; the manual has one "audio data load
    /// signal" for both.
    ///
    /// `adkcon` is the current value of ADKCON, for the attach bits.
    ///
    // UNDOCUMENTED: how a data word that arrives on the same tick as a
    // period time-out is ordered against it. Here a word takes effect at
    // once, between two ticks, so it is seen by the next tick.
    pub fn load_data(
        &mut self,
        channel: usize,
        word: u16,
        adkcon: u16,
        interrupts: &mut Interrupts,
    ) {
        let on = self.dma_on(channel);
        let (volume_attached, period_attached) = attach(adkcon, channel);
        let napnav = !period_attached || volume_attached;
        let source = IrqSource::audio(channel);
        let c = &mut self.channels[channel];
        c.dat_latch = word;

        match c.state {
            AudioState::Idle => {
                // Figure 5-8, 000 to 010: cause "AUDxDAT · /AUDxON ·
                // /AUDxIP", actions "volcntrld, percntrld, pbufld1, AUDxIR".
                // With DMA on, the next tick takes the channel to 001; with
                // the interrupt request pending, nothing starts. In both
                // cases only the holding latch has been loaded.
                if on || interrupts.is_pending(source) {
                    return;
                }
                c.state = AudioState::High;
                c.buffer = c.dat_latch;
                c.per_counter = c.per_latch;
                interrupts.request(source);
                self.present(channel, adkcon);
            }
            AudioState::DmaStart => {
                // Figure 5-8, 001 to 101: cause "AUDxON · AUDxDAT", actions
                // "AUDxIR, lencount if /lenfin". The word itself is the one
                // that "must be thrown away". Without AUDxON the cause is
                // not met; the next tick takes the channel to 000.
                if !on {
                    return;
                }
                c.state = AudioState::DmaWait;
                // UNDOCUMENTED (Figure 5-8): the figure shows no AUDxDR on
                // this transition, but the prose says that when 101 is
                // entered "a request for the next data word has already
                // gone out", and without one the channel would never leave
                // 101. Chosen: the request is raised here, with the restart
                // request under the general rule (`lenfin`, as it stands
                // before this transition counts). That rule is what makes a
                // one-word waveform restart after every word and leaves all
                // longer ones alone.
                c.raise_dma_request();
                if c.len_counter != 1 {
                    c.len_counter = c.len_counter.wrapping_sub(1);
                }
                interrupts.request(source);
            }
            AudioState::DmaWait => {
                // Figure 5-8, 101 to 010: cause "AUDxON · AUDxDAT", actions
                // "volcntrld, percntrld, pbufld1, AUDxDR if napnav". The
                // length counter is not touched here.
                if !on {
                    return;
                }
                c.state = AudioState::High;
                c.buffer = c.dat_latch;
                c.per_counter = c.per_latch;
                if napnav {
                    c.raise_dma_request();
                }
                self.present(channel, adkcon);
            }
            AudioState::High | AudioState::Low => {
                // Figure 5-8, states 010 and 011: the length counter and
                // `intreq2` react to "AUDxON & AUDxDAT" only. A word written
                // by the processor while DMA is off is not counted.
                if on {
                    c.count_word();
                }
            }
        }
    }

    /// Advances all four channels by one tick. Channel 0 is clocked first,
    /// so a modulator's word reaches the next channel's latch before that
    /// channel is clocked on the same tick.
    ///
    // UNDOCUMENTED: the order of the four channels within one tick, which
    // matters only for that coincidence.
    pub fn tick(&mut self, adkcon: u16, interrupts: &mut Interrupts) {
        let (left, right) = self.output(adkcon);
        self.sum.left += i64::from(left);
        self.sum.right += i64::from(right);
        self.sum.ticks += 1;
        for channel in 0..AUDIO_CHANNELS {
            self.tick_channel(channel, adkcon, interrupts);
        }
    }

    fn tick_channel(&mut self, channel: usize, adkcon: u16, interrupts: &mut Interrupts) {
        let on = self.dma_on(channel);
        let (volume_attached, period_attached) = attach(adkcon, channel);
        let napnav = !period_attached || volume_attached;
        let source = IrqSource::audio(channel);
        let c = &mut self.channels[channel];

        match c.state {
            AudioState::Idle => {
                // Figure 5-8, state 000: "percntrld" for as long as the
                // channel stays idle.
                c.per_counter = c.per_latch;
                if on {
                    // Figure 5-8, 000 to 001: cause "AUDxON", actions
                    // "lencntrld, AUDxDR, dmasen, percntrld". This is the
                    // one case in which the restart request goes out
                    // whatever the length counter holds.
                    c.state = AudioState::DmaStart;
                    c.len_counter = c.len_latch;
                    c.intreq2 = false;
                    c.dma_request = true;
                    c.dma_reload = true;
                }
            }
            AudioState::DmaStart | AudioState::DmaWait => {
                // Figure 5-8, 001 to 000 and 101 to 000: cause "/AUDxON".
                if !on {
                    c.go_idle();
                }
            }
            AudioState::High => {
                if c.per_counter != 1 {
                    c.per_counter = c.per_counter.wrapping_sub(1);
                    return;
                }
                // Figure 5-8, 010 to 011: actions "pbufld2 if AUDxAP, AUDxDR
                // if AUDxAP & AUDxON, percntrld", "AUDxIR if intreq2
                // occurred & AUDxON & AUDxAP" and a second AUDxIR line, read
                // here as "AUDxIR if AUDxAP & /AUDxON" (note 3 in the module
                // documentation). The cause is not printed; the prose gives
                // `perfin`.
                c.state = AudioState::Low;
                c.per_counter = c.per_latch;
                if period_attached {
                    c.buffer = c.dat_latch;
                    if on {
                        c.raise_dma_request();
                        if c.intreq2 {
                            interrupts.request(source);
                        }
                    } else {
                        interrupts.request(source);
                    }
                    c.intreq2 = false;
                }
                self.present(channel, adkcon);
            }
            AudioState::Low => {
                if c.per_counter != 1 {
                    c.per_counter = c.per_counter.wrapping_sub(1);
                    return;
                }
                // Figure 5-8, 011 to 000: cause "perfin · /(AUDxON +
                // /AUDxIP)". "As long as the interrupt is cleared by the
                // processor in time, the machine remains in the main loop.
                // Otherwise, it enters the idle state."
                if !on && interrupts.is_pending(source) {
                    c.go_idle();
                    return;
                }
                // Figure 5-8, 011 to 010: cause "perfin · (AUDxON +
                // /AUDxIP)", actions "pbufld1, AUDxDR if AUDxON & napnav,
                // percntrld", "AUDxIR if intreq2 occurred & AUDxON &
                // napnav", "AUDxIR if napnav & /AUDxON".
                c.state = AudioState::High;
                c.per_counter = c.per_latch;
                c.buffer = c.dat_latch;
                if napnav {
                    if on {
                        c.raise_dma_request();
                        // "The request goes out just as the last word of the
                        // waveform starts its output."
                        if c.intreq2 {
                            interrupts.request(source);
                        }
                    } else {
                        // "Interrupts are generated on every word transition
                        // (011-010)."
                        interrupts.request(source);
                    }
                    // UNDOCUMENTED (Figure 5-8): when "intreq2 occurred" is
                    // forgotten. Chosen: at the transition that can turn it
                    // into AUDxIR, whether or not DMA is still on, and when
                    // the channel goes idle or DMA starts.
                    c.intreq2 = false;
                }
                self.present(channel, adkcon);
            }
        }
    }

    /// Puts the byte or word that starts with the current state where it
    /// belongs: to the converter, or in attach mode to a latch of the next
    /// channel. Called on every transition into 010 or 011.
    ///
    /// "AUDxAV: Attach volume. Send data to volume latch of next channel
    /// instead of to D-A converter." "AUDxAP: Attach period. Send data to
    /// period latch of next channel instead of to the D-A converter."
    ///
    // UNDOCUMENTED (Figure 5-8): at which moment the word is copied to the
    // next channel. The figure does not show it, and the prose only says
    // "each time the period register of the modulator channel times out".
    // The figure does show `penhi` in state 010 and `/penhi` in state 011,
    // and `pbufld2` on 010 to 011 only with attach period, which is why the
    // two states are taken as the volume and the period half of an attached
    // channel. Chosen: the copy happens at the transition that starts
    // the state, when the word enters the output buffer. A volume word is
    // copied on entering 010 and a period word on entering 011, which gives
    // the documented alternation "volume, period" when both are attached,
    // and uses every word exactly once when only one is.
    fn present(&mut self, channel: usize, adkcon: u16) {
        let (volume_attached, period_attached) = attach(adkcon, channel);
        let state = self.channels[channel].state;
        let buffer = self.channels[channel].buffer;
        match state {
            AudioState::High => {
                if volume_attached {
                    if let Some(next) = self.channels.get_mut(channel + 1) {
                        next.vol_latch = (buffer & 0x7F) as u8;
                    }
                } else if !period_attached {
                    // `penhi`: "Enable the high 8 bits of data to go to the
                    // D-A converter."
                    self.channels[channel].dac = (buffer >> 8) as u8 as i8;
                }
            }
            AudioState::Low => {
                if period_attached {
                    if let Some(next) = self.channels.get_mut(channel + 1) {
                        next.per_latch = buffer;
                    }
                } else if !volume_attached {
                    self.channels[channel].dac = buffer as u8 as i8;
                }
            }
            AudioState::Idle | AudioState::DmaStart | AudioState::DmaWait => {}
        }
    }

    /// Takes the pending DMA request of `channel`, if any, and lowers the
    /// request flags. The scheduler calls this once per raster line for each
    /// channel, at the point where Agnus samples the requests, and then
    /// serves the request: see "The DMA protocol" in the
    /// [module documentation](self).
    ///
    /// Returns `None`, and leaves the flags as they are, while the channel's
    /// DMA is off.
    pub fn take_dma_request(&mut self, channel: usize) -> Option<AudioDmaRequest> {
        if !self.dma_on(channel) {
            return None;
        }
        let c = &mut self.channels[channel];
        if !c.dma_request {
            return None;
        }
        let request = AudioDmaRequest {
            reload: c.dma_reload,
        };
        c.dma_request = false;
        c.dma_reload = false;
        Some(request)
    }

    /// The state of the state machine of `channel`.
    pub const fn state(&self, channel: usize) -> AudioState {
        self.channels[channel].state
    }

    /// The sample `channel` presents to its converter. An attached channel
    /// presents 0: it "ceases to produce sound".
    ///
    // UNDOCUMENTED: what the converter of an attached channel outputs. The
    // manual only says its audio output is disabled. Chosen: 0.
    pub const fn sample(&self, channel: usize, adkcon: u16) -> i8 {
        let (volume_attached, period_attached) = attach(adkcon, channel);
        if volume_attached || period_attached {
            0
        } else {
            self.channels[channel].dac
        }
    }

    /// The volume of `channel`, 0 to 64.
    pub const fn volume(&self, channel: usize) -> u8 {
        self.channels[channel].volume()
    }

    /// The stereo output as (left, right): on each side the sum of sample
    /// times volume of its two channels, channels 1 and 2 left, channels 0
    /// and 3 right. Each side is in the range -16384 to 16256.
    pub const fn output(&self, adkcon: u16) -> (i16, i16) {
        (
            self.level(1, adkcon) + self.level(2, adkcon),
            self.level(0, adkcon) + self.level(3, adkcon),
        )
    }

    /// Sample times volume of one channel: -8192 to 8128.
    const fn level(&self, channel: usize, adkcon: u16) -> i16 {
        self.sample(channel, adkcon) as i16 * self.volume(channel) as i16
    }

    /// Takes the output integrated since the last call and starts a new
    /// interval.
    ///
    /// Every tick adds the output that was present during that tick (the
    /// value before the tick's transitions) to a running sum. A host that
    /// produces one output sample per N ticks calls this every N ticks and
    /// uses [`AudioSum::average`]. This is a box filter over the interval:
    /// unlike reading [`output`](Self::output) once per interval, it does
    /// not miss what happened between two readings. Further filtering and
    /// resampling belong to the host.
    pub fn take_sum(&mut self) -> AudioSum {
        core::mem::take(&mut self.sum)
    }

    /// How many ticks from now the next tick that does more than count
    /// periods down is: 1 means the very next tick. `u32::MAX` means no tick
    /// will do anything until an input changes.
    pub fn ticks_until_event(&self) -> u32 {
        (0..AUDIO_CHANNELS)
            .map(|channel| self.channels[channel].ticks_until_event(self.dma_on(channel)))
            .min()
            .unwrap_or(u32::MAX)
    }

    /// Advances by `ticks` ticks in one step. `ticks` must be less than
    /// [`ticks_until_event`](Self::ticks_until_event), so that only the
    /// period counters and the output sum change.
    pub fn skip(&mut self, ticks: u32, adkcon: u16) {
        debug_assert!(ticks < self.ticks_until_event());
        let (left, right) = self.output(adkcon);
        self.sum.left += i64::from(left) * i64::from(ticks);
        self.sum.right += i64::from(right) * i64::from(ticks);
        self.sum.ticks += u64::from(ticks);
        for c in &mut self.channels {
            match c.state {
                AudioState::High | AudioState::Low => {
                    c.per_counter = c.per_counter.wrapping_sub(ticks as u16);
                }
                // State 000 reloads the period counter on every tick.
                AudioState::Idle if ticks > 0 => c.per_counter = c.per_latch,
                AudioState::Idle | AudioState::DmaStart | AudioState::DmaWait => {}
            }
        }
    }
}

/// The attach bits of `channel` in ADKCON as (volume, period): bits 3-0
/// attach channels 3-0 for volume, bits 7-4 for period (Table 5-5).
const fn attach(adkcon: u16, channel: usize) -> (bool, bool) {
    (
        adkcon & (0x0001 << channel) != 0,
        adkcon & (0x0010 << channel) != 0,
    )
}

/// The Agnus side of audio DMA: the location registers AUDxLCH/AUDxLCL and
/// the running pointers. The scheduler owns this and does the memory reads.
///
/// The manual distinguishes the two: AUDxLC "are location registers, as
/// distinguished from pointer registers"; the location is copied to a
/// "back-up" register that "will be used as a pointer showing current data
/// word to fetch" (chapter 5).
///
/// # Reset state
///
/// All locations and pointers zero.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AudioPointers {
    /// AUDxLC: the start of the waveform.
    location: [u32; AUDIO_CHANNELS],
    /// The address of the next word to fetch.
    pointer: [u32; AUDIO_CHANNELS],
}

impl AudioPointers {
    /// The power-on state.
    pub const fn new() -> Self {
        Self {
            location: [0; AUDIO_CHANNELS],
            pointer: [0; AUDIO_CHANNELS],
        }
    }

    /// Resets to the power-on state.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Writes a custom register if it is one of AUDxLCH or AUDxLCL, and says
    /// whether it was. `offset` is the register offset ($0A0 for AUD0LCH).
    ///
    /// The address is kept as written, except for bit 0. How many of the
    /// high bits exist depends on the chip set ("high 3 bits, 5 bits if
    /// ECS", appendix A); whoever reads memory with the address returned by
    /// [`serve`](Self::serve) masks it to the chip memory actually present.
    ///
    // UNDOCUMENTED: bit 0 of a pointer written as 1. The manual only says
    // "The lowest bit of all pointers must be written as zero." Chosen: the
    // bit is ignored.
    pub fn write_register(&mut self, offset: u16, value: u16) -> bool {
        if !(0x0A0..0x0E0).contains(&offset) {
            return false;
        }
        let channel = usize::from((offset - 0x0A0) >> 4);
        let location = &mut self.location[channel];
        match offset & 0x00E {
            0x0 => *location = *location & 0x0000_FFFF | u32::from(value) << 16,
            0x2 => *location = *location & 0xFFFF_0000 | u32::from(value & 0xFFFE),
            _ => return false,
        }
        true
    }

    /// The location register AUDxLC of `channel`.
    pub const fn location(&self, channel: usize) -> u32 {
        self.location[channel]
    }

    /// The running pointer of `channel`: the address of the next word.
    pub const fn pointer(&self, channel: usize) -> u32 {
        self.pointer[channel]
    }

    /// Serves one DMA slot of `channel` for a request taken from
    /// [`Audio::take_dma_request`]. Returns the address of the word to read
    /// in this slot and updates the pointer: it advances by one word, or,
    /// if the request carries `reload`, it is loaded from the location
    /// register.
    ///
    /// The word read in a slot with `reload` comes from the old pointer.
    /// This is what makes the rest of the manual's description fit together:
    /// the restart request "goes to Agnus along with the regular DMA
    /// request" for the last word of the waveform, and at the start, where
    /// no waveform is in progress, "the first data word must be thrown
    /// away".
    ///
    // UNDOCUMENTED: which address Agnus reads in the slot that reloads the
    // pointer. The manual only says that the word of the first slot is
    // useless "because of pipelining in Agnus". The address matters to
    // nothing but the bus.
    pub fn serve(&mut self, channel: usize, request: AudioDmaRequest) -> u32 {
        let address = self.pointer[channel];
        self.pointer[channel] = if request.reload {
            self.location[channel]
        } else {
            address.wrapping_add(2)
        };
        address
    }
}

// ----- A saved state -----

/// The most colour clocks the sum of the output is kept over before it is
/// taken: far more than a sample of any rate lasts.
const SUM_TICKS_LIMIT: u64 = 1 << 32;

/// The loudest one side of the output can be: two channels at full volume.
const SIDE_LIMIT: i64 = 2 * 128 * AUDIO_MAX_VOLUME as i64;

impl Audio {
    /// Writes the four channels and the sum of the output into a saved
    /// state.
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self { channels, dma, sum } = self;
        for channel in channels {
            let Channel {
                state,
                len_latch,
                len_counter,
                per_latch,
                per_counter,
                vol_latch,
                dat_latch,
                buffer,
                dac,
                intreq2,
                dma_request,
                dma_reload,
            } = channel;
            w.u8(match state {
                AudioState::Idle => 0,
                AudioState::DmaStart => 1,
                AudioState::DmaWait => 2,
                AudioState::High => 3,
                AudioState::Low => 4,
            });
            w.u16s(&[*len_latch, *len_counter, *per_latch, *per_counter]);
            w.u8(*vol_latch);
            w.u16(*dat_latch);
            w.u16(*buffer);
            w.i8(*dac);
            w.bools(&[*intreq2, *dma_request, *dma_reload]);
        }
        w.u8(*dma);
        let AudioSum { left, right, ticks } = sum;
        w.i64(*left);
        w.i64(*right);
        w.u64(*ticks);
    }

    /// Reads the four channels and the sum of the output from a saved
    /// state.
    pub(super) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self { channels, dma, sum } = self;
        for channel in channels {
            *channel = Channel {
                state: match r.u8()? {
                    0 => AudioState::Idle,
                    1 => AudioState::DmaStart,
                    2 => AudioState::DmaWait,
                    3 => AudioState::High,
                    4 => AudioState::Low,
                    _ => {
                        return Err(StateError::Damaged("an audio channel is in no known state"));
                    }
                },
                len_latch: r.u16()?,
                len_counter: r.u16()?,
                per_latch: r.u16()?,
                per_counter: r.u16()?,
                vol_latch: r.u8()?,
                dat_latch: r.u16()?,
                buffer: r.u16()?,
                dac: r.i8()?,
                intreq2: r.bool()?,
                dma_request: r.bool()?,
                dma_reload: r.bool()?,
            };
            ensure(
                channel.vol_latch <= 0x7F,
                "a volume has more than seven bits",
            )?;
        }
        *dma = r.u8()?;
        ensure(*dma <= 0x0F, "a fifth audio channel has DMA")?;
        *sum = AudioSum {
            left: r.i64()?,
            right: r.i64()?,
            ticks: r.u64()?,
        };
        // What `tick` adds per colour clock is no more than `SIDE_LIMIT`.
        ensure(
            sum.ticks <= SUM_TICKS_LIMIT,
            "the audio output was summed for too long",
        )?;
        let limit = SIDE_LIMIT * sum.ticks as i64;
        ensure(
            (-limit..=limit).contains(&sum.left) && (-limit..=limit).contains(&sum.right),
            "the audio output is louder than it can be",
        )?;
        Ok(())
    }
}

impl AudioPointers {
    /// Writes the audio pointers into a saved state.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self { location, pointer } = self;
        w.u32s(location);
        w.u32s(pointer);
    }

    /// Reads the audio pointers from a saved state.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self { location, pointer } = self;
        r.u32s(location)?;
        r.u32s(pointer)?;
        Ok(())
    }
}
