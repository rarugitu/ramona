// Every text of the interface, in one place and apart from the code
// (PRD section 7.5). These are the English ones; `texts-pl.ts` has the Polish
// ones, an object of the same shape, and `texts` is the set of the language
// that this page uses (see `language.ts`).
//
// Wording rules that these texts follow:
// - "Amiga" appears only in plain descriptions of what is emulated.
// - Nothing here judges whether a use of a ROM is covered by its licence, and
//   nothing links to a download.
// - The four import verdicts ("Encoded ROM", "ROM for another machine",
//   "Unrecognised ROM", "Not a ROM") are the ones the ROM guide explains. A
//   unit test keeps the two in step.

import { formatBytes, formatCount } from '../shared/format.ts';
import { isMac, shortcutModifiers } from './keyboard-layout.ts';
import { language } from './language.ts';
import { pl } from './texts-pl.ts';

/** The two keys of Ramona's shortcuts, as they are called on the keyboard of this computer. */
const MOD = shortcutModifiers(isMac());

/** The English texts. */
export const en = {
  app: {
    name: 'Ramona',
    description: 'An Amiga emulator for your web browser.',
    /** Shown beside the name; versions before 1.0 are previews. */
    preview: (version: string): string => `Preview ${version}`,
    skipToContent: 'Skip to content',
    mainNavigation: 'Main',
    title: (view: string): string => `${view} · Ramona`,
    startFailed: 'Ramona could not start.',
    footer:
      'Ramona is an independent project. It is not affiliated with, or endorsed by, the owners of the Amiga trademarks, Cloanto or Hyperion Entertainment. "Amiga" is used only to describe what the software emulates, and all trademarks belong to their owners.',
    footerFiles: 'Ramona ships no ROM and no game. Your files stay on this device.',
  },

  nav: {
    library: 'Library',
    machine: 'Machine',
    profiles: 'Profiles',
    roms: 'ROMs',
    storage: 'Storage',
    help: 'Help',
  },

  machines: {
    /** What each machine is made of. The machines themselves, and their names, come from the core. */
    hardware: {
      a500: '68000 processor, OCS chipset, 512 KB chip memory and 512 KB slow memory.',
      a500plus: '68000 processor, ECS chipset, 1 MB chip memory.',
      a1200: '68EC020 processor, AGA chipset, 2 MB chip memory.',
    } as Record<string, string>,
    kickstart: (version: string): string => `Kickstart ${version}`,
    readyWith: (romName: string): string => `Ready, with ${romName}`,
    needs: (kickstart: string): string => `Needs ${kickstart}`,
    missingFile: (file: string, folder: string): string =>
      `In Amiga Forever the file is ${file}, in the folder ${folder}.`,
    alsoAccepted: (kickstarts: string): string => `${kickstarts} is accepted in its place.`,
    alsoStored: (romName: string): string => `Also stored: ${romName}.`,
    /** For a ROM that the table does not list: no word about whether it works (requirement ROM-11). */
    startsOn: (romName: string): string => `Starts on ${romName}, which you chose`,
    startsOnHint: 'Ramona does not know this ROM and cannot say whether the machine works with it.',
    coreLoading: 'The list of machines is loading with the emulation core…',
    coreMissing: 'The list of machines is part of the emulation core, which could not be loaded.',
  },

  library: {
    heading: 'Library',

    addHeading: 'Add games',
    addHint:
      'Drop disk image files or a whole folder anywhere on this page, or choose them here. Ramona reads ADF and ADZ files, ZIP archives with ADF files in them, and RP9 packages of games on floppy disks. It copies the disk images into this browser’s storage and tells you what it left out. Your own files are not changed and are not needed again.',
    chooseFiles: 'Choose files…',
    chooseFilesTip: 'Opens a file dialog. The disk images you choose are copied into the library in this browser; your files stay as they are.',
    chooseFolder: 'Choose a folder…',
    chooseFolderTip: 'Opens a folder dialog. Ramona examines every file in the folder and its subfolders, and copies the disk images it can read into the library.',
    dropHere: 'Drop to add these games',
    coreLoading: 'Loading the emulation core…',
    coreMissing: (reason: string): string =>
      `The emulation core could not be loaded, so files cannot be examined. ${reason}`,
    coreRetry: 'Try again',
    coreRetryTip: 'Tries again to load the emulation core, which Ramona needs to read files and to run a machine.',
    coreNotReady: 'The emulation core, which reads the files, is not loaded.',
    storageFailed: (reason: string): string => `The browser’s storage could not be used: ${reason}`,
    actionFailed: (reason: string): string => `That did not work: ${reason}`,
    noChecksums: 'This browser offers no checksums to a page that is opened this way, so disk images cannot be stored.',
    imageGone: 'The disk image is no longer in this browser’s storage. Import the file again.',
    collecting: 'Reading the dropped files…',
    examining: (done: number, total: number): string => `Examining file ${done} of ${total}…`,

    reportHeading: 'Last import',
    reportSummary: (examined: number, games: number, disks: number, already: number, leftOut: number): string => {
      const files = examined === 1 ? '1 file examined' : `${formatCount(examined)} files examined`;
      const parts = [
        `${disks === 1 ? '1 disk' : `${formatCount(disks)} disks`} added${games > 0 ? ` (${games === 1 ? '1 new game' : `${formatCount(games)} new games`})` : ''}`,
      ];
      if (already > 0) parts.push(`${already} already in the library`);
      parts.push(`${leftOut} left out`);
      return `${files}: ${parts.join(', ')}.`;
    },
    reportEmpty: 'No files were found in what you dropped.',
    reportTruncated: (limit: number): string =>
      `Only the first ${formatCount(limit)} files were examined. Add the rest in a second step.`,
    reportClose: 'Close the report',
    reportCloseTip: 'Hides this report. The games stay in the library.',
    reportAddedHeading: 'Added',
    reportAlreadyHeading: 'Already in the library',
    reportLeftOutHeading: 'Left out',
    columnGame: 'Game',
    columnDisks: 'Disk images',
    columnWhat: 'What happened',
    columnFile: 'File',
    columnReason: 'Why',
    lineAdded: 'New game',
    lineAddedLacking: (machine: string): string => `New game. Its package asks for this machine, which Ramona does not have: ${machine}. You can choose another machine in the details of the game.`,
    lineExtended: 'Disks added to this game',
    lineAlready: 'Nothing stored again',
    reason: {
      tooLarge: (limit: number): string => `Too large: more than ${formatBytes(limit)}, which no disk image is. The file was not read.`,
      unreadable:
        'The file could not be read. If it is a folder, drop it in a browser that can read folders, or choose its files.',
      /** Added to the core's sentence for formats that the plan puts after version 1.0. */
      plannedLater: 'Support for this format is planned for after version 1.0.',
    },

    gamesHeading: 'Games',
    emptyHeading: 'No games yet',
    empty: [
      'Your games will be listed here. Ramona ships no games: add disk images of your own, with "Choose files…" above or by dropping files or a folder on this page.',
      'A game needs a Kickstart ROM to start. If you have not added one, the ROMs view tells you how.',
      'Games are copyrighted too. Add only files that you have the right to use: Ramona cannot judge that for you.',
    ],
    emptyGone: 'If you had games here before, the browser may have cleared its storage.',
    emptyGoneLink: 'What to do when games are gone',
    loading: 'Reading the library…',
    goToRoms: 'Set up Kickstart ROMs',
    goToMachine: 'Open the Machine view',
    search: 'Search',
    searchHint: 'Finds titles, the names of disk images and your notes.',
    sort: 'Sort by',
    sortOption: { name: 'Name', played: 'Last played', added: 'Added most recently' },
    shown: (shown: number, total: number): string =>
      shown === total
        ? total === 1
          ? '1 game'
          : `${formatCount(total)} games`
        : `${formatCount(shown)} of ${total === 1 ? '1 game' : `${formatCount(total)} games`}`,
    noneFound: 'No game matches the search.',

    disks: (count: number): string => (count === 1 ? '1 disk' : `${count} disks`),
    neverPlayed: 'Not played yet',
    favourite: 'Favourite',
    favouriteTip: 'Marks this game as a favourite, or takes the mark away. "Show favourites only" then lists the marked games.',
    favouriteNamed: (title: string): string => `Favourite: ${title}`,
    favouritesOnly: 'Show favourites only',
    noteLabel: 'Your note',
    noteHint: 'For example which key starts the game. The search finds it, and it stands at the top of "Controls" in the overlay during play.',
    noteStore: 'Store the note',
    noteStoreTip: 'Keeps the note in the field with this game. An empty field deletes the note.',
    noteStored: 'The note was stored.',
    noteFailed: 'The note was not stored.',
    lastPlayed: (date: string): string => `Last played ${date}`,
    inDrive: (drive: number): string => `In DF${drive} now`,
    play: 'Play',
    playTip: 'Switches the machine on with the first disk of this game in DF0. A game that is on now is stopped first, and its resume point is written. If the Kickstart is missing, the ROMs view says which one to add.',
    playNamed: (title: string): string => `Play ${title}`,
    continue: 'Continue',
    continueTip: 'Brings the game back as you left it, from its resume point. A game that is on now is stopped first, and its resume point is written.',
    continueNamed: (title: string): string => `Continue ${title} where you left it`,
    fromStart: 'Start from the beginning',
    fromStartTip: 'Starts this game anew, with its first disk in DF0, without going back to its resume point.',
    fromStartNamed: (title: string): string => `Start ${title} from the beginning`,
    resumeFrom: (date: string): string => `Left on ${date}`,
    states: (count: number): string => (count === 1 ? '1 save state' : `${count} save states`),
    pictureHeading: 'Picture',
    pictureHint: 'The picture that stands for this game in the library. Automatic is the picture of the latest save state, and changes as you play. During play, "Use the picture on the screen" on the Machine view takes the picture of that moment.',
    pictureNone: 'A game gets a picture with its first save state.',
    pictureAutomatic: 'Automatic',
    pictureAutomaticTip: 'Lets the library show the picture of the latest save state, which changes as you play.',
    pictureUseTip: 'Makes this picture stand for the game in the library.',
    pictureChosen: 'The picture you chose',
    pictureCover: 'Your cover',
    coverFile: 'Choose a picture file…',
    coverFileTip: 'Opens a file dialog for a picture, such as a photograph of the box. A small copy of it then stands for this game in the library.',
    coverFileNamed: (title: string): string => `Choose a picture file… for ${title}`,
    coverHint: 'A picture of your own, such as a photograph of the box: PNG, JPEG, WebP or GIF. Ramona keeps a small copy of it in this browser and nothing else of the file.',
    coverFailed: 'The picture was not changed: the browser cannot read this file as a picture.',
    pictureChanged: 'The picture was changed.',
    savesHeading: 'Saves',
    savesFacts: (states: number, disks: number): string => {
      const first = states === 0 ? 'No save state' : states === 1 ? '1 save state' : `${states} save states`;
      const second = disks === 0 ? 'no disk the machine has written to' : disks === 1 ? '1 disk the machine has written to' : `${disks} disks the machine has written to`;
      return `${first}, ${second}.`;
    },
    exportSaves: 'Export this game’s saves',
    exportSavesTip: 'Saves the save states of this game and what the machine wrote to its disks into one ZIP file, through the browser’s download.',
    exportSavesNamed: (title: string): string => `Export the saves of ${title}`,
    exportSavesHint:
      'One file with this game’s save states and with what the machine wrote to its disks, to keep outside the browser. It holds no Kickstart and no disk image that you imported. "Import saves" on the Storage view reads it.',
    details: 'Details',
    detailsTip: 'Shows or hides the details of this game: title, note, machine, controls, disks, picture and saves.',
    detailsNamed: (title: string): string => `Details of ${title}`,
    playFailed: 'The game could not be started: its first disk did not go into the drive.',

    titleLabel: 'Title',
    rename: 'Rename',
    renameTip: 'Gives the game the title typed in the field. Enter in the field does the same.',
    renamed: 'The title was changed.',
    renameEmpty: 'A title cannot be empty.',
    machineLabel: 'Machine',
    machineNotAvailable: (name: string): string => `${name} (not available in this version)`,
    spreadDisks: 'Start with disk 2 in DF1',
    spreadHint: 'Needs the second disk drive, and a game with at least two disks.',
    settingsLegend: 'How this game starts',

    disksHeading: 'Disks',
    diskPlace: (place: number, name: string): string => `Disk ${place}: ${name}`,
    volume: (name: string): string => `Volume name: ${name}`,
    blankDisk: 'A blank disk, not formatted.',
    formattedDisk: (name: string): string => `A formatted save disk with the name ${name}.`,
    formattedEmpty: 'Nothing is saved on it yet.',
    saveDisk: 'A save disk.',
    saveDiskWritten: (tracks: number, bitCells: number): string =>
      `${tracks === 1 ? '1 track has' : `${tracks} tracks have`} something on ${tracks === 1 ? 'it' : 'them'}.${
        bitCells === 0 ? '' : ` ${tracks === 1 ? 'It is' : bitCells === 1 ? '1 of them is' : `${bitCells} of them are`} not in the standard format and cannot be part of an ADF file.`
      }`,
    emptyDisk: 'Empty this disk',
    emptyDiskTip: 'Asks first, then deletes everything on this save disk. A formatted disk is formatted again, with its name.',
    emptyDiskNamed: (name: string): string => `Empty ${name}`,
    emptyConfirm: (name: string, formatted: boolean): string =>
      `Empty ${name}? Everything on this disk is deleted. ${formatted ? 'It is then formatted again, with the name it was given here.' : 'It is then a blank disk that is not formatted.'}`,
    emptyYes: 'Delete everything on it',
    emptyYesTip: 'Deletes everything on this disk now. This cannot be undone.',
    emptyNo: 'Keep the disk as it is',
    emptyNoTip: 'Closes the question. Nothing is deleted.',
    emptied: (name: string): string => `${name} is empty.`,
    unchanged: 'As imported.',
    changed: (tracks: number, bitCells: number): string => {
      const count = tracks === 1 ? '1 track differs' : `${tracks} tracks differ`;
      const odd =
        bitCells === 0
          ? ''
          : ` ${tracks === 1 ? 'It is' : bitCells === 1 ? '1 of them is' : `${bitCells} of them are`} not in the standard format and cannot be part of an ADF file.`;
      return `The machine has written to this disk: ${count} from the imported image.${odd}`;
    },
    moveUp: 'Move up',
    moveUpTip: `Moves this disk one place up. The order counts: Play puts disk 1 into DF0, and ${MOD}+D puts the disks in one after another.`,
    moveUpNamed: (name: string): string => `Move ${name} up`,
    moveDown: 'Move down',
    moveDownTip: `Moves this disk one place down. The order counts: Play puts disk 1 into DF0, and ${MOD}+D puts the disks in one after another.`,
    moveDownNamed: (name: string): string => `Move ${name} down`,
    split: 'Make it a game of its own',
    splitTip: 'Takes this disk out of this game and makes it a separate game in the library. Nothing is deleted.',
    splitNamed: (name: string): string => `Make ${name} a game of its own`,
    download: 'Download as ADF',
    downloadTip: 'Saves this disk as an ADF file through the browser’s download, with what the machine wrote to it. Tracks in a format that is not the standard one cannot be in an ADF file and are left out.',
    downloadNamed: (name: string): string => `Download ${name} as ADF`,
    restore: 'Restore original disk',
    restoreTip: 'Asks first, then deletes everything the machine wrote to this disk, so that it is the image you imported again.',
    restoreNamed: (name: string): string => `Restore the original of ${name}`,
    restoreConfirm: (name: string): string =>
      `Restore ${name} to the image you imported? Everything the machine has written to this disk is deleted.`,
    restoreYes: 'Delete the changes',
    restoreYesTip: 'Deletes what the machine wrote to this disk now, saves made inside the game included. This cannot be undone.',
    restoreNo: 'Keep the changes',
    restoreNoTip: 'Closes the question. The disk keeps what the machine wrote to it.',
    restored: (name: string): string => `${name} is the imported image again.`,
    writeProtected: 'Write-protected',
    writeProtectedNamed: (name: string): string => `${name}: write-protected`,
    saveDiskHeading: 'A disk to save on',
    saveDiskHint:
      'Some games want a separate disk to save on. A formatted disk is ready for the Workbench and for games that save ordinary files; its name is the one the Amiga shows. A blank disk has nothing on it, as it came out of the box: take it for a game that formats its save disk itself.',
    formatName: 'Name of the formatted disk',
    addFormatted: 'Add a formatted disk',
    addFormattedTip: 'Adds a new save disk to this game, formatted with the name in the field, so that the Workbench and games can save files on it.',
    formatAdded: (name: string): string => `A formatted disk with the name ${name} was added.`,
    formatFailed: 'The disk could not be added.',
    addBlank: 'Add a blank disk',
    addBlankTip: 'Adds a new disk that is not formatted to this game, for a game that formats its save disk itself.',
    blankStem: 'Save disk',
    blankName: (stem: string, number: number): string => (number === 1 ? `${stem}.adf` : `${stem} ${number}.adf`),

    mergeLabel: 'Move these disks into another game',
    mergeChoose: 'Choose a game…',
    merge: 'Merge',
    mergeTip: 'Moves the disks of this game into the game chosen in the list, and this entry leaves the library. A disk the other game already has is not added twice, and what the machine wrote to this copy of it is let go.',
    removeHeading: 'Remove',
    remove: 'Remove this game…',
    removeTip: 'Asks first, then removes this game and its disk images from the library. Your own files are not touched.',
    removeNamed: (title: string): string => `Remove ${title}…`,
    removeConfirm: (title: string): string =>
      `Remove ${title} from the library? Its disk images are deleted from this browser, unless another game uses them. Your own files are not touched.`,
    removeSaves: (disks: number, states: number): string => {
      const parts = [];
      if (states > 0) parts.push(states === 1 ? 'its save state' : `its ${states} save states`);
      if (disks > 0) parts.push(`what the machine wrote to ${disks === 1 ? 'its disk' : `its disks (${disks} have changes)`}`);
      return `Also delete ${parts.join(' and ')}`;
    },
    removeSavesHint:
      'If you leave this off, they stay in this browser and return to the game when you import the same disk image again.',
    removeYes: 'Remove it',
    removeYesTip: 'Removes the game from the library now. Its saves go with it only if that is ticked above.',
    removeNo: 'Keep it',
    removeNoTip: 'Closes the question. The game stays in the library.',
    removed: (title: string): string => `${title} was removed.`,

    machinesHeading: 'Machines',
  },

  machine: {
    heading: 'Machine',

    screenHeading: 'Screen',
    controlsLabel: 'Power and session',
    start: 'Start',
    startTip: 'Switches the machine on, with the model and Kickstart chosen on this page and the disks that are in the drives.',
    starting: 'Starting…',
    pause: 'Pause',
    pauseTip: `Stops the machine where it is; Resume lets it run on. Shortcut: ${MOD}+P.`,
    resume: 'Resume',
    resumeTip: `Lets the paused machine run on from where it stopped. Shortcut: ${MOD}+P.`,
    speedUp: (factor: number): string => `Speed ${factor}×`,
    speedUpTip: `Runs the machine faster: each press goes on to the next of 1×, 2× and 4× the speed of a real one, so that loading and waiting go by sooner. Above 1× there is no sound. Every game starts at 1×. Shortcut: ${MOD}+T.`,
    reset: 'Reset',
    resetTip: 'Resets the machine: the Amiga starts again from its Kickstart. Memory keeps its contents, and the disks stay in the drives.',
    powerCycle: 'Power cycle',
    powerCycleTip: 'Switches the machine off and on again at once: memory is cleared, and the disks stay in the drives.',
    powerOff: 'Power off',
    powerOffTip: 'Switches the machine off. The resume point of the game is written first, and the disks stay in the drives.',
    quit: 'Quit to the library',
    quitTip: 'Switches the machine off and goes back to the library. The resume point of the game is written first, so that Continue brings it back.',
    fullScreen: 'Full screen',
    fullScreenTip: `Shows the picture on the whole screen. Esc or ${MOD}+F leaves it.`,
    leaveFullScreen: 'Leave full screen',
    leaveFullScreenTip: `Goes back from full screen to the page. Esc or ${MOD}+F does the same.`,
    screenLabel: 'Screen and keyboard of the emulated machine',
    screenOff: 'The machine is off.',
    screenStarting: 'Starting…',
    screenPaused: 'Paused',
    screenPausedHidden: 'Paused while this tab was out of sight',
    keyboardHint:
      `Click the picture, or move to it with the Tab key: the keyboard then belongs to the machine, Tab included. ${MOD}+K gives it back to the page, and so does a click anywhere else. A click on the picture also hands the mouse to the machine; Esc takes it back, and does not reach the game then.`,
    overlayHint:
      `During play, move the pointer to the lower part of the picture, or touch the picture, for an overlay with pause, saves, disks, settings and full screen. ${MOD}+O opens it from the keyboard and leads back to the machine.`,
    keyboardMapLink: 'Keyboard map and all shortcuts',
    shortcutsHint:
      `More shortcuts while the machine has the keyboard: ${MOD}+S saves the machine as it is now (quick save), ${MOD}+R restores the quick save (quick load), ${MOD}+U undoes the last load, ${MOD}+P pauses and resumes, ${MOD}+D puts the next disk of the game into DF0, ${MOD}+F enters and leaves full screen (Esc leaves it as well, and does not reach the game), ${MOD}+J switches the joystick keys, ${MOD}+M mutes, ${MOD}+E shows Amiga keys below the picture.`,
    keyboardCaptured: `The machine has the keyboard. ${MOD}+K gives it back to the page.`,
    mouseCaptured: `The machine has the keyboard and the mouse. Esc releases the mouse. ${MOD}+X is Esc for the game.`,
    keyboardReleased: 'The page has the keyboard again.',

    needsRom: (machine: string, kickstart: string): string =>
      `The ${machine} cannot start: it needs ${kickstart}, and none is stored in this browser. Ramona ships no Kickstart; add your own file on the ROMs view.`,
    goToRoms: 'Set up Kickstart ROMs',
    coreLoading: 'Loading the emulation core…',
    coreMissing: 'The emulation core could not be loaded, so no machine can be started.',
    startProblem: {
      romGone: 'The Kickstart is no longer in this browser’s storage. Add it again on the ROMs view.',
      refused: (message: string): string => `The machine did not start. ${message}`,
      failed: (reason: string): string => `The machine could not be started: ${reason}`,
    },
    continueAfterCrash: (title: string): string => `Continue ${title} from its resume point`,
    continueAfterCrashTip: 'Starts the game again from its last resume point.',
    crashed: (reason: string): string =>
      `The emulation stopped because of an error in Ramona, and the machine is off. The drives are empty now. What the machine had written to its disks is stored, except for what it wrote in the last second before it stopped. You can start the machine again. If you report this, include the following: ${reason}`,

    statusLabel: 'State of the machine',
    powerLight: (state: 'off' | 'on' | 'dim'): string => `Power light: ${state}`,
    driveLightsLabel: 'Disk drives',
    driveLight: (drive: number, state: 'empty' | 'idle' | 'busy', cylinder: number): string => {
      const name = `DF${drive}`;
      if (state === 'empty') return `${name}: empty`;
      return state === 'busy' ? `${name}: working, track ${cylinder}` : `${name}: idle`;
    },
    speedOff: 'Not running',
    speedPaused: 'Paused',
    speedMeasuring: 'Speed: measuring…',
    speed: (percent: number, fast: boolean, factor: number): string =>
      `Speed: ${percent} % of a real machine${fast ? ', loading fast' : ''}${factor > 1 ? `, set to ${factor}×` : ''}`,
    dropped: (frames: number): string =>
      frames === 1 ? '1 frame dropped' : `${formatCount(frames)} frames dropped`,
    sound: {
      idle: 'Sound: starts with the machine',
      on: 'Sound: on',
      muted: 'Sound: muted',
      waiting: 'Sound: waiting for the browser. Click the picture to let it start.',
      unavailable: (reason: string): string => `No sound: ${reason}. The machine runs without it.`,
    },

    modelHeading: 'Model',
    modelLegend: 'Which machine to start',
    modelLocked: 'All of this can be changed while the machine is off.',
    modelLockedGame: (title: string): string =>
      `All of this can be changed while the machine is off. For ${title} it can be changed in its details in the library as well, also now: it then holds from the next start.`,
    screenshot: 'Save a screenshot',
    screenshotTip: 'Saves the picture on the screen now as a PNG file, through the browser’s download.',
    screenshotName: (title: string | null, now: Date): string => {
      const name = title === null ? '' : `-${title.replace(/[^A-Za-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40)}`;
      const two = (value: number): string => String(value).padStart(2, '0');
      const time = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}-${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}`;
      return `ramona${name === '-' ? '' : name}-${time}.png`;
    },
    screenshotSaved: (name: string): string => `${name} was handed to the browser as a download.`,
    screenshotFailed: 'There is no picture to save.',
    tryOther: (title: string): string => `Does ${title} not start, or not look right? It may want another machine. It then starts from the beginning, and the library remembers the machine.`,
    tryOn: (machine: string): string => `Try it on the ${machine}`,
    tryOnTip: 'Makes this the machine of the game and starts the game on it from the beginning. The library remembers the choice.',
    setupHeading: 'Save this setup',
    setupIntro:
      'Makes a new entry in the library of what is set up here: the model, its Kickstart and memory, the controls, and the disks in the drives as they are now. The new entry gets disks of its own, so what the machine writes later stays with the entry that was played. Disks of DF2 and DF3 are put in by hand when it is played.',
    setupTitle: 'Title of the new entry',
    setupSave: 'Save as a new entry',
    setupSaveTip: 'Makes a new entry in the library, with the title in the field, this setup and the disks in the drives as they are now. The entry gets disks of its own.',
    setupName: (title: string): string => `${title} (my setup)`,
    setupNeedsDisk: 'Put a disk into DF0 first: an entry of the library starts with its first disk.',
    setupSaved: (title: string): string => `${title} is in the library now. The machine goes on with the disks it has.`,
    setupFailed: 'The entry was not made.',
    setupNoTitle: 'The new entry needs a title.',
    notAvailable: 'Not available in this version',
    checkRom:
      'A machine starts without a disk as well: to see whether a Kickstart works, start the machine with empty drives and look for the picture that asks for a disk.',

    drivesHeading: 'Disk drives',
    drivesIntro:
      'A disk comes from the library, or from a file: an ADF or ADZ file, a ZIP archive or an RP9 package, which is then added to the library like any import. You can also drop a file anywhere on this page: it goes into DF0. What the machine writes to a disk is stored in this browser and comes back with the disk; the image you imported is never changed.',
    playing: (title: string): string => `Playing: ${title}`,
    driveName: (drive: number): string => `DF${drive}`,
    driveEmpty: 'No disk in the drive.',
    driveHolds: (name: string): string => `Disk: ${name}`,
    driveGame: (place: number, of: number, title: string): string =>
      of === 1 ? `The disk of ${title}.` : `Disk ${place} of ${of} of ${title}.`,
    driveNotConnected: 'This drive is not connected to the running machine. A disk put in now is there at the next start.',
    insert: 'Insert disk…',
    insertTip: 'Opens a file dialog: the ADF, ADZ, ZIP or RP9 file you choose is added to the library and goes into this drive.',
    insertNamed: (drive: number): string => `Insert disk into DF${drive}…`,
    reading: 'Reading the disk…',
    eject: 'Eject',
    ejectTip: 'Takes the disk out of this drive. What the machine wrote to it stays stored and comes back with the disk.',
    ejectNamed: (drive: number): string => `Eject the disk in DF${drive}`,
    swapLabel: (title: string): string => `Other disks of ${title}:`,
    swap: (place: number, name: string): string => `Disk ${place}: ${name}`,
    swapTip: 'Puts this disk into the drive, in place of the one that is there.',
    swapNamed: (place: number, name: string, drive: number): string => `Put disk ${place}, ${name}, into DF${drive}`,
    swapped: (name: string, drive: number): string => `${name} is in DF${drive}.`,
    noDiskIn: (drive: number): string => `No disk is in DF${drive}. To play a game, press Play in the Library.`,
    noOtherDisk: 'The game has no other disk to put in.',
    libraryLabel: (drive: number): string => `A disk from the library for DF${drive}`,
    libraryChoose: 'Choose a disk from the library…',
    libraryInsert: 'Insert it',
    libraryInsertTip: 'Puts the disk chosen in the list into this drive, in place of the one that is there.',
    libraryInsertNamed: (drive: number): string => `Insert the chosen disk into DF${drive}`,
    libraryEmpty: 'The library holds no disks yet.',
    writeProtected: 'Write-protected',
    writeProtectedNamed: (drive: number): string => `DF${drive}: write-protected`,
    download: 'Download disk as ADF',
    downloadTip: 'Saves the disk in this drive as an ADF file through the browser’s download, with what the machine wrote to it. Tracks in a format that is not the standard one cannot be in an ADF file and are left out.',
    downloadNamed: (drive: number): string => `Download the disk in DF${drive} as ADF`,
    storingChanges: 'Storing what the machine wrote to this disk…',
    changesStored: (tracks: number, bitCells: number): string => {
      const count = tracks === 1 ? '1 track differs' : `${tracks} tracks differ`;
      const odd =
        bitCells === 0
          ? ''
          : ` ${tracks === 1 ? 'It is' : bitCells === 1 ? '1 of them is' : `${bitCells} of them are`} not in the standard format (a game’s own format, or copy protection): Ramona keeps such tracks as they are, and an ADF file cannot hold them.`;
      return `The machine has written to this disk: ${count} from the image you imported. The changes are stored in this browser and come back with the disk.${odd}`;
    },
    emptyNamed: (drive: number): string => `Empty the disk in DF${drive}`,
    emptyRunning: 'A running game may be confused by the change.',
    saveDiskStored: 'A save disk. What is on it is stored in this browser.',
    changesNotStored: (reason: string): string =>
      `What the machine wrote to this disk could not be stored in this browser: ${reason} It is kept in memory and will be tried again. Download the disk as ADF to be safe.`,
    restore: 'Restore original disk',
    restoreTip: 'Asks first, then deletes everything the machine wrote to this disk, so that it is the image you imported again.',
    restoreNamed: (drive: number): string => `Restore the original of the disk in DF${drive}`,
    restoreConfirm: (name: string): string =>
      `Restore ${name} to the image you imported? Everything the machine has written to this disk is deleted. A running game may be confused by the change.`,
    restoreYes: 'Delete the changes',
    restoreYesTip: 'Deletes what the machine wrote to this disk now, saves made inside the game included. This cannot be undone.',
    restoreNo: 'Keep the changes',
    restoreNoTip: 'Closes the question. The disk keeps what the machine wrote to it.',
    restored: (name: string): string => `${name} is the imported image again.`,
    downloaded: (name: string): string => `${name} was handed to the browser as a download.`,
    downloadedPartly: (name: string, tracks: number): string =>
      `${name} was handed to the browser as a download. ${tracks === 1 ? '1 track' : `${tracks} tracks`} that the machine wrote cannot be stored in an ADF file (not a standard format, as copy protection uses) and are missing from it.`,
    downloadFailed: 'The disk could not be made into a file.',
    inserted: (name: string, drive: number): string => `${name} is in DF${drive}.`,
    insertedFrom: (name: string, packing: string, drive: number): string =>
      `${name} is in DF${drive}, unpacked from ${packing === 'zip' ? 'a ZIP archive' : 'a compressed file'}.`,
    otherImages: (names: string): string =>
      `The file holds more disk images, which were added to the library with it: ${names}.`,
    noImage: 'No disk went in: the file holds no disk image that Ramona can read.',
    noDrive: 'No disk went in: the running machine does not have this drive.',
    noMemory: 'No disk went in: there is not enough memory for it. Close other tabs, or reload Ramona, and try again.',
    badChanges: 'No disk went in: what is stored for this disk could not be put together with its image.',
    skippedHeading: 'Left out',
    columnFile: 'File',
    columnReason: 'Why',
    tooLarge: (limit: number): string => `The file is larger than ${formatBytes(limit)}, which no disk image is. It was not read.`,
    readFailed: (reason: string): string => `The disk could not be put into the drive: ${reason}`,
    dropHere: 'Drop to put this disk into DF0',

    settingsHeading: 'Sound, controls and picture',
    volume: 'Volume',
    mute: 'Mute',
    joystickHint:
      'While this is on, the keys of the layout move the joystick and do not reach the Amiga keyboard. While it is off, they are keys like any other.',
    showBorder: 'Show the border around the picture',
    keyStrip: 'Show Amiga keys below the picture',
    scaling: 'Picture',
    scalingOption: {
      sharp: 'Fill the space, sharp pixels',
      smooth: 'Fill the space, smooth pixels',
      whole: 'Whole-number steps only',
    },
    pauseWhenHidden: 'Pause while this tab or window is out of sight',
  },

  roms: {
    heading: 'Kickstart ROMs',
    aboutHeading: 'What Ramona needs from you',
    about: [
      'A Kickstart ROM is the system software built into every Amiga. An emulated machine cannot start without one, and Ramona ships none.',
      'Kickstart ROMs are copyrighted, so the file has to be your own. Use only files that you have the right to use. A Kickstart can come from:',
    ],
    sources: [
      'Amiga Forever, a commercial package from Cloanto. Its ROM files are in the folder Amiga Files/Shared/rom.',
      'An Amiga that you own: the ROM can be read out of the real machine.',
      'The free AROS ROM, which can stand in for a Kickstart. Recognising it is planned and is not part of this version of Ramona.',
    ],
    licence:
      'Ramona does not judge whether your use of a ROM is covered by its licence. That is for you to check, for example in the Amiga Forever licence agreement.',
    local:
      'Your files never leave this device. Ramona examines them here, in your browser, and keeps the ones it can use in the browser’s storage.',
    guideLink: 'Read the ROM guide: which file is for which machine, and where to find it',

    importHeading: 'Add ROM files',
    importHint:
      'Drop files or a whole folder anywhere on this page, for example the rom folder of Amiga Forever. Ramona examines everything, keeps the ROMs it can use and tells you what it left out. File names do not matter.',
    chooseFiles: 'Choose files…',
    chooseFilesTip: 'Opens a file dialog. Ramona examines the files you choose and keeps the Kickstart ROMs it can use in this browser.',
    chooseFolder: 'Choose a folder…',
    chooseFolderTip: 'Opens a folder dialog, for example for the rom folder of Amiga Forever. Ramona examines every file in it and keeps the ROMs it can use.',
    dropHere: 'Drop to add these files',
    coreMissing: (reason: string): string =>
      `The emulation core could not be loaded, so files cannot be examined. ${reason}`,
    coreRetry: 'Try again',
    coreRetryTip: 'Tries again to load the emulation core, which Ramona needs to examine files and to run a machine.',
    coreLoading: 'Loading the emulation core…',
    examining: (done: number, total: number): string => `Examining file ${done} of ${total}…`,
    readingFolder: 'Reading the dropped files…',

    reportHeading: 'Last import',
    reportNone: 'Nothing has been imported in this session.',
    reportSummary: (examined: number, kept: number, already: number, leftOut: number): string => {
      const files = examined === 1 ? '1 file examined' : `${formatCount(examined)} files examined`;
      const parts = [`${kept} kept`];
      if (already > 0) parts.push(`${already} already stored`);
      parts.push(`${leftOut} left out`);
      return `${files}: ${parts.join(', ')}.`;
    },
    reportEmptyDrop: 'No files were found in what you dropped.',
    reportTruncated: (limit: number): string =>
      `Only the first ${formatCount(limit)} files were examined. Drop a smaller folder, such as the rom folder itself.`,
    reportKeptHeading: 'Kept',
    reportLeftOutHeading: 'Left out',
    columnFile: 'File',
    columnVerdict: 'What it is',
    columnDetail: 'Details',
    verdict: {
      added: 'Kept',
      alreadyStored: 'Already stored',
      encoded: 'Encoded ROM',
      otherMachine: 'ROM for another machine',
      unrecognised: 'Unrecognised ROM',
      notARom: 'Not a ROM',
      unknownKind: 'Not usable in this version',
      failed: 'Could not be examined',
    },
    /** The name of a ROM that the table does not list. The digits tell two of them apart. */
    unrecognisedName: (sha1: string, size: number): string => `Unrecognised ROM ${sha1.slice(0, 8)} (${formatBytes(size)})`,
    keep: 'Keep it anyway',
    keepTip: 'Stores this unrecognised ROM in this browser, so that you can choose it for a machine on the Machine view.',
    keepNamed: (file: string): string => `Keep ${file} anyway`,
    keeping: 'Storing the ROM…',
    keptNow: (name: string): string => `${name} is stored. You can choose it for a machine on the Machine view.`,
    keepFailed: 'The file was not stored. The table says why.',
    keepHint:
      'A ROM that Ramona does not recognise can be kept if you wish, and then chosen for a machine on the Machine view. Ramona never chooses it by itself and cannot say whether anything works with it.',
    detail: {
      added: (name: string): string => name,
      alreadyStored: (name: string): string => `${name}. An identical file is stored already; it is kept once.`,
      encoded: 'Ramona does not use encoded ROMs and does not decode them. Add the plain file instead.',
      otherMachine: (name: string): string =>
        `${name}. A valid Kickstart, but for a model that Ramona does not emulate.`,
      unrecognised: (size: number, sha1: string): string =>
        `Its checksum is not in Ramona’s table. Size: ${formatCount(size)} bytes. SHA-1: ${sha1}.`,
      unusableSize: (sizes: readonly number[]): string =>
        `No machine can start on it: a Kickstart has ${sizes.map(formatCount).join(' or ')} bytes.`,
      unusableSwapped: 'No machine can start on it as it is.',
      changed: 'The file has changed since it was examined. Add it again.',
      faultByteSwapped: (romName: string): string =>
        `This is ${romName} with every pair of bytes swapped. Ramona does not repair files: add a correct copy.`,
      faultRepeated: (romName: string, copies: number): string =>
        `This is ${romName} written ${copies} times in a row. A correct file holds it once.`,
      faultOverDump: (romName: string, extraBytes: number): string =>
        `This starts with ${romName}, followed by ${formatCount(extraBytes)} bytes that do not belong to it. A correct file ends where the ROM ends.`,
      notARom: 'Wrong size or content. The file is ignored.',
      tooLarge: (size: number): string => `${formatBytes(size)}: larger than any ROM. The file was not read.`,
      empty: 'The file is empty.',
      unknownKind: 'The core recognises this file, but this version of the interface cannot use it yet.',
      failed: (reason: string): string => reason,
      unreadable: 'The file could not be read. If it is a folder, drop it in a browser that can read folders, or choose its files.',
    },

    statusHeading: 'Machines',
    statusIntro: 'Each machine needs its own Kickstart.',
    wanted: (machine: string, kickstart: string): string =>
      `The game cannot start yet: the ${machine} needs ${kickstart}, and none is stored in this browser. Add your own file above; the marked line says which one.`,
    wantedReady: (machine: string): string => `The ${machine} has its Kickstart now. The disk of the game is in the drive:`,
    wantedGo: 'start it on the Machine view.',
    statusColumnMachine: 'Machine',
    statusColumnNeeds: 'Kickstart it needs',
    statusColumnStatus: 'Status',

    storedHeading: 'ROMs stored in this browser',
    storedNone: 'No ROM is stored.',
    storedIntro: 'These files are kept in this browser only. They are never part of an export.',
    storedAdded: (date: string): string => `Added ${date}`,
    storedSize: (size: number): string => formatBytes(size),
    storedNotInTable: 'Not in the table of this version of Ramona',
    storedSha1: (sha1: string): string => `SHA-1: ${sha1}`,
    delete: 'Delete',
    deleteTip: 'Asks first, then deletes this ROM from this browser. Your own file is not touched.',
    deleteNamed: (name: string): string => `Delete ${name}`,
    deleteConfirm: (name: string): string => `Delete ${name} from this browser?`,
    deleteYes: 'Delete it',
    deleteYesTip: 'Deletes the ROM from this browser now. To use it again, add the file again.',
    deleteNo: 'Keep it',
    deleteNoTip: 'Closes the question. The ROM stays.',
    deleted: (name: string): string => `${name} was deleted.`,
    deleteFailed: (name: string): string => `${name} could not be deleted. It is still stored. Reload Ramona and try again.`,
    storageFailed: (reason: string): string => `The browser’s storage could not be used: ${reason}`,
  },

  offline: {
    heading: 'Offline use',
    unsupported:
      'This browser, or the way this page is opened, does not allow Ramona to store itself. Ramona works only while you are online.',
    storing: 'Storing Ramona for offline use…',
    ready: 'Ready for offline use.',
    readyDetail: 'The complete app is stored on this device and starts without a network.',
    updateWaiting: 'A newer version of Ramona is stored. It starts the next time you open Ramona.',
    applyUpdate: 'Restart with the new version',
    applyUpdateTip: 'Reloads Ramona in the newer version that is stored. This works only while the machine is off.',
    noticeReady: 'A newer version of Ramona is stored. It starts now if you wish, or the next time you open Ramona.',
    noticeMachineOn: 'A newer version of Ramona is stored. It can start when the machine is off, or the next time you open Ramona.',
    noticeApplying: 'Starting the newer version…',
    noticeBlocked: 'Another window of Ramona has a machine on. Switch it off there first.',
    noticeLabel: 'Newer version',
    updateNow: 'Update now',
    updateNowTip: 'Reloads Ramona in the newer version that is stored. This works only while the machine is off.',
    updateLater: 'Later',
    updateLaterTip: 'Hides this bar. The newer version starts the next time you open Ramona.',
    updated: (version: string): string => `Ramona was updated. This is version ${version}, a preview.`,
    whatsNew: 'What’s new',
    close: 'Close',
    closeTip: 'Hides this note about the update.',
    failed: (reason: string): string => `Ramona could not be stored for offline use: ${reason}`,
    failedDetail: 'Ramona works while you are online. Reload the page to try again.',
    incomplete: 'The stored copy of Ramona is incomplete. Ramona is storing it again…',
    otherVersion:
      'A different version of Ramona is stored for offline use. It starts the next time you open Ramona.',
    reasonNoAnswer: 'the stored copy did not answer',
    reasonInstall: 'not every file could be fetched and checked',
  },

  storage: {
    heading: 'Storage',
    local: 'Everything Ramona stores is in this browser, on this device. Nothing is sent anywhere.',
    protectionHeading: 'Protection of your data',
    protected:
      'Protected. This browser has agreed to keep Ramona’s data: it will not clear it by itself, for example when the device runs short of space. You can still remove it yourself by clearing website data.',
    notProtected:
      'Not protected. This browser may clear Ramona’s data by itself, for example when the device runs short of space or, in Safari, when you have not opened Ramona for some time. Your ROMs and games would then have to be added again, and what games wrote to their disks would be gone.',
    unknown: 'This browser does not say whether it keeps Ramona’s data.',
    notAskedYet: 'Ramona asks the browser to protect its data after your first import.',
    refused: 'Ramona asked, and the browser declined. Browsers decide this by rules of their own; you can ask again later.',
    installAdvice:
      'We recommend installing Ramona as an app, if your browser offers that in its menu: browsers are less likely to clear the data of an installed app than that of a web page.',
    installLink: 'How to install Ramona',
    ask: 'Ask the browser to protect Ramona’s data',
    askTip: 'Asks the browser to keep Ramona’s data and not to clear it by itself. The browser decides; the answer is shown here.',
    asking: 'Asking the browser…',
    spaceHeading: 'Space',
    usage: (used: number, quota: number): string =>
      `Ramona uses about ${formatBytes(used)} of the ${formatBytes(quota)} that this browser offers it.`,
    usageUnknown: 'This browser does not say how much space Ramona uses.',
    roms: (count: number, bytes: number): string =>
      count === 0
        ? 'No ROM is stored.'
        : `${count === 1 ? '1 ROM' : `${count} ROMs`} stored, ${formatBytes(bytes)} in all.`,
    manageRoms: 'List and delete stored ROMs',
    romsHeading: 'Kickstart ROMs',
    gamesHeading: 'Games',
    games: (games: number, disks: number, bytes: number): string =>
      games === 0 && disks === 0
        ? 'No game is stored.'
        : `${games === 1 ? '1 game' : `${formatCount(games)} games`} with ${disks === 1 ? '1 disk image' : `${formatCount(disks)} disk images`}, ${formatBytes(bytes)} in all.`,
    manageGames: 'Open the library',
    changesHeading: 'What games wrote to their disks',
    changes: (disks: number, bytes: number, orphans: number): string => {
      if (disks === 0) return 'Nothing is stored: no machine has written to a disk.';
      const main = `Changes of ${disks === 1 ? '1 disk' : `${formatCount(disks)} disks`}, ${formatBytes(bytes)} in all.`;
      if (orphans === 0) return main;
      return `${main} ${orphans === 1 ? '1 of these disks belongs' : `${formatCount(orphans)} of these disks belong`} to a game that was removed from the library; the changes return when the same disk image is imported again.`;
    },
    changesHint:
      'This is what a game saved on its own disks: high scores, saved positions, a formatted save disk. The disk images you imported are stored unchanged beside it.',
    deleteRoms: 'Delete all ROMs…',
    deleteRomsTip: 'Asks first, then deletes every stored ROM from this browser.',
    deleteRomsConfirm: 'Delete every stored ROM from this browser? Machines cannot start until you add a Kickstart again. Your own files are not touched.',
    deleteGames: 'Delete all games…',
    deleteGamesTip: 'Asks first, then deletes every game and disk image. Save states and what games wrote to their disks are kept.',
    deleteGamesConfirm:
      'Delete every game and every disk image from this browser? Save states and what games wrote to their disks are kept, and return when the same disk images are imported again. Your own files are not touched.',
    deleteChanges: 'Delete everything games wrote…',
    deleteChangesTip: 'Asks first, then deletes everything machines wrote to disks, saves made inside games included.',
    deleteChangesConfirm:
      'Delete everything that machines wrote to disks? Every disk is the image you imported again, and saved positions on those disks are gone. Disks are taken out of the drives. Save states are kept; one that was saved while a game was writing to its disk may not match the disk any more. This cannot be undone.',
    deleteYes: 'Delete',
    deleteYesTip: 'Deletes now what the question names.',
    deleteNo: 'Keep',
    deleteNoTip: 'Closes the question. Nothing is deleted.',
    deletedRoms: 'All ROMs were deleted.',
    deleteFailed: 'It could not be deleted: the browser reported a problem with its storage. Reload Ramona and try again.',
    deletedGames: 'All games were deleted.',
    deletedChanges: 'Everything machines wrote to disks was deleted.',
    statesHeading: 'Save states',
    states: (slots: number, quick: number, resume: number, bytes: number, waiting: number, undoBytes: number): string => {
      const count = slots + quick + resume;
      if (count === 0 && undoBytes === 0) return 'No save state is stored.';
      const kinds = [
        slots === 1 ? '1 slot' : `${formatCount(slots)} slots`,
        quick === 1 ? '1 quick save' : `${formatCount(quick)} quick saves`,
        resume === 1 ? '1 resume point' : `${formatCount(resume)} resume points`,
      ].join(', ');
      const main = `${count === 1 ? '1 save state' : `${formatCount(count)} save states`} (${kinds}), ${formatBytes(bytes)} in all.`;
      const waits = waiting === 0 ? '' : ` ${waiting === 1 ? '1 of them waits' : `${formatCount(waiting)} of them wait`} for a game that is not in the library.`;
      const undo = undoBytes === 0 ? '' : ` The machine as it was before the last load is kept for "Undo load": ${formatBytes(undoBytes)}.`;
      return `${main}${waits}${undo}`;
    },
    statesHint:
      'A save state is the whole machine at one moment. Single states are deleted where they are listed: on the Machine view, while their game is on.',
    deleteStates: 'Delete all save states…',
    deleteStatesTip: 'Asks first, then deletes every save state of every game.',
    deleteStatesConfirm:
      'Delete every save state from this browser: all slots, quick saves and resume points, of every game? What games wrote to their own disks is kept. This cannot be undone.',
    deletedStates: 'All save states were deleted.',

    savesHeading: 'Export and import of saves',
    savesIntro:
      'One file holds what cannot be had again from your own files: save states with their pictures and names, resume points, and what games wrote to their disks, save disks included. It holds no Kickstart and no disk image that you imported. Keep it outside the browser, or carry it to another device and import it there. Nothing leaves this device unless you export.',
    exportSaves: 'Export saves',
    exportSavesTip: 'Saves all save states and everything games wrote to their disks into one ZIP file, through the browser’s download. No ROM and no imported disk image goes into it.',
    exporting: 'Putting the file together…',
    exported: (name: string, states: number, disks: number, lost: number): string =>
      `${name} was handed to the browser as a download: ${states === 1 ? '1 save state' : `${formatCount(states)} save states`} and what was written to ${disks === 1 ? '1 disk' : `${formatCount(disks)} disks`}.${lost === 0 ? '' : ` ${lost === 1 ? '1 save state is' : `${formatCount(lost)} save states are`} not in it: the browser’s storage does not have ${lost === 1 ? 'its' : 'their'} content any more.`}`,
    exportNothing: 'There is nothing to export: no save state is stored, and no machine has written to a disk.',
    exportFailed: (reason: string): string => `The file could not be made: ${reason}`,
    importSaves: 'Import saves…',
    importSavesTip: 'Opens a file dialog for a file of saves that "Export saves" made. What it holds is added beside what is here; nothing here is replaced.',
    importing: 'Reading the file…',
    importFailed: (reason: string): string => `Nothing was imported. ${reason}`,
    importReportHeading: 'Last import of saves',
    importStates: (added: number, beside: number, identical: number, waiting: number, refused: number): string => {
      const parts = [`${added === 1 ? '1 save state' : `${formatCount(added)} save states`} added`];
      if (beside > 0) parts.push(`${formatCount(beside)} kept beside ${beside === 1 ? 'a state' : 'states'} that ${beside === 1 ? 'was' : 'were'} there, marked as imported`);
      if (identical > 0) parts.push(`${formatCount(identical)} already here`);
      if (waiting > 0) parts.push(`${formatCount(waiting)} waiting for ${waiting === 1 ? 'its' : 'their'} game`);
      if (refused > 0) parts.push(`${formatCount(refused)} left out because ${refused === 1 ? 'it is' : 'they are'} damaged`);
      return `${parts.join(', ')}.`;
    },
    importDisks: (added: number, beside: number, identical: number, waiting: number): string => {
      const parts = [`What was written to ${added === 1 ? '1 disk' : `${formatCount(added)} disks`} added`];
      if (beside > 0) parts.push(`${formatCount(beside)} kept as ${beside === 1 ? 'a disk' : 'disks'} of ${beside === 1 ? 'its' : 'their'} own beside what was there, marked as imported`);
      if (identical > 0) parts.push(`${formatCount(identical)} already here`);
      if (waiting > 0) parts.push(`${formatCount(waiting)} waiting for ${waiting === 1 ? 'its' : 'their'} game`);
      return `${parts.join(', ')}.`;
    },
    importMissing: 'Games of the file that are not in the library. Their saves are kept and go to the game by themselves when you import its disk images:',
    untitledGame: 'A game without a title',
    waitingHeading: 'Saves that wait for their game',
    waiting: (states: number, disks: number): string =>
      `${states === 1 ? '1 save state' : `${formatCount(states)} save states`} and what was written to ${disks === 1 ? '1 disk' : `${formatCount(disks)} disks`} came from a file of saves and belong to games that are not in the library. They go to their game by themselves when you import its disk images on the Library view.`,
    waitingKept: (disks: number): string =>
      `${disks === 1 ? '1 save disk was' : `${formatCount(disks)} save disks were`} kept when ${disks === 1 ? 'its game was' : 'their games were'} removed. ${disks === 1 ? 'It returns' : 'They return'} to the game when you import its disk images again.`,
    waitingGame: (title: string, items: number): string => `${title}: ${items === 1 ? '1 item' : `${formatCount(items)} items`}`,
    deleteWaiting: 'Delete the waiting saves…',
    deleteWaitingTip: 'Asks first, then deletes the saves whose games are not in the library.',
    deleteWaitingConfirm: (kept: number): string =>
      `Delete the saves that wait for their game? If you still have the file they came from, you can import it again later.${kept === 0 ? '' : ' Save disks of removed games came from no file: they cannot be brought back.'}`,
    deletedWaiting: 'The waiting saves were deleted.',
    formatLink: 'How the file of saves is built',
  },

  help: {
    heading: 'Help',
    aboutHeading: 'About Ramona',
    version: (version: string, build: string): string => `Version ${version} (build ${build}), a preview.`,
    coreVersion: (version: string): string => `Emulation core: version ${version}.`,
    coreMissing: 'Emulation core: not loaded.',
    status:
      'This build starts an emulated Amiga 500 or Amiga 500 Plus from a Kickstart ROM that you add, keeps a library of your game disks with what games write to them, makes save states, and works offline. It is an early preview: expect software that does not work.',
    licence: 'Ramona is open source, licensed under MIT.',
    thirdParty:
      'The interface contains no third-party code. The emulation core is compiled together with parts of the Rust standard library, which have licences of their own.',
    noticesLink: 'Licence texts and third-party notices',
    pagesHeading: 'What is here',
    privacy:
      'Ramona collects nothing: no statistics, no error reports, no cookies. It contacts only its own address, and only to fetch its own files.',
    repository: 'Source code and issue tracker',
    diagnosticsHeading: 'Diagnostics',
    diagnosticsIntro:
      'Nothing is reported automatically. If you report a problem, this text helps: it holds the version, your browser, the settings, how many games and disks are stored, and the most recent log entries. It contains no ROM or game data, no titles and no file names.',
    copyDiagnostics: 'Copy diagnostics',
    copyDiagnosticsTip: 'Copies the diagnostics text below to the clipboard, to paste into a report. Nothing is sent.',
    refreshDiagnostics: 'Refresh',
    refreshDiagnosticsTip: 'Writes the diagnostics text below anew, with the latest state and log entries.',
    diagnosticsLabel: 'Diagnostics text',
    copied: 'Copied to the clipboard.',
    copyFailed: 'The browser did not allow copying. Select the text below and copy it by hand.',
    savesHeading: 'Saves: two kinds',
    saves: [
      'A game can save in two ways, and they are not the same thing.',
      'Saves made inside the game are what the game itself writes to its disk: a saved position, a high score table, a save disk it asked for. On a real machine they would be on the floppy. Ramona stores what the machine writes beside the disk image you imported, and it comes back with the disk. These saves are the long-lived form of your progress: they do not depend on the version of Ramona, and a disk can be downloaded as an ADF file at any time.',
      'A save state is a picture of the whole machine at one moment, made by Ramona and not by the game: memory, processor, chips and the disks in the drives. It works at any moment, also in games that cannot save, and brings you back to exactly that moment. Each game has a quick save, a resume point that Ramona writes when you leave the game, and slots that you name.',
      'A save state is tied to the version of Ramona that made it. During the previews, before version 1.0, a save state may stop loading after an update of Ramona. Ramona then says so and does not load it; it never loads a state wrongly. So for progress that matters, save inside the game as well.',
      'Loading a save state also puts the disks in the drives back to how they were at that moment. If the game has saved on its disk since then, Ramona tells you which disk would go back and asks first. "Undo load" brings back the machine and the disks as they were just before the last load.',
      '"Export saves" on the Storage view writes both kinds into one file that you can keep outside the browser.',
    ],
    formatIntro: 'This is the description of the file that "Export saves" writes, for those who want to read such a file with other tools.',
    guideHeading: 'ROM guide',
    contents: 'On this page',
  },

  saves: {
    heading: 'Save states',
    quickLabel: 'Save states',
    quickSave: 'Quick save',
    quickSaveTip: `Saves the machine as it is now as the quick save, in place of the earlier one. Shortcut: ${MOD}+S.`,
    quickLoad: 'Quick load',
    quickLoadTip: `Brings back the machine and its disks as they were at the quick save. If the game has written to a disk since then, Ramona asks first. Shortcut: ${MOD}+R.`,
    undoLoad: 'Undo load',
    undoLoadTip: `Brings back the machine and its disks as they were just before the last load. Shortcut: ${MOD}+U.`,
    ownerGame: (title: string): string => `Save states of ${title}.`,
    ownerMachine:
      'Save states of the machine without a game: no disk of a game from the library is in a drive. They are listed here whenever that is so.',
    intro:
      'A save state is the whole machine at this moment. Loading one brings that moment back, with the disks as they were then. A state names its Kickstart and its disks and does not hold them.',
    saveNew: 'Save to a new slot',
    saveNewTip: 'Saves the machine as it is now in a new slot; the other slots stay as they are.',
    none: 'Nothing is saved here yet.',
    load: 'Load',
    loadTip: 'Brings back the machine and its disks as they were when this state was saved. A machine that is off is started. If the game has written to a disk since then, Ramona asks first.',
    loadNamed: (name: string): string => `Load ${name}`,
    overwrite: 'Save over it',
    overwriteTip: 'Asks first, then replaces the state in this slot with the machine as it is now. The name stays.',
    overwriteNamed: (name: string): string => `Save the machine as it is now over ${name}`,
    overwriteConfirm: (name: string, time: string): string =>
      `Save the machine as it is now over ${name}, saved ${time}? The state that is in the slot is replaced.`,
    overwriteYes: 'Save over it',
    overwriteYesTip: 'Replaces the state in this slot with the machine as it is now. The earlier state is gone.',
    overwriteNo: 'Keep it',
    overwriteNoTip: 'Closes the question. The slot keeps its state.',
    delete: 'Delete',
    deleteTip: 'Asks first, then deletes this save state.',
    deleteNamed: (name: string): string => `Delete ${name}`,
    deleteConfirm: (name: string, time: string): string => `Delete ${name}, saved ${time}? This cannot be undone.`,
    deleteYes: 'Delete it',
    deleteYesTip: 'Deletes the save state now. This cannot be undone.',
    deleteNo: 'Keep it',
    deleteNoTip: 'Closes the question. The save state stays.',
    deleted: (name: string): string => `${name} was deleted.`,
    deleteFailed: (name: string): string => `${name} could not be deleted. It is still stored. Reload Ramona and try again.`,
    nameLabel: (name: string): string => `Name of ${name}`,
    rename: 'Rename',
    renameTip: 'Gives the slot the name typed in the field. Enter in the field does the same.',
    renamed: 'The name was changed.',
    renameEmpty: 'A name cannot be empty.',
    savedAt: (time: string): string => `Saved ${time}`,
    imported: 'Imported from a file of saves.',
    pictureOf: (name: string): string => `The picture of the machine when ${name} was saved`,
    noPicture: 'No picture',
    usePicture: 'Use this picture',
    usePictureTip: 'Makes the picture of this save state stand for the game in the library.',
    usePictureNamed: (name: string): string => `Use this picture for the game: ${name}`,
    usePictureNow: 'Use the picture on the screen',
    usePictureNowTip: 'Makes the picture on the screen now stand for this game in the library.',
    usePictureNowNamed: 'Use the picture on the screen for this game in the library',
    pictureUsed: 'This picture stands for the game in the library.',
    pictureSet: 'The picture now stands for the game in the library. It stays until you choose another.',
    pictureFailed: 'The picture could not be taken.',
    pictureAutomatic: 'Automatic picture',
    pictureAutomaticTip: 'Lets the library show the picture of the latest save state again, in place of the one chosen.',
    pictureAutomaticNamed: 'Automatic picture: show the latest save state in the library',
    pictureAutomaticSet: 'The library shows the picture of the latest save state again.',
    machineOffHint: 'Saving needs a machine that is on. A state of this list can be loaded while the machine is off: Ramona starts the machine it was saved on.',

    kind: { quick: 'Quick save', resume: 'Resume point', slot: 'Unnamed slot' },
    slotName: (number: number): string => `Slot ${number}`,
    beforeLoad: 'The machine before the last load',
    earlierQuick: 'Earlier quick save',
    earlierResume: 'Earlier resume point',
    importedMark: 'imported',
    someKickstart: 'a Kickstart that is not stored any more',
    unnamedDisk: (number: number): string => `Disk ${number}`,
    fileName: (title: string | null, day: string): string => {
      const name = title === null ? '' : `-${title.replace(/[^A-Za-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40)}`;
      return `ramona-saves${name === '-' ? '' : name}-${day}.zip`;
    },

    noStorage: 'The browser’s storage is not open.',
    lost: 'The emulation stopped before it answered.',
    busy: 'Another save or load is under way. Try again in a moment.',
    unknownDisk: (drive: number): string => `The disk in DF${drive} is not a disk of the library, so a state cannot name it.`,
    changedMeanwhile: 'Another tab of Ramona changed the library at the same moment. Nothing was stored: try it again.',
    exportTooLarge: 'All the saves together are too large for one file. Export the saves of each game by itself: the button is in the details of the game on the Library view.',
    exportLost: (lost: number): string => `The browser’s storage does not have the content of ${lost === 1 ? 'the save state' : `the ${formatCount(lost)} save states`} any more.`,
    fileTooLarge: 'The file is larger than a file of saves can be. It was not read.',
    coreNotReady: 'The emulation core, which examines save states, is not loaded.',

    notice: {
      saving: 'Saving…',
      loading: 'Loading…',
      saved: (what: 'slot' | 'quick' | 'resume', name: string): string =>
        what === 'quick' ? 'Quick save made.' : what === 'resume' ? 'Resume point written.' : `Saved to ${name}.`,
      saveFailed: (reason: string): string => `The state was not saved: ${reason}`,
      machineOff: 'The machine is off: there is nothing to save.',
      noQuickSave: `There is no quick save here yet. ${MOD}+S makes one.`,
      noUndo: 'There is no load to undo.',
      undoElsewhere: (game: string | null): string =>
        `The last load was ${game === null ? 'in another session' : `in ${game}`}. Nothing was undone: to undo it, power off first.`,
      full: (limit: number): string => `There are ${limit} slots already, and that is the most. Save over one, or delete one.`,
      confirm: (name: string, disks: readonly string[]): string => {
        const which = disks.length === 1 ? `the disk ${disks[0]}` : `the disks ${disks.join(', ')}`;
        return `Loading ${name} rewinds ${which}: since this state was saved, the machine has written to ${disks.length === 1 ? 'it' : 'them'}, and what it wrote, saves made inside the game included, would be replaced by the disk as it was then. "Undo load" brings it back once. Load the state?`;
      },
      confirmShortcut: `${MOD}+R once more loads it.`,
      confirmYes: 'Load it',
      confirmYesTip: 'Loads the state. The disks named above go back to how they were then; Undo load brings them back once.',
      confirmNo: 'Do not load',
      confirmNoTip: 'Does not load the state. The machine and its disks stay as they are.',
      loaded: (name: string): string => `${name} is loaded.`,
      undone: 'The load was undone: the machine and its disks are as they were just before it.',
      rewound: (name: string, tracks: number): string =>
        `${name} is as it was at that moment: ${tracks === 1 ? '1 track' : `${tracks} tracks`} of what was stored for it changed.`,
      canUndo: `"Undo load" (${MOD}+U) brings back the machine and the disks as they were before.`,
      loadedNotStored: (name: string, reason: string): string =>
        `${name} is loaded, but this browser could not store how its disks are now: ${reason} That is kept in memory and tried again when the machine writes to a disk. "Undo load" is not available for this load.`,
      undoneOff: (disks: number): string =>
        disks === 0
          ? 'The load was undone: the machine is off again.'
          : `The load was undone: the machine is off again, and ${disks === 1 ? 'its disk is' : 'its disks are'} as before the load.`,
      notLoaded: 'Nothing was loaded: the machine and its disks are as they were.',
      problem: {
        romMissing: (name: string, rom: string): string =>
          `${name} cannot be loaded: it was saved on ${rom}, and that Kickstart is not stored in this browser. Add the file again on the ROMs view, then load the state.`,
        diskMissing: (name: string, disk: string, drive: number, game: string | null): string =>
          `${name} cannot be loaded: it needs the disk ${disk} in DF${drive}${game === null ? '' : `, a disk of ${game}`}, and that disk image is not in the library. Import the same disk image again on the Library view, then load the state.`,
        saveDiskMissing: (name: string, disk: string, drive: number): string =>
          `${name} cannot be loaded: it needs the save disk ${disk} in DF${drive}, and that disk is not in the library any more. If you have a file of saves that holds it, import it on the Storage view, then load the state.`,
        newer: (name: string): string =>
          `${name} cannot be loaded: it was saved by a newer version of Ramona than this one. Update Ramona, then load it again.`,
        older: (name: string): string =>
          `${name} cannot be loaded: it was saved by another version of Ramona, in a form that this version does not read. During the previews this can happen after an update. Saves made inside the game, on its disk, are not affected.`,
        damaged: (name: string): string =>
          `${name} cannot be loaded: its data is damaged. Ramona checks a state completely before it loads any of it.`,
        gone: (name: string): string => `${name} cannot be loaded: it is no longer in this browser’s storage.`,
        failed: (name: string, reason: string): string => `${name} could not be loaded: ${reason}`,
      },
      goToRoms: 'Open the ROMs view',
      goToLibrary: 'Open the Library view',
      goToStorage: 'Open the Storage view',
    },
  },

  /** The reminder to export saves (DATA-9) and what is said when stored data has gone (DATA-10). */
  dataCare: {
    remindLabel: 'Reminder to export saves',
    remind: (newer: number, before: boolean): string =>
      `${formatCount(newer)} saves are only in this browser${before ? ': they are newer than your last export' : ''}. An exported file keeps them safe if the browser clears its storage.`,
    remindExport: 'Export all saves',
    remindExportTip: 'Saves all save states and everything games wrote to their disks into one ZIP file, through the browser’s download.',
    remindLater: 'Later',
    remindLaterTip: 'Hides this reminder until more new saves have built up.',
    remindNever: 'Do not remind me again',
    remindNeverTip: 'Switches the reminder off. It can be switched on again on the Storage view.',
    remindOff: 'Ramona will not remind you again. The switch is on the Storage view.',
    remindSwitch: 'Remind me to export when saves have built up',
    newer: (count: number, day: string | null): string => {
      const last = day === null ? 'Not everything was exported from here yet.' : `Everything was last exported on ${day}.`;
      return count === 0 ? `${last} No save is newer than its last export.` : `${last} ${count === 1 ? '1 save is' : `${formatCount(count)} saves are`} in no exported file.`;
    },
    andMore: (names: string, more: number): string => `${names} and ${formatCount(more)} more`,
    goneHeading: 'Some of Ramona’s stored data has gone.',
    goneIntro: (day: string): string =>
      `It was here on ${day}, and Ramona has not deleted it. The browser may have cleared it, or it was removed with a tool. Your own files on this device are not affected.`,
    goneRoms: (count: number, names: string): string =>
      `${count === 1 ? 'A Kickstart ROM' : `${formatCount(count)} Kickstart ROMs`}: ${names}. Add the ${count === 1 ? 'file' : 'files'} again.`,
    goneGames: (count: number, names: string): string =>
      `${count === 1 ? 'A game' : `${formatCount(count)} games`}: ${names}. Import the same disk images again; saves that are still here return to them.`,
    goneDisks: (names: string): string => `Disk images of these games: ${names}. Import the same disk images again.`,
    goneStates: (count: number): string =>
      `${count === 1 ? 'A save state' : `${formatCount(count)} save states`}. If you have an exported file of saves, import it.`,
    gonePrevent: 'To make this less likely, let the browser protect Ramona’s data, on the Storage view, and export your saves from time to time.',
    goToRoms: 'Open the ROMs view',
    goToLibrary: 'Open the Library view',
    goToStorage: 'Open the Storage view',
    goneClose: 'I have read this',
    goneCloseTip: 'Hides this notice. It does not bring anything back.',
  },

  /** The Profiles view (IN-12). */
  profiles: {
    heading: 'Profiles',
    intro: 'A profile says what a gamepad and the keyboard do in a game. Choose one for each controller port, on the Machine view or in the details of a game. A change here counts at once, in every game that uses the profile.',
    connected: (names: readonly string[]): string => `Connected: ${names.join(', ')}. Press a button or move a stick, and its line below is marked.`,
    notConnected: 'Connect a gamepad and press one of its buttons: what you press is then marked below.',
    own: 'Your profiles',
    ownNone: 'None yet. Make a new one, or copy one of those below.',
    ready: 'From Ramona',
    openTip: (name: string): string => `Shows the profile "${name}".`,
    inPort: (port: number): string => `in port ${port} now`,
    defaultMark: { keyboard: 'automatic for the keyboard', playstation: 'automatic for PlayStation', other: 'automatic for other gamepads' },
    create: 'New profile',
    createTip: 'Makes a profile of your own that starts like "Standard".',
    newName: 'My profile',
    made: (name: string): string => `"${name}" is made. Give it a name and change it as you like.`,
    full: 'There is no room for more profiles. Delete one first.',
    notStored: 'The browser did not store the change: it is there until Ramona is closed.',

    name: 'Name',
    nameEmpty: 'The profile needs a name.',
    nameTaken: 'Another profile has this name. Choose a different one.',
    readyFixed: 'This profile comes with Ramona and stays as it is. To change something, make a copy.',
    copyReady: 'Make a copy to change',
    copy: 'Make a copy',
    copyTip: 'Makes a profile of your own that starts like this one.',
    copyName: (name: string): string => `${name}, my copy`,
    remove: 'Delete',
    removeTip: 'Asks first, then deletes this profile.',
    removeAsk: (name: string): string => `Delete the profile "${name}"? Games that use it get the automatic one.`,
    removeYes: 'Delete the profile',
    removeYesTip: 'Deletes the profile for good.',
    removed: (name: string): string => `"${name}" is deleted.`,
    cancel: 'Cancel',
    cancelTip: 'Changes nothing.',

    defaults: 'Automatic choice',
    defaultsHint: 'A port that is set to "Automatic" gets this profile for:',
    defaultFor: { keyboard: 'Keyboard', playstation: 'PlayStation controllers', other: 'Other gamepads' },

    gamepad: 'Gamepad',
    gamepadHint: '"Up" on a button is for platform games that jump with it. "Second fire" is for games that use two buttons. The start button (Options or Menu) always opens the overlay over the picture.',

    joystick: 'Joystick on the keyboard',
    joystickHint: 'These keys move the joystick and do not reach the Amiga keyboard.',

    map: 'Key mapping',
    mapHint: 'Every other key is the Amiga key in the same place. Here a key of yours can stand for a different one.',
    mapNone: 'No key is changed.',
    mapAdd: 'Add a key',
    mapAddTip: 'Press this, then the key of your keyboard that is to stand for another one.',
    mapPress: 'Press a key…',
    mapAsk: 'Press the key of your keyboard, or Esc to leave everything as it is.',
    mapCannot: 'This key cannot be changed. Choose another.',
    mapThere: (key: string): string => `${key} is in the list already.`,
    mapAdded: (key: string): string => `${key} is in the list. Choose the Amiga key it stands for.`,
    mapKey: (key: string): string => `${key} is the Amiga key`,
    mapRemove: 'Remove',
    mapRemoveTip: (key: string): string => `Makes ${key} an ordinary key again.`,
    mapRemoveNamed: (key: string): string => `Remove: ${key}`,
    mapRemoved: (key: string): string => `${key} is an ordinary key again.`,
  },

  /** What a machine is started with, on the Machine view and for each game. */
  setup: {
    kickstart: 'Kickstart',
    kickstartAutomatic: (using: string | null): string => (using === null ? 'Automatic' : `Automatic: ${using}`),
    kickstartRole: {
      default: (name: string): string => name,
      substitute: (name: string): string => `${name} (accepted in its place)`,
      optional: (name: string): string => `${name} (for a few early games)`,
      unrecognised: (name: string): string => `${name} (not in Ramona’s table)`,
    },
    kickstartHint: 'The list holds the Kickstarts you have added that the ROM guide names for this machine, and the unrecognised ROMs you kept.',
    kickstartNone: 'No Kickstart for this machine is stored yet.',
    chipMemory: 'Chip memory',
    slowMemory: 'Slow memory',
    memory: (bytes: number, preset: boolean): string =>
      `${bytes === 0 ? 'None' : bytes >= 1024 * 1024 ? `${bytes / (1024 * 1024)} MB` : `${bytes / 1024} KB`}${preset ? ' (default)' : ''}`,
    video: 'Television standard',
    videoOption: { pal: 'PAL, 50 pictures a second', ntsc: 'NTSC, 60 pictures a second' },
    videoHint: 'Machines sold in Europe are PAL, those sold in North America NTSC. A game made for the other one can run at the wrong speed or lose part of its picture.',
    secondDrive: 'Second disk drive (DF1)',
    thirdDrive: 'Third disk drive (DF2)',
    fourthDrive: 'Fourth disk drive (DF3)',

    fastLoading: 'Fast loading from disks',
    fastLoadingHint:
      'While the machine reads a disk, it runs as fast as this device can. Music and animation then run too fast until it has loaded. Leave it off for a game that does not load or goes wrong with it.',

    portLabel: (port: number): string => `Controller port ${port}`,
    portOption: { mouse: 'Mouse', none: 'Nothing' },
    portProfiles: 'Joystick or gamepad, with a profile',
    portForced: (port: number): string => `Joystick, from the profile in port ${port}`,
    portForcedHint: (name: string, port: number): string => `"${name}" uses both ports, so port ${port} has a joystick as well, and no mouse.`,
    portsHint: 'Most games want the mouse in port 1 and a joystick in port 2. There is one mouse: if you choose it here and the other port has it, the two change places.',
    playedWithLabel: (port: number): string => `Port ${port} is played with`,
    playedWith: { joystick: 'Keyboard and gamepad', keys: 'Keyboard only', gamepad: 'Gamepad only' },
    editProfiles: 'Open the profiles, to change what buttons and keys do',
    editProfilesHint: 'What buttons and keys do is changed on the Profiles view.',
    ownControls: 'Keys or buttons were changed here in an earlier version of Ramona. They still count while the profile is automatic.',
    ownControlsKeep: 'Make a profile of them',
    ownControlsKeepTip: 'Saves these keys and buttons as a profile of your own, and chooses it here.',
    ownControlsForget: 'Forget them',
    ownControlsForgetTip: 'Goes back to what the automatic profile says.',
    ownControlsName: 'My controls',
    joystickKeys: (layout: string, mac: boolean, port: number): string =>
      `${
        {
          'arrows-space': 'Arrow keys and space bar are',
          'arrows-ctrl': `Arrow keys and ${mac ? 'right Control or right Option' : 'right Ctrl'} are`,
          'wasd-space': 'W, A, S, D and space bar are',
          numpad: 'The numeric pad is',
          custom: 'Your own keys are',
        }[layout] ?? 'The keys are'
      } the joystick in port ${port}`,
    layout: 'Joystick keys',
    layoutOption: (layout: string, mac: boolean): string =>
      ({
        'arrows-space': 'Arrow keys, space bar fires',
        'arrows-ctrl': `Arrow keys, ${mac ? 'right Control or right Option' : 'right Ctrl'} fires`,
        'wasd-space': 'W, A, S, D, space bar fires',
        numpad: 'Numeric pad, 0 or Enter fires',
        custom: 'Your own keys',
      })[layout] ?? '',
    switchName: { up: 'Up', down: 'Down', left: 'Left', right: 'Right', fire: 'Fire', fire2: 'Second fire' },
    customHint: 'Press a button here, then the key it should have. Esc keeps the key it has.',
    customKey: (name: string, key: string): string => `${name}: ${key}`,
    customKeyTip: (name: string): string => `Press this, then the key that is to be "${name}". Esc keeps the key it has.`,
    customPress: (name: string): string => `${name}: press a key…`,
    customAsk: (name: string): string => `Press the key for ${name.toLowerCase()}, or Esc to keep the one it has.`,
    customSet: (name: string, key: string): string => `${name} is now ${key}.`,

    extraKeyNone: 'none',
    extraKeyTaken: (key: string): string => `${key} is a key of the joystick already. Choose another.`,
    extraKeyRemove: 'Remove it',
    extraKey: {
      up: {
        name: 'One more key for up',
        removeNamed: 'Remove it: the key added for up',
        tip: 'Press this, then a key that moves the joystick up as well. Esc keeps the key it has.',
        removeTip: 'Takes the added key away from up: it is an ordinary key again.',
        removed: 'The key added for up is an ordinary key again.',
        hint: (_mac: boolean): string => 'For platform games that jump with "up": a key beside the fire button can do it as well.',
      },
      fire2: {
        name: 'Key for the second fire button',
        removeNamed: 'Remove it: the key for the second fire button',
        tip: 'Press this, then the key for the second fire button. Esc keeps the key it has.',
        removeTip: 'Takes the key away from the second fire button: it is an ordinary key again.',
        removed: 'The second fire button has no key now.',
        hint: (mac: boolean): string =>
          `Some games use a second fire button, and most do not. It works with every choice of joystick keys. To begin with it is on End, a key that the Amiga does not have.${mac ? ' A MacBook has no End key of its own (it is Fn and the right arrow together), so choose another key there.' : ''}`,
      },
    },

    padMouseSpeed: 'Speed of the mouse',
    padMouseSpeedOption: { slow: 'Slow', normal: 'Normal', fast: 'Fast' },
    groupAction: {
      joystick: 'Joystick',
      port1: 'Joystick in port 1',
      port2: 'Joystick in port 2',
      mouse: 'Moves the mouse',
      each: 'Each direction on its own',
      none: 'Nothing',
    },
    padActionGroup: { own: 'Joystick', port1: 'Joystick in port 1', port2: 'Joystick in port 2', mouse: 'Mouse', keys: 'Amiga keyboard' },
    padActionPort: (name: string, port: number): string => `${name}, port ${port}`,
    padActionKey: (legend: string): string => `Key: ${legend}`,
    padAction: { 'mouse-left': 'Left mouse button', 'mouse-right': 'Right mouse button', none: 'Nothing' },

    profileAutomatic: (name: string): string => `Automatic: ${name}`,
    profileReady: 'From Ramona',
    profileOwn: 'Your own',
    readyProfile: {
      standard: { name: 'Standard', hint: 'Directional pad and left stick are the joystick, the four buttons fire, and the right stick is the mouse.' },
      platform: { name: 'Platform games', hint: 'The lower button is "up", to jump with. The buttons beside it fire, and the upper one is the second fire button.' },
      mouse: { name: 'Mouse games', hint: 'Both sticks move the mouse. The lower and the right button are its buttons, as the triggers are.' },
      pinball: {
        name: 'Pinball on the keyboard',
        hint: 'Shoulder buttons and triggers are the two Shift keys, the directions are the cursor keys, and the lower button is the space bar. Games differ: the help of the game says which keys it wants.',
      },
      split: { name: 'Two joysticks in one gamepad', hint: 'The left half is the joystick in port 1, the right half the one in port 2.' },
    },

    gamepads: (usable: readonly string[], ports: readonly (number | 'both' | null)[], unknown: readonly string[]): string => {
      if (usable.length > 0) {
        const names = `${usable.length === 1 ? 'Gamepad' : 'Gamepads'} connected: ${usable.join(', ')}.`;
        const places = usable.map((name, index) => {
          const port = ports[index] ?? null;
          if (port === 'both') return `${name} is the joystick in both ports.`;
          return port === null ? `${name} is in no port.` : `${name} is the joystick in port ${port + 1}.`;
        });
        return [names, ...places].join(' ');
      }
      if (unknown.length > 0) return `The browser does not know the layout of this gamepad, so Ramona cannot use it: ${unknown.join(', ')}.`;
      return 'A gamepad works as a joystick as well. Connect it and press one of its buttons: browsers report a gamepad only then.';
    },
  },

  /** How the current game is controlled (PLAY-8). */
  controls: {
    portHeading: (port: number, device: string): string => `Port ${port}: ${device}`,
    device: { mouse: 'mouse', joystick: 'joystick', keys: 'joystick, from the keyboard', gamepad: 'joystick, from a gamepad', none: 'nothing' },
    or: ' or ',
    directions: 'Directions',
    diagonals: 'Diagonals',
    padGroup: { dpad: 'directional pad', left: 'left stick', right: 'right stick' },
    padGroupDirection: (group: string, direction: 'up' | 'down' | 'left' | 'right'): string => `${group} ${direction}`,
    ofPad: (names: string): string => `${names} of the gamepad`,
    /** By their number in the browsers' standard layout. */
    padButton: [
      'lower button (A or cross)',
      'right button (B or circle)',
      'left button (X or square)',
      'upper button (Y or triangle)',
      'left shoulder button',
      'right shoulder button',
      'left trigger',
      'right trigger',
      'View, Share or Create button',
      'start button (Options or Menu)',
      'left stick, pressed in',
      'right stick, pressed in',
    ] as readonly string[],
    /** The same, as a PlayStation controller names them (requirement IN-11). */
    padButtonPlayStation: ['cross ✕', 'circle ○', 'square □', 'triangle △', 'L1', 'R1', 'L2', 'R2', 'Create', 'Options', 'L3', 'R3'] as readonly string[],
    profile: (name: string): string => `Profile: ${name}.`,
    profileOwnControls: (name: string): string => `${name}, with earlier changes`,
    keyNothing: 'Nothing',
    padKeysHeading: 'Amiga keys on the gamepad',
    padMenuHeading: 'Gamepad and the overlay',
    /** Requirement IN-9: how a gamepad works the overlay. */
    padMenu: (start: string, press: string, back: string) =>
      [
        ['Overlay over the picture', `${start}, also to go back to the game`],
        ['Moving in the overlay', 'directional pad or left stick'],
        ['Choosing', press],
        ['Going back', back],
      ] as const,
    padStart: 'start button (Options or Menu)',
    padStartPlayStation: 'Options',
    mouse: [
      ['Pointer', 'your mouse'],
      ['Left mouse button', 'left button'],
      ['Right mouse button', 'right button'],
    ] as const,
    mouseNote: 'A click on the picture hands the mouse to the machine, and Esc takes it back without reaching the game.',
    keysOff: `The joystick keys are switched off, so they are ordinary keys. ${MOD}+J switches them on.`,
    padHere: (names: readonly string[]): string => `Connected here: ${names.join(', ')}.`,
    padMissing: 'No gamepad is connected for this port.',
    keyboardHeading: 'Keyboard of the Amiga',
    keyboardJoystick: 'The keys of the joystick do not reach the Amiga keyboard. All others are the Amiga keys in the same place.',
    keyboardAll: 'Every key is the Amiga key in the same place.',
    special: (mac: boolean) =>
      [
        ['Left and right Amiga key', `${mac ? 'left and right Command' : 'left and right Windows key'}, or ${shortcutModifiers(mac)}+Comma and ${shortcutModifiers(mac)}+Period`],
        ['Esc', `Esc, or ${shortcutModifiers(mac)}+X while the machine has the mouse or fills the screen`],
        ['Help', `${shortcutModifiers(mac)}+H`],
        ['F1 to F10', `the same keys${mac ? ' (together with Fn if they change the brightness or the sound)' : ''}, or ${shortcutModifiers(mac)}+1 to 0`],
        ['Keyboard reset', `${shortcutModifiers(mac)}+B`],
      ] as const,
    does: 'On the Amiga',
    with: 'You use',
    change: 'To choose another profile, open "Settings". What a profile does is changed on the Profiles view.',
    mapHeading: 'Keyboard map',
  },

  overlay: {
    label: 'Overlay over the picture',
    named: (name: string): string => `${name} (overlay)`,
    pause: 'Pause',
    resume: 'Resume',
    speedUp: (factor: number): string => `Speed ${factor}×`,
    quickSave: 'Quick save',
    quickLoad: 'Quick load',
    mute: 'Mute',
    muteTip: `Turns the sound off; the machine runs on. Shortcut: ${MOD}+M.`,
    unmute: 'Sound on',
    unmuteTip: `Turns the sound on again. Shortcut: ${MOD}+M.`,
    fullScreen: 'Full screen',
    leaveFullScreen: 'Leave full screen',
    keyStrip: 'Amiga keys',
    keyStripTip: `Shows or hides the Amiga keys below the picture, for keys that your keyboard or browser does not pass on. Shortcut: ${MOD}+E.`,
    quit: 'Quit to the library',
    quitShort: 'Quit',
    opener: { slots: 'Saves', disks: 'Disks', settings: 'Settings', keys: 'Controls' },
    openerTip: {
      slots: 'Opens or closes the panel of save states: a new slot, loading, undoing the last load, the picture for the library and a screenshot.',
      disks: 'Opens or closes the panel of the drives: another disk of this game, or eject.',
      settings: 'Opens or closes the panel of settings: sound, controls and picture.',
      keys: 'Opens or closes the panel that says how this game is controlled, with the keyboard map.',
    },
    panel: { slots: 'Save states', disks: 'Disks', settings: 'Settings', keys: 'Controls' },
    close: 'Close',
    closeTip: 'Closes this panel. Esc does the same.',
    closeNamed: 'Close this panel of the overlay',
    slotsHint: 'Naming, overwriting and deleting states is on the Machine view, below the picture.',
    disksHint: `Other disks are put in on the Machine view, below the picture. ${MOD}+D puts the next disk of the game into DF0.`,
  },

  keyStrip: {
    label: 'Amiga keys',
    sticky: { 0x63: 'Ctrl', 0x60: 'Shift', 0x64: 'Alt', 0x66: 'Left Amiga', 0x67: 'Right Amiga' } as Record<number, string>,
    stickyTip: (name: string): string => `Holds ${name} down on the Amiga keyboard for the next key, from here or from your keyboard. Pressed again, it lets go.`,
    keyTip: (name: string): string => `Presses "${name}" on the Amiga keyboard.`,
    escape: 'Esc',
    help: 'Help',
    reset: 'Keyboard reset',
    resetHint: 'Presses Ctrl and both Amiga keys together: the keyboard resets the Amiga.',
    pad: 'Numeric pad',
    padTip: 'Shows or hides the keys of the Amiga’s numeric pad and the two keys that only international keyboards have.',
    padLabel: 'Numeric pad and international keys',
    /** Short legends for the buttons, by raw key code. */
    padCap: {
      0x0f: '0',
      0x1d: '1',
      0x1e: '2',
      0x1f: '3',
      0x2d: '4',
      0x2e: '5',
      0x2f: '6',
      0x3d: '7',
      0x3e: '8',
      0x3f: '9',
      0x3c: '.',
      0x43: 'Enter',
      0x4a: '-',
      0x5a: '(',
      0x5b: ')',
      0x5c: '/',
      0x5d: '*',
      0x5e: '+',
      0x2b: 'Key beside Return',
      0x30: 'Key beside left Shift',
    } as Record<number, string>,
    padKey: (legend: string): string => `${legend} on the Amiga keyboard`,
  },

  keyboardMap: {
    heading: 'Keyboard map and shortcuts',
    loading: 'The table of keys is loading with the emulation core…',
    missing: 'The table of keys is part of the emulation core, which could not be loaded.',
    intro: (mac: boolean): string =>
      `This is the keyboard of the Amiga 500. A key of your keyboard acts as the Amiga key in the same place, whatever is printed on it. Where the two have different names, yours is in the second line. ${mac ? 'The Command keys are the Amiga keys and the Option keys are Alt.' : 'The Windows keys are the Amiga keys.'}`,
    drawingLabel: 'Drawing of the Amiga 500 keyboard. The table below it says the same in words.',
    /** Shorter legends for the drawing, by raw key code. */
    cap: {
      0x0f: '0',
      0x1d: '1',
      0x1e: '2',
      0x1f: '3',
      0x2d: '4',
      0x2e: '5',
      0x2f: '6',
      0x3d: '7',
      0x3e: '8',
      0x3f: '9',
      0x3c: '.',
      0x43: 'Enter',
      0x4a: '-',
      0x5a: '(',
      0x5b: ')',
      0x5c: '/',
      0x5d: '*',
      0x5e: '+',
      0x2b: '*',
      0x30: '*',
      0x40: '',
      0x41: '←',
      0x4c: '↑',
      0x4d: '↓',
      0x4e: '→',
      0x4f: '←',
      0x60: 'Shift',
      0x61: 'Shift',
      0x62: 'Caps',
      0x64: 'Alt',
      0x65: 'Alt',
      0x66: 'Amiga',
      0x67: 'Amiga',
    } as Record<number, string>,
    missingKeys:
      `Every Amiga key can be reached. The two keys marked * exist only on international keyboards. Keys that your keyboard does not have, such as a numeric pad on a laptop, and keys that your browser or your system keeps for itself are among the Amiga keys below the picture: ${MOD}+E shows them.`,
    tableSummary: 'The same as a table',
    tableCaption: 'Amiga keys and the keys of your keyboard that act as them',
    columnAmiga: 'Amiga key',
    columnYours: 'Your key',
    or: ' or ',
    /** Shortcuts that stand for an Amiga key, by raw key code. */
    alternative: {
      0x45: `${MOD}+X`,
      0x50: `${MOD}+1`,
      0x51: `${MOD}+2`,
      0x52: `${MOD}+3`,
      0x53: `${MOD}+4`,
      0x54: `${MOD}+5`,
      0x55: `${MOD}+6`,
      0x56: `${MOD}+7`,
      0x57: `${MOD}+8`,
      0x58: `${MOD}+9`,
      0x59: `${MOD}+0`,
      0x5f: `${MOD}+H`,
      0x66: `${MOD}+Comma`,
      0x67: `${MOD}+Period`,
    } as Record<number, string>,
    shortcutsCaption: 'Shortcuts while the machine has the keyboard',
    columnKey: 'Press',
    columnDoes: 'What it does',
    shortcuts: [
      [`${MOD}+O`, 'Opens the overlay over the picture, and leads from it back to the machine'],
      [`${MOD}+K`, 'Gives the keyboard back to the page'],
      [`${MOD}+P`, 'Pauses and resumes'],
      [`${MOD}+S`, 'Quick save'],
      [`${MOD}+R`, 'Quick load'],
      [`${MOD}+U`, 'Undoes the last load'],
      [`${MOD}+D`, 'Puts the next disk of the game into DF0'],
      [`${MOD}+F`, 'Enters and leaves full screen'],
      [`${MOD}+M`, 'Mutes and turns the sound on again'],
      [`${MOD}+T`, 'Runs the machine at 1×, 2× and 4× its speed, in turn'],
      [`${MOD}+J`, 'Switches the joystick keys on and off'],
      [`${MOD}+E`, 'Shows and hides the Amiga keys below the picture'],
      [`${MOD}+1 to 0`, 'The function keys F1 to F10'],
      [`${MOD}+H`, 'The Help key'],
      [`${MOD}+X`, 'The Esc key, also while Esc itself would release the mouse or leave full screen'],
      [`${MOD}+Comma`, 'The left Amiga key: it stays down for the next key'],
      [`${MOD}+Period`, 'The right Amiga key: it stays down for the next key'],
      [`${MOD}+B`, 'Keyboard reset: Ctrl and both Amiga keys together'],
    ] as const,
  },

  errors: {
    unexpected: (reason: string): string => `Something went wrong: ${reason}`,
  },
} as const;

/**
 * The shape that every language's texts have: that of the English ones, with
 * any text in place of each English one. Lists keep their length.
 */
type Widen<T> = T extends string
  ? string
  : T extends (...args: infer A) => infer R
    ? (...args: A) => Widen<R>
    : T extends object
      ? { readonly [K in keyof T]: Widen<T[K]> }
      : T;
export type Texts = Widen<typeof en>;

/** The texts of the language that this page uses. */
export const texts: Texts = language === 'pl' ? pl : en;
