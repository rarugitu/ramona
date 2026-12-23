// The machine's side of the core's interface: one emulated machine and its
// disks. The other side, with the full description, is
// `crates/ramona-wasm/src/lib.rs`.
//
// Unlike `Core`, every call here is synchronous: this class is used where the
// machine runs, which in the app is a worker of its own, and a frame must not
// wait for a promise. Like `core.ts`, it uses nothing but WebAssembly and
// text coding, so the same code runs in a worker and under Node in the tests.

import {
  checkExports,
  compileCore,
  CoreError,
  CORE_FUNCTIONS,
  describeError,
  readPanic,
  takeText,
  unpack,
  type CoreExports,
} from './core.ts';
import {
  parseExport,
  parseInsert,
  parseStart,
  STATUS_LEN,
  type ExportReport,
  type InsertReport,
  type StartResult,
} from './machine-json.ts';
import type { VideoStandard } from './rom-json.ts';
import { parseRestore, parseSave, type RestoreAnswer, type SaveAnswer } from './state-json.ts';

interface MachineExports extends CoreExports {
  ramona_machine_start(
    presetPtr: number,
    presetLen: number,
    romPtr: number,
    romLen: number,
    audioRate: number,
    drives: number,
    chipMemory: number,
    slowMemory: number,
    video: number,
  ): bigint;
  ramona_machine_stop(): void;
  ramona_machine_run_frame(): number;
  ramona_machine_frame(): bigint;
  ramona_machine_audio(): bigint;
  ramona_machine_audio_clear(): void;
  ramona_machine_status(): bigint;
  ramona_machine_fast_loading(on: number): number;
  ramona_machine_host_time(seconds: number): number;
  ramona_machine_may_run_unthrottled(): number;
  ramona_machine_reset(): number;
  ramona_machine_power_cycle(): number;
  ramona_machine_joystick(port: number, bits: number): number;
  ramona_machine_mouse_move(port: number, dx: number, dy: number): number;
  ramona_machine_mouse_buttons(port: number, bits: number): number;
  ramona_machine_key(raw: number, down: number): number;
  ramona_machine_key_code(ptr: number, len: number, down: number): number;
  ramona_disk_insert(
    drive: number,
    namePtr: number,
    nameLen: number,
    dataPtr: number,
    dataLen: number,
    writeProtected: number,
  ): bigint;
  ramona_disk_eject(drive: number): number;
  ramona_disk_write_protect(drive: number, on: number): number;
  ramona_disk_export(drive: number): bigint;
  ramona_disk_export_data(): bigint;
  ramona_disk_export_release(): void;
  ramona_disk_insert_image(
    drive: number,
    namePtr: number,
    nameLen: number,
    imagePtr: number,
    imageLen: number,
    changesPtr: number,
    changesLen: number,
    writeProtected: number,
  ): bigint;
  ramona_disk_changes(drive: number): bigint;
  ramona_disk_changes_release(): void;
  ramona_disk_all_changes(drive: number): bigint;
  ramona_state_save(): bigint;
  ramona_state_data(): bigint;
  ramona_state_release(): void;
  ramona_state_offer_disk(
    drive: number,
    namePtr: number,
    nameLen: number,
    imagePtr: number,
    imageLen: number,
    writeProtected: number,
  ): number;
  ramona_state_load(statePtr: number, stateLen: number, romPtr: number, romLen: number, audioRate: number): bigint;
}

/** What was chosen about a machine, sizes in bytes; `null` leaves it to the preset. */
export interface StartChoice {
  chipMemory: number | null;
  slowMemory: number | null;
  video: VideoStandard | null;
}

/** The number that leaves a choice to the preset (`session::PRESET_DEFAULT` in the core). */
const PRESET_DEFAULT = 0xffff_ffff;

/** The original image of a disk that a saved state names, for a load. */
export interface OfferedDisk {
  drive: number;
  /** The name the drive shows afterwards. */
  name: string;
  /** The plain image as it was imported. */
  image: Uint8Array;
  /** Where the write-protect tab is to be after the load. */
  writeProtected: boolean;
}

