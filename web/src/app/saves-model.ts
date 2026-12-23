// Saved states as plain data, and every decision about them that needs no
// browser: how slots are named and ordered (requirement SAVE-2), what a
// load does to the stored changes of a disk, and how imported saves find
// their games (DATA-5).
//
// # What a load does to the disks: the rule
//
// A saved state carries, for each disk in a drive, the tracks in which the
// disk differed from its imported image at the moment of saving. After a
// load, those tracks are the truth for that disk, in the machine and in the
// library alike:
//
// 1. For every disk in a drive of the loaded state, what the library has
//    stored of the machines' writing is replaced by the tracks the state
//    carries. A track that equals the imported image is no change and is
//    not stored. If the stored tracks are the same already, nothing is
//    written.
// 2. What is replaced is not lost. In the same transaction, the tracks the
//    library held before go into the one "before the last load" record,
//    together with the state of the machine as it was just before the
//    load. "Undo load" brings both back. It is a load like any other, so it
//    can be undone in turn; the record holds one step, the last one.
// 3. Disks that are not in a drive of the loaded state are not touched.
// 4. Before a load that would change what is stored for a disk, the user is
//    told which disk, and asked. A load that changes no disk happens at
//    once.
//
// Whether a load will change a disk is known beforehand from a stamp: a
// short checksum of the stored tracks, written into the state's record
// when the state is saved ({@link changesStamp}).

import { sameBytes, sortChanges, type TrackChange } from '../emu/disk-changes.ts';
import { crc32 } from '../shared/crc32.ts';
import { onlyFormatted, type GameDisk, type StoredGame } from './library-model.ts';

// ---------------------------------------------------------------------------
// The records

/**
 * The owner of the states of a session without a game: a machine that was
 * started with no disk of the library in its drives.
 */
export const MACHINE_OWNER = 'machine';

/** The start of the owner of an imported state whose game is not in the library. */
export const WAITING_OWNER = 'waiting:';

/** A slot the user saved to, the one quick save of a game, or its resume point (SAVE-2, SAVE-3). */
export type StateKind = 'slot' | 'quick' | 'resume';

/** The ROM a state needs (requirement SAVE-4). */
export interface StateRom {
  /** The checksum under which the library stores the ROM. */
  sha1: string;
  /** How the state itself names the ROM: CRC-32 and length. */
  crc32: string;
  len: number;
  /** Its name, to say what is missing. */
  name: string;
}

/** A disk a state needs: the image the disk in a drive was made from. */
export interface StateDiskRef {
  drive: number;
  /** The identity of the disk in its game when the state was saved, or `null` if it is not known. */
  diskId: string | null;
  /** The image, by the library's checksum. */
  sha256: string;
  /** How the state itself names the image: CRC-32 and length. */
  crc32: string;
  len: number;
  /** The name of the disk, to say what is missing. */
  name: string;
  /** A blank disk made in Ramona: its image says nothing about which disk it is, its identity does. */
  blank: boolean;
  /**
   * The stamp of what the library had stored for the disk when the state
   * was saved ({@link changesStamp}), or `null` if that is not known, as
   * for an imported state.
   */
  stamp: string | null;
}

/** What is stored about a saved state, beside its bytes and its picture. */
export interface StateRecord {
  /** Made up when the state is first saved. A quick save or a resume point that is replaced keeps its `id`. */
  id: string;
  /** The `id` of the game, {@link MACHINE_OWNER}, or `waiting:<id>` for an imported state whose game is not in the library. */
  owner: string;
  kind: StateKind;
  /** The user's name for a slot. */
  name: string;
  /** When it was saved, as an ISO 8601 time. */
  createdAt: string;
  /** The version of the state format, as the core says. */
  formatVersion: number;
  /** The version of the app that saved it. */
  appVersion: string;
  /** Bytes of the state. */
  size: number;
  /** SHA-256 of the state, to tell an identical one. */
  sha256: string;
  /** The machine preset. */
  preset: string;
  /** How many drives the machine has. */
  drives: number;
  rom: StateRom;
  /** The disks in its drives. */
  disks: StateDiskRef[];
  /**
   * The raw codes of the keys that were down in the machine when the state
   * was saved: a quick save by shortcut is made with Control and Alt held.
   * After a load, those the user does not hold are let go.
   */
  keys: number[];
  /** A picture is stored with it. */
  picture: boolean;
  /** It came out of a file of saves, and stands beside something that was there. */
  imported: boolean;
}

