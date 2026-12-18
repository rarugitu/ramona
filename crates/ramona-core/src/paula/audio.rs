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
//! Figure 5-8, the state diagram. **Figure 5-8 is not legible in the OCR
//! text this module was written from.** Only scattered labels survive.
//! Everything here is therefore derived from the prose and the signal list.
//! Where those two leave a detail open that the figure would settle, the
//! code says so in a comment that starts with `UNDOCUMENTED (Figure 5-8)`,
//! and the choice made is the simplest one that agrees with the text. Each
//! of these points should be checked against a legible copy of the figure.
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
//! ## Transitions
//!
//! Transitions that depend on a level or on the period counter happen in
//! [`Audio::tick`]. Transitions caused by a data word happen at once in
//! [`Audio::load_data`], which is called for a processor write to AUDxDAT
//! and for a word delivered by DMA alike.
//!
//! | From | Cause                         | To   | Actions                                             |
//! |------|-------------------------------|------|-----------------------------------------------------|
//! | 000  | tick, AUDxON                  | 001  | `lencntrld`, AUDxDR, AUDxDSR                        |
//! | 000  | data word, not AUDxON         | 010  | `pbufld1`, `percntrld`, AUDxIR (1)                  |
//! | 001  | tick, not AUDxON              | 000  |                                                     |
//! | 001  | data word                     | 101  | the word is discarded; AUDxDR (2), AUDxIR           |
//! | 101  | tick, not AUDxON              | 000  |                                                     |
//! | 101  | data word                     | 010  | `lencount` (3), `pbufld1`, `percntrld`, AUDxDR (1)(2) |
//! | 010  | tick, `perfin`                | 011  | `percntrld`; with attach period: `pbufld2` and the requests (4) |
//! | 011  | tick, `perfin`, AUDxON or not AUDxIP | 010 | `pbufld1`, `percntrld`; the requests (1)(4)   |
//! | 011  | tick, `perfin`, not AUDxON, AUDxIP | 000 |                                                |
//! | 010, 011 | tick, not `perfin`        | same | `percount`                                          |
//! | 010, 011 | data word                 | same | `lencount` (3)                                      |
//!
//! 1. Only if `napnav` is true: the channel is not attached, or attached for
//!    volume. `napnav` is the "condition for normal DMA and interrupt
//!    requests".
//! 2. AUDxDSR goes with AUDxDR if `lenfin` is true at that moment.
//! 3. If `lenfin`: `lencntrld` and `intreq2` is set. Otherwise `lencount`.
//! 4. "The requests" at a main-loop transition are: with AUDxON, AUDxDR (2)
//!    and, if `intreq2` is set, AUDxIR, and `intreq2` is cleared; without
//!    AUDxON, AUDxIR.
//!
//! The parts of this table that the prose states directly:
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
//! ## Timing that follows from the table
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
//!   last word arrives;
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

    /// Raises AUDxDR, and AUDxDSR with it if `lenfin` is true now
    /// ("AUDxDSR = AUDxDR · dmasen"; `dmasen` is true "only when LENFIN=1",
    /// from the legible fragments of the notes in Figure 5-8).
    fn raise_dma_request(&mut self) {
        self.dma_request = true;
        if self.len_counter == 1 {
            self.dma_reload = true;
        }
    }

    /// One data word came in: "The length counter counts down once with each
    /// word that comes in." When it has finished, "the length counter is
    /// reloaded" and the interrupt is prepared.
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
    // UNDOCUMENTED (Figure 5-8): the signal list has `volcntrld`, "reload
    // volume counter from back-up latch", but the prose never says on which
    // transitions it happens. Chosen: the volume latch acts on the output at
    // once.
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
        let c = &mut self.channels[channel];
        c.dat_latch = word;

        // DMA was turned off while the channel waited for a word, and the
        // tick that takes it back to idle has not come yet.
        if !on && matches!(c.state, AudioState::DmaStart | AudioState::DmaWait) {
            c.go_idle();
        }

        match c.state {
            AudioState::Idle => {
                if on {
                    // DMA was turned on and the tick that leaves the idle
                    // state has not come yet. Only the latch is loaded.
                    return;
                }
                // 000 -> 010: "transfer to the main loop ... occurs
                // immediately after data is written by the processor."
                c.state = AudioState::High;
                c.buffer = c.dat_latch;
                c.per_counter = c.per_latch;
                // UNDOCUMENTED (Figure 5-8): whether this transition
                // requests the interrupt. The state machine prose only
                // names the word transitions 011-010. Chosen: it does,
                // because chapter 7 says "In manual mode, it occurs when the
                // audio data register is ready to accept another word of
                // data", which is the case as soon as the latch has been
                // copied to the output buffer; and because chapter 5 says
                // the output ceases "if you do not write a new set of data
                // ... before two sampling intervals have elapsed", which is
                // true of the first word only if its interrupt is already
                // pending at the first word boundary.
                if napnav {
                    interrupts.request(IrqSource::audio(channel));
                }
                self.present(channel, adkcon);
            }
            AudioState::DmaStart => {
                // 001 -> 101: "the first data word must be thrown away.
                // State 101 is entered as soon as this word arrives; a
                // request for the next data word has already gone out."
                c.state = AudioState::DmaWait;
                c.raise_dma_request();
                // UNDOCUMENTED (Figure 5-8): whether the interrupt of the
                // start is requested here or on entering 010. Chosen: here.
                // The pointer has just been loaded from the location
                // register and "Interrupts occur immediately after the audio
                // DMA channel has read the location and length registers";
                // the list "System Response" in chapter 5 also puts the
                // interrupt before the first retrieval of audio data.
                interrupts.request(IrqSource::audio(channel));
            }
            AudioState::DmaWait => {
                // 101 -> 010: "When the data arrives, state 010 is entered."
                c.count_word();
                c.state = AudioState::High;
                c.buffer = c.dat_latch;
                c.per_counter = c.per_latch;
                if napnav {
                    c.raise_dma_request();
                }
                self.present(channel, adkcon);
            }
            AudioState::High | AudioState::Low => {
                // "The length counter counts down once with each word that
                // comes in." This is taken literally: every word counts,
                // also one written by the processor and also while DMA is
                // off, where the counter has no effect.
                c.count_word();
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
                if on {
                    // 000 -> 001: "transition to the 001 state occurs and
                    // DMA requests are sent to Agnus as soon as DMA is
                    // turned on." The restart request goes with the first
                    // request whatever the length counter holds; chapter 5
                    // lists the copies made "as soon as DMA starts": the
                    // length register, then the location register.
                    //
                    // UNDOCUMENTED (Figure 5-8): on which transition the
                    // length counter is first loaded, and whether the
                    // discarded word is counted. Chosen: loaded here and not
                    // counted, so that a waveform has exactly AUDxLEN words,
                    // "the number of words in the data set".
                    c.state = AudioState::DmaStart;
                    c.len_counter = c.len_latch;
                    c.intreq2 = false;
                    c.dma_request = true;
                    c.dma_reload = true;
                }
            }
            AudioState::DmaStart | AudioState::DmaWait => {
                // UNDOCUMENTED (Figure 5-8): what these two states do when
                // DMA is turned off before the awaited word arrives. Chosen:
                // back to idle, since the word will never come.
                if !on {
                    c.go_idle();
                }
            }
            AudioState::High => {
                if c.per_counter != 1 {
                    c.per_counter = c.per_counter.wrapping_sub(1);
                    return;
                }
                // 010 -> 011.
                c.state = AudioState::Low;
                c.per_counter = c.per_latch;
                if period_attached {
                    // `pbufld2`: "Like pbufld1, but only during 010-011
                    // with attach period." "In attach period, a set of
                    // requests occurs on the 010-011 transition."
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
                // "As long as the interrupt is cleared by the processor in
                // time, the machine remains in the main loop. Otherwise, it
                // enters the idle state." With DMA on, "the main loop
                // continues until the DMA is turned off."
                if !on && interrupts.is_pending(source) {
                    c.go_idle();
                    return;
                }
                // 011 -> 010.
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
    // next channel. The prose says "each time the period register of the
    // modulator channel times out". Chosen: at the transition that starts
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
            if matches!(c.state, AudioState::High | AudioState::Low) {
                c.per_counter = c.per_counter.wrapping_sub(ticks as u16);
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