export const MACHINE_FUNCTIONS = [
  ...CORE_FUNCTIONS,
  'ramona_machine_start',
  'ramona_machine_stop',
  'ramona_machine_run_frame',
  'ramona_machine_frame',
  'ramona_machine_audio',
  'ramona_machine_audio_clear',
  'ramona_machine_status',
  'ramona_machine_fast_loading',
  'ramona_machine_host_time',
  'ramona_machine_may_run_unthrottled',
  'ramona_machine_reset',
  'ramona_machine_power_cycle',
  'ramona_machine_joystick',
  'ramona_machine_mouse_move',
  'ramona_machine_mouse_buttons',
  'ramona_machine_key',
  'ramona_machine_key_code',
  'ramona_disk_insert',
  'ramona_disk_eject',
  'ramona_disk_write_protect',
  'ramona_disk_export',
  'ramona_disk_export_data',
  'ramona_disk_export_release',
  'ramona_disk_insert_image',
  'ramona_disk_changes',
  'ramona_disk_changes_release',
  'ramona_disk_all_changes',
  'ramona_state_save',
  'ramona_state_data',
  'ramona_state_release',
  'ramona_state_offer_disk',
  'ramona_state_load',
] as const;

/**
 * The sample rates the core makes sound at (`machine/config.rs` in the
 * core), in samples per second. It starts no machine at any other.
 */
export const AUDIO_RATES = { lowest: 8_000, highest: 192_000 } as const;

/** The rate nearest to `rate` that the core makes sound at. */
export function audioRateFor(rate: number): number {
  return Math.min(AUDIO_RATES.highest, Math.max(AUDIO_RATES.lowest, rate));
}

/** A buffer in the core's memory that this side filled and has to give back. */
interface Lent {
  ptr: number;
  len: number;
}

/**
 * One instance of the core with its machine.
 *
 * If the core stops (a panic in Rust is a trap in WebAssembly), the call
 * fails with a {@link CoreError} of kind `stopped` that carries the panic
 * message, and the instance is dead: {@link stopped} is `true`, and every
 * later call fails the same way. The machine and what was written to its
 * disks are lost with it; whoever owns this object makes a new one.
 */
export class MachineCore {
  readonly #exports: MachineExports;
  #stopped: string | null = null;

  private constructor(exports: MachineExports) {
    this.#exports = exports;
  }

  /** Compiles the core from the bytes of its `.wasm` file and starts an instance. */
  static async load(bytes: BufferSource): Promise<MachineCore> {
    return MachineCore.fromModule(await compileCore(bytes));
  }

  static async fromModule(module: WebAssembly.Module): Promise<MachineCore> {
    const instance = await WebAssembly.instantiate(module, {});
    const exports = checkExports<MachineExports>(instance, MACHINE_FUNCTIONS);
    exports.ramona_init();
    return new MachineCore(exports);
  }

  /** Whether the core has stopped and this object is of no more use. */
  get stopped(): boolean {
    return this.#stopped !== null;
  }

  #run<T>(work: (exports: MachineExports) => T): T {
    if (this.#stopped !== null) throw new CoreError('stopped', this.#stopped);
    try {
      return work(this.#exports);
    } catch (error) {
      if (error instanceof CoreError && error.kind === 'out-of-memory') throw error;
      const panic = readPanic(this.#exports);
      this.#stopped = `The core stopped: ${panic !== '' ? panic : describeError(error)}`;
      throw new CoreError('stopped', this.#stopped);
    }
  }

  /** Copies bytes into a buffer of the core. The view is made after the allocation: growing the memory replaces its buffer. */
  #lend(exports: MachineExports, data: Uint8Array): Lent {
    const ptr = exports.ramona_alloc(data.length);
    if (ptr === 0) throw new CoreError('out-of-memory', 'The core has no memory left for this file.');
    new Uint8Array(exports.memory.buffer, ptr, data.length).set(data);
    return { ptr, len: data.length };
  }

  version(): string {
    return this.#run((exports) => takeText(exports, exports.ramona_version()));
  }

  /**
   * Builds the machine of a preset on a ROM image and turns it on, with the
   * memory and the television standard chosen. A machine that is on is
   * turned off first; disks stay in their drives.
   */
  start(preset: string, rom: Uint8Array, audioRate: number, drives: number, choice: Partial<StartChoice> = {}): StartResult {
    return this.#run((exports) => {
      const name = this.#lend(exports, new TextEncoder().encode(preset));
      let image: Lent;
      try {
        image = this.#lend(exports, rom);
      } catch (error) {
        exports.ramona_free(name.ptr, name.len);
        throw error;
      }
      const packed = exports.ramona_machine_start(name.ptr, name.len, image.ptr, image.len, audioRate, drives, choice.chipMemory ?? PRESET_DEFAULT, choice.slowMemory ?? PRESET_DEFAULT, choice.video == null ? PRESET_DEFAULT : choice.video === 'ntsc' ? 1 : 0);
      exports.ramona_free(name.ptr, name.len);
      exports.ramona_free(image.ptr, image.len);
      return parseStart(takeText(exports, packed));
    });
  }

