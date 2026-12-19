// Small formatting helpers without any dependency on a browser or on Node.

const UNITS = ['bytes', 'KB', 'MB', 'GB', 'TB'] as const;

/**
 * A size for people: "512 KB", "1.5 MB". Uses the binary units that Amiga
 * sizes are quoted in (1 KB = 1,024 bytes).
 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '?';
  if (bytes < 1024) return bytes === 1 ? '1 byte' : `${bytes} bytes`;
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const rounded = value >= 100 || Number.isInteger(value) ? Math.round(value).toString() : value.toFixed(1);
  return `${rounded.replace(/\.0$/, '')} ${UNITS[unit] as string}`;
}

/** An exact byte count with thousands separators: "262,144". */
export function formatCount(value: number): string {
  return Math.trunc(value)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

/**
 * How long ago something happened, in plain words: "just now", "5 minutes",
 * "3 days 4 hours".
 */
export function formatAge(milliseconds: number): string {
  if (!Number.isFinite(milliseconds)) return '?';
  const seconds = Math.max(0, Math.floor(milliseconds / 1000));
  if (seconds < 60) return 'less than a minute';
  const plural = (count: number, unit: string): string => `${count} ${unit}${count === 1 ? '' : 's'}`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return plural(minutes, 'minute');
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    const rest = minutes % 60;
    return rest === 0 ? plural(hours, 'hour') : `${plural(hours, 'hour')} ${plural(rest, 'minute')}`;
  }
  const days = Math.floor(hours / 24);
  const rest = hours % 24;
  return rest === 0 ? plural(days, 'day') : `${plural(days, 'day')} ${plural(rest, 'hour')}`;
}

/**
 * The name of the file a disk is saved as: the name of its image without
 * any folder, ending in `.adf` whatever it was packed in.
 */
export function adfFileName(imageName: string): string {
  const base = imageName.split(/[\\/]/).pop() ?? '';
  // `.adf.gz` loses both endings.
  const stem = base.replace(/(\.(adf|adz|gz|zip))+$/i, '').trim();
  return `${stem === '' ? 'disk' : stem}.adf`;
}