/** The one quick save or the one resume point of an owner, or `null`. */
export function singleState(records: readonly StateRecord[], owner: string, kind: 'quick' | 'resume'): StateRecord | null {
  return orderStates(records, owner).find((record) => record.kind === kind) ?? null;
}

/**
 * After states changed their owner (two games were merged, or a game came
 * back): an owner has one quick save and one resume point, the newest of
 * each; older ones become slots, named by `name`, so that nothing is lost.
 * Returns the records that have to be written.
 */
export function demoteDuplicates(records: readonly StateRecord[], name: (kind: 'quick' | 'resume') => string): StateRecord[] {
  const changed: StateRecord[] = [];
  const seen = new Set<string>();
  // Newest first, so that the first of each owner and kind is the one that stays.
  const newestFirst = [...records].sort((a, b) => (a.createdAt < b.createdAt ? 1 : a.createdAt > b.createdAt ? -1 : a.id.localeCompare(b.id)));
  for (const record of newestFirst) {
    if (record.kind === 'slot') continue;
    const key = `${record.kind}\u0000${record.owner}`;
    if (seen.has(key)) changed.push({ ...record, kind: 'slot', name: name(record.kind) });
    else seen.add(key);
  }
  return changed;
}

// ---------------------------------------------------------------------------
// Slots (requirement SAVE-2)

/** The most slots one game can have. */
export const MAX_SLOTS = 99;

/**
 * The name of a new slot: `name(n)` for the smallest number from 1 that no
 * slot of the game has yet.
 */
export function nextSlotName(taken: readonly string[], name: (number: number) => string): string {
  const used = new Set(taken.map((entry) => entry.trim()));
  let number = 1;
  while (used.has(name(number))) number += 1;
  return name(number);
}

/** A slot's name as the user typed it, tidied: at most 60 characters, or `null` if nothing is left. */
export function cleanSlotName(text: string): string | null {
  const name = text.replace(/\s+/g, ' ').trim().slice(0, 60).trim();
  return name === '' ? null : name;
}

const KIND_ORDER: Record<StateKind, number> = { resume: 0, quick: 1, slot: 2 };

/**
 * The states of one owner in the order they are shown: the resume point,
 * the quick save, then the slots, newest first.
 */
export function orderStates(records: readonly StateRecord[], owner: string): StateRecord[] {
  return records
    .filter((record) => record.owner === owner)
    .sort(
      (a, b) =>
        KIND_ORDER[a.kind] - KIND_ORDER[b.kind] ||
        (a.createdAt < b.createdAt ? 1 : a.createdAt > b.createdAt ? -1 : 0) ||
        a.name.localeCompare(b.name) ||
        a.id.localeCompare(b.id),
    );
}

// ---------------------------------------------------------------------------
// Disks and loads

/** The changes of a disk in a fixed order, one per track: the last one for each. */
function ordered(changes: readonly TrackChange[]): TrackChange[] {
  const last = new Map<number, TrackChange>();
  for (const change of changes) last.set(change.track, change);
  return [...last.values()].sort((a, b) => a.track - b.track);
}

function sameTrack(a: TrackChange, b: TrackChange): boolean {
  return a.track === b.track && a.form === b.form && (a.form === 'sectors' || a.bits === b.bits) && a.known === b.known && sameBytes(a.data, b.data);
}

/**
 * A stamp of the changes stored for a disk: equal stamps mean equal tracks,
 * as far as a count and a CRC-32 can tell. No changes give the empty text.
 */
