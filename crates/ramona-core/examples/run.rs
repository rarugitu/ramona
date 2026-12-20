//! Runs an Amiga on a ROM image for a number of fields and reports
//! what state it is in. A tool for working on the core, not a front end:
//! no window, no sound output, standard library only.
//!
//! ```text
//! cargo run --release -p ramona-core --example run -- --rom <file> [options]
//! ```
//!
//! Nothing is built in and nothing is downloaded: you supply the ROM file.
//! The report holds addresses, counts, names and values of hardware
//! registers, and processor registers. It never prints the contents of the
//! ROM or of memory; the README of this crate says how to report a problem
//! with it.
//!
//! # The machine
//!
//! - `--rom <file>`: the ROM image, 262,144 or 524,288 bytes.
//! - `--df0 <adf>`: an ADF image of 901,120 bytes for the internal drive.
//! - `--machine <name>`: `a500` (the default), `a500plus` or `a1200`.
//! - `--chip <KB>`: Chip memory, 256 or 512, up to 1024 on an A500 Plus and
//!   2048 on an A1200. Without it, what the machine was sold with: 512, 1024
//!   and 2048.
//! - `--slow <KB>`: slow memory at `$C00000`, 0 to 1536 in steps of 256
//!   (default 512 on an A500 and 0 on the others; an A1200 has none).
//! - `--ntsc`: an NTSC machine instead of a PAL one.
//!
//! # Saved states
//!
//! - `--save-state <file>`: writes the complete state of the machine to
//!   the file when the run is over (`ramona_core::state` describes what
//!   that is).
//! - `--load-state <file>`: starts from the state in the file instead of
//!   turning the machine on. `--rom` is still needed, and it has to be the
//!   ROM the state was saved with: a state names its ROM and does not
//!   contain it. The same holds for `--df0` if the state has a disk in the
//!   internal drive that was made from an image. (If the drive is empty in
//!   the state, `--df0` puts a disk in, as it does without a state.) The
//!   machine is the one of the state: `--machine`, `--chip`, `--slow` and
//!   `--ntsc` are not used. A file that is not a state, is damaged, comes from a
//!   version this build does not read or needs another ROM or disk is
//!   refused, and the message says which of these it is.
//!
//! A state file holds the contents of the machine's memory, and the tracks
//! a program wrote to its disk. It is as private as a memory dump: do not
//! attach one to a problem report.
//!
//! # How long, and when to stop
//!
//! - `--frames N`: how many fields to run (default 50, one second).
//! - `--stop`: stop before that, and say why, when
//!   - the processor halts (a double bus or address fault, UM 6.3.9),
//!   - the processor is about to execute outside ROM and RAM, or
//!   - the processor has been in the same small loop, or stopped by STOP
//!     with no interrupt to wake it, for more than `--loop-frames` fields.
//!
//!   Without `--stop` the same things are noticed and reported at the end.
//!   A program that waits for something, a disk for instance, with few
//!   instructions is such a loop too, and nothing is wrong with it.
//! - `--loop-frames N`: how many fields a loop has to last (default 100);
//!   0 means that loops are not looked for.
//!
//! # What to print
//!
//! By default: the state of the machine at the end and a few lines of
//! notes. More on request:
//!
//! - `--report`: everything below that is a list (`--exceptions`,
//!   `--accesses`, `--colours`, `--where`), and `--stop`. The switch to
//!   start with when a ROM does not come up.
//! - `--exceptions`: the exceptions taken, by vector, with the address of
//!   the first one of each.
//! - `--accesses`: the first access to each address where the machine has
//!   nothing, each write to the ROM, and each access to a custom chip
//!   register in the direction it does not have or to an address in the
//!   register block that is not a register: address, kind, how often, and
//!   the address of the instruction that did it first.
//! - `--colours`: the values the processor wrote to COLOR00, the
//!   background colour, in order. A ROM may show what it is doing or what
//!   it found wrong in that colour. The manuals this project works from do
//!   not say which colour means what, so the values are printed as they
//!   are. `--colour-notes <file>` gives meanings of your own: a text file
//!   with lines of a three-digit hexadecimal colour and a text, such as
//!   `0F0 my note`; the text is printed next to a value that matches.
//! - `--blits [M]`: the blits the processor started: how many of each
//!   sort, and the blitter's registers for the first M of them (default
//!   200; 0 for the sorts alone). Not a part of `--report`.
//! - `--chip-watch FIRST-LAST`: who writes to these addresses of Chip
//!   memory (hexadecimal, such as `000400-0007FF`), the disk transfers the
//!   processor starts, and the changes of the Copper's two location
//!   registers, in order. Not a part of `--report`.
//! - `--register-watch LIST`: every access of the processor to these
//!   registers of the custom chips and the 8520s, in order, with the values.
//!   The list is of hexadecimal addresses and ranges with commas between
//!   them, such as `DFF004-DFF007,BFE801`. Repeated accesses of the same
//!   instruction are one line. Not a part of `--report`.
//! - `--where`: where the processor is after the run (one more field is run
//!   on a copy of the machine): how many instructions at how many
//!   addresses, and if it is a small loop, its addresses and the hardware
//!   registers it reads and writes, with the values. It is printed
//!   without being asked for when one of the things `--stop` looks for
//!   was found.
//! - `--frame-log [K]`: one line every K fields (default 1): program
//!   counter, beam position, DMACON, INTENA, INTREQ, BPLCON0, the Copper's
//!   two location registers, COLOR00, motor and cylinder of each drive,
//!   the power light and the overlay.
//! - `--screenshot out.ppm`: writes the last field as a binary PPM picture
//!   of 736 by 284 pixels (pixels are half as wide as they are high).
//! - `--screenshot-every K`: with `--screenshot out.ppm`, also writes
//!   every K-th field, as `out-000050.ppm`, `out-000100.ppm` and so on.
//! - `--trace [M]`: prints the address of each of the first M instructions
//!   (default 1000) before it is executed.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

