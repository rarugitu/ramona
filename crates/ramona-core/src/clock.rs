//! The battery-backed clock: OKI's MSM6242B, as the Amiga 500 Plus has it.
//!
//! Sources, and the short names used for them in comments:
//!
//! - **DS**: OKI Semiconductor, "MSM6242B, Direct Bus Connected CMOS Real
//!   Time Clock/Calendar", data sheet FEDL6242B-02;
//! - **SM**: Commodore International Spare Parts, "Service Manual A500 Plus",
//!   October 1991, with the schematic of the board.
//!
//! # The registers
//!
//! Sixteen registers of four bits (DS Figure 1). The first thirteen are the
//! digits of the date and the time, the ones before the tens: seconds,
//! minutes, hours, day, month and year, and the day of the week. Three are
//! for control. A bit that does not exist is "unrecognized during a write
//! and held at '0' during a read".
//!
//! # On the board
//!
//! The address inputs A0 to A3 are on the processor's address lines A2 to
//! A5, the data lines D0 to D3 on those of the same number, and the second
//! chip select on the supply (SM, schematic sheet 8). So register `n` is the
//! low half of the byte at `$DC0001 + 4 * n`. The output STD.P goes to a
//! solder pad: the clock cannot interrupt the processor.
//!
//! # Time
//!
//! The chip counts in the time of the machine, so that a run can be
//! repeated. A real one also counts while the computer is off. The host
//! makes up for that with [`Clock::host_time`]: it says what time it is when
//! the machine is turned on, goes on after a pause or comes from a saved
//! state. As long as no program has set the clock, the clock then shows that
//! time. Once one has, the clock goes forward by the time that has passed
//! since the host last said, and keeps its difference.
//!
//! The chip is brought up to date when somebody looks at it, not in every
//! colour clock.
//!
//! # What is not there
//!
//! The TEST bit can be written and read and does nothing (it makes the chip
//! count fast, "Test Mode"). The delays of up to 125 microseconds that DS
//! gives for the busy time of a carry, the 30-second adjustment and the STOP
//! bit are none here: each is done at once, so BUSY always reads 0, which
//! says that the digits can be read and written.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// The numbers of the registers.
mod register {
    pub const S1: usize = 0x0;
    pub const S10: usize = 0x1;
    pub const MI1: usize = 0x2;
    pub const H1: usize = 0x4;
    pub const H10: usize = 0x5;
    pub const D1: usize = 0x6;
    pub const MO1: usize = 0x8;
    pub const MO10: usize = 0x9;
    pub const Y1: usize = 0xA;
    pub const Y10: usize = 0xB;
    pub const W: usize = 0xC;
    pub const CD: usize = 0xD;
    pub const CE: usize = 0xE;
    pub const CF: usize = 0xF;
}
use register::{CD, CE, CF, D1, H1, H10, MI1, MO1, MO10, S1, S10, W, Y1, Y10};

/// How many registers hold digits.
const DIGITS: usize = 13;

/// The bits that exist in each digit (DS Figure 1).
const EXISTING: [u8; DIGITS] = [15, 7, 15, 7, 15, 7, 15, 3, 15, 1, 15, 15, 7];

/// Register D: HOLD, the interrupt flag and the 30-second adjustment. (Bit
/// 1 is BUSY.)
const CD_HOLD: u8 = 0x1;
const CD_IRQ: u8 = 0x4;
const CD_ADJUST: u8 = 0x8;
/// Register E: MASK, and interrupt mode instead of standard pulses. Bits 3
/// and 2 select the period.
const CE_MASK: u8 = 0x1;
const CE_INTERRUPT: u8 = 0x2;
/// Register F: RESET, STOP and the 24-hour mode. (Bit 3 is TEST.)
const CF_RESET: u8 = 0x1;
const CF_STOP: u8 = 0x2;
const CF_24_HOURS: u8 = 0x4;
/// Register H10: PM in the 12-hour mode.
const H10_PM: u8 = 0x4;

/// The chip's divider is followed in steps of 1/128 second, 7.8125 ms: the
/// width of a standard pulse (DS, register E, note d).
const TICKS_PER_SECOND: u64 = 128;
const SECONDS_PER_DAY: u64 = 86_400;

