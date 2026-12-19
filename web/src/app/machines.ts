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

/** How a Kickstart stands to a machine, as the ROM guide has it. */
export type KickstartRole = 'default' | 'substitute' | 'optional';

/** The stored ROMs that can be chosen for a machine, best first, each with its role in the core's table. */
export function kickstartChoices(status: MachineStatus): { rom: RomFacts; role: KickstartRole }[] {
  const { machine } = status;
  const stored = [...(status.using === null ? [] : [status.using]), ...status.extras];
  const found: { rom: RomFacts; role: KickstartRole }[] = [];
  for (const [role, ids] of [['default', machine.preferred], ['substitute', machine.substitutes], ['optional', machine.optional]] as const) {
    for (const id of ids) {
      const rom = stored.find((candidate) => candidate.id === id);
      if (rom !== undefined) found.push({ rom, role });
    }
  }
  return found;
}

/**
 * The ROM a machine starts on: the one that was chosen, if it is stored and
 * the table names it for this machine, and otherwise the best there is.
 * `null`: there is none.
 */
export function kickstartFor(status: MachineStatus, chosen: string | null): RomFacts | null {
  return kickstartChoices(status).find((choice) => choice.rom.id === chosen)?.rom ?? status.using;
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