use ramona_core::agnus::VideoStandard;
use ramona_core::blitter::{bltcon0, bltcon1};
use ramona_core::cia::{Cia, reg};
use ramona_core::cpu::State;
use ramona_core::floppy::Disk;
use ramona_core::machine::access::{
    AccessKind, AccessLog, BLITS_KEPT, BlitRecord, CHIP_EVENTS_KEPT, ChipEvent, REGISTER_RUNS_KEPT,
};
use ramona_core::machine::{
    FRAME_HEIGHT, FRAME_WIDTH, Machine, MachineConfig, RUN_FRAME_LIMIT_CLOCKS,
};
use ramona_core::state::{self, StateDisk, StateError};

/// What the command line asks for.
struct Options {
    rom: String,
    df0: Option<String>,
    machine: MachineConfig,
    chip_kb: Option<usize>,
    slow_kb: Option<usize>,
    ntsc: bool,
    load_state: Option<String>,
    save_state: Option<String>,
    frames: u64,
    stop: bool,
    loop_frames: u64,
    exceptions: bool,
    accesses: bool,
    colours: bool,
    colour_notes: Option<String>,
    blits: Option<u64>,
    chip_watch: Option<(u32, u32)>,
    register_watch: Vec<(u32, u32)>,
    whereabouts: bool,
    frame_log: u64,
    screenshot: Option<String>,
    screenshot_every: u64,
    trace: u64,
}

const USAGE: &str = "usage: run --rom <file> [--df0 <adf>] [--machine a500|a500plus|a1200]
           [--chip KB] [--slow KB] [--ntsc]
           [--load-state <file>] [--save-state <file>]
           [--frames N] [--stop] [--loop-frames N]
           [--report] [--exceptions] [--accesses] [--colours]
           [--colour-notes <file>] [--blits [M]] [--where]
           [--chip-watch FIRST-LAST] [--register-watch LIST] [--frame-log [K]]
           [--screenshot out.ppm] [--screenshot-every K] [--trace [M]]