export function changesStamp(changes: readonly TrackChange[]): string {
  const tracks = ordered(changes);
  if (tracks.length === 0) return '';
  let crc = 0;
  const head = new Uint8Array(8);
  const view = new DataView(head.buffer);
  for (const change of tracks) {
    view.setUint16(0, change.track, true);
    // A track in part is not the same as any whole track.
    view.setUint8(2, change.known !== undefined ? 3 : change.form === 'sectors' ? 1 : 2);
    view.setUint8(3, 0);
    view.setUint32(4, change.known ?? (change.form === 'sectors' ? 0 : change.bits), true);
    crc = crc32(head, crc);
    crc = crc32(change.data, crc);
  }
  return `${tracks.length}:${crc.toString(16).padStart(8, '0')}`;
}

/** What a load does to the stored changes of one disk. */
export interface DiskReconciliation {
  /** The stored tracks differ from the state's and are replaced by {@link tracks}. */
  replace: boolean;
  /** What is stored for the disk after the load: the state's tracks, without those that equal the imported image. */
  tracks: TrackChange[];
  /** How many tracks differ between what was stored and what the state carries. */
  differing: number;
}

/**
 * The rule for one disk (see the top of this file): `stored` is what the
 * library holds for the disk, `loaded` what the state carries for it, and
 * `original` the imported image, or `null` if it is not at hand.
 */
export function reconcileDisk(original: Uint8Array | null, stored: readonly TrackChange[], loaded: readonly TrackChange[]): DiskReconciliation {
  const tracks = sortChanges(original, loaded).store;
  const before = new Map(ordered(stored).map((change) => [change.track, change]));
  let differing = 0;
  for (const change of tracks) {
    const old = before.get(change.track);
    if (old === undefined || !sameTrack(old, change)) differing += 1;
    before.delete(change.track);
  }
  // Stored tracks the state does not carry: the disk had the imported track there.
  differing += before.size;
  return { replace: differing > 0, tracks, differing };
}

/**
 * Whether loading a state will change what is stored for a disk, from the
 * stamp in the state's record and the stamp of what is stored now. Without
 * a stamp in the record, any stored change counts: it cannot be known that
 * the state carries the same.
 */
export function willChangeDisk(recorded: string | null, now: string): boolean {
  return recorded === null ? now !== '' : recorded !== now;
}

// ---------------------------------------------------------------------------
// Finding the disks of a state in the library (requirement SAVE-4)

/** A disk of the library that a state's disk was resolved to. */
export interface ResolvedDisk {
  game: StoredGame;
  disk: GameDisk;
}

/**
 * The disk of the library that a state means: the very disk it was saved
 * with if that is still there, otherwise a disk with the same image, first
 * in the state's own game. A blank disk is only ever itself. `null`: the
 * disk is not in the library.
 */
export function resolveStateDisk(games: readonly StoredGame[], owner: string, wanted: StateDiskRef): ResolvedDisk | null {
  const all = games.flatMap((game) => game.disks.map((disk) => ({ game, disk })));
  const same = all.find((entry) => entry.disk.id === wanted.diskId && entry.disk.sha256 === wanted.sha256);
  if (same !== undefined) return same;
  if (wanted.blank) return null;
  const holds = (entry: ResolvedDisk): boolean => entry.disk.blank !== true && entry.disk.sha256 === wanted.sha256;
  return all.find((entry) => entry.game.id === owner && holds(entry)) ?? all.find(holds) ?? null;
}

// ---------------------------------------------------------------------------
// Import of saves (requirement DATA-5)

/** A disk of a game in a file of saves, as far as matching needs it. */
export interface IncomingDisk {
  /** The name the file's states use for the disk. */
  key: string;
  name: string;
  /** `image`: a disk made from an imported image, known by its checksum. `save-disk`: a blank disk made in Ramona. */
  kind: 'image' | 'save-disk';
  /** For `image`: the checksum of the imported image. */
  sha256: string | null;
  /**
   * The disk belongs to another game and is listed only because a state of
   * this game had it in a drive: it says nothing about which game this is,
   * and carries no tracks.
   */
  foreign: boolean;
  /**
   * The tracks that differ from the image (for a save disk: from a disk of
   * zeroes). Of a track of sectors, a file holds only the sectors that
   * differ, if the image was at hand when it was written.
   */
  tracks: TrackChange[];
}

