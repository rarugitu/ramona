// The Library view: the user's games (PRD section 6.2). Adding games, the
// report of the last import, and the grid of games with search and sorting.
// A game opens in place to show its details: title, machine, how it starts,
// its disks, and the ways to merge, split and remove it.
//
// The grid is redrawn when the library changes, but a game whose facts did
// not change keeps its elements, and the focus is put back on the control
// it was on. So a key press or a click never throws the user to the top.
//
// The picture of a game is from the user's own play: the one that was taken
// with its latest save state, the resume point included, or the one the user
// chose (requirement LIB-12). Until there is one the game shows a neutral
// placeholder, drawn by the style sheet.

import { dateLocale } from '../language.ts';
import { noteExport } from '../data-watch.ts';
import { button, h, setChildren, uniqueId } from '../dom.ts';
import { driveSlots } from '../emulator.ts';
import { collectPickedFiles } from '../file-drop.ts';
import { importFromLibrary } from '../intake.ts';
import { isChosenState, useAutomaticPicture, useCover, useStatePicture } from '../game-picture.ts';
import {
  addBlankDisk,
  addFormattedDisk,
  changeSets,
  chosenPicture,
  diskAsFile,
  games,
  libraryImport,
  libraryProblem,
  libraryReady,
  libraryReport,
  mergeGameInto,
  moveGameDisk,
  playGame,
  removeGame,
  renameGame,
  restoreOriginal,
  setDiskProtected,
  setFavourite,
  setGameMachine,
  setGameNote,
  setGameSettings,
  splitGameDisk,
  storedDisks,
} from '../library.ts';
import {
  compareNames,
  MAX_NOTE,
  searchGames,
  sortGames,
  SORTS,
  type GameDisk,
  type LibraryImportReport,
  type Sort,
  type StoredGame,
  onlyFormatted,
} from '../library-model.ts';
import type { ChangeSummary } from '../library-store.ts';
import { MAX_IMPORT_FILES } from '../rom-import.ts';
import { continueGame, exportSaves, stateLabel, statePicture, stateRecords, statesOf } from '../saves.ts';
import { coreState, startCore, storeProblem } from '../state.ts';
import type { SessionSettings } from '../session-settings.ts';
import { drawPicture, PICTURE_HEIGHT, PICTURE_WIDTH } from '../state-picture.ts';
import { texts } from '../texts.ts';
import type { MachineStatus } from '../machines.ts';
import { exportReminder } from './data-notices.ts';
import { fastLoadingField, joystickFields, machineFields } from './play-fields.ts';
import { checkbox, currentStatuses, download, machineSummaryList, section, viewFrame, viewLink, watchMachines, type View } from './common.ts';

const t = texts.library;

// ---------------------------------------------------------------------------
// Adding games

/** A hidden file input with a visible button that opens it. */
function picker(label: string, hint: string, folder: boolean): { control: HTMLButtonElement; input: HTMLInputElement } {
  const input = h('input', {
    type: 'file',
    multiple: true,
    class: 'visually-hidden',
    'aria-label': label,
    'aria-hidden': 'true',
    tabindex: '-1',
  });
  if (folder) input.setAttribute('webkitdirectory', '');
  else input.accept = '.adf,.adz,.zip,.gz,.rp9';
  input.dataset['picker'] = folder ? 'game-folder' : 'game-files';
  input.addEventListener('change', () => {
    const picked = collectPickedFiles(input.files ?? []);
    // Emptied so that picking the same files again is noticed as a change.
    input.value = '';
    if (picked.files.length > 0) void importFromLibrary(picked);
  });
  return { control: button(label, hint, () => input.click()), input };
}

function addPanel(): HTMLElement {
  const files = picker(t.chooseFiles, t.chooseFilesTip, false);
  const folder = picker(t.chooseFolder, t.chooseFolderTip, true);
  // Choosing a whole folder is not possible everywhere, notably not on the
  // iPad; choosing several files always is.
  const folderSupported = 'webkitdirectory' in HTMLInputElement.prototype;
  const problem = h('div', { class: 'problem', role: 'alert' });
  const progress = h('p', { role: 'status', class: 'progress' });

  const refresh = (): void => {
    const core = coreState.get();
    const busy = libraryImport.get();
    const ready = core.status === 'ready' && busy.status === 'idle' && storeProblem.get() === null;
    files.control.disabled = !ready;
    folder.control.disabled = !ready;

    const storage = storeProblem.get();
    const failed = libraryProblem.get();
    setChildren(
      problem,
      core.status === 'failed'
        ? h('p', {}, t.coreMissing(core.reason), ' ', button(t.coreRetry, t.coreRetryTip, () => void startCore(), { class: 'secondary' }))
        : null,
      storage !== null ? h('p', {}, t.storageFailed(storage)) : null,
      failed !== null ? h('p', {}, t.actionFailed(failed)) : null,
    );
    problem.hidden = problem.childElementCount === 0;

    if (core.status === 'loading') progress.textContent = t.coreLoading;
    else if (busy.status === 'collecting') progress.textContent = t.collecting;
    else if (busy.status === 'examining') progress.textContent = t.examining(busy.done, busy.total);
    else progress.textContent = '';
  };
  coreState.watch(refresh);
  libraryImport.watch(refresh);
  storeProblem.watch(refresh);
  libraryProblem.watch(refresh);

  return section(
    t.addHeading,
    h('p', {}, t.addHint),
    h(
      'p',
      { class: 'buttons' },
      files.control,
      files.input,
      folderSupported ? folder.control : null,
      folderSupported ? folder.input : null,
    ),
    progress,
    problem,
  );
}

