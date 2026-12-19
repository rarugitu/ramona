// Every text of the interface, in one place and apart from the code
// (PRD section 7.5). The interface is in English for now; a translation is a
// second object of the same shape.
//
// Wording rules that these texts follow:
// - "Amiga" appears only in plain descriptions of what is emulated.
// - Nothing here judges whether a use of a ROM is covered by its licence, and
//   nothing links to a download.
// - The four import verdicts ("Encoded ROM", "ROM for another machine",
//   "Unrecognised ROM", "Not a ROM") are the ones the ROM guide explains. A
//   unit test keeps the two in step.

import { formatBytes, formatCount } from '../shared/format.ts';

export const texts = {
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
    coreLoading: 'The list of machines is loading with the emulation core…',
    coreMissing: 'The list of machines is part of the emulation core, which could not be loaded.',
  },

  library: {
    heading: 'Library',

    addHeading: 'Add games',
    addHint:
      'Drop disk image files or a whole folder anywhere on this page, or choose them here. Ramona reads ADF and ADZ files, and ZIP archives with ADF files in them. It copies the disk images into this browser’s storage and tells you what it left out. Your own files are not changed and are not needed again.',
    chooseFiles: 'Choose files…',
    chooseFolder: 'Choose a folder…',
    dropHere: 'Drop to add these games',
    coreLoading: 'Loading the emulation core…',
    coreMissing: (reason: string): string =>
      `The emulation core could not be loaded, so files cannot be examined. ${reason}`,
    coreRetry: 'Try again',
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
    reportAddedHeading: 'Added',
    reportAlreadyHeading: 'Already in the library',
    reportLeftOutHeading: 'Left out',
    columnGame: 'Game',
    columnDisks: 'Disk images',
    columnWhat: 'What happened',
    columnFile: 'File',
    columnReason: 'Why',
    lineAdded: 'New game',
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
    ],
    loading: 'Reading the library…',
    goToRoms: 'Set up Kickstart ROMs',
    goToMachine: 'Open the Machine view',
    search: 'Search',
    searchHint: 'Finds titles and the names of disk images.',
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
    lastPlayed: (date: string): string => `Last played ${date}`,
    inDrive: (drive: number): string => `In DF${drive} now`,
    play: 'Play',
    playNamed: (title: string): string => `Play ${title}`,
    details: 'Details',
    detailsNamed: (title: string): string => `Details of ${title}`,
    playFailed: 'The game could not be started: its first disk did not go into the drive.',

    titleLabel: 'Title',
    rename: 'Rename',
    renamed: 'The title was changed.',
    renameEmpty: 'A title cannot be empty.',
    machineLabel: 'Machine',
    machineNotAvailable: (name: string): string => `${name} (not available in this version)`,
    secondDrive: 'Second disk drive (DF1)',
    spreadDisks: 'Start with disk 2 in DF1',
    spreadHint: 'Needs the second disk drive, and a game with at least two disks.',
    joystickKeys: 'Arrow keys and space bar are the joystick in port 2',
    settingsLegend: 'How this game starts',

    disksHeading: 'Disks',
    diskPlace: (place: number, name: string): string => `Disk ${place}: ${name}`,
    volume: (name: string): string => `Volume name: ${name}`,
    blankDisk: 'A blank disk, not formatted.',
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
    moveUpNamed: (name: string): string => `Move ${name} up`,
    moveDown: 'Move down',
    moveDownNamed: (name: string): string => `Move ${name} down`,
    split: 'Make it a game of its own',
    splitNamed: (name: string): string => `Make ${name} a game of its own`,
    download: 'Download as ADF',
    downloadNamed: (name: string): string => `Download ${name} as ADF`,
    restore: 'Restore original disk',
    restoreNamed: (name: string): string => `Restore the original of ${name}`,
    restoreConfirm: (name: string): string =>
      `Restore ${name} to the image you imported? Everything the machine has written to this disk is deleted.`,
    restoreYes: 'Delete the changes',
    restoreNo: 'Keep the changes',
    restored: (name: string): string => `${name} is the imported image again.`,
    writeProtected: 'Write-protected',
    writeProtectedNamed: (name: string): string => `${name}: write-protected`,
    addBlank: 'Add a blank disk',
    addBlankHint:
      'For a game that asks for a separate disk to save on. The disk is not formatted: if the game or the Workbench asks for a formatted disk, format it in the machine.',
    blankName: (number: number): string => (number === 1 ? 'Save disk.adf' : `Save disk ${number}.adf`),

    mergeLabel: 'Move these disks into another game',
    mergeChoose: 'Choose a game…',
    merge: 'Merge',
    removeHeading: 'Remove',
    remove: 'Remove this game…',
    removeNamed: (title: string): string => `Remove ${title}…`,
    removeConfirm: (title: string): string =>
      `Remove ${title} from the library? Its disk images are deleted from this browser, unless another game uses them. Your own files are not touched.`,
    removeSaves: (disks: number): string =>
      `Also delete what the machine wrote to ${disks === 1 ? 'its disk' : `its disks (${disks} have changes)`}`,
    removeSavesHint:
      'If you leave this off, the changes stay in this browser and return to the disk when you import the same disk image again.',
    removeYes: 'Remove it',
    removeNo: 'Keep it',
    removed: (title: string): string => `${title} was removed.`,

    machinesHeading: 'Machines',
  },

  machine: {
    heading: 'Machine',

    screenHeading: 'Screen',
    controlsLabel: 'Power and session',
    start: 'Start',
    starting: 'Starting…',
    pause: 'Pause',
    resume: 'Resume',
    reset: 'Reset',
    powerCycle: 'Power cycle',
    powerOff: 'Power off',
    fullScreen: 'Full screen',
    leaveFullScreen: 'Leave full screen',
    screenLabel: 'Screen and keyboard of the emulated machine',
    screenOff: 'The machine is off.',
    screenStarting: 'Starting…',
    screenPaused: 'Paused',
    screenPausedHidden: 'Paused while this tab was out of sight',
    keyboardHint:
      'Click the picture, or move to it with the Tab key: the keyboard then belongs to the machine, Tab included. Control+Alt+K gives it back to the page, and so does a click anywhere else. A click on the picture also hands the mouse to the machine; Esc takes it back.',
    shortcutsHint:
      'More shortcuts while the machine has the keyboard: Control+Alt+P pauses and resumes, Control+Alt+D puts the next disk of the game into DF0, Control+Alt+F enters and leaves full screen (Esc leaves it as well), Control+Alt+J switches the joystick keys, Control+Alt+M mutes. On a Mac, Alt is the Option key.',
    keyboardCaptured: 'The machine has the keyboard. Control+Alt+K gives it back to the page.',
    mouseCaptured: 'The machine has the keyboard and the mouse. Esc releases the mouse.',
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
    crashed: (reason: string): string =>
      `The emulation stopped because of an error in Ramona, and the machine is off. The drives are empty now. What the machine had written to its disks is stored, except for what it wrote in the last second before it stopped. You can start the machine again. If you report this, include the following: ${reason}`,

    statusLabel: 'State of the machine',
    powerLight: (state: 'off' | 'on' | 'dim'): string => `Power light: ${state}`,
    driveLight: (drive: number, state: 'empty' | 'idle' | 'busy', cylinder: number): string => {
      const name = `DF${drive}`;
      if (state === 'empty') return `${name}: empty`;
      return state === 'busy' ? `${name}: working, track ${cylinder}` : `${name}: idle`;
    },
    speedOff: 'Not running',
    speedPaused: 'Paused',
    speedMeasuring: 'Speed: measuring…',
    speed: (percent: number): string => `Speed: ${percent} % of a real machine`,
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
    modelLocked: 'The model and its drives can be changed while the machine is off.',
    notAvailable: 'Not available in this version',
    secondDrive: 'Second disk drive (DF1)',

    drivesHeading: 'Disk drives',
    drivesIntro:
      'A disk comes from the library, or from a file: an ADF or ADZ file or a ZIP archive, which is then added to the library like any import. You can also drop a file anywhere on this page: it goes into DF0. What the machine writes to a disk is stored in this browser and comes back with the disk; the image you imported is never changed.',
    playing: (title: string): string => `Playing: ${title}`,
    driveName: (drive: number): string => `DF${drive}`,
    driveEmpty: 'No disk in the drive.',
    driveHolds: (name: string): string => `Disk: ${name}`,
    driveGame: (place: number, of: number, title: string): string =>
      of === 1 ? `The disk of ${title}.` : `Disk ${place} of ${of} of ${title}.`,
    driveNotConnected: 'This drive is not connected to the running machine. A disk put in now is there at the next start.',
    insert: 'Insert disk…',
    insertNamed: (drive: number): string => `Insert disk into DF${drive}…`,
    reading: 'Reading the disk…',
    eject: 'Eject',
    ejectNamed: (drive: number): string => `Eject the disk in DF${drive}`,
    swapLabel: (title: string): string => `Other disks of ${title}:`,
    swap: (place: number, name: string): string => `Disk ${place}: ${name}`,
    swapNamed: (place: number, name: string, drive: number): string => `Put disk ${place}, ${name}, into DF${drive}`,
    swapped: (name: string, drive: number): string => `${name} is in DF${drive}.`,
    libraryLabel: (drive: number): string => `A disk from the library for DF${drive}`,
    libraryChoose: 'Choose a disk from the library…',
    libraryInsert: 'Insert it',
    libraryInsertNamed: (drive: number): string => `Insert the chosen disk into DF${drive}`,
    libraryEmpty: 'The library holds no disks yet.',
    writeProtected: 'Write-protected',
    writeProtectedNamed: (drive: number): string => `DF${drive}: write-protected`,
    download: 'Download disk as ADF',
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
    changesNotStored: (reason: string): string =>
      `What the machine wrote to this disk could not be stored in this browser: ${reason} It is kept in memory and will be tried again. Download the disk as ADF to be safe.`,
    restore: 'Restore original disk',
    restoreNamed: (drive: number): string => `Restore the original of the disk in DF${drive}`,
    restoreConfirm: (name: string): string =>
      `Restore ${name} to the image you imported? Everything the machine has written to this disk is deleted. A running game may be confused by the change.`,
    restoreYes: 'Delete the changes',
    restoreNo: 'Keep the changes',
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
    badChanges: 'No disk went in: what is stored for this disk could not be put together with its image.',
    skippedHeading: 'Left out',
    columnFile: 'File',
    columnReason: 'Why',
    tooLarge: (limit: number): string => `The file is larger than ${formatBytes(limit)}, which no disk image is. It was not read.`,
    readFailed: (reason: string): string => `The disk could not be put into the drive: ${reason}`,
    dropHere: 'Drop to put this disk into DF0',

    settingsHeading: 'Sound and controls',
    volume: 'Volume',
    mute: 'Mute',
    joystickKeys: 'Arrow keys and space bar are the joystick in port 2',
    joystickHint:
      'On: the arrow keys steer and the space bar fires. Off: they are the cursor keys and the space bar of the Amiga keyboard. The mouse is in port 1.',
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
      'Kickstart ROMs are copyrighted, so the file has to be your own. It can come from:',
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
    chooseFolder: 'Choose a folder…',
    dropHere: 'Drop to add these files',
    coreMissing: (reason: string): string =>
      `The emulation core could not be loaded, so files cannot be examined. ${reason}`,
    coreRetry: 'Try again',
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
    detail: {
      added: (name: string): string => name,
      alreadyStored: (name: string): string => `${name}. An identical file is stored already; it is kept once.`,
      encoded: 'Ramona does not use encoded ROMs and does not decode them. Add the plain file instead.',
      otherMachine: (name: string): string =>
        `${name}. A valid Kickstart, but for a model that Ramona does not emulate.`,
      unrecognised: (size: number, sha1: string): string =>
        `Its checksum is not in Ramona’s table. Size: ${formatCount(size)} bytes. SHA-1: ${sha1}.`,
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
    statusColumnMachine: 'Machine',
    statusColumnNeeds: 'Kickstart it needs',
    statusColumnStatus: 'Status',

    storedHeading: 'ROMs stored in this browser',
    storedNone: 'No ROM is stored.',
    storedIntro: 'These files are kept in this browser only. They are never part of an export.',
    storedAdded: (date: string): string => `Added ${date}`,
    storedSize: (size: number): string => formatBytes(size),
    storedNotInTable: 'Not in the table of this version of Ramona',
    delete: 'Delete',
    deleteNamed: (name: string): string => `Delete ${name}`,
    deleteConfirm: (name: string): string => `Delete ${name} from this browser?`,
    deleteYes: 'Delete it',
    deleteNo: 'Keep it',
    deleted: (name: string): string => `${name} was deleted.`,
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
    ask: 'Ask the browser to protect Ramona’s data',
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
    deleteRomsConfirm: 'Delete every stored ROM from this browser? Machines cannot start until you add a Kickstart again. Your own files are not touched.',
    deleteGames: 'Delete all games…',
    deleteGamesConfirm:
      'Delete every game and every disk image from this browser? What games wrote to their disks is kept, and returns when the same disk images are imported again. Your own files are not touched.',
    deleteChanges: 'Delete everything games wrote…',
    deleteChangesConfirm:
      'Delete everything that machines wrote to disks? Every disk is the image you imported again, and saved positions on those disks are gone. Disks are taken out of the drives. This cannot be undone.',
    deleteYes: 'Delete',
    deleteNo: 'Keep',
    deletedRoms: 'All ROMs were deleted.',
    deletedGames: 'All games were deleted.',
    deletedChanges: 'Everything machines wrote to disks was deleted.',
    exportNote:
      'A file with everything games wrote, to keep outside the browser, is planned for a later version. Until then, a disk can be downloaded as an ADF file, one at a time, from the Library and the Machine view.',
  },

  help: {
    heading: 'Help',
    aboutHeading: 'About Ramona',
    version: (version: string, build: string): string => `Version ${version} (build ${build}), a preview.`,
    coreVersion: (version: string): string => `Emulation core: version ${version}.`,
    coreMissing: 'Emulation core: not loaded.',
    status:
      'Ramona is at the very beginning. This build identifies and stores Kickstart ROMs, keeps a library of your game disks with what games write to them, works offline, and starts an emulated Amiga 500 with picture, sound, keyboard, mouse, joystick and disk drives. This is an early preview: expect software that does not work.',
    licence: 'Ramona is open source, licensed under MIT.',
    thirdParty:
      'Third-party notices: the interface contains no third-party code. The emulation core is compiled together with the Rust standard library, which is used under the MIT and Apache-2.0 licences.',
    privacy:
      'Ramona collects nothing: no statistics, no error reports, no cookies. It contacts only its own address, and only to fetch its own files.',
    repository: 'Source code and issue tracker',
    diagnosticsHeading: 'Diagnostics',
    diagnosticsIntro:
      'Nothing is reported automatically. If you report a problem, this text helps: it holds the version, your browser, the settings, how many games and disks are stored, and the most recent log entries. It contains no ROM or game data, no titles and no file names.',
    copyDiagnostics: 'Copy diagnostics',
    refreshDiagnostics: 'Refresh',
    diagnosticsLabel: 'Diagnostics text',
    copied: 'Copied to the clipboard.',
    copyFailed: 'The browser did not allow copying. Select the text below and copy it by hand.',
    guideHeading: 'ROM guide',
    contents: 'On this page',
  },

  errors: {
    unexpected: (reason: string): string => `Something went wrong: ${reason}`,
  },
} as const;

export type Texts = typeof texts;