/** A state in a file of saves, as far as matching needs it. */
export interface IncomingState {
  kind: StateKind;
  name: string;
  /** SHA-256 of the state. */
  sha256: string;
  /** The keys of the disks in its drives. */
  disks: { drive: number; key: string }[];
}

export interface IncomingGame {
  title: string | null;
  disks: IncomingDisk[];
  states: IncomingState[];
}

/** What the library holds, as far as matching needs it. */
export interface LibraryFacts {
  games: readonly StoredGame[];
  /** By the identity of a game's disk: the stamp of what is stored for it; missing means nothing is stored. */
  stamps: ReadonlyMap<string, string>;
  /** The identities of the disks that are in a drive now. */
  inDrives: ReadonlySet<string>;
  /** The stored states, as far as matching needs them. */
  states: readonly Pick<StateRecord, 'id' | 'owner' | 'kind' | 'sha256'>[];
  /** The disks that wait for their game, by {@link waitingKey}: their identities. A disk that waits already is not kept twice. */
  waiting?: ReadonlyMap<string, string>;
}

/** What tells a disk that waits for its game from others: the title of the game, the disk, and the stamp of its tracks. */
export function waitingKey(title: string | null, disk: Pick<IncomingDisk, 'kind' | 'sha256' | 'name'>, stamp: string): string {
  return JSON.stringify([title, disk.kind === 'image' ? disk.sha256 : disk.name, disk.kind, stamp]);
}

/** Where an incoming disk ends up. */
export type DiskPlacement =
  /** The game's disk holds the same already. */
  | { outcome: 'identical'; diskId: string }
  /** The game's disk had no changes: it gets the incoming tracks. */
  | { outcome: 'attached'; diskId: string; sha256: string }
  /** The game's disk has other changes, or is in use: the incoming disk stands beside it as a disk of its own. */
  | { outcome: 'beside'; diskId: string; sha256: string | null; name: string; gameId: string }
  /** A save disk that the game does not have yet. */
  | { outcome: 'added'; diskId: string; name: string; gameId: string }
  /** No game of the library has the image: kept until one does. */
  | { outcome: 'waiting'; diskId: string }
  /** The disk carries nothing to keep: an imported image with no changes. */
  | { outcome: 'nothing' };

/** Where an incoming state ends up. */
export type StatePlacement =
  /** The same state is stored already. */
  | { outcome: 'identical' }
  /** Stored with the game, as what it was: slot, quick save or resume point. */
  | { outcome: 'attached'; owner: string; kind: StateKind }
  /** The game has another quick save or resume point: the incoming one becomes a slot beside it. */
  | { outcome: 'beside'; owner: string }
  /** The game is not in the library: kept until it is. */
  | { outcome: 'waiting' };

export interface GamePlacement {
  /** The game of the library the incoming game was matched to, or `null`. */
  gameId: string | null;
  /** One per incoming disk, in order. */
  disks: DiskPlacement[];
  /** One per incoming state, in order. */
  states: StatePlacement[];
  /** For each key of an incoming disk: the identity of the library's disk that holds it now, where there is one. */
  diskIds: Map<string, string>;
  /** By the identity of a disk that gets tracks: their stamp. The next game of the same file has to know. */
  stamps: Map<string, string>;
}

/** The checksums of the imported images that are a game's own. */
export function gameImages(game: IncomingGame): string[] {
  return game.disks.flatMap((disk) => (disk.kind === 'image' && disk.sha256 !== null && !disk.foreign ? [disk.sha256] : []));
}

function holdsImage(game: StoredGame, sha256: string): boolean {
  return game.disks.some((disk) => disk.blank !== true && disk.sha256 === sha256);
}

/**
 * The game of the library that a set of disk images belongs to: one that
 * holds every one of them. Of several, the one with the given title wins,
 * then the one with the fewest disks. `null` if there is none, or if no
 * image is named: without a checksum nothing can be matched.
 */