// ---------------------------------------------------------------------------
// The report of an import (requirement LIB-3)

function reportTable(className: string, caption: string, columns: string[], rows: string[][]): HTMLElement | null {
  if (rows.length === 0) return null;
  return h(
    'table',
    { class: `report ${className}` },
    h('caption', {}, `${caption} (${rows.length})`),
    h('thead', {}, h('tr', {}, ...columns.map((column) => h('th', { scope: 'col' }, column)))),
    h(
      'tbody',
      {},
      ...rows.map((row) =>
        h(
          'tr',
          {},
          ...row.map((cell, index) =>
            index === 0 ? h('th', { scope: 'row', class: 'file-name' }, cell) : h('td', { class: 'detail' }, cell),
          ),
        ),
      ),
    ),
  );
}

function reportBody(report: LibraryImportReport): (HTMLElement | null)[] {
  const added: string[][] = [];
  const already: string[][] = [];
  const leftOut: string[][] = [];
  for (const line of report.lines) {
    if (line.kind === 'added') added.push([line.title, line.lacking === undefined ? t.lineAdded : t.lineAddedLacking(line.lacking), line.disks.join(', ')]);
    else if (line.kind === 'extended') added.push([line.title, t.lineExtended, line.disks.join(', ')]);
    else if (line.kind === 'already') already.push([line.title, line.disks.join(', ')]);
    else leftOut.push([line.name, line.sentence]);
  }
  return [
    h(
      'p',
      { class: 'report-summary' },
      report.examined === 0
        ? t.reportEmpty
        : t.reportSummary(report.examined, report.gamesAdded, report.disksAdded, report.alreadyThere, report.skipped),
    ),
    report.truncated ? h('p', { class: 'problem' }, t.reportTruncated(MAX_IMPORT_FILES)) : null,
    reportTable('added', t.reportAddedHeading, [t.columnGame, t.columnWhat, t.columnDisks], added),
    reportTable('already', t.reportAlreadyHeading, [t.columnGame, t.columnDisks], already),
    reportTable('skipped', t.reportLeftOutHeading, [t.columnFile, t.columnReason], leftOut),
  ];
}

function reportPanel(): HTMLElement {
  const body = h('div', { role: 'status' });
  const close = button(t.reportClose, t.reportCloseTip, () => libraryReport.set(null), { class: 'secondary' });
  const panel = section(t.reportHeading, body, h('p', { class: 'buttons' }, close));
  panel.id = 'library-report';
  libraryReport.watch((report) => {
    panel.hidden = report === null;
    setChildren(body, ...(report === null ? [] : reportBody(report)));
  });
  return panel;
}

// ---------------------------------------------------------------------------
// One game

/** What the grid needs to know besides the games themselves. */
interface SavedSummary {
  count: number;
  resume: string | null;
  /** The latest state that has a picture. */
  picture: { id: string; createdAt: string } | null;
}

interface Surroundings {
  changes: ReadonlyMap<string, ChangeSummary>;
  /** By the identity of a disk: the drive it is in. */
  drives: ReadonlyMap<string, number>;
  /** By the checksum of an image: the volume name on it, if it has one. */
  volumes: ReadonlyMap<string, string>;
  /** By the identity of a game: how many save states it has, and when its resume point was written, if it has one. */
  states: ReadonlyMap<string, SavedSummary>;
  /** The titles of the other games, for merging. */
  others: { id: string; title: string }[];
  machines: { id: string; name: string; available: boolean }[];
  /** The machine of the game, for its details. */
  status: MachineStatus | null;
}

/** Which game is open, and what it is showing besides its details. */
const view = {
  open: null as string | null,
  /** A question that waits for an answer: `remove`, or `restore:<disk id>`. */
  asking: null as string | null,
  /** What the last action said, for the game that is open. */
  note: '',
  sort: 'name' as Sort,
  query: '',
  /** Only the favourites are shown. */
  favourites: false,
};

/** Notes that were typed and are not stored yet, by game: a redraw of the card keeps them. */
const noteDrafts = new Map<string, string>();
/** The same for the name of a disk to be formatted, and what was wrong with the last one. */
const volumeDrafts = new Map<string, string>();
const volumeProblems = new Map<string, string>();

let redraw: () => void = () => undefined;
/**
 * The key of the control that an action wants the focus on once the
 * library has changed, and when it asked. Set through `focusNext`.
 */
let focusWish: { key: string; at: number } | null = null;
const focusTarget = {
  set next(key: string) {
    focusWish = { key, at: Date.now() };
  },
};

/** Marks a control so that the focus finds it again after a redraw. */
function keyed<T extends HTMLElement>(element: T, key: string): T {
  element.dataset['key'] = key;
  return element;
}

