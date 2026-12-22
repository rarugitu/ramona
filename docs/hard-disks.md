# Hard disks on the Amiga 1200: how it could be done

| | |
|---|---|
| **Status** | Plan for the first milestone after 1.0 ([PRD section 5.3](PRD.md#53-after-10-optional-milestones), decision D75). Nothing of it is built. |
| **Date** | 2026-12-22 |
| **Scope** | The Amiga 1200 with Kickstart 3.1. The Amiga 500 is out of scope here. |

This document says how Ramona could give its Amiga 1200 a hard disk using only the sources that the [clean-room policy](../CONTRIBUTING.md#clean-room-policy) allows, which facts are still missing, and in what order the work would go. The choices in it are proposals until the owner makes them (question Q17 in the PRD).

## In short

- There are two ways to connect a hard disk: **an expansion board of our own**, or **the IDE port** that a real Amiga 1200 has on its main board.
- **The board is the recommended way.** Everything it needs is in Commodore's published manuals, and its first half, autoconfig, is needed for fast memory anyway (requirement MACH-7).
- **The IDE port is blocked for now.** The schematics show how the drive is wired, but no allowed source has been found for the addresses and registers of the gate array between the drive and the processor.
- To the programs of the Amiga both look alike: AmigaDOS sees partitions such as `DH0:`, whichever device is behind them.

## Hard disks and floppies

| | Floppy disk | Hard disk |
|---|---|---|
| Size | 880 KB | From about 20 MB to several GB |
| What the hardware delivers | The raw signal of a track, which software decodes | Finished sectors of 512 bytes, asked for by number |
| Who drives it | Paula, Agnus and the CIAs, in every Amiga | A controller of its own, with a driver |
| Divided into | One volume | Partitions, listed in the Rigid Disk Block (RDB) within the first 16 blocks |
| Copy protection in the track format | Common | Not possible: there are only sectors |
| Image file | ADF | HDF |

**From floppy to hard disk.** The files of an AmigaDOS disk can be copied. A game that starts from its boot block and reads tracks itself has no files to copy, and goes on looking for a floppy. WHDLoad exists for those games: a small program for each game, the slave, redirects its loading to files on the hard disk. An ADF can therefore not be turned into a hard-disk game automatically.

**From hard disk to floppy.** Files that fit can be copied. An installed game as a whole usually cannot.

**HDF files come in two kinds.** One is an image of a whole drive and begins with an RDB. The other is a single partition without one. Ramona should take both.

## How an Amiga starts from a hard disk

As the manuals describe it for expansion boards:

1. After a reset the system finds the expansion boards one by one and gives each an address (autoconfig).
2. A board can have a ROM. The system copies the part of it that the board names into memory and runs its set-up routine. The driver starts from there.
3. The driver looks for the RDB, reads the list of partitions, and registers each partition with its boot priority. If a partition needs a file system that Kickstart does not have, the driver loads it from the RDB.
4. The system tries what is registered in the order of priority. The internal floppy drive has priority 5, the external ones have −10, −20 and −30. A hard-disk partition brings its own number from the RDB, so a bootable floppy usually goes first.
5. The volume that starts runs `S/Startup-Sequence`.

Sources: S1, S2.

## Way A: a board of our own (recommended)

Ramona adds an expansion board that never existed as a product: a simple hard-disk controller with a small boot ROM, both written for this project. That is how real expansion boards for the Amiga worked; only the controller behind the driver is ours to define, so there is no undocumented chip to imitate.

### Parts

| Part | Where | What it does | Source |
|---|---|---|---|
| Autoconfig | Core | Shows each board in turn at `$E80000`, takes the address it is given, passes on to the next | S1, S3 |
| Fast memory | Core | A board with 4 or 8 MB in the 8 MB space from `$200000` (MACH-7, planned for 1.0) | S1, S3 |
| Controller | Core | A few registers of our own: drive, first sector, number of sectors, memory address, command, status. An interrupt when done | Our own design; interrupt on `_INT2`, which the expansion connector carries (S4, sheet 13) |
| Boot ROM | 68000 code in the core | Set-up routine, driver, and the code that reads the RDB and registers partitions | S1, S2 |
| Sectors | Shell | Supplies sectors to the core and stores changed ones | Our own design |

### The driver in the boot ROM

It is an ordinary Exec device, named for example `ramonahd.device`. It has to:

- read and write, and answer the commands that the file system and the start-up code use: at least `CMD_READ`, `CMD_WRITE`, `CMD_UPDATE`, `CMD_CLEAR`, `TD_CHANGENUM`, `TD_CHANGESTATE`, `TD_PROTSTATUS`, `TD_GETGEOMETRY` and `TD_MOTOR`; the list is confirmed by a test program before it is fixed;
- find the RDB, follow the list of partitions, respect the flags "do not mount" and "bootable", and change a name that is taken;
- load a file system from the RDB when a partition asks for one that is not in the system;
- register a single-partition HDF directly, with a size worked out from the length of the file. Such a file needs no invented RDB.

The manuals describe all of this, step by step. Their example listings are not copied: the driver is written from the description.

### Things to settle

- **Number of the manufacturer.** Every board carries one. The manual's own example uses 2011, marked "for hackers only". Whether that is right for a public program is to be decided.
- **Building the boot ROM.** Its source is in the repository, and so is whatever turns it into bytes. The tests of the core already contain small programs of our own, which is a starting point. The file must not have a name or size that `tools/check_repo.py` takes for a Kickstart ROM.
- **Speed.** A transfer takes a fixed emulated time that follows from its length, so that a run is repeatable (MACH-6). How long is a free choice: there is no real board to match. A value like that of a drive of the period is a sensible start.
- **Size limit.** Exec's request holds a position in bytes as 32 bits, so the first version takes drives of less than 4 GB.

### For and against

- **For:** every part is documented; fast memory shares half of it; the same board could later serve the Amiga 500 with Kickstart 1.3, which can also start from expansion boards.
- **Against:** the machine is no longer exactly a stock Amiga 1200, and a program that talks to the IDE port directly finds nothing there. Games started through AmigaDOS or WHDLoad are not expected to notice, which has to be tested.

## Way B: the IDE port of the Amiga 1200

With this, Kickstart's own driver would do the work, and no boot ROM would be needed. The schematics (S4) settle more than expected:

| Fact | Source |
|---|---|
| The drive's 16 data lines are on D31 to D16 of the processor. The drawing says "Byte Swapped": the drive's line 7 is on D31 and its line 8 on D16, so the lower byte of the drive is at the even address | Sheet 12, connector CN16 |
| The three address lines of the drive are A2, A3 and A4, so its registers are four bytes apart | Sheet 12 |
| Pins 21 and 29, which are for DMA in the standard, are not connected: the processor moves all data itself | Sheet 12; the meaning of the pins is to be checked in S5 |
| Two select lines go from the gate array to the drive, and the drive's interrupt goes into the gate array | Sheets 11 and 12 |
| The gate array drives both `_INT2` and `_INT6` | Sheet 11 |

How the drive itself behaves, its registers, commands and the block with its description, is in the published ATA standard (S5).

**What is missing:**

1. the addresses at which the gate array selects the drive;
2. its registers for the interrupt: how a program sees it, enables it and clears it, and which of the two lines it uses;
3. how a program recognises that the port is there;
4. how long an access takes.

**Where to look, in this order:**

1. the two books already used for this project, "Amiga Hardware ... auf einen Schlag" (1996) and "Amiga Intern" (1992). Neither has been checked for this yet;
2. other published books and magazine articles about the Amiga 1200;
3. prose articles and forum posts whose author says where the facts come from. A register list that was taken from an emulator or from Commodore's internal documents stays out;
4. a measurement by someone with a real Amiga 1200 (question Q15).

**Not used:**

- Commodore's specification of the gate array. It can be found on the web, but it is an internal document (decision D65).
- Source code of operating-system drivers for this port. It is not among the allowed sources.
- What Kickstart's code does with the port. Nothing learned from a run or a listing of the ROM is written down in this project.

Until points 1 to 3 have an allowed source, this way cannot be built. If they are found, it can be added beside the board later: everything outside the core stays the same.

## The shell: storing and playing

**Large files.** A floppy image is held in memory as a whole. A hard-disk image can be hundreds of megabytes, while a running session has to stay below 512 MB (PRD section 7.2). So:

- the image is stored in pieces, and the core is given only the sectors that it asks for, with a cache;
- if a sector is not there yet, emulated time stands still until it is. The game does not notice, and the run stays repeatable;
- importing reads the file in pieces too, also from an RP9 package, which is a ZIP archive;
- the storage screen (DATA-6) shows how much an image takes, and an import that will not fit is refused before it begins.

IndexedDB, which the app uses today, and the browser's private file system are both candidates. The choice waits for the result of the Safari storage test (question Q3) and for a measurement.

**Changes.** As for floppies (DISK-3), the imported image is never changed. Changed sectors are stored beside it, "restore original disk" discards them, and the file of saves holds only them (decision D58).

**Save states.** A state names the image by checksum and holds the sectors that differ from it, as it does for floppy tracks today. Loading a state takes the hard disk back to that moment too (decision D59). A game that has written a lot makes states large. If that turns out to matter, states can share changed sectors instead of each holding all of them.

**Safe leaving.** A file system writes some time after the program does: WHDLoad's documentation speaks of one to three seconds. Leaving a game keeps the resume point (SAVE-3), which holds the machine and the disk together, so nothing is lost there. "Reset" and "start from the beginning" should wait until the disk has been quiet for a few seconds, or warn.

**Light.** The Amiga 1200 has a hard-disk light. It joins the lights of the floppy drives (DISK-4).

## What the user can play

### Hard-disk images

A bootable HDF becomes one entry in the library and starts like a game. It brings its own system files. Ramona ships none.

### RP9 packages with a hard disk

RetroPlatform's description names HDF as the preferred format for hard disks in a package, and the manifest lists them as `harddrive`. Ramona already recognises such packages and leaves them out (LIB-17). With hard disks it takes the images in the order of the package, together with the title, the machine and the picture. The manifest also has an element for memory, which decides whether fast memory is added. Packages that expect system files from the Amiga Forever installation are reported as such.

### WHDLoad packages

This is the largest part, and comes last. From WHDLoad's documentation:

- It needs Kickstart 2.0 or newer. The Amiga 1200 has that.
- Each game states how much chip memory and how much other memory it needs. Examples on its pages range from 512 KB of each to 2 MB of chip memory with 4 MB of other memory. The Amiga 1200 preset has 2 MB of chip memory and nothing else, so **fast memory is a precondition**.
- Some games also need an image of an original Kickstart, such as 1.3, in `DEVS:Kickstarts`, with a matching `.RTB` file. The user has to supply both. Ramona could put a Kickstart from its own ROM store there.
- It keeps what a game writes in memory until the user leaves the game with the quit key. **A player who closes the tab instead would find no save on the disk**; only the resume point has it. Its option `NoWriteCache` writes at once, and Ramona should set it.
- The quit key needs a 68010 or better for many games. The Amiga 1200 has that.

To start such a package, a bootable volume with WHDLoad on it has to be there. There are two ways: the user supplies one, for example a system image from Amiga Forever, or Ramona makes a small volume from the user's own files. The first is simpler and comes first. The second needs code that writes a hard-disk file system; the code that formats blank floppies is a start.

The packages are usually LhA archives. Unpacking needs either a library under a permissive licence or code of our own.

Before this part starts, the licence of WHDLoad is read. Ramona does not ship it in any case.

## Order of the work

| Step | Delivers | Done when |
|---|---|---|
| H0 | Autoconfig and fast memory for the Amiga 1200 (MACH-7, part of 1.0) | A test program finds the memory where autoconfig put it |
| H1 | Board, boot ROM and driver, tried with the native runner | A test image of our own is found, mounted, read and written; the owner's Kickstart 3.1 starts from the owner's own HDF |
| H2 | Storage, import of HDF files, changes, save states, light | An image of 500 MB is played within the memory limit; after the app is closed, what was written is still there |
| H3 | RP9 packages with a hard disk | The owner's packages start with one click |
| H4 | WHDLoad packages | An agreed list of games plays correctly (PRD section 11.1) |
| Later | The IDE port, if allowed sources turn up | Kickstart's own driver starts from the same images |

H1 answers the biggest question, whether the board works with Kickstart 3.1, and needs nothing from the shell. It goes first after 1.0.

## Tests

- **In public CI:** autoconfig, the controller and the driver, with programs and disk images that are made by the tests themselves. The driver needs an operating system around it, so its parts are tested one by one, against small stand-ins for the system functions it calls.
- **On the owner's machine only:** starting from a hard disk with a real Kickstart, RP9 packages and WHDLoad games. Nothing from those runs goes into the repository.
- **Damaged input:** an HDF is untrusted. A list of partitions that runs in a circle, sizes that do not fit and wrong checksums must give a message and never hang the app.

## Requirements in draft

They move to section 6 of the PRD, with numbers and priorities, when the milestone starts.

- An Amiga 1200 can have at least two hard disks.
- HDF files with and without an RDB are imported, and so are RP9 packages with a hard disk.
- What is written to a hard disk is kept; the imported image is never changed; the original can be restored.
- Save states, the resume point and the file of saves cover hard disks.
- An image too large for the browser's storage is refused with a clear message before anything is stored.
- WHDLoad packages start with one click once the user has supplied what they need, and the app names what is missing.
- A bootable floppy in DF0 still starts first, so that nothing changes for floppy games.

## Sources

| | Source | Used for | State |
|---|---|---|---|
| S1 | "Amiga ROM Kernel Reference Manual: Libraries" (Commodore), chapter on the expansion library; [current edition in the AmigaOS documentation wiki](https://wiki.amigaos.net/wiki/Expansion_Library) of Hyperion Entertainment | Autoconfig, boot ROMs, registering partitions, RDB | Read in the wiki |
| S2 | "Amiga ROM Kernel Reference Manual: Devices", third edition (Commodore, 1991), chapter on the SCSI device; [current edition](https://wiki.amigaos.net/wiki/SCSI_Device) | How a driver uses the RDB, loading file systems, order of starting, boot priorities | Read in the wiki |
| S3 | "Amiga Hardware Reference Manual", third edition (Commodore, 1991), appendix K | Autoconfig on the side of the hardware, address space | To be read in full before H0 |
| S4 | Amiga 1200 schematics (Commodore, 1992), revision 1, sheets 11 to 13 | Wiring of the drive, the gate array and the expansion connector | Read |
| S5 | "AT Attachment Interface for Disk Drives" (ATA-1), ANSI X3.221-1994 | Registers and commands of the drive, for the IDE port only | Not read yet |
| S6 | [RetroPlatform: RP9 format](https://www.retroplatform.com/kb/15-122) and [XML schema](https://www.retroplatform.com/xsd/rp9.xsd) | Hard disks in packages | Read |
| S7 | WHDLoad: [requirements](https://www.whdload.de/docs/en/need.html), [options](https://www.whdload.de/docs/en/opt.html), and the pages of single games | What WHDLoad needs, how it writes | Read in part |
