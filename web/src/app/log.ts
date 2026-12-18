// The app's log. Nothing is ever sent anywhere (PRD section 7.3): entries
// stay in memory and are shown only in "Copy diagnostics".
//
// Entries must not contain ROM or game data, and no file names either: a file
// name can say more about a person than a bug report needs.

export type LogLevel = 'info' | 'warning' | 'error';

export interface LogEntry {
  time: Date;
  level: LogLevel;
  message: string;
}

const LIMIT = 200;
const entries: LogEntry[] = [];

export function log(level: LogLevel, message: string): void {
  entries.push({ time: new Date(), level, message });
  if (entries.length > LIMIT) entries.splice(0, entries.length - LIMIT);
}

export function recentLog(): readonly LogEntry[] {
  return entries;
}

export function formatLogEntry(entry: LogEntry): string {
  return `${entry.time.toISOString()} ${entry.level.padEnd(7)} ${entry.message}`;
}