function say(note: string): void {
  view.note = note;
  redraw();
}

function date(iso: string): string {
  const time = new Date(iso);
  return Number.isNaN(time.getTime()) ? iso : time.toLocaleDateString(dateLocale, { year: 'numeric', month: 'short', day: 'numeric' });
}

function diskItem(game: StoredGame, disk: GameDisk, index: number, around: Surroundings): HTMLElement {
  const key = `${game.id}:${disk.id}`;
  const summary = around.changes.get(disk.id);
  const drive = around.drives.get(disk.id);
  const last = index === game.disks.length - 1;

  const protect = checkbox(t.writeProtected, (checked) => void setDiskProtected(disk.id, checked));
  protect.input.checked = disk.writeProtected;
  protect.input.setAttribute('aria-label', t.writeProtectedNamed(disk.name));
  keyed(protect.input, `${key}:protect`);

  const up = keyed(
    button(
      t.moveUp,
      t.moveUpTip,
      () => {
        focusTarget.next = `${key}:${index === 1 ? 'down' : 'up'}`;
        void moveGameDisk(game.id, disk.id, index - 1);
      },
      { class: 'secondary', 'aria-label': t.moveUpNamed(disk.name) },
    ),
    `${key}:up`,
  );
  up.disabled = index === 0;
  const down = keyed(
    button(
      t.moveDown,
      t.moveDownTip,
      () => {
        focusTarget.next = `${key}:${index === game.disks.length - 2 ? 'up' : 'down'}`;
        void moveGameDisk(game.id, disk.id, index + 1);
      },
      { class: 'secondary', 'aria-label': t.moveDownNamed(disk.name) },
    ),
    `${key}:down`,
  );
  down.disabled = last;

  const split =
    game.disks.length < 2
      ? null
      : keyed(
          button(
            t.split,
            t.splitTip,
            () => {
              focusTarget.next = `${game.id}:details`;
              void splitGameDisk(game.id, disk.id);
            },
            { class: 'secondary', 'aria-label': t.splitNamed(disk.name) },
          ),
          `${key}:split`,
        );

  const save = keyed(
    button(
      t.download,
      t.downloadTip,
      () => {
        void diskAsFile(disk.id).then((file) => {
          if (file === null) {
            say(texts.machine.downloadFailed);
            return;
          }
          download(file.name, file.data);
          say(file.missing > 0 ? texts.machine.downloadedPartly(file.name, file.missing) : texts.machine.downloaded(file.name));
        });
      },
      { class: 'secondary', 'aria-label': t.downloadNamed(disk.name) },
    ),
    `${key}:download`,
  );

  const question = `restore:${disk.id}`;
  // For a disk that was made here there is no original: it can be emptied.
  const own = disk.blank === true;
  const untouched = onlyFormatted(disk, summary);
  const restore =
    summary === undefined || untouched
      ? null
      : keyed(
          button(
            own ? t.emptyDisk : t.restore,
            own ? t.emptyDiskTip : t.restoreTip,
            () => {
              view.asking = question;
              focusTarget.next = `${key}:restore-no`;
              redraw();
            },
            { class: 'secondary', 'aria-label': own ? t.emptyDiskNamed(disk.name) : t.restoreNamed(disk.name) },
          ),
          `${key}:restore`,
        );
  const confirm =
    view.asking !== question || summary === undefined || untouched
      ? null
      : h(
          'div',
          { class: 'problem', role: 'alert' },
          h('p', {}, own ? t.emptyConfirm(disk.name, disk.formatted !== undefined) : t.restoreConfirm(disk.name)),
          h(
            'p',
            { class: 'buttons' },
            keyed(
              button(
                own ? t.emptyNo : t.restoreNo,
                own ? t.emptyNoTip : t.restoreNoTip,
                () => {
                  view.asking = null;
                  focusTarget.next = `${key}:restore`;
                  redraw();
                },
                { class: 'secondary' },
              ),
              `${key}:restore-no`,
            ),
            keyed(
              button(
                own ? t.emptyYes : t.restoreYes,
                own ? t.emptyYesTip : t.restoreYesTip,
                () => {
                  view.asking = null;
                  focusTarget.next = `${key}:download`;
                  void restoreOriginal(disk.id).then(() => say(own ? t.emptied(disk.name) : t.restored(disk.name)));
                },
                { class: 'danger' },
              ),
              `${key}:restore-yes`,
            ),
          ),
        );

  const facts = [
    ...(own
      ? [
          disk.formatted !== undefined ? t.formattedDisk(disk.formatted.name) : summary === undefined ? t.blankDisk : t.saveDisk,
          summary === undefined ? null : untouched ? t.formattedEmpty : t.saveDiskWritten(summary.tracks, summary.bitCellTracks),
        ]
      : [around.volumes.get(disk.sha256) ?? null, summary === undefined ? t.unchanged : t.changed(summary.tracks, summary.bitCellTracks)]),
    drive === undefined ? null : t.inDrive(drive),
  ].filter((fact) => fact !== null);

  const item = h(
    'li',
    { class: 'game-disk' },
    h('p', { class: 'game-disk-name' }, t.diskPlace(index + 1, disk.name)),
    h('p', { class: 'hint game-disk-facts' }, facts.join(' ')),
    h('p', { class: 'buttons' }, up, down, split, save, restore),
    protect.row,
    confirm,
  );
  item.dataset['disk'] = disk.name;
  item.dataset['changed'] = String(summary !== undefined);
  return item;
}