/// What a carry has reached, for the interrupt flag: the units of Table 2.
const CARRY_SECOND: u8 = 1;
const CARRY_MINUTE: u8 = 2;
const CARRY_HOUR: u8 = 4;

/// The clock chip. See the [module documentation](self).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    /// Colour clocks per second. Follows from the configuration.
    cck_hz: u32,
    /// The digits, in the order of the registers.
    digits: [u8; DIGITS],
    hold: bool,
    /// The interrupt flag.
    irq: bool,
    /// Registers E and F.
    ce: u8,
    cf: u8,
    /// A second has passed under HOLD.
    held_back: bool,
    /// Where in its second the clock is, in 1/128 seconds, and the rest
    /// below that, in 1/128 of a colour clock.
    tick: u8,
    rest: u64,
    /// The colour clock up to which all of this is worked out.
    cck: u64,
    /// What the host said last: its seconds, and the colour clock then.
    host: Option<(u64, u64)>,
    /// A program has written a digit, or used the adjustment.
    programmed: bool,
}

impl Clock {
    /// A clock that runs, in the 24-hour mode, with its output masked.
    ///
    /// UNDOCUMENTED: what the chip holds when its battery is new is
    /// "undefined" (DS, Figure 20). Here it is midnight on 1 January 1978,
    /// a Sunday, until the host says what time it is: the beginning of the
    /// Amiga's own time, to which the system resets the clock (Amiga ROM
    /// Kernel Reference Manual: Devices, "BattClock Resource").
    #[must_use]
    pub const fn new(cck_hz: u32) -> Self {
        Self {
            cck_hz,
            digits: [0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 8, 7, 0],
            hold: false,
            irq: false,
            ce: CE_MASK,
            cf: CF_24_HOURS,
            held_back: false,
            tick: 0,
            rest: 0,
            cck: 0,
            host: None,
            programmed: false,
        }
    }

    /// Lets a new clock begin at colour clock `cck` of a machine that has
    /// run already.
    pub(crate) fn start_at(&mut self, cck: u64) {
        self.cck = cck;
    }

    // ----- The processor's side -----

    /// Reads register `register` (0 to 15) at colour clock `cck`.
    pub fn read(&mut self, register: u8, cck: u64) -> u8 {
        self.advance_to(cck);
        match usize::from(register & 0xF) {
            CD => (u8::from(self.hold) * CD_HOLD) | (u8::from(self.irq) * CD_IRQ),
            CE => self.ce,
            CF => self.cf,
            // "In reading out the PM/AM bit in the 24-hour mode, it is
            // continuously read out as 0" (DS, note d on the registers).
            H10 if self.cf & CF_24_HOURS != 0 => self.digits[H10] & !H10_PM,
            digit => self.digits[digit],
        }
    }

    /// Writes register `register` (0 to 15) at colour clock `cck`.
    pub fn write(&mut self, register: u8, value: u8, cck: u64) {
        self.advance_to(cck);
        let value = value & 0xF;
        match usize::from(register & 0xF) {
            CD => {
                // "The IRQ FLAG bit can only be set to a '0'" (Figure 1,
                // note 3).
                self.irq &= value & CD_IRQ != 0;
                if value & CD_ADJUST != 0 {
                    self.adjust();
                }
                self.hold = value & CD_HOLD != 0;
                if !self.hold && std::mem::take(&mut self.held_back) {
                    // "If a carry occurs the S1 counter will be incremented
                    // by 1 second after HOLD = 0."
                    let carry = self.count_second();
                    self.signal(carry);
                }
            }
            CE => self.ce = value,
            CF => {
                // "REST bit must = 1 to write to the 24/12 hour bit."
                // UNDOCUMENTED: whether a write that sets both is enough.
                // Here it is.
                let hours = if (self.cf | value) & CF_RESET != 0 {
                    value & CF_24_HOURS
                } else {
                    self.cf & CF_24_HOURS
                };
                self.cf = value & !CF_24_HOURS | hours;
                if self.cf & CF_RESET != 0 {
                    self.clear_divider();
                }
            }
            digit => {
                self.digits[digit] = value & EXISTING[digit];
                self.programmed = true;
            }
        }
    }

