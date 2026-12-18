// Whether each machine preset is ready: which Kickstart it needs, and
// whether that is among the stored ROMs (requirement ROM-5).
//
// The facts come from the core: which images a machine prefers, accepts in
// their place or takes as extras, and the Amiga Forever file to look for.
// This module only compares them with what is stored, so the shell has no
// table of its own that could drift from the core's.

import type { KnownRom, MachineInfo } from '../core/rom-json.ts';

/** What the status needs to know about a stored ROM. */
export interface RomFacts {
  /** The identifier of the table entry. */
  id: string;
  name: string;
  /** The machine presets the ROM serves. */
  machines: readonly string[];
}

export interface MachineStatus {
  machine: MachineInfo;
  ready: boolean;
  /** The stored ROM the machine would start with: the best preferred image, or else the best substitute. */
  using: RomFacts | null;
  /** Other stored ROMs for this machine. */
  extras: RomFacts[];
  /** Kickstart versions accepted in place of the default, such as "3.0". */
  substituteVersions: string[];
}

/** Works out whether a machine is ready, given the core's table and the stored ROMs. */
export function machineStatus(
  machine: MachineInfo,
  table: readonly KnownRom[],
  stored: readonly RomFacts[],
): MachineStatus {
  let using: RomFacts | null = null;
  for (const id of [...machine.preferred, ...machine.substitutes]) {
    const rom = stored.find((candidate) => candidate.id === id);
    if (rom !== undefined) {
      using = rom;
      break;
    }
  }
  const named = new Set([...machine.preferred, ...machine.substitutes, ...machine.optional]);
  const extras = stored.filter((rom) => rom !== using && (named.has(rom.id) || rom.machines.includes(machine.id)));

  const substituteVersions: string[] = [];
  for (const id of machine.substitutes) {
    const version = table.find((rom) => rom.id === id)?.version;
    if (version !== undefined && !substituteVersions.includes(version)) substituteVersions.push(version);
  }

  return { machine, ready: using !== null, using, extras, substituteVersions };
}

export function allMachineStatuses(
  machines: readonly MachineInfo[],
  table: readonly KnownRom[],
  stored: readonly RomFacts[],
): MachineStatus[] {
  return machines.map((machine) => machineStatus(machine, table, stored));
}