function details(game: StoredGame, around: Surroundings): HTMLElement {
  const key = game.id;

  // Title (requirement LIB-6).
  const titleId = uniqueId('game-title');
  const title = keyed(h('input', { type: 'text', id: titleId, maxlength: '120', autocomplete: 'off' }), `${key}:title`);
  title.value = game.title;
  const rename = async (): Promise<void> => {
    if (title.value.trim() === game.title) return;
    focusTarget.next = `${key}:title`;
    say((await renameGame(game.id, title.value)) ? t.renamed : t.renameEmpty);
  };
  title.addEventListener('keydown', (event) => {
    if (event.key === 'Enter') void rename();
  });
  const renameButton = keyed(button(t.rename, t.renameTip, () => void rename(), { class: 'secondary' }), `${key}:rename`);

  // What the user writes down about the game (requirement LIB-15).
  const noteId = uniqueId('game-note');
  const noteHintId = uniqueId('game-note-hint');
  const note = keyed(h('textarea', { id: noteId, rows: '3', maxlength: String(MAX_NOTE), 'aria-describedby': noteHintId }), `${key}:note`);
  note.value = noteDrafts.get(game.id) ?? game.note ?? '';
  note.addEventListener('input', () => noteDrafts.set(game.id, note.value));
  const storeNote = keyed(
    button(
      t.noteStore,
      t.noteStoreTip,
      () => {
        focusTarget.next = `${key}:note-store`;
        void setGameNote(game.id, note.value).then((done) => {
          if (done) noteDrafts.delete(game.id);
          say(done ? t.noteStored : t.noteFailed);
        });
      },
      { class: 'secondary' },
    ),
    `${key}:note-store`,
  );

  // Machine and how the game starts (requirement LIB-9).
  const machineId = uniqueId('game-machine');
  const machine = keyed(
    h(
      'select',
      { id: machineId },
      ...around.machines.map((entry) => {
        const option = h('option', { value: entry.id }, entry.available ? entry.name : t.machineNotAvailable(entry.name));
        option.disabled = !entry.available;
        return option;
      }),
    ),
    `${key}:machine`,
  );
  if (!around.machines.some((entry) => entry.id === game.machine)) machine.append(h('option', { value: game.machine }, game.machine));
  machine.value = game.machine;
  machine.addEventListener('change', () => void setGameMachine(game.id, machine.value));

  const source = {
    key,
    get: () => game.settings,
    change: (part: Partial<SessionSettings>) => void setGameSettings(game.id, part),
    status: () => around.status,
    locked: () => false,
  };
  const setup = machineFields(source);
  const spread = checkbox(t.spreadDisks, (checked) => void setGameSettings(game.id, { spreadDisks: checked }));
  spread.input.checked = game.settings.spreadDisks;
  spread.input.disabled = !game.settings.secondDrive || game.disks.length < 2;
  const spreadHintId = uniqueId('game-spread-hint');
  spread.input.setAttribute('aria-describedby', spreadHintId);
  keyed(spread.input, `${key}:spread`);
  const fast = fastLoadingField(source);
  const joystick = joystickFields(source);

  // Merging (requirement LIB-4).
  const mergeId = uniqueId('game-merge');
  const target = keyed(
    h(
      'select',
      { id: mergeId },
      h('option', { value: '' }, t.mergeChoose),
      ...around.others.map((other) => h('option', { value: other.id }, other.title)),
    ),
    `${key}:merge-target`,
  );
  const merge = keyed(
    button(
      t.merge,
      t.mergeTip,
      () => {
        if (target.value === '') return;
        const into = target.value;
        view.open = into;
        focusTarget.next = `${into}:details`;
        void mergeGameInto(into, game.id);
      },
      { class: 'secondary' },
    ),
    `${key}:merge`,
  );
  merge.disabled = true;
  target.addEventListener('change', () => {
    merge.disabled = target.value === '';
  });

  // Removing (requirement LIB-10).
  const withChanges = game.disks.filter((disk) => around.changes.has(disk.id) && !onlyFormatted(disk, around.changes.get(disk.id))).length;
  const withStates = around.states.get(game.id)?.count ?? 0;
  const anySaves = withChanges > 0 || withStates > 0;
  const savesToo = checkbox(t.removeSaves(withChanges, withStates), () => undefined);
  keyed(savesToo.input, `${key}:remove-saves`);
  const remove = keyed(
    button(
      t.remove,
      t.removeTip,
      () => {
        view.asking = 'remove';
        focusTarget.next = `${key}:remove-no`;
        redraw();
      },
      { class: 'danger', 'aria-label': t.removeNamed(game.title) },
    ),
    `${key}:remove`,
  );
  const removeConfirm =
    view.asking !== 'remove'
      ? null
      : h(
          'div',
          { class: 'problem', role: 'alert' },
          h('p', {}, t.removeConfirm(game.title)),
          anySaves ? savesToo.row : null,
          anySaves ? h('p', { class: 'hint' }, t.removeSavesHint) : null,
          h(
            'p',
            { class: 'buttons' },
            keyed(
              button(
                t.removeNo,
                t.removeNoTip,
                () => {
                  view.asking = null;
                  focusTarget.next = `${key}:remove`;
                  redraw();
                },
                { class: 'secondary' },
              ),
              `${key}:remove-no`,
            ),
            keyed(
              button(
                t.removeYes,
                t.removeYesTip,
                () => {
                  view.asking = null;
                  view.open = null;
                  focusTarget.next = 'search';
                  void removeGame(game.id, savesToo.input.checked).then((done) => {
                    if (done) announceRemoved(t.removed(game.title));
                  });
                },
                { class: 'danger' },
              ),
              `${key}:remove-yes`,
            ),
          ),
        );

  // A disk to save on (requirement DISK-6).
  const volumeId = uniqueId('format-name');
  const saveDiskHintId = uniqueId('save-disk-hint');
  const volume = keyed(h('input', { type: 'text', id: volumeId, autocomplete: 'off', 'aria-describedby': saveDiskHintId }), `${key}:format-name`);
  volume.value = volumeDrafts.get(game.id) ?? t.blankStem;
  volume.addEventListener('input', () => volumeDrafts.set(game.id, volume.value));
  const addFormatted = async (): Promise<void> => {
    const name = volume.value.trim();
    const problem = await addFormattedDisk(game.id, name);
    if (problem === null) {
      volumeDrafts.delete(game.id);
      volumeProblems.delete(game.id);
      focusTarget.next = `${key}:format`;
      say(t.formatAdded(name));
    } else {
      volumeProblems.set(game.id, problem);
      redraw();
    }
  };
  volume.addEventListener('keydown', (event) => {
    if (event.key === 'Enter') void addFormatted();
  });
  const nameProblem = volumeProblems.get(game.id);
  if (nameProblem !== undefined) volume.setAttribute('aria-invalid', 'true');
  const format = keyed(button(t.addFormatted, t.addFormattedTip, () => void addFormatted(), { class: 'secondary' }), `${key}:format`);
  const blank = keyed(button(t.addBlank, t.addBlankTip, () => void addBlankDisk(game.id), { class: 'secondary' }), `${key}:blank`);

  // The file of this game's saves (requirement DATA-4).
  const exportButton = keyed(
    button(
      t.exportSaves,
      t.exportSavesTip,
      () => {
        void exportSaves(game.id).then((file) => {
          if (file.ok) {
            download(file.name, file.data);
            noteExport(game.id);
            say(texts.storage.exported(file.name, file.states, file.disks, file.lost));
          } else say(file.reason === 'nothing' ? texts.storage.exportNothing : texts.storage.exportFailed(file.message));
        });
      },
      { class: 'secondary', 'aria-label': t.exportSavesNamed(game.title) },
    ),
    `${key}:export`,
  );
  exportButton.disabled = !anySaves && !game.disks.some((disk) => disk.blank === true);

  return h(
    'div',
    { class: 'game-details' },
    h('p', { class: 'field' }, h('label', { for: titleId }, t.titleLabel), title, renameButton),
    h('p', { class: 'hint game-note', role: 'status' }, view.note),
    h('p', { class: 'field game-own' }, h('label', { for: noteId }, t.noteLabel), note, storeNote),
    h('p', { class: 'hint', id: noteHintId }, t.noteHint),
    h(
      'fieldset',
      { class: 'plain' },
      h('legend', {}, t.settingsLegend),
      h('p', { class: 'field' }, h('label', { for: machineId }, t.machineLabel), machine),
      setup.element,
      spread.row,
      h('p', { class: 'hint', id: spreadHintId }, t.spreadHint),
      fast.element,
      joystick.element,
    ),
    h('h4', {}, t.disksHeading),
    h('ol', { class: 'game-disks' }, ...game.disks.map((disk, index) => diskItem(game, disk, index, around))),
    h('h5', {}, t.saveDiskHeading),
    h('p', { class: 'hint', id: saveDiskHintId }, t.saveDiskHint),
    h('p', { class: 'field' }, h('label', { for: volumeId }, t.formatName), volume, format),
    nameProblem === undefined ? null : h('p', { class: 'problem', role: 'alert' }, nameProblem),
    h('p', { class: 'buttons' }, blank),
    ...pictureFields(game, around),
    h('h4', {}, t.savesHeading),
    h('p', { class: 'game-saves' }, t.savesFacts(withStates, withChanges)),
    h('p', { class: 'buttons' }, exportButton),
    h('p', { class: 'hint' }, t.exportSavesHint),
    around.others.length === 0 ? null : h('p', { class: 'field' }, h('label', { for: mergeId }, t.mergeLabel), target, merge),
    h('p', { class: 'buttons' }, remove),
    removeConfirm,
  );
}