export function matchGame(games: readonly StoredGame[], needs: readonly string[], title: string | null): StoredGame | null {
  if (needs.length === 0) return null;
  const candidates = games.filter((game) => needs.every((sha256) => holdsImage(game, sha256)));
  return (
    candidates.find((game) => game.title === title) ??
    [...candidates].sort((a, b) => a.disks.length - b.disks.length || a.title.localeCompare(b.title) || a.id.localeCompare(b.id))[0] ??
    null
  );
}

/** A name that no disk of the game has yet: the wanted one, or that with a mark and, if need be, a number. */
export function freeDiskName(taken: readonly string[], wanted: string, mark: string): string {
  if (!taken.includes(wanted)) return wanted;
  const dot = wanted.toLowerCase().endsWith('.adf') ? wanted.length - 4 : wanted.length;
  const stem = wanted.slice(0, dot);
  const ending = wanted.slice(dot);
  for (let number = 1; ; number += 1) {
    const name = `${stem} (${mark}${number === 1 ? '' : ` ${number}`})${ending}`;
    if (!taken.includes(name)) return name;
  }
}

/**
 * Decides where the saves of one game of a file go (requirement DATA-5).
 * Nothing is lost and nothing is overwritten: what differs from what is
 * there stands beside it, marked as imported, and what is identical is
 * left out.
 *
 * `newId` makes up identities; `mark` is the word that marks an imported
 * disk in its name.
 */
export function placeGame(incoming: IncomingGame, library: LibraryFacts, newId: () => string, mark: string): GamePlacement {
  const needs = gameImages(incoming);
  // A game without a disk is the machine by itself: its states need no game.
  const machineOnly = incoming.disks.length === 0;
  const game = machineOnly ? null : matchGame(library.games, needs, incoming.title);
  const diskIds = new Map<string, string>();
  const names = game === null ? [] : game.disks.map((disk) => disk.name);
  // A disk of the game that stands for one incoming disk is taken: another one never gets its place.
  const taken = new Set<string>();
  const stamps = new Map<string, string>();
  const stampOf = (disk: GameDisk): string => library.stamps.get(disk.id) ?? '';
  const free = (candidates: readonly GameDisk[]): GameDisk | undefined => candidates.find((candidate) => !taken.has(candidate.id));
  const settleOn = (key: string, diskId: string): void => {
    taken.add(diskId);
    diskIds.set(key, diskId);
  };

  /** No game has the disk: it waits, unless the very same one waits already. */
  const wait = (disk: IncomingDisk, stamp: string): DiskPlacement => {
    const there = library.waiting?.get(waitingKey(incoming.title, disk, stamp));
    const diskId = there ?? newId();
    diskIds.set(disk.key, diskId);
    return there === undefined ? { outcome: 'waiting', diskId } : { outcome: 'identical', diskId };
  };

  const disks = incoming.disks.map((disk): DiskPlacement => {
    const stamp = changesStamp(disk.tracks);
    if (disk.foreign) {
      // Another game's disk: found wherever it is, and never changed from here.
      const sha256 = disk.sha256;
      const elsewhere = sha256 === null ? undefined : library.games.flatMap((entry) => entry.disks).find((entry) => entry.blank !== true && entry.sha256 === sha256);
      if (elsewhere !== undefined) diskIds.set(disk.key, elsewhere.id);
      return { outcome: 'nothing' };
    }
    if (disk.kind === 'image' && disk.sha256 !== null) {
      const sha256 = disk.sha256;
      if (game === null) {
        return stamp === '' ? { outcome: 'nothing' } : wait(disk, stamp);
      }
      const own = game.disks.filter((candidate) => candidate.blank !== true && candidate.sha256 === sha256);
      const same = own.filter((candidate) => stampOf(candidate) === stamp);
      if (stamp === '') {
        // An image without changes carries nothing: the game's own disk stands for it.
        const diskId = (free(same) ?? free(own) ?? same[0] ?? own[0])?.id;
        if (diskId !== undefined) settleOn(disk.key, diskId);
        return { outcome: 'nothing' };
      }
      const identical = free(same) ?? same[0];
      if (identical !== undefined) {
        settleOn(disk.key, identical.id);
        return { outcome: 'identical', diskId: identical.id };
      }
      const empty = free(own.filter((candidate) => stampOf(candidate) === '' && !library.inDrives.has(candidate.id)));
      const diskId = empty?.id ?? newId();
      settleOn(disk.key, diskId);
      stamps.set(diskId, stamp);
      if (empty !== undefined) return { outcome: 'attached', diskId, sha256 };
      const name = freeDiskName(names, disk.name, mark);
      names.push(name);
      return { outcome: 'beside', diskId, sha256, name, gameId: game.id };
    }
    // A save disk: a blank disk of the game with what was written to it.
    if (game === null) return wait(disk, stamp);
    const blanks = game.disks.filter((candidate) => candidate.blank === true);
    const identical = free(blanks.filter((candidate) => stampOf(candidate) === stamp && (stamp !== '' || candidate.name === disk.name)));
    if (identical !== undefined) {
      settleOn(disk.key, identical.id);
      return { outcome: 'identical', diskId: identical.id };
    }
    const diskId = newId();
    const beside = names.includes(disk.name);
    const name = freeDiskName(names, disk.name, mark);
    names.push(name);
    settleOn(disk.key, diskId);
    stamps.set(diskId, stamp);
    return beside ? { outcome: 'beside', diskId, sha256: null, name, gameId: game.id } : { outcome: 'added', diskId, name, gameId: game.id };
  });

  const owner = machineOnly ? MACHINE_OWNER : (game?.id ?? null);
  const own = owner === null ? [] : library.states.filter((state) => state.owner === owner);
  let hasQuick = own.some((state) => state.kind === 'quick');
  let hasResume = own.some((state) => state.kind === 'resume');
  const seen = new Set(own.map((state) => state.sha256));
  // The same state waits already.
  if (owner === null) for (const state of library.states) if (state.owner.startsWith(WAITING_OWNER)) seen.add(state.sha256);
  const states = incoming.states.map((state): StatePlacement => {
    if (seen.has(state.sha256)) return { outcome: 'identical' };
    seen.add(state.sha256);
    if (owner === null) return { outcome: 'waiting' };
    if (state.kind === 'quick') {
      if (hasQuick) return { outcome: 'beside', owner };
      hasQuick = true;
    } else if (state.kind === 'resume') {
      if (hasResume) return { outcome: 'beside', owner };
      hasResume = true;
    }
    return { outcome: 'attached', owner, kind: state.kind };
  });

  return { gameId: game?.id ?? null, disks, states, diskIds, stamps };
}

