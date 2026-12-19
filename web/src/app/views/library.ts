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
// with its latest save state, the resume point included (requirement
// LIB-12). Until there is one the game shows a neutral placeholder, drawn
// by the style sheet.

import { button, h, setChildren, uniqueId } from '../dom.ts';
import { driveSlots } from '../emulator.ts';
import { collectPickedFiles } from '../file-drop.ts';
import {
  addBlankDisk,
  changeSets,
  diskAsFile,
  games,
  importGames,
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
  setGameMachine,
  setGameSettings,
  splitGameDisk,
  storedDisks,
} from '../library.ts';
import {
  compareNames,
  searchGames,
  sortGames,
  SORTS,
  type GameDisk,
  type LibraryImportReport,
  type Sort,
  type StoredGame,
} from '../library-model.ts';
import type { ChangeSummary } from '../library-store.ts';
import { MAX_IMPORT_FILES } from '../rom-import.ts';
import { continueGame, exportSaves, statePicture, stateRecords } from '../saves.ts';
import { coreState, startCore, storeProblem } from '../state.ts';
import type { SessionSettings } from '../session-settings.ts';
import { drawPicture, PICTURE_HEIGHT, PICTURE_WIDTH } from '../state-picture.ts';
import { texts } from '../texts.ts';
import type { MachineStatus } from '../machines.ts';
import { joystickFields, machineFields } from './play-fields.ts';
import { checkbox, currentStatuses, download, machineSummaryList, section, viewFrame, viewLink, watchMachines, type View } from './common.ts';

const t = texts.library;

// ---------------------------------------------------------------------------
// Adding games

/** A hidden file input with a visible button that opens it. */
function picker(label: string, folder: boolean): { control: HTMLButtonElement; input: HTMLInputElement } {
  const input = h('input', {
    type: 'file',
    multiple: true,
    class: 'visually-hidden',
    'aria-label': label,
    'aria-hidden': 'true',
    tabindex: '-1',
  });
  if (folder) input.setAttribute('webkitdirectory', '');
  else input.accept = '.adf,.adz,.zip,.gz';
  input.dataset['picker'] = folder ? 'game-folder' : 'game-files';
  input.addEventListener('change', () => {
    const picked = collectPickedFiles(input.files ?? []);
    // Emptied so that picking the same files again is noticed as a change.
    input.value = '';
    if (picked.files.length > 0) void importGames(picked);
  });
  return { control: button(label, () => input.click()), input };
}