    // ----- The host's side -----

    /// The host says that its clock shows `seconds` since the beginning of
    /// 1970, in local time, at colour clock `cck`. See "Time" in the [module
    /// documentation](self).
    pub fn host_time(&mut self, seconds: u64, cck: u64) {
        self.advance_to(cck);
        if !self.programmed {
            self.set(seconds);
        } else if let Some((then, at)) = self.host
            && self.cf & (CF_STOP | CF_RESET) == 0
        {
            // UNDOCUMENTED, and no matter of the hardware: a host whose
            // clock went back, or that ran the machine faster than real
            // time, does not turn the clock back.
            let counted = (cck - at) / u64::from(self.cck_hz);
            self.count(seconds.saturating_sub(then).saturating_sub(counted));
        }
        self.host = Some((seconds, cck));
    }

    /// The machine's count of colour clocks, which is at `cck`, starts again
    /// at zero. The clock goes on.
    pub fn restart_count(&mut self, cck: u64) {
        self.advance_to(cck);
        self.cck = 0;
        if let Some((seconds, at)) = &mut self.host {
            *seconds += (cck - *at) / u64::from(self.cck_hz);
            *at = 0;
        }
    }

    /// Puts a date and a time into the digits.
    fn set(&mut self, seconds: u64) {
        let (mut days, time) = (seconds / SECONDS_PER_DAY, seconds % SECONDS_PER_DAY);
        // 1 January 1970 was a Thursday; Sunday is 0 (DS Table 1).
        let weekday = (days + 4) % 7;
        let mut year = 1970;
        loop {
            let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let length = if leap { 366 } else { 365 };
            if days < length {
                break;
            }
            days -= length;
            year += 1;
        }
        self.put(Y1, year % 100);
        let mut month = 1;
        while days >= u64::from(self.days_of_month(month)) {
            days -= u64::from(self.days_of_month(month));
            month += 1;
        }
        self.put(MO1, u64::from(month));
        self.put(D1, days + 1);
        let hour = time / 3600;
        if self.cf & CF_24_HOURS != 0 {
            self.put(H1, hour);
        } else {
            self.put(H1, (hour + 11) % 12 + 1);
            self.digits[H10] |= if hour >= 12 { H10_PM } else { 0 };
        }
        self.put(MI1, time / 60 % 60);
        self.put(S1, time % 60);
        self.digits[W] = weekday as u8;
        self.held_back = false;
        self.clear_divider();
    }

    /// Writes a number of two digits; `ones` is the register of its ones.
    fn put(&mut self, ones: usize, value: u64) {
        self.digits[ones] = (value % 10) as u8;
        self.digits[ones + 1] = (value / 10 % 10) as u8;
    }

    // ----- Counting -----

    fn clear_divider(&mut self) {
        self.tick = 0;
        self.rest = 0;
    }

    /// Lets the time up to colour clock `cck` pass.
    fn advance_to(&mut self, cck: u64) {
        let passed = cck.saturating_sub(self.cck);
        self.cck = cck;
        // REST holds the divider at zero, STOP keeps the crystal from it
        // (DS, register F).
        if passed == 0 || self.cf & (CF_RESET | CF_STOP) != 0 {
            return;
        }
        let hz = u64::from(self.cck_hz);
        // In two steps, so that no length of time is too long.
        let mut ticks = passed / hz * TICKS_PER_SECOND;
        let rest = self.rest + passed % hz * TICKS_PER_SECOND;
        ticks += rest / hz;
        self.rest = rest % hz;
        if ticks == 0 {
            return;
        }
        let sum = u64::from(self.tick) + ticks;
        self.tick = (sum % TICKS_PER_SECOND) as u8;
        // A standard pulse ends by itself after 1/128 second.
        if self.ce & CE_INTERRUPT == 0 {
            self.irq = false;
        }
        if self.ce >> 2 == 0 && (ticks > 1 || self.tick & 1 == 0) {
            self.pulse(self.tick & 1 == 0);
        }
        let seconds = sum / TICKS_PER_SECOND;
        if seconds > 0 {
            self.count(seconds);
        }
    }

