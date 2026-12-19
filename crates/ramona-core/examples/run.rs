//! Runs an Amiga 500 on a ROM image for a number of fields and reports
//! what state it is in. A tool for working on the core, not a front end:
//! no window, no sound output, standard library only.
//!
//! ```text
//! cargo run --release -p ramona-core --example run -- --rom <file>
//!     [--df0 <adf>] [--frames N] [--screenshot out.ppm] [--trace [M]]
//! ```
//!
//! - `--rom <file>`: the ROM image, 262,144 or 524,288 bytes. Nothing is
//!   built in and nothing is downloaded: you supply the file.
//! - `--df0 <adf>`: an ADF image of 901,120 bytes for the internal drive.
//! - `--frames N`: how many fields to run (default 50, one second).
//! - `--screenshot out.ppm`: writes the last field as a binary PPM picture
//!   of 736 by 284 pixels (pixels are half as wide as they are high).
//! - `--trace [M]`: prints the address of each of the first M instructions
//!   (default 1000) before it is executed.

use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

use ramona_core::cia::{Cia, reg};
use ramona_core::floppy::Disk;
use ramona_core::machine::{FRAME_HEIGHT, FRAME_WIDTH, Machine, MachineConfig};

/// What the command line asks for.
struct Options {
    rom: String,
    df0: Option<String>,
    frames: u64,
    screenshot: Option<String>,
    trace: u64,
}

const USAGE: &str = "usage: run --rom <file> [--df0 <adf>] [--frames N] \
[--screenshot out.ppm] [--trace [M]]";

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        rom: String::new(),
        df0: None,
        frames: 50,
        screenshot: None,
        trace: 0,
    };
    let mut index = 0;
    let value = |index: &mut usize, name: &str| -> Result<String, String> {
        *index += 1;
        args.get(*index)
            .cloned()
            .ok_or_else(|| format!("{name} needs a value"))
    };
    while index < args.len() {
        match args[index].as_str() {
            "--rom" => options.rom = value(&mut index, "--rom")?,
            "--df0" => options.df0 = Some(value(&mut index, "--df0")?),
            "--screenshot" => options.screenshot = Some(value(&mut index, "--screenshot")?),
            "--frames" => {
                options.frames = value(&mut index, "--frames")?
                    .parse()
                    .map_err(|_| "--frames needs a number".to_string())?;
            }
            "--trace" => {
                // The count is optional.
                options.trace = 1000;
                if let Some(count) = args.get(index + 1).and_then(|next| next.parse().ok()) {
                    options.trace = count;
                    index += 1;
                }
            }
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    if options.rom.is_empty() {
        return Err("--rom is required".to_string());
    }
    Ok(options)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let options = match parse(&args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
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

fn run(options: &Options) -> Result<(), String> {
    let rom = fs::read(&options.rom).map_err(|error| format!("{}: {error}", options.rom))?;
    let mut machine = Machine::new(MachineConfig::a500(), rom)
        .map_err(|error| format!("{}: {error}", options.rom))?;
    if let Some(path) = &options.df0 {
        let image = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        let disk = Disk::from_adf_bytes(&image)
            .ok_or_else(|| format!("{path}: not an ADF image of 901,120 bytes"))?;
        if machine.insert_disk(0, disk).is_err() {
            return Err("the machine has no drive 0".to_string());
        }
    }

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
            machine.step_instruction();
        }
        out.flush().map_err(|error| error.to_string())?;
    }
    let mut fields = 0u64;
    for _ in 0..options.frames {
        fields += u64::from(machine.run_frame());
        // Nobody listens: the sample buffer is emptied like a host would.
        machine.clear_audio();
    }
    let real = started.elapsed().as_secs_f64();
    let emulated = (machine.clock() - clock) as f64 / f64::from(machine.clock_hz());

    if let Some(path) = &options.screenshot {
        write_ppm(path, machine.frame_buffer()).map_err(|error| format!("{path}: {error}"))?;
    }
    summary(&machine);
    println!(
        "ran {fields} fields, {emulated:.3} s emulated in {real:.3} s: {:.2} times real time, {:.0} fields per second",
        emulated / real.max(1e-9),
        fields as f64 / real.max(1e-9),
    );
    Ok(())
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
    println!(
        "chips  dmacon {:04X}  intena {:04X}  intreq {:04X}  adkcon {:04X}  ipl {}",
        machine.agnus().dmaconr(),
        interrupts.intena(),
        interrupts.intreq(),
        machine.paula().adkcon(),
        machine.paula().ipl(),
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