/** The pictures a game can have, each one a button (requirement LIB-12). */
function pictureFields(game: StoredGame, around: Surroundings): HTMLElement[] {
  const saved = around.states.get(game.id);
  const choices: HTMLElement[] = [];
  const choice = (key: string, label: string, hint: string, source: PictureSource, used: boolean, act: () => Promise<boolean>): void => {
    const control = keyed(
      button(
        '',
        used ? texts.saves.pictureUsed : hint,
        () => {
          if (used) return;
          focusTarget.next = `${game.id}:${key}`;
          void act().then((done) => say(done ? t.pictureChanged : texts.saves.pictureFailed));
        },
        { class: 'picture-choice', 'aria-label': label, 'aria-pressed': String(used) },
      ),
      `${game.id}:${key}`,
    );
    const canvas = h('canvas', { width: String(PICTURE_WIDTH), height: String(PICTURE_HEIGHT), 'aria-hidden': 'true' });
    void source.read().then((file) => (file === null ? false : drawPicture(canvas, file)));
    control.append(canvas, h('span', {}, label));
    choices.push(h('li', {}, control));
  };
  const chosen = chosenSource(game);
  if (saved?.picture != null) choice('picture-automatic', t.pictureAutomatic, t.pictureAutomaticTip, stateSource(saved.picture), chosen === null, () => useAutomaticPicture(game.id));
  const records = statesOf(game.id).filter((record) => record.picture);
  if (chosen !== null && !records.some((record) => isChosenState(game, record))) choice('picture-chosen', game.picture?.kind === 'cover' ? t.pictureCover : t.pictureChosen, t.pictureUseTip, chosen, true, () => Promise.resolve(true));
  for (const record of records) choice(`picture-${record.id}`, stateLabel(record), t.pictureUseTip, stateSource(record), isChosenState(game, record), () => useStatePicture(record.id));
  // A picture from a file of the user's (requirement LIB-16).
  const input = h('input', { type: 'file', class: 'visually-hidden', accept: 'image/png,image/jpeg,image/webp,image/gif', 'aria-label': t.coverFileNamed(game.title), 'aria-hidden': 'true', tabindex: '-1' });
  input.dataset['picker'] = 'cover';
  input.addEventListener('change', () => {
    const file = input.files?.[0];
    input.value = '';
    if (file === undefined) return;
    void useCover(game.id, file).then((done) => say(done ? t.pictureChanged : t.coverFailed));
  });
  const fromFile = keyed(button(t.coverFile, t.coverFileTip, () => input.click(), { class: 'secondary', 'aria-label': t.coverFileNamed(game.title) }), `${game.id}:cover`);
  return [
    h('h4', {}, t.pictureHeading),
    h('p', { class: 'hint' }, t.pictureHint),
    choices.length === 0 ? h('p', { class: 'hint' }, t.pictureNone) : h('ul', { class: 'picture-choices' }, ...choices),
    h('p', { class: 'buttons' }, fromFile, input),
    h('p', { class: 'hint' }, t.coverHint),
  ];
}