    /// `seconds` carries reach the digits.
    fn count(&mut self, mut seconds: u64) {
        if seconds == 0 {
            return;
        }
        if self.hold {
            // "This condition is guaranteed as long as HOLD = 1 does not
            // exceed 1 second": one second is made up for, and no more.
            self.held_back = true;
            return;
        }
        let mut carry = 0;
        while seconds >= SECONDS_PER_DAY {
            self.count_day();
            carry = CARRY_SECOND | CARRY_MINUTE | CARRY_HOUR;
            seconds -= SECONDS_PER_DAY;
        }
        for _ in 0..seconds {
            carry |= self.count_second();
        }
        self.signal(carry);
    }

    /// Passes a carry on to the interrupt flag (DS Table 2).
    fn signal(&mut self, carry: u8) {
        let wanted = match self.ce >> 2 {
            0 => return,
            1 => CARRY_SECOND,
            2 => CARRY_MINUTE,
            _ => CARRY_HOUR,
        };
        if carry & wanted != 0 {
            self.pulse(self.tick == 0);
        }
    }

    /// The moment of the interrupt or the standard pulse; `now` if it is in
    /// the present 1/128 second.
    fn pulse(&mut self, now: bool) {
        if self.ce & CE_MASK == 0 && (now || self.ce & CE_INTERRUPT != 0) {
            self.irq = true;
        }
    }

    /// One counter of two digits goes up. Returns whether it carries, which
    /// it does from `last` to `first`.
    ///
    /// UNDOCUMENTED: what becomes of digits that are none; "it can result in
    /// erroneous clock data being read back". Here a number of `last` or
    /// more carries.
    fn count_up(&mut self, ones: usize, first: u64, last: u64) -> bool {
        let value = u64::from(self.digits[ones]) + 10 * u64::from(self.digits[ones + 1]);
        let carries = value >= last;
        self.put(ones, if carries { first } else { value + 1 });
        carries
    }

    fn count_second(&mut self) -> u8 {
        if !self.count_up(S1, 0, 59) {
            return CARRY_SECOND;
        }
        self.count_minute()
    }

    fn count_minute(&mut self) -> u8 {
        if !self.count_up(MI1, 0, 59) {
            return CARRY_SECOND | CARRY_MINUTE;
        }
        self.count_hour();
        CARRY_SECOND | CARRY_MINUTE | CARRY_HOUR
    }

    fn count_hour(&mut self) {
        let pm = self.digits[H10] & H10_PM;
        self.digits[H10] &= !H10_PM;
        if self.cf & CF_24_HOURS != 0 {
            if self.count_up(H1, 0, 23) {
                self.count_day();
            }
            return;
        }
        // 12, 1, 2 ... 11, and the half of the day changes from 11 to 12.
        let eleven = self.digits[H1] == 1 && self.digits[H10] == 1;
        self.count_up(H1, 1, 12);
        let after = if eleven { pm ^ H10_PM } else { pm };
        self.digits[H10] |= after;
        if eleven && after == 0 {
            self.count_day();
        }
    }

    /// "If the date February 29 or November 31, 1985, was written, it would
    /// be changed automatically to March 1, or December 1, 1985 at the exact
    /// time at which a carry pulse occurs for the day's digit" (DS, note e
    /// on the registers).
    fn count_day(&mut self) {
        self.digits[W] = if self.digits[W] >= 6 {
            0
        } else {
            self.digits[W] + 1
        };
        let month = self.digits[MO1] + 10 * self.digits[MO10];
        let days = u64::from(self.days_of_month(month));
        if self.count_up(D1, 1, days) && self.count_up(MO1, 1, 12) {
            self.count_up(Y1, 0, 99);
        }
    }

