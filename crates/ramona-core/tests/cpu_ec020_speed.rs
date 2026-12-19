//! How fast the processors run by themselves, on a bus that is nothing but
//! memory: the upper limit for a machine around them. Not a test of anything:
//!
//! ```sh
//! cargo test --release -p ramona-core --test cpu_ec020_speed -- --ignored --nocapture
//! ```

mod common;

use std::time::Instant;

use common::asm::*;
use common::{Ea, Sz, Xn};
use ramona_core::bus::{Bus, BusError, FunctionCode, InterruptAck, Port};
use ramona_core::cpu::{Cpu, Model};

/// 64 KiB, as long words for the 32-bit port.
struct Plain {
    ram: Vec<u32>,
    port: Port,
}

impl Plain {
    fn at(&mut self, address: u32) -> &mut u32 {
        &mut self.ram[(address as usize / 4) % 0x4000]
    }
}

impl Bus for Plain {
    fn read_byte(&mut self, address: u32, _: FunctionCode) -> Result<u8, BusError> {
        Ok(self.at(address).to_be_bytes()[address as usize % 4])
    }
    fn read_word(&mut self, address: u32, _: FunctionCode) -> Result<u16, BusError> {
        Ok((*self.at(address) >> (16 - 8 * (address & 2))) as u16)
    }
    fn write_byte(&mut self, address: u32, _: FunctionCode, data: u8) -> Result<(), BusError> {
        let shift = 24 - 8 * (address & 3);
        let long = self.at(address);
        *long = *long & !(0xFF << shift) | u32::from(data) << shift;
        Ok(())
    }
    fn write_word(&mut self, address: u32, _: FunctionCode, data: u16) -> Result<(), BusError> {
        let shift = 16 - 8 * (address & 2);
        let long = self.at(address);
        *long = *long & !(0xFFFF << shift) | u32::from(data) << shift;
        Ok(())
    }
    fn idle(&mut self, _: u32) {}
    fn interrupt_level(&mut self) -> u8 {
        0
    }
    fn acknowledge_interrupt(&mut self, _: u8) -> InterruptAck {
        InterruptAck::Autovector
    }
    fn reset_devices(&mut self) {}
    fn read_sized(
        &mut self,
        address: u32,
        _: u32,
        _: FunctionCode,
    ) -> Result<(Port, u32), BusError> {
        let long = *self.at(address);
        Ok(match self.port {
            Port::Long => (Port::Long, long),
            _ => (Port::Word, long << (8 * (address & 2))),
        })
    }
    fn write_sized(
        &mut self,
        address: u32,
        bytes: u32,
        _: FunctionCode,
        data: u32,
    ) -> Result<Port, BusError> {
        let port = self.port;
        let (mut lanes, mut data) = (port.lanes(address, bytes), data);
        if port == Port::Word {
            lanes >>= 8 * (address & 2);
            data >>= 8 * (address & 2);
        }
        let long = self.at(address);
        *long = *long & !lanes | data & lanes;
        Ok(port)
    }
}

#[test]
#[ignore = "a measurement: run in release mode with --ignored --nocapture"]
fn speed_of_the_processors_alone() {
    // A mixture of what programs do: copying, arithmetic, tables, calls.
    let body = [
        lea(Ea::AbsW(0x4000), 0),
        lea(Ea::AbsW(0x5000), 1),
        moveq(63, 7),
        move_(Sz::L, Ea::Inc(0), Ea::D(0)),
        add(Sz::L, Ea::D(0), 1),
        move_(Sz::L, Ea::D(1), Ea::Inc(1)),
        shift_imm(LS, false, Sz::L, 3, 1),
        and(Sz::W, Ea::Disp(0, 8), 2),
        move_(Sz::W, Ea::Idx(1, Xn::Dw(5), 4), Ea::D(3)),
        cmpi(Sz::W, 5, Ea::D(3)),
        bcc_b(7, 2),
        addq(Sz::L, 1, Ea::D(4)),
        dbcc(1, 7, -26),
        bcc_w(0, -40),
    ]
    .concat();
    for (name, model, port, control) in [
        ("MC68000", Model::Mc68000, Port::Word, 0u32),
        ("MC68EC020, cache on", Model::Mc68ec020, Port::Long, 1),
        ("MC68EC020, cache off", Model::Mc68ec020, Port::Long, 0),
        ("MC68EC020, 16-bit port", Model::Mc68ec020, Port::Word, 1),
    ] {
        let mut bus = Plain {
            ram: vec![0; 0x4000],
            port,
        };
        let mut words = vec![0, 0x8000, 0, 0x1000];
        words.resize(0x800, 0);
        if model == Model::Mc68ec020 {
            // MOVEC D0,CACR.
            words.extend([0x4E7B, 0x0002]);
        } else {
            words.extend([0x4E71, 0x4E71]);
        }
        words.extend(&body);
        for (n, &word) in words.iter().enumerate() {
            let _ = bus.write_word(2 * n as u32, FunctionCode::SupervisorData, word);
        }
        let mut cpu = Cpu::with_model(model);
        cpu.reset(&mut bus);
        cpu.set_d(0, control);
        let steps = 40_000_000;
        let mut clocks = 0u64;
        let start = Instant::now();
        for _ in 0..steps {
            clocks += u64::from(cpu.step(&mut bus));
        }
        let seconds = start.elapsed().as_secs_f64();
        assert_eq!(cpu.exception_count(), 0);
        println!(
            "{name}: {:.0} million instructions per second, {:.0} million clock periods per second",
            f64::from(steps) / seconds / 1e6,
            clocks as f64 / seconds / 1e6,
        );
    }
}