// ---------------------------------------------------------------------------
// Saves that wait for their game

/** An imported save whose game is not in the library (requirement DATA-5). */
export interface WaitingSave {
  id: string;
  /** When it was imported, as an ISO 8601 time. */
  importedAt: string;
  /** The title the game had where the file was made, or `null`. */
  title: string | null;
  /** The checksums of the game's imported disk images: a game that holds them all is the one. */
  needs: string[];
  kind: 'state' | 'changes' | 'save-disk';
  /** For `state`: the `id` of the stored state; its owner is `waiting:<id of this record>`. */
  stateId: string | null;
  /** For `changes` and `save-disk`: the identity under which the tracks are stored. */
  diskId: string | null;
  /** For `changes`: the checksum of the image the tracks belong to. */
  sha256: string | null;
  /** For `changes` and `save-disk`: the name of the disk. For `state`: its name. */
  name: string;
  /** For a `save-disk` that was kept when its game was removed: the disk as the game had it. */
  disk?: GameDisk;
}

/**
 * What is to be remembered of the save disks of a game that is removed while
 * its saves are kept. An imported disk is found again by the checksum of its
 * image. A save disk has none of its own, so it waits for its game like an
 * imported save, under the identity by which the states of the game know it.
 * `empty`: disks that Ramona formatted and nothing was saved on. They hold
 * nothing to keep.
 */
