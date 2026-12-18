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
    emptyHeading: 'No games yet',
    empty:
      'Your games will be listed here. Importing game disks is not part of this version of Ramona: it arrives with a later one.',
    nowHeading: 'What you can do now',
    now: 'Add your Kickstart ROMs, so that the machines are ready when the games arrive.',
    goToRoms: 'Set up Kickstart ROMs',
    machinesHeading: 'Machines',
  },

  machine: {
    heading: 'Machine',
    placeholderHeading: 'Not built yet',
    placeholder:
      'This view will show the emulated computer itself: its Kickstart, its memory and its disk drives, with power and reset. The emulation core does not exist yet, so there is nothing to switch on.',
    presetsHeading: 'The machines Ramona will emulate',
    goToRoms: 'See which ROMs are present',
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
      'Not protected. This browser may clear Ramona’s data by itself, for example when the device runs short of space or, in Safari, when you have not opened Ramona for some time. Your ROMs would then have to be added again.',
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
  },

  help: {
    heading: 'Help',
    aboutHeading: 'About Ramona',
    version: (version: string, build: string): string => `Version ${version} (build ${build}), a preview.`,
    coreVersion: (version: string): string => `Emulation core: version ${version}.`,
    coreMissing: 'Emulation core: not loaded.',
    status:
      'Ramona is at the very beginning. This build can identify and store Kickstart ROMs and works offline; it cannot run anything yet.',
    licence: 'Ramona is open source, licensed under MIT.',
    thirdParty:
      'Third-party notices: the interface contains no third-party code. The emulation core is compiled together with the Rust standard library, which is used under the MIT and Apache-2.0 licences.',
    privacy:
      'Ramona collects nothing: no statistics, no error reports, no cookies. It contacts only its own address, and only to fetch its own files.',
    repository: 'Source code and issue tracker',
    diagnosticsHeading: 'Diagnostics',
    diagnosticsIntro:
      'Nothing is reported automatically. If you report a problem, this text helps: it holds the version, your browser, the settings and the most recent log entries. It contains no ROM or game data and no file names.',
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
