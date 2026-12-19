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
  /** The checksum of the file, where it is known. */
  sha1?: string;
  /** `false`: the table does not list the ROM. It can be chosen, and is never chosen by the app (requirement ROM-11). */
  inTable?: boolean;
}

/**
 * The identifier of a ROM that the table does not list: made from its
 * checksum, so that it stays the same wherever the file is added again.
 */
export function unrecognisedId(sha1: string): string {
  return `sha1:${sha1}`;
}

export interface MachineStatus {
  machine: MachineInfo;
  ready: boolean;
  /** The stored ROM the machine would start with: the best preferred image, or else the best substitute. */
  using: RomFacts | null;
  /** Other stored ROMs for this machine. */
  extras: RomFacts[];
  /** Stored ROMs that the table does not list. Ramona cannot say whether the machine works with them. */
  unrecognised: RomFacts[];
  /** Kickstart versions accepted in place of the default, such as "3.0". */
  substituteVersions: string[];
}

/** How a Kickstart stands to a machine, as the ROM guide has it. `unrecognised`: the table says nothing about it. */
export type KickstartRole = 'default' | 'substitute' | 'optional' | 'unrecognised';

/**
 * The stored ROMs that can be chosen for a machine, best first, each with
 * its role in the core's table. Those the table does not list come last.
 */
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
  for (const rom of status.unrecognised) {
    if (!found.some((choice) => choice.rom === rom)) found.push({ rom, role: 'unrecognised' });
  }
  return found;
}

/** The stored choice of a Kickstart as one of those on offer, or `null` if none was chosen or it is not stored. */
export function chosenKickstart(status: MachineStatus, chosen: string | null): { rom: RomFacts; role: KickstartRole } | null {
  if (chosen === null) return null;
  // A ROM can enter the table in a later version of Ramona: a choice by its checksum still finds it.
  return kickstartChoices(status).find(({ rom }) => rom.id === chosen || (rom.sha1 !== undefined && unrecognisedId(rom.sha1) === chosen)) ?? null;
}

/**
 * The ROM a machine starts on: the one that was chosen, if it is stored and
 * can be chosen for this machine, and otherwise the best the table names
 * for it. `null`: there is none. A ROM that the table does not list is
 * never taken by itself.
 */
export function kickstartFor(status: MachineStatus, chosen: string | null): RomFacts | null {
  return chosenKickstart(status, chosen)?.rom ?? status.using;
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

  // A stored ROM without a machine was kept as unrecognised by an earlier version, whose table did not list it yet.
  const unrecognised = stored.filter((rom) => rom.inTable === false || rom.machines.length === 0);
  return { machine, ready: using !== null, using, extras, unrecognised, substituteVersions };
}

export function allMachineStatuses(
  machines: readonly MachineInfo[],
  table: readonly KnownRom[],
  stored: readonly RomFacts[],
): MachineStatus[] {
  return machines.map((machine) => machineStatus(machine, table, stored));
}

/** The machines a game could be tried on instead: those this version has, with a Kickstart to start on (requirement LIB-13). */
export function otherMachines(statuses: readonly MachineStatus[], current: string): MachineStatus[] {
  return statuses.filter((status) => status.machine.id !== current && status.machine.available && status.using !== null);
}