The options are described at the top of crates/ramona-core/examples/run.rs.";

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        rom: String::new(),
        df0: None,
        machine: MachineConfig::a500(),
        chip_kb: None,
        slow_kb: None,
        ntsc: false,
        load_state: None,
        save_state: None,
        frames: 50,
        stop: false,
        loop_frames: 100,
        exceptions: false,
        accesses: false,
        colours: false,
        colour_notes: None,
        blits: None,
        chip_watch: None,
        register_watch: Vec::new(),
        whereabouts: false,
        frame_log: 0,
        screenshot: None,
        screenshot_every: 0,
        trace: 0,
    };
    let mut index = 0;
    let value = |index: &mut usize, name: &str| -> Result<String, String> {
        *index += 1;
        args.get(*index)
            .cloned()
            .ok_or_else(|| format!("{name} needs a value"))
    };
    let number = |index: &mut usize, name: &str| -> Result<u64, String> {
        value(index, name)?
            .parse()
            .map_err(|_| format!("{name} needs a number"))
    };
    // A count that may be left out.
    let optional = |index: &mut usize, default: u64| -> u64 {
        match args.get(*index + 1).and_then(|next| next.parse().ok()) {
            Some(count) => {
                *index += 1;
                count
            }
            None => default,
        }
    };
    while index < args.len() {
        match args[index].as_str() {
            "--rom" => options.rom = value(&mut index, "--rom")?,
            "--df0" => options.df0 = Some(value(&mut index, "--df0")?),
            "--machine" => {
                options.machine = match value(&mut index, "--machine")?.as_str() {
                    "a500" => MachineConfig::a500(),
                    "a500plus" => MachineConfig::a500_plus(),
                    "a1200" => MachineConfig::a1200(),
                    _ => return Err("--machine is a500, a500plus or a1200".to_string()),
                };
            }
            "--chip" => options.chip_kb = Some(number(&mut index, "--chip")? as usize),
            "--slow" => options.slow_kb = Some(number(&mut index, "--slow")? as usize),
            "--ntsc" => options.ntsc = true,
            "--load-state" => options.load_state = Some(value(&mut index, "--load-state")?),
            "--save-state" => options.save_state = Some(value(&mut index, "--save-state")?),
            "--frames" => options.frames = number(&mut index, "--frames")?,
            "--stop" => options.stop = true,
            "--loop-frames" => options.loop_frames = number(&mut index, "--loop-frames")?,
            "--report" => {
                options.stop = true;
                options.exceptions = true;
                options.accesses = true;
                options.colours = true;
                options.whereabouts = true;
            }
            "--exceptions" => options.exceptions = true,
            "--accesses" => options.accesses = true,
            "--colours" => options.colours = true,
            "--colour-notes" => {
                options.colour_notes = Some(value(&mut index, "--colour-notes")?);
                options.colours = true;
            }
            "--blits" => options.blits = Some(optional(&mut index, 200)),
            "--chip-watch" => {
                let text = value(&mut index, "--chip-watch")?;
                let range = text.split_once('-').and_then(|(first, last)| {
                    let first = u32::from_str_radix(first, 16).ok()?;
                    Some((first, u32::from_str_radix(last, 16).ok()?))
                });
                options.chip_watch = Some(range.ok_or_else(|| {
                    "--chip-watch needs two hexadecimal addresses, FIRST-LAST".to_string()
                })?);
            }
            "--register-watch" => {
                let text = value(&mut index, "--register-watch")?;
                let ranges: Option<Vec<_>> = text
                    .split(',')
                    .map(|part| {
                        let (first, last) = part.split_once('-').unwrap_or((part, part));
                        let first = u32::from_str_radix(first, 16).ok()?;
                        Some((first, u32::from_str_radix(last, 16).ok()?))
                    })
                    .collect();
                options.register_watch = ranges.ok_or_else(|| {
                    "--register-watch needs hexadecimal addresses or ranges, with commas between them"
                        .to_string()
                })?;
            }
            "--where" => options.whereabouts = true,
            "--frame-log" => options.frame_log = optional(&mut index, 1).max(1),
            "--screenshot" => options.screenshot = Some(value(&mut index, "--screenshot")?),
            "--screenshot-every" => {
                options.screenshot_every = number(&mut index, "--screenshot-every")?;
            }
            "--trace" => options.trace = optional(&mut index, 1000),
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    if options.rom.is_empty() {
        return Err("--rom is required".to_string());
    }
    if options.screenshot_every > 0 && options.screenshot.is_none() {
        return Err("--screenshot-every needs --screenshot <file>".to_string());
    }
    Ok(options)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let options = match parse(&args) {
        Ok(options) => options,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("{message}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

// ----- Watching the processor -----

/// How many different instruction addresses still make a "small loop".
const LOOP_ADDRESSES: usize = 48;
/// How many instruction addresses are remembered for the report of a
/// stop.
const TRAIL: usize = 24;

/// The instruction addresses of one field, as long as they are few.
#[derive(Clone, PartialEq, Eq)]
struct Addresses {
    /// A small hash set: 0 is an empty place (the address is stored plus
    /// one).
    places: [u32; 128],
    count: usize,
    /// More than [`LOOP_ADDRESSES`] different ones: the set is given up.
    many: bool,
    lowest: u32,
    highest: u32,
}

impl Addresses {
    fn new() -> Self {
        Self {
            places: [0; 128],
            count: 0,
            many: false,
            lowest: u32::MAX,
            highest: 0,
        }
    }

    #[inline]
    fn add(&mut self, pc: u32) {
        self.lowest = self.lowest.min(pc);
        self.highest = self.highest.max(pc);
        if self.many {
            return;
        }
        let key = pc.wrapping_add(1);
        let mut place = (pc >> 1) as usize & 127;
        loop {
            if self.places[place] == key {
                return;
            }
            if self.places[place] == 0 {
                break;
            }
            place = (place + 1) & 127;
        }
        if self.count == LOOP_ADDRESSES {
            self.many = true;
        } else {
            self.places[place] = key;
            self.count += 1;
        }
    }

    fn sorted(&self) -> Vec<u32> {
        let mut list: Vec<u32> = self
            .places
            .iter()
            .filter(|&&key| key != 0)
            .map(|key| key.wrapping_sub(1))
            .collect();
        list.sort_unstable();
        list
    }
}

/// What is known about the exceptions of one vector.
#[derive(Clone, Copy)]
struct ExceptionRecord {
    count: u64,
    /// The address of the instruction that was executed, or was about to
    /// be, when the first one was taken.
    first_pc: u32,
    first_field: u64,
}

/// Why the run was ended before its time, or would have been with
/// `--stop`.
enum Finding {
    Halted {
        pc: u32,
        trail: Vec<u32>,
    },
    Outside {
        pc: u32,
        trail: Vec<u32>,
    },
    Loop {
        addresses: Vec<u32>,
        fields: u64,
        stopped: bool,
    },
}

/// What the runner keeps while the machine runs.
struct Watch {
    /// The areas an instruction can be in: Chip memory (or the ROM over
    /// it), slow memory, the ROM.
    chip_end: u32,
    slow_end: u32,
    exceptions: BTreeMap<u8, ExceptionRecord>,
    exceptions_seen: u32,
    trail: [u32; TRAIL],
    trail_at: usize,
    steps: u64,
    field: Addresses,
    previous: Option<Addresses>,
    /// For how many fields in a row the set of addresses has been the
    /// same small one.
    same: u64,
    /// The first finding of each kind (halt, outside, loop), in order.
    findings: Vec<Finding>,
    outside_count: u64,
    loop_reported: bool,
}

impl Watch {
    fn new(machine: &Machine) -> Self {
        Self {
            chip_end: machine.chip_memory().len() as u32,
            slow_end: 0xC0_0000 + machine.slow_memory().len() as u32,
            exceptions: BTreeMap::new(),
            exceptions_seen: machine.cpu().exception_count(),
            trail: [0; TRAIL],
            trail_at: 0,
            steps: 0,
            field: Addresses::new(),
            previous: None,
            same: 0,
            findings: Vec::new(),
            outside_count: 0,
            loop_reported: false,
        }
    }

    /// The last instruction addresses, oldest first.
    fn trail(&self) -> Vec<u32> {
        let filled = (self.steps as usize).min(TRAIL);
        (0..filled)
            .map(|n| self.trail[(self.trail_at + TRAIL - filled + n) % TRAIL])
            .collect()
    }

    fn has(&self, wanted: fn(&Finding) -> bool) -> bool {
        self.findings.iter().any(wanted)
    }

    /// Whether `pc` is an address with ROM or RAM behind it.
    fn inside(&self, pc: u32) -> bool {
        let pc = pc & 0x00FF_FFFF;
        pc < self.chip_end || (0xC0_0000..self.slow_end).contains(&pc) || pc >= 0xF8_0000
    }

    /// Runs one instruction and looks at what it did. Returns `false` if
    /// there is a new finding of the kind that `--stop` stops for.
    fn step(&mut self, machine: &mut Machine) -> bool {
        let pc = machine.cpu().pc();
        let mut fine = true;
        if machine.cpu().state() == State::Running {
            self.field.add(pc);
            if !self.inside(pc) {
                self.outside_count += 1;
                if !self.has(|f| matches!(f, Finding::Outside { .. })) {
                    self.findings.push(Finding::Outside {
                        pc,
                        trail: self.trail(),
                    });
                    fine = false;
                }
            }
            self.trail[self.trail_at] = pc;
            self.trail_at = (self.trail_at + 1) % TRAIL;
            self.steps += 1;
        }
        machine.step_instruction();
        let count = machine.cpu().exception_count();
        if count != self.exceptions_seen {
            // One step takes one exception at most; a second one inside it
            // is the double fault that halts.
            self.exceptions_seen = count;
            let field = machine.frames();
            self.exceptions
                .entry(machine.cpu().last_exception_vector())
                .and_modify(|record| record.count += 1)
                .or_insert(ExceptionRecord {
                    count: 1,
                    first_pc: pc,
                    first_field: field,
                });
        }
        if machine.cpu().state() == State::Halted
            && !self.has(|f| matches!(f, Finding::Halted { .. }))
        {
            self.findings.push(Finding::Halted {
                pc,
                trail: self.trail(),
            });
            fine = false;
        }
        fine
    }

    /// Runs to the end of the field like `Machine::run_frame`. Returns
    /// whether a field ended, and whether nothing was found to stop for.
    fn run_field(&mut self, machine: &mut Machine, stop: bool) -> (bool, bool) {
        let frames = machine.frames();
        // The constant is for the two clocks per colour clock of an A500.
        let clocks = u64::from(machine.config().model.clocks_per_colour_clock());
        let limit = machine.clock() + RUN_FRAME_LIMIT_CLOCKS / 2 * clocks;
        while machine.frames() == frames {
            if machine.clock() >= limit {
                return (false, true);
            }
            if !self.step(machine) && stop {
                return (false, false);
            }
        }
        (true, true)
    }

    /// Compares the field that has ended with the one before. Returns
    /// `false` when the same small loop has lasted `loop_frames` fields.
    fn end_field(&mut self, machine: &Machine, loop_frames: u64) -> bool {
        let field = std::mem::replace(&mut self.field, Addresses::new());
        let small = !field.many;
        if small && self.previous.as_ref() == Some(&field) {
            self.same += 1;
        } else {
            self.same = 0;
        }
        let mut fine = true;
        if small && loop_frames > 0 && self.same >= loop_frames && !self.loop_reported {
            self.loop_reported = true;
            self.findings.push(Finding::Loop {
                addresses: field.sorted(),
                fields: self.same,
                stopped: machine.cpu().state() == State::Stopped,
            });
            fine = false;
        }
        self.previous = Some(field);
        fine
    }
}

// ----- The run -----

/// The machine of the state in the file `path`, with the ROM `rom` and the
/// disk image `df0` if the state's disk in the internal drive needs one.
/// Returns the machine and whether the drive is empty in the state.
fn machine_from_state(
    path: &str,
    rom: Vec<u8>,
    df0: Option<&[u8]>,
) -> Result<(Machine, bool), String> {
    let bytes = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
    let explain = |error: StateError| {
        let hint = match error {
            StateError::WrongRom { .. } => "; give the ROM it was saved with as --rom",
            StateError::MissingDisk { drive: 0, .. } | StateError::WrongDisk { drive: 0, .. } => {
                "; give the disk image it was saved with as --df0"
            }
            StateError::MissingDisk { .. } | StateError::WrongDisk { .. } => {
                "; this tool has only --df0"
            }
            _ => "",
        };
        format!("{path}: {error}{hint}")
    };
    let info = state::inspect(&bytes).map_err(explain)?;
    let empty = info.disks[0] == StateDisk::Empty;
    if info.disks[0] == StateDisk::Whole && df0.is_some() {
        println!("the disk in DF0 is in the state as a whole; --df0 is not used");
    }
    let machine = Machine::from_state(&bytes, rom, &[df0]).map_err(explain)?;
    println!(
        "state loaded from {path}: {} bytes, {:.3} s after power-on",
        bytes.len(),
        machine.clock() as f64 / f64::from(machine.clock_hz()),
    );
    Ok((machine, empty))
}

fn run(options: &Options) -> Result<(), String> {
    let rom = fs::read(&options.rom).map_err(|error| format!("{}: {error}", options.rom))?;
    let image = match &options.df0 {
        Some(path) => Some(fs::read(path).map_err(|error| format!("{path}: {error}"))?),
        None => None,
    };
    let (mut machine, insert) = match &options.load_state {
        Some(path) => machine_from_state(path, rom, image.as_deref())?,
        None => {
            let mut config = options.machine;
            if let Some(size) = options.chip_kb {
                config.chip_memory = size * 1024;
            }
            if let Some(size) = options.slow_kb {
                config.slow_memory = size * 1024;
            }
            if options.ntsc {
                config.video = VideoStandard::Ntsc;
            }
            let machine =
                Machine::new(config, rom).map_err(|error| format!("{}: {error}", options.rom))?;
            (machine, true)
        }
    };
    if insert && let (Some(path), Some(image)) = (&options.df0, &image) {
        let disk = Disk::from_adf_bytes(image)
            .ok_or_else(|| format!("{path}: not an ADF image of 901,120 bytes"))?;
        if machine.insert_disk(0, disk).is_err() {
            return Err("the machine has no drive 0".to_string());
        }
    }
    let notes = match &options.colour_notes {
        Some(path) => colour_notes(path)?,
        None => BTreeMap::new(),
    };
    machine.record_accesses(true);
    machine.watch_blits(options.blits.is_some());
    machine.watch_chip_memory(options.chip_watch);
    machine.watch_registers(&options.register_watch);
    let mut watch = Watch::new(&machine);

    let started = Instant::now();
    let clock = machine.clock();
    if options.trace > 0 {
        let stdout = io::stdout();
        let mut out = BufWriter::new(stdout.lock());
        for _ in 0..options.trace {
            let (line, h) = machine.beam();
            writeln!(
                out,
                "{:06X}  clock {:>10}  line {:>3} h {:>3}",
                machine.cpu().pc(),
                machine.clock(),
                line,
                h
            )
            .map_err(|error| error.to_string())?;
            watch.step(&mut machine);
        }
        out.flush().map_err(|error| error.to_string())?;
    }
    let mut fields = 0u64;
    let mut early = false;
    for index in 0..options.frames {
        let (ended, fine) = watch.run_field(&mut machine, options.stop);
        fields += u64::from(ended);
        // Nobody listens: the sample buffer is emptied like a host would.
        machine.clear_audio();
        if !fine {
            early = true;
            break;
        }
        if options.frame_log > 0 && (index + 1).is_multiple_of(options.frame_log) {
            frame_line(&machine);
        }
        if options.screenshot_every > 0
            && (index + 1).is_multiple_of(options.screenshot_every)
            && let Some(path) = &options.screenshot
        {
            let numbered = numbered_path(path, index + 1);
            write_ppm(&numbered, machine.frame_buffer())
                .map_err(|error| format!("{numbered}: {error}"))?;
        }
        if !watch.end_field(&machine, options.loop_frames) && options.stop {
            early = true;
            break;
        }
    }
    let real = started.elapsed().as_secs_f64();
    let emulated = (machine.clock() - clock) as f64 / f64::from(machine.clock_hz());

    if let Some(path) = &options.screenshot {
        write_ppm(path, machine.frame_buffer()).map_err(|error| format!("{path}: {error}"))?;
    }
    if let Some(path) = &options.save_state {
        let bytes = machine.save_state();
        fs::write(path, &bytes).map_err(|error| format!("{path}: {error}"))?;
        println!("state saved to {path}: {} bytes", bytes.len());
    }
    summary(&machine);
    println!(
        "ran {fields} fields{}, {emulated:.3} s emulated in {real:.3} s: {:.2} times real time, {:.0} fields per second",
        if early { " and stopped" } else { "" },
        emulated / real.max(1e-9),
        fields as f64 / real.max(1e-9),
    );
    report(options, &machine, &watch, &notes);
    Ok(())
}

/// `out.ppm` and 50 give `out-000050.ppm`.
fn numbered_path(path: &str, field: u64) -> String {
    let (stem, extension) = match path.rfind('.') {
        Some(dot) if !path[dot..].contains(['/', '\\']) => path.split_at(dot),
        _ => (path, ""),
    };
    format!("{stem}-{field:06}{extension}")
}

/// Reads the owner's own notes on background colours: lines of a
/// three-digit hexadecimal colour and a text.
fn colour_notes(path: &str) -> Result<BTreeMap<u16, String>, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let mut notes = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (colour, note) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let colour = u16::from_str_radix(colour.trim_start_matches('$'), 16)
            .map_err(|_| format!("{path}: {colour} is not a hexadecimal colour"))?;
        notes.insert(colour & 0x0FFF, note.trim().to_string());
    }
    Ok(notes)
}

/// Writes the frame buffer as a binary PPM (P6): the alpha byte is left
/// out.
fn write_ppm(path: &str, frame: &[u8]) -> io::Result<()> {
    let mut out = BufWriter::new(fs::File::create(path)?);
    write!(out, "P6\n{FRAME_WIDTH} {FRAME_HEIGHT}\n255\n")?;
    let (pixels, _) = frame.as_chunks::<4>();
    for pixel in pixels {
        out.write_all(&pixel[..3])?;
    }
    out.flush()
}

// ----- The state of the machine -----

/// One line for `--frame-log`.
fn frame_line(machine: &Machine) {
    let (line, h) = machine.beam();
    let interrupts = machine.paula().interrupts();
    let copper = machine.agnus().copper();
    print!(
        "field {:>5}  pc {:06X}  beam {line:>3},{h:<3}  dmacon {:04X} intena {:04X} intreq {:04X} \
         bplcon0 {:04X}  cop1 {:06X} cop2 {:06X}  col0 {:03X} ",
        machine.frames(),
        machine.cpu().pc(),
        machine.agnus().dmaconr(),
        interrupts.intena(),
        interrupts.intreq(),
        machine.denise().bplcon0(),
        copper.location[0],
        copper.location[1],
        machine.denise().colour(0),
    );
    for unit in 0..machine.drives() {
        if let Some(drive) = machine.drive(unit) {
            print!(
                " df{unit} {} cyl {:>2}",
                if drive.motor_on() { "on " } else { "off" },
                drive.cylinder()
            );
        }
    }
    println!(
        "  led {}  ovl {}",
        if machine.power_led() { "bright" } else { "dim" },
        on_off(machine.overlay()),
    );
}

fn summary(machine: &Machine) {
    let cpu = machine.cpu();
    let (line, h) = machine.beam();
    println!(
        "cpu    pc {:06X}  sr {:04X}  state {:?}  instructions {}",
        cpu.pc(),
        cpu.sr(),
        cpu.state(),
        machine.instructions()
    );
    print!("       d0-d7");
    for n in 0..8 {
        print!(" {:08X}", cpu.d(n));
    }
    print!("\n       a0-a7");
    for n in 0..8 {
        print!(" {:08X}", cpu.a(n));
    }
    println!();
    println!(
        "beam   line {line} h {h:#04X}  field {}  {}{}",
        machine.frames(),
        if machine.long_frame() {
            "long"
        } else {
            "short"
        },
        if machine.interlace() {
            ", interlace"
        } else {
            ""
        },
    );
    let interrupts = machine.paula().interrupts();
    let copper = machine.agnus().copper();
    println!(
        "chips  dmacon {:04X}  intena {:04X}  intreq {:04X}  adkcon {:04X}  ipl {}",
        machine.agnus().dmaconr(),
        interrupts.intena(),
        interrupts.intreq(),
        machine.paula().adkcon(),
        machine.paula().ipl(),
    );
    println!(
        "       bplcon0 {:04X}  cop1lc {:06X}  cop2lc {:06X}  copper pc {:06X}  color00 {:03X}",
        machine.denise().bplcon0(),
        copper.location[0],
        copper.location[1],
        copper.pc,
        machine.denise().colour(0),
    );
    cia("cia-a", machine.cia_a());
    cia("cia-b", machine.cia_b());
    println!(
        "board  overlay {}  power light {}  clock {}",
        on_off(machine.overlay()),
        if machine.power_led() { "bright" } else { "dim" },
        machine.clock(),
    );
    for unit in 0..machine.drives() {
        let Some(drive) = machine.drive(unit) else {
            continue;
        };
        let disk = match machine.disk(unit) {
            None => "no disk".to_string(),
            Some(disk) => format!(
                "disk{}{}",
                if disk.is_write_protected() {
                    ", write-protected"
                } else {
                    ""
                },
                if disk.has_dirty_tracks() {
                    ", unsaved tracks"
                } else {
                    ""
                },
            ),
        };
        println!(
            "df{unit}    motor {}  ready {}  cylinder {}  side {}  {disk}",
            on_off(drive.motor_on()),
            on_off(drive.is_ready()),
            drive.cylinder(),
            drive.side(),
        );
    }
}

fn cia(name: &str, chip: &Cia) {
    let timer = |low, high| u16::from(chip.peek(high)) << 8 | u16::from(chip.peek(low));
    println!(
        "{name}  pra {:02X} prb {:02X} ddra {:02X} ddrb {:02X}  ta {:04X} tb {:04X}  \
         tod {:02X}{:02X}{:02X}  icr {:02X}  cra {:02X} crb {:02X}  irq {}",
        chip.port_a_pins(),
        chip.port_b_pins(),
        chip.peek(reg::DDRA),
        chip.peek(reg::DDRB),
        timer(reg::TALO, reg::TAHI),
        timer(reg::TBLO, reg::TBHI),
        chip.peek(reg::TODHI),
        chip.peek(reg::TODMID),
        chip.peek(reg::TODLO),
        chip.peek(reg::ICR),
        chip.peek(reg::CRA),
        chip.peek(reg::CRB),
        on_off(chip.irq()),
    );
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

// ----- The report -----

/// The name of an exception vector (UM Table 6-2).
fn vector_name(vector: u8) -> String {
    match vector {
        2 => "bus error".to_string(),
        3 => "address error".to_string(),
        4 => "illegal instruction".to_string(),
        5 => "zero divide".to_string(),
        6 => "CHK instruction".to_string(),
        7 => "TRAPV instruction".to_string(),
        8 => "privilege violation".to_string(),
        9 => "trace".to_string(),
        10 => "line 1010 emulator".to_string(),
        11 => "line 1111 emulator".to_string(),
        15 => "uninitialized interrupt vector".to_string(),
        24 => "spurious interrupt".to_string(),
        25..=31 => format!("level {} interrupt autovector", vector - 24),
        32..=47 => format!("TRAP #{}", vector - 32),
        _ => "unassigned or user vector".to_string(),
    }
}

/// The name of the custom chip register at `offset` (HRM Appendix B), or
/// an empty string.
fn custom_name(offset: u16) -> String {
    const LOW: [&str; 80] = [
        "BLTDDAT", "DMACONR", "VPOSR", "VHPOSR", "DSKDATR", "JOY0DAT", "JOY1DAT", "CLXDAT",
        "ADKCONR", "POT0DAT", "POT1DAT", "POTGOR", "SERDATR", "DSKBYTR", "INTENAR", "INTREQR",
        "DSKPTH", "DSKPTL", "DSKLEN", "DSKDAT", "REFPTR", "VPOSW", "VHPOSW", "COPCON", "SERDAT",
        "SERPER", "POTGO", "JOYTEST", "STREQU", "STRVBL", "STRHOR", "STRLONG", "BLTCON0",
        "BLTCON1", "BLTAFWM", "BLTALWM", "BLTCPTH", "BLTCPTL", "BLTBPTH", "BLTBPTL", "BLTAPTH",
        "BLTAPTL", "BLTDPTH", "BLTDPTL", "BLTSIZE", "BLTCON0L", "BLTSIZV", "BLTSIZH", "BLTCMOD",
        "BLTBMOD", "BLTAMOD", "BLTDMOD", "", "", "", "", "BLTCDAT", "BLTBDAT", "BLTADAT", "",
        "SPRHDAT", "", "DENISEID", "DSKSYNC", "COP1LCH", "COP1LCL", "COP2LCH", "COP2LCL",
        "COPJMP1", "COPJMP2", "COPINS", "DIWSTRT", "DIWSTOP", "DDFSTRT", "DDFSTOP", "DMACON",
        "CLXCON", "INTENA", "INTREQ", "ADKCON",
    ];
    let offset = offset & 0x1FE;
    let index = usize::from(offset / 2);
    let pointer = |n: u16| if n.is_multiple_of(2) { "H" } else { "L" };
    match offset {
        0x000..=0x09E => LOW[index].to_string(),
        0x0A0..=0x0DE => {
            let part = ["LCH", "LCL", "LEN", "PER", "VOL", "DAT", "", ""][index & 7];
            if part.is_empty() {
                String::new()
            } else {
                format!("AUD{}{part}", (offset - 0x0A0) / 0x10)
            }
        }
        0x0E0..=0x0F6 => format!("BPL{}PT{}", (offset - 0x0E0) / 4 + 1, pointer(offset / 2)),
        0x100..=0x106 => format!("BPLCON{}", (offset - 0x100) / 2),
        0x108 => "BPL1MOD".to_string(),
        0x10A => "BPL2MOD".to_string(),
        0x110..=0x11A => format!("BPL{}DAT", (offset - 0x110) / 2 + 1),
        0x120..=0x13E => format!("SPR{}PT{}", (offset - 0x120) / 4, pointer(offset / 2)),
        0x140..=0x17E => format!(
            "SPR{}{}",
            (offset - 0x140) / 8,
            ["POS", "CTL", "DATA", "DATB"][index & 3]
        ),
        0x180..=0x1BE => format!("COLOR{:02}", (offset - 0x180) / 2),
        0x1C0..=0x1CE => [
            "HTOTAL", "HSSTOP", "HBSTRT", "HBSTOP", "VTOTAL", "VSSTOP", "VBSTRT", "VBSTOP",
        ][index & 7]
            .to_string(),
        0x1DC => "BEAMCON0".to_string(),
        0x1DE => "HSSTRT".to_string(),
        0x1E0 => "VSSTRT".to_string(),
        0x1E2 => "HCENTER".to_string(),
        0x1E4 => "DIWHIGH".to_string(),
        _ => String::new(),
    }
}

/// The name of a hardware register at `address`: a custom chip register,
/// or a register of an 8520 (HRM Appendix F), or an empty string.
fn io_name(address: u32) -> String {
    const CIA: [&str; 16] = [
        "PRA", "PRB", "DDRA", "DDRB", "TALO", "TAHI", "TBLO", "TBHI", "TODLO", "TODMID", "TODHI",
        "", "SDR", "ICR", "CRA", "CRB",
    ];
    match address >> 16 & 0xFF {
        0xDF => custom_name((address & 0x1FE) as u16),
        0xA0..=0xBF => {
            let register = CIA[(address >> 8 & 0xF) as usize];
            match address & 0x3000 {
                0x2000 => format!("CIA-A {register}"),
                0x1000 => format!("CIA-B {register}"),
                0x0000 => format!("CIA-A and CIA-B {register}"),
                _ => "no 8520 selected".to_string(),
            }
        }
        _ => String::new(),
    }
}

fn seconds(machine: &Machine, clock: u64) -> f64 {
    clock as f64 / f64::from(machine.clock_hz())
}

fn report(options: &Options, machine: &Machine, watch: &Watch, notes: &BTreeMap<u16, String>) {
    let log = machine.access_log();
    println!("notes");
    let mut any = false;

    // What ended the run, or would have.
    for finding in &watch.findings {
        any = true;
        match finding {
            Finding::Halted { pc, trail } => {
                println!(
                    "  the processor halted at {pc:06X}: a bus or address fault while it was \
                     processing one (UM 6.3.9)."
                );
                println!(
                    "  Its supervisor stack pointer is now {:08X}. An odd stack pointer does that \
                     at the first exception.",
                    machine.cpu().ssp()
                );
                addresses("  the instructions before it", trail);
            }
            Finding::Outside { pc, trail } => {
                println!(
                    "  the processor executed at {pc:06X}, where there is neither ROM nor RAM \
                     (instructions executed in such places in all: {}).",
                    watch.outside_count
                );
                addresses("  the instructions before it", trail);
            }
            Finding::Loop {
                addresses: list,
                fields,
                stopped,
            } => {
                if *stopped && list.len() <= 1 {
                    println!(
                        "  the processor has been stopped by a STOP instruction for {fields} \
                         fields and no interrupt has woken it."
                    );
                } else {
                    println!(
                        "  the processor has executed at the same {} instruction addresses and no \
                         others for {fields} fields: a loop, or a program that waits.",
                        list.len()
                    );
                }
                addresses("  its addresses", list);
            }
        }
    }

    // Exceptions.
    let faults: Vec<(&u8, &ExceptionRecord)> = watch
        .exceptions
        .iter()
        .filter(|(vector, _)| !(25..=31).contains(*vector))
        .collect();
    let interrupts: u64 = watch
        .exceptions
        .iter()
        .filter(|(vector, _)| (25..=31).contains(*vector))
        .map(|(_, record)| record.count)
        .sum();
    if options.exceptions {
        any = true;
        if watch.exceptions.is_empty() {
            println!("  exceptions: none");
        } else {
            println!(
                "  exceptions: vector, name, how often, first one (instruction address, field)"
            );
        }
        for (vector, record) in &watch.exceptions {
            println!(
                "    {vector:>3}  {:<32} x{:<8} {:06X}  field {}",
                vector_name(*vector),
                record.count,
                record.first_pc,
                record.first_field
            );
        }
    } else if !faults.is_empty() {
        any = true;
        let list: Vec<String> = faults
            .iter()
            .map(|(vector, record)| {
                format!("{} ({}) x{}", vector, vector_name(**vector), record.count)
            })
            .collect();
        println!(
            "  exceptions besides {interrupts} interrupts: {}  (--exceptions lists them)",
            list.join(", ")
        );
    }

    // Unusual accesses.
    if let Some(log) = log {
        let records = log.records();
        if options.accesses {
            any = true;
            access_list(machine, log);
        } else if let Some(first) = records.first() {
            any = true;
            println!(
                "  unusual accesses to {} places; the first: {} at {:06X} from the instruction at \
                 {:06X}  (--accesses lists them)",
                records.len(),
                first.kind.label(),
                first.first_address,
                first.first_pc
            );
        }
        if options.colours {
            any = true;
            colour_list(machine, log, notes);
        }
        if let Some(listed) = options.blits {
            any = true;
            blit_list(machine, log, listed);
        }
        if options.chip_watch.is_some() {
            any = true;
            chip_event_list(machine, log);
        }
        if !options.register_watch.is_empty() {
            any = true;
            register_run_list(machine, log);
        }
    }

    // Where the processor is.
    if options.whereabouts || !watch.findings.is_empty() {
        any = true;
        whereabouts(machine);
    }
    if !any {
        println!(
            "  nothing unusual: no exception besides {interrupts} interrupts, no unusual access"
        );
    }
}

/// Prints a list of addresses, eight to a line.
fn addresses(title: &str, list: &[u32]) {
    if list.is_empty() {
        return;
    }
    println!("{title}:");
    for row in list.chunks(8) {
        let row: Vec<String> = row.iter().map(|address| format!("{address:06X}")).collect();
        println!("    {}", row.join(" "));
    }
}

fn access_list(machine: &Machine, log: &AccessLog) {
    let records = log.records();
    if records.is_empty() {
        println!("  unusual accesses: none");
        return;
    }
    println!(
        "  unusual accesses, in the order of their first occurrence: address or range, kind, \
         how often, first one (instruction address, time)"
    );
    for record in &records {
        let place = if record.kind.is_register() {
            format!(
                "{:06X} {:<9}",
                record.first_address,
                custom_name((record.first_address & 0x1FE) as u16)
            )
        } else if record.lowest == record.highest {
            format!("{:06X}          ", record.lowest)
        } else {
            format!("{:06X}-{:06X}   ", record.lowest, record.highest)
        };
        println!(
            "    {place} {:<28} x{:<8} {:06X}  {:.3} s",
            record.kind.label(),
            record.count,
            record.first_pc,
            seconds(machine, record.first_clock)
        );
    }
    for kind in AccessKind::ALL {
        let count = log.count(kind);
        if count > 0 {
            println!("    {count} in all: {}", kind.label());
        }
    }
}

fn colour_list(machine: &Machine, log: &AccessLog, notes: &BTreeMap<u16, String>) {
    let writes = log.background_writes();
    if writes.is_empty() {
        println!("  COLOR00: the processor never wrote it");
        return;
    }
    println!(
        "  COLOR00 as the processor wrote it, each change: time, colour (red green blue), \
         instruction address"
    );
    for write in writes {
        let colour = write.colour;
        println!(
            "    {:>8.3} s  {colour:03X} ({:>2} {:>2} {:>2})  {:06X}  {}",
            seconds(machine, write.clock),
            colour >> 8,
            colour >> 4 & 0xF,
            colour & 0xF,
            write.pc,
            notes.get(&colour).map_or("", String::as_str)
        );
    }
    if log.background_writes_dropped() > 0 {
        println!(
            "    and {} more changes after these",
            log.background_writes_dropped()
        );
    }
    if notes.is_empty() {
        println!(
            "    (what a colour means is not in the manuals this project works from; \
             --colour-notes <file> adds notes of your own)"
        );
    }
}

/// What a blit is, in a few words: the line or area mode with its options,
/// the channels in use and the logic function.
fn blit_sort(blit: &BlitRecord) -> String {
    let [control0, control1] = blit.control;
    let mut sort = String::new();
    let mut options = |names: &[(u16, &str)]| {
        for &(bit, name) in names {
            if control1 & bit != 0 {
                sort.push_str(name);
            }
        }
    };
    if control1 & bltcon1::LINE != 0 {
        options(&[(bltcon1::LINE, "line"), (bltcon1::SING, ", one dot a row")]);
    } else {
        options(&[
            (bltcon1::DESC, "descending "),
            (bltcon1::IFE, "inclusive fill "),
            (bltcon1::EFE, "exclusive fill "),
            (bltcon1::FCI, "carry in "),
        ]);
        sort.push_str("area");
    }
    sort.push_str(", channels ");
    for (bit, name) in [
        (bltcon0::USEA, 'A'),
        (bltcon0::USEB, 'B'),
        (bltcon0::USEC, 'C'),
        (bltcon0::USED, 'D'),
    ] {
        sort.push(if control0 & bit != 0 { name } else { '-' });
    }
    sort.push_str(&format!(", function {:02X}", control0 & 0xFF));
    if blit.while_running {
        sort.push_str(", ABANDONS THE BLIT BEFORE IT");
    }
    sort
}

fn chip_event_list(machine: &Machine, log: &AccessLog) {
    let events = log.chip_events();
    println!(
        "  Chip memory watch: {} events{}",
        events.len(),
        if events.len() == CHIP_EVENTS_KEPT {
            " (no more are kept)"
        } else {
            ""
        }
    );
    for event in events {
        match *event {
            ChipEvent::Write {
                writer,
                first,
                last,
                count,
                pc,
                clock,
            } => println!(
                "    {:>10.5} s  {writer:?} writes {first:06X} to {last:06X}, {count} times  ({pc:06X})",
                seconds(machine, clock)
            ),
            ChipEvent::DiskLength {
                value,
                pointer,
                pc,
                clock,
            } => println!(
                "    {:>10.5} s  DSKLEN {value:04X}, disk pointer {pointer:06X}  ({pc:06X})",
                seconds(machine, clock)
            ),
            ChipEvent::CopperLocation {
                location,
                by_copper,
                copper_pc,
                pc,
                clock,
            } => println!(
                "    {:>10.5} s  COP1LC {:06X} COP2LC {:06X} by the {}  (Copper at {copper_pc:06X}, {pc:06X})",
                seconds(machine, clock),
                location[0],
                location[1],
                if by_copper { "Copper" } else { "processor" }
            ),
        }
    }
}

fn register_run_list(machine: &Machine, log: &AccessLog) {
    let runs = log.register_runs();
    println!(
        "  register watch: {} entries{}",
        runs.len(),
        if runs.len() == REGISTER_RUNS_KEPT {
            " (no more are kept)"
        } else {
            ""
        }
    );
    for run in runs {
        print!(
            "    {:>10.5} s  {} {:06X}  {:04X}",
            seconds(machine, run.clocks.0),
            if run.write { "write" } else { "read " },
            run.address,
            run.first
        );
        if run.count > 1 {
            print!(
                " ... {:04X}, {} times to {:.5} s, lowest {:04X}, highest {:04X}",
                run.last,
                run.count,
                seconds(machine, run.clocks.1),
                run.lowest,
                run.highest
            );
        }
        println!("  ({:06X})", run.pc);
    }
}

fn blit_list(machine: &Machine, log: &AccessLog, listed: u64) {
    let blits = log.blits();
    println!(
        "  blits started by the processor: {}{}",
        blits.len(),
        if blits.len() == BLITS_KEPT {
            " (no more are kept)"
        } else {
            ""
        }
    );
    let mut sorts: BTreeMap<(String, u32), (u64, f64)> = BTreeMap::new();
    for blit in blits {
        sorts
            .entry((blit_sort(blit), blit.pc))
            .or_insert((0, seconds(machine, blit.clock)))
            .0 += 1;
    }
    for ((sort, pc), (count, first)) in &sorts {
        println!("    {count:>6} from {pc:06X}, first at {first:.3} s: {sort}");
    }
    if listed == 0 || blits.is_empty() {
        return;
    }
    println!(
        "    time, width x height, BLTCON0 BLTCON1, masks, pointers A B C D, modulos A B C D, \
         instruction address"
    );
    for blit in blits
        .iter()
        .take(usize::try_from(listed).unwrap_or(usize::MAX))
    {
        let [a, b, c, d] = blit.pointers;
        let [am, bm, cm, dm] = blit.modulos;
        println!(
            "    {:>8.3} {:>2}x{:<4} {:04X} {:04X}  {:04X} {:04X}  {a:06X} {b:06X} {c:06X} {d:06X}  \
             {am:04X} {bm:04X} {cm:04X} {dm:04X}  {:06X}",
            seconds(machine, blit.clock),
            blit.width,
            blit.height,
            blit.control[0],
            blit.control[1],
            blit.masks[0],
            blit.masks[1],
            blit.pc
        );
    }
}

/// Runs one more field on a copy of the machine and says where the
/// processor is in it and what it does with the hardware.
fn whereabouts(end: &Machine) {
    let mut machine = end.clone();
    machine.watch_io(true);
    let mut watch = Watch::new(&machine);
    let before = watch.steps;
    watch.run_field(&mut machine, false);
    let field = &watch.field;
    if watch.steps == before {
        println!(
            "  the next field, on a copy: no instruction is executed (processor {:?})",
            machine.cpu().state()
        );
        return;
    }
    println!(
        "  the next field, on a copy: {} instructions at addresses {:06X} to {:06X}{}",
        watch.steps - before,
        field.lowest,
        field.highest,
        if field.many {
            format!(", more than {LOOP_ADDRESSES} different ones")
        } else {
            format!(", {} different ones", field.count)
        }
    );
    if field.many {
        return;
    }
    addresses("  its addresses", &field.sorted());
    let Some(log) = machine.access_log() else {
        return;
    };
    // Per register and direction: how often, and the values.
    let mut uses: BTreeMap<(u32, bool), (u64, Vec<u16>)> = BTreeMap::new();
    for access in log.io_accesses() {
        let entry = uses.entry((access.address, access.write)).or_default();
        entry.0 += 1;
        if !entry.1.contains(&access.value) && entry.1.len() < 6 {
            entry.1.push(access.value);
        }
    }
    if uses.is_empty() {
        println!("  it touched no hardware register");
        return;
    }
    println!("  the hardware registers it used: address, name, direction, how often, values");
    for ((address, write), (count, values)) in &uses {
        let values: Vec<String> = values.iter().map(|value| format!("{value:04X}")).collect();
        println!(
            "    {address:06X} {:<12} {} x{count:<6} {}{}",
            io_name(*address),
            if *write { "write" } else { "read " },
            values.join(" "),
            if values.len() == 6 { " ..." } else { "" }
        );
    }
}
