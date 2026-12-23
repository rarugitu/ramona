// What the build tells the app about itself.

/** Replaced by the build with the version of Ramona, from the Cargo workspace. */
declare const __APP_VERSION__: string;
/** Replaced by the build with the file name of the core, which contains a checksum of its content. */
declare const __CORE_FILE__: string;

/** Replaced by the build with the file name of the worker that runs the emulated machine. */
declare const __WORKER_FILE__: string;
/** Replaced by the build with the file name of the worker that reads imported files. */
declare const __INSPECT_WORKER_FILE__: string;
/** Replaced by the build with the file name of the audio worklet. */
declare const __WORKLET_FILE__: string;

export const APP_VERSION: string = __APP_VERSION__;
export const CORE_FILE: string = __CORE_FILE__;
export const WORKER_FILE: string = __WORKER_FILE__;
export const INSPECT_WORKER_FILE: string = __INSPECT_WORKER_FILE__;
export const WORKLET_FILE: string = __WORKLET_FILE__;

export const REPOSITORY_URL = 'https://github.com/rarugitu/ramona';

/**
 * The identifier of this exact build. The build writes it into the page
 * (`<meta name="ramona-build">`) and into the service worker, which is how the
 * page can tell whether the stored copy is the version it is running.
 */
export function buildId(): string {
  return document.querySelector('meta[name="ramona-build"]')?.getAttribute('content') ?? 'unknown';
}
