// What an RP9 package means for the library (requirement LIB-17): the
// machine it asks for, as far as Ramona has it. The core reads the package;
// see `crates/ramona-disk/src/rp9.rs` for the sources.

import type { InspectedPackage } from '../core/disk-json.ts';
import type { KnownRom } from '../core/rom-json.ts';
import type { MachineStatus } from './machines.ts';
import type { SessionSettings } from './session-settings.ts';

/** What the package of a title asks for, in Ramona's terms. */
export interface PackageSetup {
  /** The machine preset, or `null` if the package names none that Ramona has. */
  machine: string | null;
  /** The name of a machine that was asked for and is not there. */
  lacking: string | null;
  settings: Partial<SessionSettings>;
}

/** The identifier of a machine as the presets have it: `a-1200` is `a1200`. */
function machineId(system: string): string {
  return system
    .toLowerCase()
    .replace(/\+/g, 'plus')
    .replace(/[^a-z0-9]/g, '');
}

/** What people call the machine: `a-600` is "Amiga 600". Anything else stays as it is. */
function machineName(system: string): string {
  const model = /^a-?(\d{3,4})$/i.exec(system)?.[1];
  return model === undefined ? system : `Amiga ${model}`;
}

/** A Kickstart version the way packages and the ROM files of Amiga Forever write it: "1.3" is `130`, "2.04" is `204`. */
export function packedVersion(version: string): string {
  const [major = '', minor = ''] = version.split('.');
  return `${major}${minor.padEnd(2, '0')}`;
}

/**
 * The machine for a package. A Kickstart is chosen only if it is another one
 * than the machine has by itself and the table lists it for this machine:
 * the one that is stored, or else the first, which then counts from the
 * moment it is added.
 */
export function packageSetup(about: InspectedPackage, statuses: readonly MachineStatus[], table: readonly KnownRom[]): PackageSetup {
  const id = about.system === null ? null : machineId(about.system);
  const status = statuses.find(({ machine }) => machine.id === id && machine.available);
  const settings: Partial<SessionSettings> = about.video?.toLowerCase() === 'ntsc' ? { video: 'ntsc' } : {};
  if (status === undefined) return { machine: null, lacking: about.system === null ? null : machineName(about.system), settings };
  const { machine } = status;
  if (about.rom !== null && about.rom !== packedVersion(machine.kickstart)) {
    const named = [...machine.preferred, ...machine.substitutes, ...machine.optional];
    const fitting = named.filter((rom) => table.some((entry) => entry.id === rom && packedVersion(entry.version) === about.rom));
    const stored = [status.using, ...status.extras].map((rom) => rom?.id);
    const kickstart = fitting.find((rom) => stored.includes(rom)) ?? fitting[0];
    if (kickstart !== undefined) settings.kickstart = kickstart;
  }
  return { machine: machine.id, lacking: null, settings };
}