function addPanel(): HTMLElement {
  const files = picker(t.chooseFiles, false);
  const folder = picker(t.chooseFolder, true);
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
        ? h('p', {}, t.coreMissing(core.reason), ' ', button(t.coreRetry, () => void startCore(), { class: 'secondary' }))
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
    if (line.kind === 'added') added.push([line.title, t.lineAdded, line.disks.join(', ')]);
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
  const close = button(t.reportClose, () => libraryReport.set(null), { class: 'secondary' });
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
};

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
  return Number.isNaN(time.getTime()) ? iso : time.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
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
  const restore =
    summary === undefined
      ? null
      : keyed(
          button(
            t.restore,
            () => {
              view.asking = question;
              focusTarget.next = `${key}:restore-no`;
              redraw();
            },
            { class: 'secondary', 'aria-label': t.restoreNamed(disk.name) },
          ),
          `${key}:restore`,
        );
  const confirm =
    view.asking !== question || summary === undefined
      ? null
      : h(
          'div',
          { class: 'problem', role: 'alert' },
          h('p', {}, t.restoreConfirm(disk.name)),
          h(
            'p',
            { class: 'buttons' },
            keyed(
              button(
                t.restoreNo,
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
                t.restoreYes,
                () => {
                  view.asking = null;
                  focusTarget.next = `${key}:download`;
                  void restoreOriginal(disk.id).then(() => say(t.restored(disk.name)));
                },
                { class: 'danger' },
              ),
              `${key}:restore-yes`,
            ),
          ),
        );

  const facts = [
    disk.blank === true ? t.blankDisk : null,
    disk.blank === true ? null : (around.volumes.get(disk.sha256) ?? null),
    summary === undefined ? (disk.blank === true ? null : t.unchanged) : t.changed(summary.tracks, summary.bitCellTracks),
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
  const renameButton = keyed(button(t.rename, () => void rename(), { class: 'secondary' }), `${key}:rename`);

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
  const withChanges = game.disks.filter((disk) => around.changes.has(disk.id)).length;
  const withStates = around.states.get(game.id)?.count ?? 0;
  const anySaves = withChanges > 0 || withStates > 0;
  const savesToo = checkbox(t.removeSaves(withChanges, withStates), () => undefined);
  keyed(savesToo.input, `${key}:remove-saves`);
  const remove = keyed(
    button(
      t.remove,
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

  const blank = keyed(button(t.addBlank, () => void addBlankDisk(game.id), { class: 'secondary' }), `${key}:blank`);

  // The file of this game's saves (requirement DATA-4).
  const exportButton = keyed(
    button(
      t.exportSaves,
      () => {
        void exportSaves(game.id).then((file) => {
          if (file.ok) {
            download(file.name, file.data);
            say(texts.storage.exported(file.name, file.states, file.disks));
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
    h(
      'fieldset',
      { class: 'plain' },
      h('legend', {}, t.settingsLegend),
      h('p', { class: 'field' }, h('label', { for: machineId }, t.machineLabel), machine),
      setup.element,
      spread.row,
      h('p', { class: 'hint', id: spreadHintId }, t.spreadHint),
      joystick.element,
    ),
    h('h4', {}, t.disksHeading),
    h('ol', { class: 'game-disks' }, ...game.disks.map((disk, index) => diskItem(game, disk, index, around))),
    h('p', { class: 'buttons' }, blank),
    h('p', { class: 'hint' }, t.addBlankHint),
    h('h4', {}, t.savesHeading),
    h('p', { class: 'game-saves' }, t.savesFacts(withStates, withChanges)),
    h('p', { class: 'buttons' }, exportButton),
    h('p', { class: 'hint' }, t.exportSavesHint),
    around.others.length === 0 ? null : h('p', { class: 'field' }, h('label', { for: mergeId }, t.mergeLabel), target, merge),
    h('p', { class: 'buttons' }, remove),
    removeConfirm,
  );
}

/** The pictures as drawn, by state and time of saving: a redraw of the card does not read them again. */
const pictures = new Map<string, HTMLElement>();

/** The picture of a state, or the neutral placeholder. It says nothing that the text beside it does not. */
function gamePicture(state: { id: string; createdAt: string } | null): HTMLElement {
  const placeholder = h('div', { class: 'game-picture', 'aria-hidden': 'true' }, h('span', {}));
  if (state === null) return placeholder;
  const key = `${state.id}@${state.createdAt}`;
  const known = pictures.get(key);
  if (known !== undefined) return known;
  const canvas = h('canvas', { width: String(PICTURE_WIDTH), height: String(PICTURE_HEIGHT) });
  const element = h('div', { class: 'game-picture', 'aria-hidden': 'true' }, canvas);
  element.dataset['drawn'] = 'false';
  void statePicture(state.id).then(async (file) => {
    if (file !== null && (await drawPicture(canvas, file))) element.dataset['drawn'] = 'true';
    // Not there after all: the placeholder.
    else element.replaceChildren(h('span', {}));
  });
  pictures.set(key, element);
  return element;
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
      ? keyed(button(t.play, fromStart, { 'aria-label': t.playNamed(game.title) }), `${game.id}:play`)
      : keyed(button(t.continue, () => void continueGame(game.id), { 'aria-label': t.continueNamed(game.title) }), `${game.id}:play`);
  const start =
    resume === null ? null : keyed(button(t.fromStart, fromStart, { class: 'secondary', 'aria-label': t.fromStartNamed(game.title) }), `${game.id}:start`);
  const toggle = keyed(
    button(
      t.details,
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

  const element = h(
    'li',
    { class: 'game' },
    gamePicture(saved?.picture ?? null),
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
    h('p', { class: 'buttons' }, play, start, toggle),
    open ? details(game, around) : null,
  );
  element.dataset['game'] = game.title;
  element.dataset['open'] = String(open);
  element.dataset['states'] = String(saved?.count ?? 0);
  return element;
}

// ---------------------------------------------------------------------------
// The grid

function gamesPanel(): HTMLElement {
  const searchId = uniqueId('library-search');
  const search = keyed(h('input', { type: 'search', id: searchId, autocomplete: 'off' }), 'search');
  const sortId = uniqueId('library-sort');
  const sort = h('select', { id: sortId }, ...SORTS.map((value) => h('option', { value }, t.sortOption[value])));
  const count = h('p', { class: 'hint library-count', role: 'status' });
  const removedNote = h('p', { class: 'hint', role: 'status' });
  const list = h('ul', { class: 'games' });
  const toolbar = h(
    'div',
    { class: 'library-tools' },
    h('p', { class: 'field' }, h('label', { for: searchId }, t.search), search),
    h('p', { class: 'field' }, h('label', { for: sortId }, t.sort), sort),
  );
  const empty = h(
    'div',
    { class: 'library-empty' },
    h('h3', {}, t.emptyHeading),
    ...t.empty.map((paragraph) => h('p', {}, paragraph)),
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

    const shown = sortGames(searchGames(all, view.query), view.sort);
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
    const typed = before instanceof HTMLInputElement && before.type === 'text' ? { value: before.value, at: before.selectionStart } : null;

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
        open ? [view.asking, view.note, around.others, around.status] : null,
      ]);
      const before = drawn.get(game.id);
      if (before !== undefined && before.signature === signature) return before.element;
      const element = card(game, around);
      drawn.set(game.id, { signature, element });
      return element;
    });
    for (const key of [...pictures.keys()]) {
      if (![...states.values()].some((entry) => entry.picture !== null && key === `${entry.picture.id}@${entry.picture.createdAt}`)) pictures.delete(key);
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
      if (typed !== null && again instanceof HTMLInputElement && again !== before) {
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
  return viewFrame('library', t.heading, addPanel(), reportPanel(), gamesPanel(), section(t.machinesHeading, machineSummaryList(false)));
}
