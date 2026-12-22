// The shell's side of the core's interface. The other side, with the full
// description, is `crates/ramona-wasm/src/lib.rs`.
//
// This file uses nothing but WebAssembly and text decoding, so the same code
// runs in the page, in a worker and under Node in the unit tests.

/** The functions and the memory that the core's module exports and that every user of it needs. */
export interface CoreExports {
  memory: WebAssembly.Memory;
  ramona_init(): void;
  ramona_alloc(len: number): number;
  ramona_free(ptr: number, len: number): void;
  ramona_version(): bigint;
  ramona_identify_rom(ptr: number, len: number): bigint;
  ramona_known_roms(): bigint;
  ramona_machines(): bigint;
  ramona_key_map(): bigint;
  ramona_last_panic(): bigint;
  ramona_disk_inspect(namePtr: number, nameLen: number, dataPtr: number, dataLen: number): bigint;
  ramona_disk_inspect_image(index: number): bigint;
  ramona_disk_inspect_picture(): bigint;
  ramona_disk_inspect_release(): void;
  ramona_disk_format(namePtr: number, nameLen: number, seconds: bigint): bigint;
  ramona_disk_format_data(): bigint;
  ramona_disk_format_release(): void;
  ramona_state_inspect(ptr: number, len: number): bigint;
}

export const CORE_FUNCTIONS = [
  'ramona_init',
  'ramona_alloc',
  'ramona_free',
  'ramona_version',
  'ramona_identify_rom',
  'ramona_known_roms',
  'ramona_machines',
  'ramona_key_map',
  'ramona_last_panic',
  'ramona_disk_inspect',
  'ramona_disk_inspect_image',
  'ramona_disk_inspect_picture',
  'ramona_disk_inspect_release',
  'ramona_disk_format',
  'ramona_disk_format_data',
  'ramona_disk_format_release',
  'ramona_state_inspect',
] as const;

/** What went wrong: the module is not a core, or it stopped while working. */
export type CoreErrorKind = 'not-a-core' | 'stopped' | 'out-of-memory';

export class CoreError extends Error {
  readonly kind: CoreErrorKind;

  constructor(kind: CoreErrorKind, message: string) {
    super(message);
    this.name = 'CoreError';
    this.kind = kind;
  }
}

/** Address and length of a text in the core's memory. */
export interface Packed {
  ptr: number;
  len: number;
}

/**
 * Splits a packed result: the address is in the upper 32 bits, the length in
 * the lower 32 bits. WebAssembly hands a 64-bit result over as a signed
 * BigInt, hence the conversion to unsigned first.
 */
export function unpack(packed: bigint): Packed {
  const unsigned = BigInt.asUintN(64, packed);
  return {
    ptr: Number(unsigned >> 32n),
    len: Number(unsigned & 0xffff_ffffn),
  };
}

/** Checks that an instance has the memory and the functions named, and returns its exports. */
export function checkExports<T extends CoreExports>(instance: WebAssembly.Instance, functions: readonly string[]): T {
  const exports = instance.exports;
  if (!(exports['memory'] instanceof WebAssembly.Memory)) {
    throw new CoreError('not-a-core', 'The core module exports no memory.');
  }
  for (const name of functions) {
    if (typeof exports[name] !== 'function') {
      throw new CoreError('not-a-core', `The core module lacks the function ${name}.`);
    }
  }
  return exports as unknown as T;
}

/** Compiles the bytes of a `.wasm` file and checks that the module asks for nothing from its host. */
export async function compileCore(bytes: BufferSource): Promise<WebAssembly.Module> {
  let module: WebAssembly.Module;
  try {
    module = await WebAssembly.compile(bytes);
  } catch (error) {
    throw new CoreError('not-a-core', `The core module is not valid WebAssembly: ${describeError(error)}`);
  }
  if (WebAssembly.Module.imports(module).length > 0) {
    throw new CoreError('not-a-core', 'The core module asks for imports, which the core never does.');
  }
  return module;
}

/**
 * The emulation core.
 *
 * Every call is asynchronous, which leaves room to move the core into a
 * worker later without changing its users.
 *
 * If the core stops (a panic in Rust is a trap in WebAssembly), the call
 * fails with a {@link CoreError} that carries the panic message, the broken
 * instance is thrown away, and the next call starts on a fresh one. A failure
 * in the core can therefore never leave the shell with corrupt state.
 */