/** Where a picture of a card comes from, with a key that changes whenever the picture does. */
interface PictureSource {
  key: string;
  read: () => Promise<Uint8Array<ArrayBuffer> | null>;
}

function stateSource(state: { id: string; createdAt: string }): PictureSource {
  return { key: `${state.id}@${state.createdAt}`, read: () => statePicture(state.id) };
}

function chosenSource(game: StoredGame): PictureSource | null {
  return game.picture === undefined ? null : { key: `${game.id}@chosen@${game.picture.setAt}`, read: () => chosenPicture(game.id) };
}

/** The pictures as drawn: a redraw of the card does not read them again. */
const pictures = new Map<string, HTMLElement>();

/** A picture, or the neutral placeholder. It says nothing that the text beside it does not. */
function gamePicture(source: PictureSource | null): HTMLElement {
  const placeholder = h('div', { class: 'game-picture', 'aria-hidden': 'true' }, h('span', {}));
  if (source === null) return placeholder;
  const key = source.key;
  const known = pictures.get(key);
  if (known !== undefined) return known;
  const canvas = h('canvas', { width: String(PICTURE_WIDTH), height: String(PICTURE_HEIGHT) });
  const element = h('div', { class: 'game-picture', 'aria-hidden': 'true' }, canvas);
  element.dataset['drawn'] = 'false';
  void source.read().then(async (file) => {
    if (file !== null && (await drawPicture(canvas, file))) element.dataset['drawn'] = 'true';
    // Not there after all: the placeholder.
    else element.replaceChildren(h('span', {}));
  });
  pictures.set(key, element);
  return element;
}

/** What stands for a game: what the user chose, or else the latest state that has a picture (requirement LIB-12). */
function pictureOf(game: StoredGame, saved: SavedSummary | undefined): PictureSource | null {
  return chosenSource(game) ?? (saved?.picture == null ? null : stateSource(saved.picture));
}

let announceRemoved: (text: string) => void = () => undefined;

