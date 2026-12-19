// "Copy diagnostics" (PRD section 7.6): a text with the version, the
// browser, the settings and the recent log, for pasting into an issue.
// Nothing is sent anywhere; the user copies it. It contains no ROM or game
// data, no titles and no file names: of the library it holds counts only.

import { formatBytes } from '../shared/format.ts';
import { APP_VERSION, buildId } from './build-info.ts';
import { describeMachine } from './emulator.ts';
import { formatLogEntry, recentLog } from './log.ts';
import { describeOfflineState, offlineState, serviceWorkerSummary } from './offline.ts';
import { describeLibrary } from './library.ts';
import { playSettings, settingsAreKept, storedSettingsStatus } from './play-settings.ts';
import { describeSaves } from './saves.ts';
import { describeSound } from './sound.ts';
import { allSettings, coreState, storedRoms } from './state.ts';
import { storageState } from './storage-status.ts';

function describeCore(): string {
  const core = coreState.get();
  switch (core.status) {
    case 'loading':
      return 'loading';
    case 'ready':
      return `${core.version}, ${core.table.length} ROMs in its table, stopped ${core.core.stops} times`;
    case 'failed':
      return `not loaded: ${core.reason}`;
  }
}

function isStandalone(): boolean {
  const legacy = (navigator as Navigator & { standalone?: boolean }).standalone === true;
  return legacy || window.matchMedia('(display-mode: standalone)').matches;
}

export async function diagnosticsText(): Promise<string> {
  const storage = storageState.get();
  const roms = storedRoms.get();
  const settings = await allSettings();
  const usage =
    storage.usage !== null && storage.quota !== null
      ? `${formatBytes(storage.usage)} of ${formatBytes(storage.quota)}`
      : 'not reported';

  const lines = [
    'Ramona diagnostics',
    `Time: ${new Date().toISOString()}`,
    `Version: ${APP_VERSION} (build ${buildId()})`,
    `Core: ${describeCore()}`,
    `Machine: ${describeMachine()}`,
    `Sound: ${describeSound()}`,
    `Play settings: ${JSON.stringify(playSettings.get())}`,
    `Address: ${window.location.origin}${window.location.pathname}`,
    `View: ${window.location.hash || '(start)'}`,
    `Browser: ${navigator.userAgent}`,
    `Language: ${navigator.language}`,
    `Window: ${window.innerWidth} x ${window.innerHeight}, pixel ratio ${window.devicePixelRatio}`,
    `Installed as an app: ${isStandalone() ? 'yes' : 'no'}`,
    `Online: ${navigator.onLine ? 'yes' : 'no'}`,
    `Offline copy: ${describeOfflineState(offlineState.get())}`,
    `Service worker: ${serviceWorkerSummary()}`,
    `Storage protection: ${storage.protection}`,
    `Storage use: ${usage}`,
    `ROMs stored: ${roms.length}${roms.length > 0 ? ` (${roms.map((rom) => rom.rom.id).join(', ')})` : ''}`,
    `Settings: ${JSON.stringify(settings)}`,
    `Play settings kept: ${settingsAreKept() ? 'yes' : 'no'} (found at the start: ${storedSettingsStatus})`,
    `Library: ${describeLibrary()}`,
    `Save states: ${describeSaves()}`,
    '',
    'Log, oldest first:',
    ...recentLog().map(formatLogEntry),
  ];
  return lines.join('\n');
}