    /// UNDOCUMENTED: which years are leap years. The chip "is capable of
    /// identifying a leap year automatically" and has two digits of the
    /// year: here it is every fourth, with 00, which is right up to 2099.
    fn days_of_month(&self, month: u8) -> u8 {
        let year = self.digits[Y1] + 10 * self.digits[Y10];
        match month {
            2 if year.is_multiple_of(4) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }

    /// The 30-second adjustment: to the nearest whole minute. From the 30th
    /// second on "a carry can occur" (DS, register E, note f).
    fn adjust(&mut self) {
        self.programmed = true;
        let up = self.digits[S10] >= 3;
        self.digits[S1] = 0;
        self.digits[S10] = 0;
        if up {
            let carry = self.count_minute();
            self.signal(carry & !CARRY_SECOND);
        }
    }

    // ----- Saved states -----

    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            cck_hz: _,
            digits,
            hold,
            irq,
            ce,
            cf,
            held_back,
            tick,
            rest,
            cck,
            host,
            programmed,
        } = self;
        w.u8s(digits);
        w.bool(*hold);
        w.bool(*irq);
        w.u8(*ce);
        w.u8(*cf);
        w.bool(*held_back);
        w.u8(*tick);
        w.u64(*rest);
        w.u64(*cck);
        w.bool(host.is_some());
        let (seconds, at) = host.unwrap_or((0, 0));
        w.u64(seconds);
        w.u64(at);
        w.bool(*programmed);
    }

    /// `now` is the colour clock the machine has reached.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>, now: u64) -> Result<(), StateError> {
        let Self {
            cck_hz,
            digits,
            hold,
            irq,
            ce,
            cf,
            held_back,
            tick,
            rest,
            cck,
            host,
            programmed,
        } = self;
        r.u8s(digits)?;
        ensure(
            digits.iter().zip(EXISTING).all(|(d, bits)| d & !bits == 0),
            "the clock has bits that do not exist",
        )?;
        *hold = r.bool()?;
        *irq = r.bool()?;
        *ce = r.u8()?;
        *cf = r.u8()?;
        ensure(*ce <= 0xF && *cf <= 0xF, "the clock has four data lines")?;
        *held_back = r.bool()?;
        *tick = r.u8()?;
        *rest = r.u64()?;
        ensure(
            u64::from(*tick) < TICKS_PER_SECOND && *rest < u64::from(*cck_hz),
            "the clock is outside its second",
        )?;
        *cck = r.u64()?;
        let said = r.bool()?;
        let (seconds, at) = (r.u64()?, r.u64()?);
        ensure(
            *cck <= now && at <= now,
            "the clock is ahead of the machine",
        )?;
        // Far more than any clock of a host shows, and nothing overflows.
        ensure(seconds < 1 << 40, "there is no such time")?;
        *host = said.then_some((seconds, at));
        *programmed = r.bool()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u32 = 3_546_895;

    fn second(n: u64) -> u64 {
        n * u64::from(HZ)
    }

    /// Year, month, day, weekday, hour register pair, minutes, seconds.
    fn show(clock: &mut Clock, cck: u64) -> String {
        let d: Vec<u8> = (0..13).map(|n| clock.read(n, cck)).collect();
        format!(
            "{}{}-{}{}-{}{} w{} {}{}:{}{}:{}{}",
            d[11], d[10], d[9], d[8], d[7], d[6], d[12], d[5], d[4], d[3], d[2], d[1], d[0]
        )
    }

    fn set_digits(clock: &mut Clock, digits: [u8; 13], cck: u64) {
        for (register, digit) in digits.into_iter().enumerate() {
            clock.write(register as u8, digit, cck);
        }
    }

    #[test]
    fn shows_the_time_of_the_host() {
        let mut clock = Clock::new(HZ);
        assert_eq!(show(&mut clock, 0), "78-01-01 w0 00:00:00");
        // 2024-02-29 23:59:58, a Thursday.
        clock.host_time(1_709_251_198, 0);
        assert_eq!(show(&mut clock, 0), "24-02-29 w4 23:59:58");
        assert_eq!(show(&mut clock, second(2) - 1), "24-02-29 w4 23:59:59");
        assert_eq!(show(&mut clock, second(2)), "24-03-01 w5 00:00:00");
    }

    #[test]
    fn the_end_of_a_century_and_dates_that_do_not_exist() {
        let mut clock = Clock::new(HZ);
        // Friday, 31 December 1999, 23:59:59.
        set_digits(&mut clock, [9, 5, 9, 5, 3, 2, 1, 3, 2, 1, 9, 9, 5], 0);
        assert_eq!(show(&mut clock, second(1)), "00-01-01 w6 00:00:00");
        // The two examples of the data sheet, in 1985.
        for (day, month, after) in [([9, 2], [2, 0], "85-03-01"), ([1, 3], [1, 1], "85-12-01")] {
            let mut clock = Clock::new(HZ);
            let digits = [
                9, 5, 9, 5, 3, 2, day[0], day[1], month[0], month[1], 5, 8, 0,
            ];
            set_digits(&mut clock, digits, 0);
            assert!(show(&mut clock, second(1)).starts_with(after));
        }
    }

    #[test]
    fn counts_twelve_hours_twice() {
        let mut clock = Clock::new(HZ);
        // The mode can only be changed together with REST.
        clock.write(0xF, 0, 0);
        assert_eq!(clock.read(0xF, 0), 4);
        clock.write(0xF, 1, 0);
        clock.write(0xF, 0, 0);
        assert_eq!(clock.read(0xF, 0), 0);
        // 11:59:59 AM: H10 has PM in bit 2.
        set_digits(&mut clock, [9, 5, 9, 5, 1, 1, 1, 0, 1, 0, 0, 9, 1], 0);
        assert_eq!(show(&mut clock, second(1)), "90-01-01 w1 52:00:00");
        assert_eq!(show(&mut clock, second(3601)), "90-01-01 w1 41:00:00");
        let midnight = second(1 + 12 * 3600);
        assert_eq!(show(&mut clock, midnight - 1), "90-01-01 w1 51:59:59");
        assert_eq!(show(&mut clock, midnight), "90-01-02 w2 12:00:00");
        // The host's time is shown in the same way.
        let mut clock = Clock::new(HZ);
        clock.write(0xF, 1, 0);
        clock.write(0xF, 0, 0);
        clock.host_time(13 * 3600, 0);
        assert_eq!(show(&mut clock, 0), "70-01-01 w4 41:00:00");
        clock.host_time(0, 0);
        assert_eq!(show(&mut clock, 0), "70-01-01 w4 12:00:00");
    }

    #[test]
    fn hold_keeps_the_digits_and_makes_up_for_one_second() {
        let mut clock = Clock::new(HZ);
        clock.write(0xD, 1, second(1) - 10);
        assert_eq!(clock.read(0xD, second(1)), 1, "held, not busy");
        assert_eq!(clock.read(0, second(1) + 10), 0);
        clock.write(0xD, 0, second(1) + 20);
        assert_eq!(clock.read(0, second(1) + 20), 1);
        assert_eq!(clock.read(0, second(2)), 2, "the divider went on");
        clock.write(0xD, 1, second(2));
        clock.write(0xD, 0, second(9));
        assert_eq!(clock.read(0, second(9)), 3);
    }

    #[test]
    fn stop_and_reset() {
        let mut clock = Clock::new(HZ);
        let half = second(1) / 2;
        clock.write(0xF, 6, half);
        clock.write(0xF, 4, second(10));
        assert_eq!(clock.read(0, second(10) + half - 100), 0);
        assert_eq!(clock.read(0, second(10) + half + 100), 1);
        // RESET throws the part of the second away.
        clock.write(0xF, 5, second(11));
        clock.write(0xF, 4, second(11));
        assert_eq!(clock.read(0, second(12) - 1), 1);
        assert_eq!(clock.read(0, second(12)), 2);
    }

    #[test]
    fn adjusts_to_the_nearest_minute() {
        for (seconds, after) in [([9, 2], "00:10:00"), ([0, 3], "00:11:00")] {
            let mut clock = Clock::new(HZ);
            let digits = [seconds[0], seconds[1], 0, 1, 0, 0, 1, 0, 1, 0, 0, 9, 1];
            set_digits(&mut clock, digits, 0);
            clock.write(0xD, 8, 0);
            assert!(show(&mut clock, 0).ends_with(after));
            assert_eq!(clock.read(0xD, 0), 0);
        }
    }

    #[test]
    fn the_interrupt_flag() {
        // Interrupt mode, once a second: the flag stays until it is cleared.
        let mut clock = Clock::new(HZ);
        clock.write(0xE, 0b0110, 0);
        assert_eq!(clock.read(0xD, second(1) - 1), 0);
        assert_eq!(clock.read(0xD, second(1) + second(1) / 2), 4);
        clock.write(0xD, 4, second(1) + second(1) / 2);
        assert_eq!(clock.read(0xD, second(1) + second(1) / 2), 4);
        clock.write(0xD, 0, second(1) + second(1) / 2);
        assert_eq!(clock.read(0xD, second(1) + second(1) / 2), 0);
        // A standard pulse is 1/128 second long.
        clock.write(0xE, 0b0100, second(2) - 1);
        assert_eq!(clock.read(0xD, second(2)), 4);
        assert_eq!(clock.read(0xD, second(2) + second(1) / 100), 0);
        // Every minute, and masked.
        clock.write(0xE, 0b1010, second(2) + second(1) / 100);
        assert_eq!(clock.read(0xD, second(59)), 0);
        assert_eq!(clock.read(0xD, second(60)), 4);
        clock.write(0xE, 0b1011, second(61));
        clock.write(0xD, 0, second(61));
        assert_eq!(clock.read(0xD, second(121)), 0);
        // 64 times a second.
        clock.write(0xE, 0b0000, second(121));
        assert_eq!(clock.read(0xD, second(121) + second(1) / 100), 0);
        assert_eq!(clock.read(0xD, second(121) + second(1) / 60), 4);
    }

    #[test]
    fn bits_that_do_not_exist_read_as_zero() {
        let mut clock = Clock::new(HZ);
        set_digits(&mut clock, [0xFF; 13], 0);
        let read: Vec<u8> = (0..13).map(|n| clock.read(n, 0)).collect();
        // The PM bit is not shown in the 24-hour mode.
        assert_eq!(read, [15, 7, 15, 7, 15, 3, 15, 3, 15, 1, 15, 15, 7]);
        // Counting on from there does not fail.
        clock.read(0, second(100_000));
    }

    #[test]
    fn keeps_the_difference_a_program_has_made() {
        let mut clock = Clock::new(HZ);
        clock.host_time(1_000_000, 0);
        // The host is right again after a pause: ten seconds here, an hour
        // there.
        clock.host_time(1_003_600, second(10));
        let mut right = Clock::new(HZ);
        right.host_time(1_003_600, 0);
        assert_eq!(show(&mut clock, second(10)), show(&mut right, 0));
        // 1 May 1990, 12:00:00, a Tuesday.
        let noon = [0, 0, 0, 0, 2, 1, 1, 0, 5, 0, 0, 9, 2];
        set_digits(&mut clock, noon, second(10));
        assert_eq!(show(&mut clock, second(20)), "90-05-01 w2 12:00:10");
        // Two days and five seconds later by the host, with ten of the
        // seconds counted already.
        clock.host_time(1_003_600 + 172_805 + 10, second(20));
        assert_eq!(show(&mut clock, second(20)), "90-05-03 w4 12:00:15");
        // A host that goes back changes nothing.
        clock.host_time(5, second(21));
        assert_eq!(show(&mut clock, second(21)), "90-05-03 w4 12:00:16");
    }

    #[test]
    fn goes_on_when_the_count_of_the_machine_starts_again() {
        let mut clock = Clock::new(HZ);
        clock.host_time(1_000_000, second(5));
        let before = show(&mut clock, second(65));
        clock.restart_count(second(65));
        assert_eq!(show(&mut clock, 0), before);
        clock.write(0, 0, 0);
        clock.host_time(1_000_060, 0);
        let mut second_digit = clock.clone();
        assert_eq!(second_digit.read(0, 0), 0, "nothing was missed");
    }

    #[test]
    fn a_saved_clock_goes_on() {
        let mut clock = Clock::new(HZ);
        clock.host_time(1_700_000_000, 1234);
        clock.write(0xE, 0b1000, 5678);
        clock.write(0xD, 1, second(3));
        clock.read(0, second(4) + 99);
        let mut w = Writer::with_capacity(100);
        clock.save_state(&mut w);
        let bytes = w.into_bytes();
        let mut back = Clock::new(HZ);
        back.load_state(&mut Reader::new(&bytes, 1), second(5))
            .expect("it was just saved");
        assert_eq!(back, clock);
        assert!(
            Clock::new(HZ)
                .load_state(&mut Reader::new(&bytes, 1), second(4))
                .is_err(),
            "a clock ahead of the machine"
        );
    }
}