  /** Turns the machine off. Disks stay in their drives. */
  stop(): void {
    this.#run((exports) => exports.ramona_machine_stop());
  }

  /** Runs to the start of the next field: 1 a field ended, 0 none did within the core's limit, -1 the machine is off. */
  runFrame(): number {
    return this.#run((exports) => exports.ramona_machine_run_frame());
  }

  /**
   * The last completed field, as a view of the core's memory: rows of
   * pixels of four bytes, red, green, blue, alpha. Copy it before the next
   * call; the view is worthless after that.
   */
  frame(): Uint8Array {
    return this.#run((exports) => {
      const { ptr, len } = unpack(exports.ramona_machine_frame());
      return new Uint8Array(exports.memory.buffer, ptr, len);
    });
  }

  /**
   * The audio samples made since the last {@link clearAudio}, as a view of
   * the core's memory: signed 16-bit, interleaved left, right. Copy them
   * before the next call.
   */
  audio(): Int16Array {
    return this.#run((exports) => {
      const { ptr, len } = unpack(exports.ramona_machine_audio());
      return new Int16Array(exports.memory.buffer, ptr, len);
    });
  }

  clearAudio(): void {
    this.#run((exports) => exports.ramona_machine_audio_clear());
  }

  /**
   * The status block, brought up to date, as a view of the core's memory
   * (`parseStatus` reads it). Copy it before the next call.
   */
  status(): Uint8Array {
    return this.#run((exports) => {
      const { ptr, len } = unpack(exports.ramona_machine_status());
      if (len !== STATUS_LEN) throw new Error(`The status block has ${len} bytes, not ${STATUS_LEN}.`);
      return new Uint8Array(exports.memory.buffer, ptr, len);
    });
  }

  /**
   * Switches fast loading on or off (requirement DISK-5). A machine that is
   * built starts with it off and a loaded state brings its own setting, so
   * this is said again after either. `false`: the machine is off.
   */
  fastLoading(on: boolean): boolean {
    return this.#run((exports) => exports.ramona_machine_fast_loading(on ? 1 : 0) !== 0);
  }

  /**
   * Says what time it is, for a machine with a battery-backed clock. Said
   * when a machine starts or a state is loaded, and when a pause ends.
   * `false`: the machine is off or has no such clock.
   */
  hostTime(now: Date): boolean {
    // The clock shows local time, so the offset of the time zone is added.
    const seconds = Math.floor(now.getTime() / 1000) - now.getTimezoneOffset() * 60;
    return this.#run((exports) => exports.ramona_machine_host_time(seconds) !== 0);
  }

  /** Whether the next field may be run at once instead of at its time: fast loading is on, and the machine is loading. Asked after every field. */
  mayRunUnthrottled(): boolean {
    return this.#run((exports) => exports.ramona_machine_may_run_unthrottled() !== 0);
  }

  reset(): boolean {
    return this.#run((exports) => exports.ramona_machine_reset() !== 0);
  }

  powerCycle(): boolean {
    return this.#run((exports) => exports.ramona_machine_power_cycle() !== 0);
  }

  /** Joystick switches in controller port `port`: bit 0 up, 1 down, 2 left, 3 right, 4 fire, 5 the second fire button. */
  joystick(port: number, bits: number): boolean {
    return this.#run((exports) => exports.ramona_machine_joystick(port, bits) !== 0);
  }

  /** Mouse movement in counts: `dx` to the right, `dy` towards the user; at most 127 per call and axis. */
  mouseMove(port: number, dx: number, dy: number): boolean {
    return this.#run((exports) => exports.ramona_machine_mouse_move(port, dx, dy) !== 0);
  }

  /** Mouse buttons: bit 0 left, 1 right, 2 middle. */
  mouseButtons(port: number, bits: number): boolean {
    return this.#run((exports) => exports.ramona_machine_mouse_buttons(port, bits) !== 0);
  }

  /** A key goes down or up, by its raw key code. */
  key(raw: number, down: boolean): boolean {
    return this.#run((exports) => exports.ramona_machine_key(raw, down ? 1 : 0) !== 0);
  }

  /** A key goes down or up, by the `code` of a keyboard event. Returns the raw key code, or -1. */
  keyCode(code: string, down: boolean): number {
    return this.#run((exports) => {
      const text = this.#lend(exports, new TextEncoder().encode(code));
      const raw = exports.ramona_machine_key_code(text.ptr, text.len, down ? 1 : 0);
      exports.ramona_free(text.ptr, text.len);
      return raw;
    });
  }

  /** Reads a file (ADF, ADZ or ZIP) and puts its first disk image into a drive. Works while the machine is off as well. */
  insertDisk(drive: number, fileName: string, data: Uint8Array, writeProtected: boolean): InsertReport {
    return this.#run((exports) => {
      const name = this.#lend(exports, new TextEncoder().encode(fileName));
      let file: Lent;
      try {
        file = this.#lend(exports, data);
      } catch (error) {
        exports.ramona_free(name.ptr, name.len);
        throw error;
      }
      const packed = exports.ramona_disk_insert(drive, name.ptr, name.len, file.ptr, file.len, writeProtected ? 1 : 0);
      exports.ramona_free(name.ptr, name.len);
      exports.ramona_free(file.ptr, file.len);
      return parseInsert(takeText(exports, packed));
    });
  }

  /**
   * Puts a plain disk image into a drive, together with the changes that
   * are stored for it: a block as `encodeChanges` of `emu/disk-changes.ts`
   * writes it, which may be empty. Works while the machine is off as well.
   */
  insertImage(drive: number, name: string, image: Uint8Array, changes: Uint8Array, writeProtected: boolean): InsertReport {
    return this.#run((exports) => {
      const lent: Lent[] = [];
      try {
        for (const bytes of [new TextEncoder().encode(name), image, changes]) lent.push(this.#lend(exports, bytes));
      } catch (error) {
        for (const buffer of lent) exports.ramona_free(buffer.ptr, buffer.len);
        throw error;
      }
      const [text, disk, block] = lent as [Lent, Lent, Lent];
      const packed = exports.ramona_disk_insert_image(
        drive,
        text.ptr,
        text.len,
        disk.ptr,
        disk.len,
        block.ptr,
        block.len,
        writeProtected ? 1 : 0,
      );
      for (const buffer of lent) exports.ramona_free(buffer.ptr, buffer.len);
      return parseInsert(takeText(exports, packed));
    });
  }

  /**
   * The tracks of the disk in a drive that the machine wrote since the last
   * call, as a block for `decodeChanges` of `emu/disk-changes.ts`; `null` if
   * there are none or the drive is empty. The tracks count as saved from
   * here on: whoever calls this stores what it gets. The bytes are a copy
   * that belongs to the caller.
   */
  collectChanges(drive: number): Uint8Array<ArrayBuffer> | null {
    return this.#run((exports) => {
      const { ptr, len } = unpack(exports.ramona_disk_changes(drive));
      if (len === 0) return null;
      const block = new Uint8Array(exports.memory.buffer, ptr, len).slice();
      exports.ramona_disk_changes_release();
      return block;
    });
  }

  /**
   * Every track of the disk in a drive that differs from the image the disk
   * was made from, written lately or not, as a block for `decodeChanges`;
   * `null` if there are none or the drive is empty. This is what a disk
   * holds after a state was loaded: whoever calls this brings what is
   * stored for the disk in line with it. Nothing counts as written
   * afterwards. The bytes are a copy that belongs to the caller.
   */
  collectAllChanges(drive: number): Uint8Array<ArrayBuffer> | null {
    return this.#run((exports) => {
      const { ptr, len } = unpack(exports.ramona_disk_all_changes(drive));
      if (len === 0) return null;
      const block = new Uint8Array(exports.memory.buffer, ptr, len).slice();
      exports.ramona_disk_changes_release();
      return block;
    });
  }

  /**
   * The complete state of the running machine (requirement SAVE-1), with
   * what it is of and which files it needs: the ROM and the disk images are
   * named in it, not contained. The bytes are a copy that belongs to the
   * caller. Fails with `no-machine` while the machine is off.
   */
  saveState(): { answer: SaveAnswer; data: Uint8Array<ArrayBuffer> | null } {
    return this.#run((exports) => {
      const answer = parseSave(takeText(exports, exports.ramona_state_save()));
      if (!answer.ok) return { answer, data: null };
      const { ptr, len } = unpack(exports.ramona_state_data());
      const data = new Uint8Array(exports.memory.buffer, ptr, len).slice();
      exports.ramona_state_release();
      return { answer, data };
    });
  }

  /**
   * Loads a saved state. `disks` holds, for every disk the state names, the
   * image it was made from, as it was imported.
   *
   * Without a ROM the state goes into the machine that is on, which has to
   * be the state's machine on the state's ROM. With a ROM, a machine of the
   * state's configuration is built on it, with `audioRate` samples per
   * second, and takes the place of the one that is on.
   *
   * All or nothing: after a failure the machine and its disks are as they
   * were, and the answer says what was wrong.
   */
  loadState(state: Uint8Array, rom: Uint8Array | null, audioRate: number, disks: readonly OfferedDisk[]): RestoreAnswer {
    return this.#run((exports) => {
      const lent: Lent[] = [];
      const lend = (bytes: Uint8Array): Lent => {
        const buffer = this.#lend(exports, bytes);
        lent.push(buffer);
        return buffer;
      };
      try {
        for (const disk of disks) {
          const before = lent.length;
          const name = lend(new TextEncoder().encode(disk.name));
          const image = lend(disk.image);
          exports.ramona_state_offer_disk(disk.drive, name.ptr, name.len, image.ptr, image.len, disk.writeProtected ? 1 : 0);
          for (const buffer of lent.splice(before)) exports.ramona_free(buffer.ptr, buffer.len);
        }
        const bytes = lend(state);
        const image = rom === null || rom.length === 0 ? { ptr: 0, len: 0 } : lend(rom);
        return parseRestore(takeText(exports, exports.ramona_state_load(bytes.ptr, bytes.len, image.ptr, image.len, audioRate)));
      } catch (error) {
        // What was offered already must not be left for a later load: a load of nothing fails and forgets it.
        if (error instanceof CoreError && error.kind === 'out-of-memory') takeText(exports, exports.ramona_state_load(0, 0, 0, 0, audioRate));
        throw error;
      } finally {
        // Not after the core has stopped: its memory is of no more use then.
        for (const buffer of lent) {
          try {
            exports.ramona_free(buffer.ptr, buffer.len);
          } catch {
            break;
          }
        }
      }
    });
  }

  ejectDisk(drive: number): boolean {
    return this.#run((exports) => exports.ramona_disk_eject(drive) !== 0);
  }

  writeProtect(drive: number, on: boolean): boolean {
    return this.#run((exports) => exports.ramona_disk_write_protect(drive, on ? 1 : 0) !== 0);
  }

  /**
   * A standard disk image of the disk in a drive as it is now, with
   * everything the machine wrote that such an image can hold. `null` if the
   * drive is empty. The bytes are a copy that belongs to the caller.
   */
  exportDisk(drive: number): { report: ExportReport; data: Uint8Array<ArrayBuffer> } | null {
    return this.#run((exports) => {
      const report = parseExport(takeText(exports, exports.ramona_disk_export(drive)));
      if (report === null) return null;
      const { ptr, len } = unpack(exports.ramona_disk_export_data());
      const data = new Uint8Array(exports.memory.buffer, ptr, len).slice();
      exports.ramona_disk_export_release();
      return { report, data };
    });
  }

  /**
   * Makes the core stop on purpose, by breaking the contract of
   * `ramona_identify_rom` (no address, but a length). For tests of what the
   * app does then: nothing in the interface calls this.
   */
  provokeStop(): void {
    this.#run((exports) => {
      exports.ramona_identify_rom(0, 1);
    });
  }
}