export function keepSaveDisks(
  game: StoredGame,
  changes: readonly { diskId: string; updatedAt: string }[],
  newId: () => string,
  now: Date,
): { kept: WaitingSave[]; empty: string[] } {
  const needs = [...new Set(game.disks.flatMap((disk) => (disk.blank === true ? [] : [disk.sha256])))];
  const kept: WaitingSave[] = [];
  const empty: string[] = [];
  for (const disk of game.disks) {
    const written = changes.find((entry) => entry.diskId === disk.id);
    if (disk.blank !== true || written === undefined) continue;
    if (onlyFormatted(disk, written)) empty.push(disk.id);
    else kept.push({ id: newId(), importedAt: now.toISOString(), title: game.title, needs, kind: 'save-disk', stateId: null, diskId: disk.id, sha256: null, name: disk.name, disk });
  }
  return { kept, empty };
}

/** What becomes of a waiting save once the library has changed. */
export type WaitingStep =
  /** A disk of a game has taken the tracks under its own identity: the record is done with. */
  | { waiting: WaitingSave; step: 'done' }
  /** The game gets one more disk, which holds the tracks. */
  | { waiting: WaitingSave; step: 'add-disk'; gameId: string; disk: GameDisk }
  /** The state goes to the game. */
  | { waiting: WaitingSave; step: 'attach-state'; gameId: string };

/**
 * Looks which waiting saves have their game now. `blankSha256` is the
 * checksum of the image all blank disks share; `mark` marks an imported
 * disk in its name; `stateDisks` gives, for a waiting state, the disks it
 * names.
 */
export function settleWaiting(
  waiting: readonly WaitingSave[],
  games: readonly StoredGame[],
  stateDisks: (stateId: string) => readonly StateDiskRef[],
  blankSha256: string,
  mark: string,
): WaitingStep[] {
  const steps: WaitingStep[] = [];
  // Disks first: a state may name a save disk that arrives in the same go.
  const added = new Map<string, string>();
  const names = new Map(games.map((game) => [game.id, game.disks.map((disk) => disk.name)]));
  const inGames = new Set(games.flatMap((game) => game.disks.map((disk) => disk.id)));
  for (const entry of waiting) {
    if (entry.kind === 'state' || entry.diskId === null) continue;
    if (inGames.has(entry.diskId)) {
      steps.push({ waiting: entry, step: 'done' });
      continue;
    }
    const needs = entry.kind === 'changes' && entry.sha256 !== null ? [entry.sha256] : entry.needs;
    const game = matchGame(games, needs, entry.title);
    if (game === null) continue;
    const taken = names.get(game.id) ?? [];
    const name = freeDiskName(taken, entry.name, mark);
    taken.push(name);
    const disk: GameDisk =
      entry.kind === 'save-disk'
        ? { ...entry.disk, id: entry.diskId, sha256: blankSha256, name, number: entry.disk?.number ?? null, writeProtected: entry.disk?.writeProtected ?? false, blank: true }
        : { id: entry.diskId, sha256: entry.sha256 ?? '', name, number: null, writeProtected: false };
    added.set(entry.diskId, game.id);
    steps.push({ waiting: entry, step: 'add-disk', gameId: game.id, disk });
  }
  for (const entry of waiting) {
    if (entry.kind !== 'state' || entry.stateId === null) continue;
    const disks = stateDisks(entry.stateId);
    const named = disks.flatMap((disk) => (disk.blank ? [] : [disk.sha256]));
    const game =
      matchGame(games, entry.needs.length > 0 ? entry.needs : named, entry.title) ??
      // A state that names save disks only goes where its save disk went.
      games.find((candidate) => disks.some((disk) => disk.diskId !== null && added.get(disk.diskId) === candidate.id)) ??
      null;
    if (game !== null) steps.push({ waiting: entry, step: 'attach-state', gameId: game.id });
  }
  return steps;
}

/**
 * The game that states go to whose own game is gone from the library: the
 * one that holds the disks they name, by identity first and by image
 * second. `null`: they stay where they are.
 */
export function adoptOwner(games: readonly StoredGame[], disks: readonly StateDiskRef[]): StoredGame | null {
  const byId = games.find((game) => disks.some((wanted) => wanted.diskId !== null && game.disks.some((disk) => disk.id === wanted.diskId)));
  if (byId !== undefined) return byId;
  return matchGame(
    games,
    disks.flatMap((disk) => (disk.blank ? [] : [disk.sha256])),
    null,
  );
}