function card(game: StoredGame, around: Surroundings): HTMLElement {
  const open = view.open === game.id;
  const machine = around.machines.find((entry) => entry.id === game.machine);
  const inDrive = game.disks.map((disk) => around.drives.get(disk.id)).find((drive) => drive !== undefined);

  const saved = around.states.get(game.id);
  const resume = saved?.resume ?? null;
  const fromStart = (): void => {
    void playGame(game.id).then((outcome) => {
      if (outcome === 'failed') say(t.playFailed);
    });
  };
  // Requirement SAVE-3: a game that was left offers both ways back in.
  const play =
    resume === null
      ? keyed(button(t.play, t.playTip, fromStart, { 'aria-label': t.playNamed(game.title) }), `${game.id}:play`)
      : keyed(button(t.continue, t.continueTip, () => void continueGame(game.id), { 'aria-label': t.continueNamed(game.title) }), `${game.id}:play`);
  const start =
    resume === null ? null : keyed(button(t.fromStart, t.fromStartTip, fromStart, { class: 'secondary', 'aria-label': t.fromStartNamed(game.title) }), `${game.id}:start`);
  const toggle = keyed(
    button(
      t.details,
      t.detailsTip,
      () => {
        view.open = open ? null : game.id;
        view.asking = null;
        view.note = '';
        redraw();
      },
      { class: 'secondary', 'aria-label': t.detailsNamed(game.title), 'aria-expanded': String(open) },
    ),
    `${game.id}:details`,
  );

  const favourite = game.favourite === true;
  const star = keyed(
    button(
      favourite ? `★ ${t.favourite}` : `☆ ${t.favourite}`,
      t.favouriteTip,
      () => {
        focusTarget.next = `${game.id}:favourite`;
        void setFavourite(game.id, !favourite);
      },
      { class: 'secondary', 'aria-label': t.favouriteNamed(game.title), 'aria-pressed': String(favourite) },
    ),
    `${game.id}:favourite`,
  );

  const element = h(
    'li',
    { class: 'game' },
    gamePicture(pictureOf(game, saved)),
    h('h3', { class: 'game-title' }, game.title),
    h(
      'p',
      { class: 'hint game-facts' },
      [
        t.disks(game.disks.length),
        machine?.name ?? game.machine,
        game.lastPlayedAt === null ? t.neverPlayed : t.lastPlayed(date(game.lastPlayedAt)),
        inDrive === undefined ? null : t.inDrive(inDrive),
        saved === undefined ? null : t.states(saved.count),
        resume === null ? null : t.resumeFrom(date(resume)),
      ]
        .filter((fact) => fact !== null)
        .join(' · '),
    ),
    game.note === undefined || open ? null : h('p', { class: 'game-own-note' }, game.note),
    h('p', { class: 'buttons' }, play, start, toggle, star),
    open ? details(game, around) : null,
  );
  element.dataset['game'] = game.title;
  element.dataset['open'] = String(open);
  element.dataset['states'] = String(saved?.count ?? 0);
  element.dataset['picture'] = game.picture?.kind ?? (saved?.picture == null ? 'none' : 'automatic');
  return element;
}

// ---------------------------------------------------------------------------
// The grid