export class Core {
  readonly #module: WebAssembly.Module;
  #instance: Promise<CoreExports> | null = null;
  #stops = 0;

  private constructor(module: WebAssembly.Module) {
    this.#module = module;
  }

  /** Compiles the core from the bytes of its `.wasm` file and starts it. */
  static async load(bytes: BufferSource): Promise<Core> {
    const core = new Core(await compileCore(bytes));
    await core.#exports();
    return core;
  }

  /** How many times the core has stopped and been replaced since it was loaded. */
  get stops(): number {
    return this.#stops;
  }

  #exports(): Promise<CoreExports> {
    this.#instance ??= WebAssembly.instantiate(this.#module, {}).then((instance) => {
      const exports = checkExports<CoreExports>(instance, CORE_FUNCTIONS);
      exports.ramona_init();
      return exports;
    });
    return this.#instance;
  }

  /** Runs one piece of work on the current instance, and replaces the instance if it stops. */
  async #run<T>(work: (exports: CoreExports) => T): Promise<T> {
    const exports = await this.#exports();
    try {
      return work(exports);
    } catch (error) {
      if (error instanceof CoreError && error.kind === 'out-of-memory') throw error;
      this.#instance = null;
      this.#stops += 1;
      const panic = readPanic(exports);
      const reason = panic !== '' ? panic : describeError(error);
      throw new CoreError('stopped', `The core stopped: ${reason}`);
    }
  }

  /** The version of the core. */
  version(): Promise<string> {
    return this.#run((exports) => takeText(exports, exports.ramona_version()));
  }

  /** Examines the content of a file. The answer is a JSON document for `parseRomInfo`. */
  identifyRom(data: Uint8Array): Promise<string> {
    return this.#run((exports) => {
      const ptr = exports.ramona_alloc(data.length);
      if (ptr === 0) {
        throw new CoreError('out-of-memory', 'The core has no memory left for this file.');
      }
      // The view is made after the allocation: growing the memory replaces
      // its buffer, and an older view would point at nothing.
      new Uint8Array(exports.memory.buffer, ptr, data.length).set(data);
      const packed = exports.ramona_identify_rom(ptr, data.length);
      exports.ramona_free(ptr, data.length);
      return takeText(exports, packed);
    });
  }

  /** The built-in table of known Kickstart images. A JSON document for `parseKnownRoms`. */
  knownRoms(): Promise<string> {
    return this.#run((exports) => takeText(exports, exports.ramona_known_roms()));
  }

  /** The machine presets and the Kickstarts they use. A JSON document for `parseMachines`. */
  machines(): Promise<string> {
    return this.#run((exports) => takeText(exports, exports.ramona_machines()));
  }

  /** The Amiga keys and the host keys that act as them. A JSON document for `parseKeyMap`. */
  keyMap(): Promise<string> {
    return this.#run((exports) => takeText(exports, exports.ramona_key_map()));
  }

  /**
   * Reads a file as the user supplied it (ADF, ADZ, ZIP or RP9) for the game
   * library: a JSON document for `parseInspection` about the disk images in
   * it and about what was left out, and the plain images themselves, in the
   * order of the document. `picture` is the one that an RP9 package brings
   * (requirement LIB-17). All of it are copies that belong to the caller.
   */
  inspectDisks(fileName: string, data: Uint8Array): Promise<{ json: string; images: Uint8Array<ArrayBuffer>[]; picture: Uint8Array<ArrayBuffer> | null }> {
    return this.#run((exports) => {
      const name = new TextEncoder().encode(fileName);
      const namePtr = exports.ramona_alloc(name.length);
      const dataPtr = namePtr === 0 ? 0 : exports.ramona_alloc(data.length);
      if (namePtr === 0 || dataPtr === 0) {
        if (namePtr !== 0) exports.ramona_free(namePtr, name.length);
        throw new CoreError('out-of-memory', 'The core has no memory left for this file.');
      }
      // The views are made after both allocations: growing the memory
      // replaces its buffer.
      new Uint8Array(exports.memory.buffer, namePtr, name.length).set(name);
      new Uint8Array(exports.memory.buffer, dataPtr, data.length).set(data);
      const packed = exports.ramona_disk_inspect(namePtr, name.length, dataPtr, data.length);
      exports.ramona_free(namePtr, name.length);
      exports.ramona_free(dataPtr, data.length);
      const json = takeText(exports, packed);
      const images: Uint8Array<ArrayBuffer>[] = [];
      for (let index = 0; ; index += 1) {
        const { ptr, len } = unpack(exports.ramona_disk_inspect_image(index));
        if (len === 0) break;
        images.push(new Uint8Array(exports.memory.buffer, ptr, len).slice());
      }
      const drawn = unpack(exports.ramona_disk_inspect_picture());
      const picture = drawn.len === 0 ? null : new Uint8Array(exports.memory.buffer, drawn.ptr, drawn.len).slice();
      exports.ramona_disk_inspect_release();
      return { json, images, picture };
    });
  }

  /**
   * Makes an empty, formatted disk with a name (requirement DISK-6).
   * `localSeconds` is the time it is given as its date: seconds since the
   * start of 1970, counted in the user's local time. The answer is a JSON
   * document for `parseFormatAnswer`; the image is `null` if the name cannot
   * be the name of a disk.
   */
  formatDisk(volume: string, localSeconds: number): Promise<{ json: string; image: Uint8Array<ArrayBuffer> | null }> {
    return this.#run((exports) => {
      const name = new TextEncoder().encode(volume);
      const ptr = name.length === 0 ? 0 : exports.ramona_alloc(name.length);
      if (ptr === 0 && name.length > 0) throw new CoreError('out-of-memory', 'The core has no memory left for this disk.');
      if (ptr !== 0) new Uint8Array(exports.memory.buffer, ptr, name.length).set(name);
      const packed = exports.ramona_disk_format(ptr, name.length, BigInt(Math.trunc(localSeconds)));
      if (ptr !== 0) exports.ramona_free(ptr, name.length);
      const json = takeText(exports, packed);
      const data = unpack(exports.ramona_disk_format_data());
      const image = data.len === 0 ? null : new Uint8Array(exports.memory.buffer, data.ptr, data.len).slice();
      exports.ramona_disk_format_release();
      return { json, image };
    });
  }

  /**
   * Says what a saved state is of and which ROM and disk images it needs,
   * without loading it and without a machine. The answer is a JSON document
   * for `parseStateInfo`.
   */
  inspectState(state: Uint8Array): Promise<string> {
    return this.#run((exports) => {
      const ptr = exports.ramona_alloc(state.length);
      if (ptr === 0) {
        throw new CoreError('out-of-memory', 'The core has no memory left for this state.');
      }
      new Uint8Array(exports.memory.buffer, ptr, state.length).set(state);
      const packed = exports.ramona_state_inspect(ptr, state.length);
      exports.ramona_free(ptr, state.length);
      return takeText(exports, packed);
    });
  }

  /**
   * Makes the core stop on purpose, by breaking the contract of
   * `ramona_identify_rom` (no address, but a length). For tests of the
   * recovery: nothing in the app calls this.
   */
  provokeStop(): Promise<void> {
    return this.#run((exports) => {
      exports.ramona_identify_rom(0, 1);
    });
  }
}

/** Copies a packed text out of the core's memory and gives the buffer back. */
export function takeText(exports: CoreExports, packed: bigint): string {
  const { ptr, len } = unpack(packed);
  const text = decodeText(exports, ptr, len);
  exports.ramona_free(ptr, len);
  return text;
}

/** Decodes a UTF-8 text in the core's memory, which stays where it is. */
export function decodeText(exports: CoreExports, ptr: number, len: number): string {
  if (len === 0) return '';
  const bytes = new Uint8Array(exports.memory.buffer, ptr, len);
  // `slice` copies: decoding straight from WebAssembly memory is not allowed
  // everywhere when that memory can grow.
  return new TextDecoder('utf-8', { fatal: true }).decode(bytes.slice());
}

/** The panic message of a stopped instance, or an empty text. */
export function readPanic(exports: CoreExports): string {
  try {
    const { ptr, len } = unpack(exports.ramona_last_panic());
    return decodeText(exports, ptr, len).replace(/\s+/g, ' ').trim();
  } catch {
    return '';
  }
}

export function describeError(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