function gamesPanel(): HTMLElement {
  const searchId = uniqueId('library-search');
  const search = keyed(h('input', { type: 'search', id: searchId, autocomplete: 'off' }), 'search');
  const sortId = uniqueId('library-sort');
  const sort = h('select', { id: sortId }, ...SORTS.map((value) => h('option', { value }, t.sortOption[value])));
  // Requirement LIB-15. The switch is there once there is a favourite.
  const onlyFavourites = checkbox(t.favouritesOnly, (checked) => {
    view.favourites = checked;
    redraw();
  });
  const count = h('p', { class: 'hint library-count', role: 'status' });
  const removedNote = h('p', { class: 'hint', role: 'status' });
  const list = h('ul', { class: 'games' });
  const toolbar = h(
    'div',
    { class: 'library-tools' },
    h('p', { class: 'field' }, h('label', { for: searchId }, t.search), search),
    h('p', { class: 'field' }, h('label', { for: sortId }, t.sort), sort),
    onlyFavourites.row,
  );
  const empty = h(
    'div',
    { class: 'library-empty' },
    h('h3', {}, t.emptyHeading),
    ...t.empty.map((paragraph) => h('p', {}, paragraph)),
    h('p', {}, t.emptyGone, ' ', viewLink('help', t.emptyGoneLink, 'start-troubleshooting', 'plain')),
    h('p', { class: 'buttons' }, viewLink('roms', t.goToRoms), viewLink('machine', t.goToMachine)),
  );
  const loading = h('p', { class: 'hint' }, t.loading);
  announceRemoved = (text) => {
    removedNote.textContent = text;
  };

  /** The elements of each game as last drawn, with what they were drawn from. */
  const drawn = new Map<string, { signature: string; element: HTMLElement }>();

  redraw = (): void => {
    const all = games.get();
    const ready = libraryReady.get();
    loading.hidden = ready;
    empty.hidden = !ready || all.length > 0;
    toolbar.hidden = all.length === 0;
    list.hidden = all.length === 0;
    if (view.open !== null && !all.some((game) => game.id === view.open)) view.open = null;

    const anyFavourite = all.some((game) => game.favourite === true);
    if (!anyFavourite) view.favourites = false;
    onlyFavourites.row.hidden = !anyFavourite;
    onlyFavourites.input.checked = view.favourites;
    const shown = sortGames(searchGames(all, view.query), view.sort).filter((game) => !view.favourites || game.favourite === true);
    count.textContent = all.length === 0 ? '' : shown.length === 0 ? t.noneFound : t.shown(shown.length, all.length);

    const changes = new Map(changeSets.get().map((entry) => [entry.diskId, entry]));
    const drives = new Map(driveSlots.get().flatMap((slot, drive) => (slot.disk === null ? [] : [[slot.disk.diskId, drive] as const])));
    const machines = currentStatuses().map((status) => ({ id: status.machine.id, name: status.machine.name, available: status.machine.available }));
    const titles = [...all].sort((a, b) => compareNames(a.title, b.title)).map((game) => ({ id: game.id, title: game.title }));

    const volumes = new Map(storedDisks.get().flatMap((disk) => (disk.volume === null ? [] : [[disk.sha256, t.volume(disk.volume)] as const])));

    const states = new Map<string, SavedSummary>();
    for (const record of stateRecords.get()) {
      const entry = states.get(record.owner) ?? { count: 0, resume: null, picture: null };
      entry.count += 1;
      if (record.kind === 'resume') entry.resume = record.createdAt;
      if (record.picture && record.createdAt > (entry.picture?.createdAt ?? '')) entry.picture = { id: record.id, createdAt: record.createdAt };
      states.set(record.owner, entry);
    }

    const active = document.activeElement;
    const before = active instanceof HTMLElement && panel.contains(active) ? active : null;
    const beforeKey = before?.dataset['key'] ?? null;
    const typed = (before instanceof HTMLInputElement && before.type === 'text') || before instanceof HTMLTextAreaElement ? { value: before.value, at: before.selectionStart } : null;

    const elements = shown.map((game) => {
      const open = view.open === game.id;
      const around: Surroundings = {
        changes,
        drives,
        volumes,
        machines,
        states,
        others: open ? titles.filter((other) => other.id !== game.id) : [],
        status: open ? (currentStatuses().find((status) => status.machine.id === game.machine) ?? null) : null,
      };
      const signature = JSON.stringify([
        game,
        open,
        machines,
        game.disks.map((disk) => [changes.get(disk.id) ?? null, drives.get(disk.id) ?? null, volumes.get(disk.sha256) ?? null]),
        states.get(game.id) ?? null,
        open ? [view.asking, view.note, volumeProblems.get(game.id) ?? null, around.others, around.status, statesOf(game.id).map((record) => [record.id, record.createdAt, stateLabel(record)])] : null,
      ]);
      const before = drawn.get(game.id);
      if (before !== undefined && before.signature === signature) return before.element;
      const element = card(game, around);
      drawn.set(game.id, { signature, element });
      return element;
    });
    const wanted = new Set(all.map((game) => pictureOf(game, states.get(game.id))?.key));
    for (const key of [...pictures.keys()]) {
      if (!wanted.has(key)) pictures.delete(key);
    }
    for (const id of [...drawn.keys()]) {
      if (!shown.some((game) => game.id === id)) drawn.delete(id);
    }
    // Only when something moved: putting an element where it is already
    // would take the focus from it in some browsers.
    if (elements.length !== list.children.length || elements.some((element, index) => list.children[index] !== element)) {
      list.replaceChildren(...elements);
    }

    // The focus goes to where the action sent it, or back to where it was.
    const find = (key: string | null): HTMLElement | null =>
      key === null
        ? null
        : ([...panel.querySelectorAll<HTMLElement>('[data-key]')].find(
            (element) => element.dataset['key'] === key && !(element as HTMLButtonElement).disabled && element.offsetParent !== null,
          ) ?? null);
    const lost = before !== null && (!before.isConnected || document.activeElement !== before);
    // A wish is honoured while the focus is still in this panel, or nowhere, and not long after it was made.
    const wish = focusWish !== null && Date.now() - focusWish.at < 5000 && (before !== null || document.activeElement === document.body) ? focusWish.key : null;
    const wished = find(wish);
    if (wished !== null) {
      focusWish = null;
      wished.focus();
    } else if (lost) {
      const again = before.isConnected ? before : find(beforeKey);
      const fallback = find(`${(beforeKey ?? '').split(':')[0]}:details`) ?? find('search') ?? document.getElementById('view-library-title');
      (again ?? fallback)?.focus();
      if (typed !== null && (again instanceof HTMLInputElement || again instanceof HTMLTextAreaElement) && again !== before) {
        again.value = typed.value;
        again.setSelectionRange(typed.at, typed.at);
      }
    }
  };

  search.addEventListener('input', () => {
    view.query = search.value;
    redraw();
  });
  sort.addEventListener('change', () => {
    view.sort = sort.value as Sort;
    redraw();
  });

  const panel = section(t.gamesHeading, loading, empty, toolbar, count, removedNote, list);
  panel.id = 'library-games';
  games.watch(() => redraw());
  libraryReady.watch(() => redraw());
  changeSets.watch(() => redraw());
  stateRecords.watch(() => redraw());
  driveSlots.watch(() => redraw());
  storedDisks.watch(() => redraw());
  watchMachines(() => redraw());
  return panel;
}

export function libraryView(): View {
  return viewFrame('library', t.heading, exportReminder(), addPanel(), reportPanel(), gamesPanel(), section(t.machinesHeading, machineSummaryList(false)));
}
