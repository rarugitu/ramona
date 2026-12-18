# ROM guide

Which Kickstart ROM Ramona needs for which machine, where those files are in Amiga Forever, what the AROS ROM is, and what to do when a file is not recognised.

> **Ramona is not built yet.** This guide describes ROM setup as specified in the [product requirements](PRD.md), so that the files can be prepared and the app built to match. Points still to be checked against a real Amiga Forever installation are listed under [Verification status](#verification-status).

Ramona ships no ROM. Kickstart ROMs are copyrighted, so you supply your own: from [Amiga Forever](https://www.amigaforever.com/), or read out of an Amiga you own. The free [AROS ROM](#aros-rom) can stand in for a Kickstart. Ramona never sends your files anywhere; they stay in your browser's storage on your device.

> **Your decision.** This guide only documents which file is what. Ramona does not judge whether your use of a ROM is covered by its licence: that is for you to check or decide. For Amiga Forever, Cloanto's knowledge base says that use of its ROM files outside Amiga Forever is subject to its licence agreement, describes the agreement as allowing emulation use on two systems where the software is installed, and tells readers to check the agreement for details. This guide is not legal advice.

## The short version

| To play | You need | File in Amiga Forever |
|---|---|---|
| Amiga 500 games | Kickstart 1.3 | `amiga-os-130.rom` |
| Amiga 1200 (AGA) games | Kickstart 3.1 for the A1200 | `amiga-os-310-a1200.rom` |
| Either, if your ROMs are encoded | The key file | `rom.key` |

All three are in the same folder: `Amiga Files/Shared/rom`.

**The easy way:** drag that whole `rom` folder onto Ramona. It picks out what it can use, tells you which machines are now ready, and ignores everything else. File names do not matter to Ramona: it recognises ROMs by their content.

**No Kickstart at hand?** Ramona also recognises the free [AROS ROM](#aros-rom). It is a substitute: games are tested with the original Kickstarts.

## Where the files are in Amiga Forever

Amiga Forever keeps everything in one folder called **Amiga Files**. The ROMs are in its `Shared/rom` subfolder.

| Where you are | How to get there |
|---|---|
| In the Amiga Forever player | Menu **File**, then **Open Folder**, then **Amiga Files**. Go into `Shared`, then `rom`. |
| On Windows, in Explorer | `%AMIGAFOREVERDATA%\Shared\rom`, which is typically `C:\Users\Public\Documents\Amiga Files\Shared\rom`. |
| On the CD, DVD or disc image | The same `Amiga Files` folder is at the top level of the medium (Amiga Forever 2008 and newer). |
| On an Amiga Forever CD from before 2008 | The folder is called `Emulation` instead of `Amiga Files`. |

Not in the installer: Cloanto states that the Windows installer file cannot be unpacked to get at the ROMs. Amiga Forever has to be installed and started once.

**On a Mac.** Amiga Forever is a Windows product. Either copy the `rom` folder from a Windows computer or virtual machine where Amiga Forever is installed, or open the Amiga Forever disc image and take the folder from there.

## What is in the `rom` folder

The Plus Edition contains more than 30 ROM files. Ramona needs two of them, and can use three more. The names follow one pattern:

```
amiga-<type>-<version>-<machine>.rom
```

| Part | Meaning | Examples |
|---|---|---|
| type | `os` is a Kickstart ROM. `boot` is a boot ROM. `crt` is a cartridge. | `amiga-os-130.rom`, `amiga-boot-a1000.rom` |
| version | Three digits. | `130` is 1.3, `204` is 2.04, `310` is 3.1 |
| machine | The model a ROM was built for. **No machine part means the general version for the 68000 models:** Amiga 500, 500 Plus and 2000. | `a1200`, `a4000`, `a600`, `cd32`, `cdtv` |
| `-ext` at the end | An extended ROM, used by the CDTV and CD32. | `amiga-os-310-cd32-ext.rom` |

What to do with each kind:

| Files | For Ramona |
|---|---|
| The five files in the table under [Which ROM goes with which machine](#which-rom-goes-with-which-machine) | Used. Add them. |
| Other `amiga-os-*.rom` files: Kickstarts for the A600, A1000, A3000, A4000, CDTV and CD32, and Cloanto's own "3.X" ROMs | Recognised and set aside. Ramona 1.0 does not emulate those machines. |
| The AROS ROM: two files with a build date where the version would be, the second ending in `-ext.rom` | Used together. See [AROS ROM](#aros-rom). |
| `amiga-boot-*.rom`, `amiga-crt-*.rom` and the `-ext.rom` files for the CDTV and CD32 | Ignored. |
| `rom.key` | Add it if it is there. It is needed only for encoded ROMs. |

Adding everything does no harm.

## Folders you do not need

| Folder | Contents | Why not |
|---|---|---|
| `Shared/adf` | Workbench and other system disks | Games on floppy start without them |
| `Shared/hdf`, `Shared/dir` | Hard-disk images and folders | Ramona 1.0 runs floppy games only |
| `Titles/Games`, `Titles/Demoscene`, `Titles/Applications` | One `.rp9` package per title | Ramona 1.0 does not read RP9 packages; support is planned afterwards |

## Which edition has which ROMs

| Amiga Forever edition | Kickstart ROMs included | Enough for |
|---|---|---|
| Value | 1.1, 1.2 and 1.3 | Amiga 500 |
| Plus | All versions | Amiga 500, Amiga 500 Plus, Amiga 1200 |
| Premium | Same as Plus | Same as Plus |

For Amiga 1200 games you need the Plus or Premium edition.

## Which ROM goes with which machine

Sizes and checksums are from Cloanto's published list of Kickstart versions.

| Ramona machine | Kickstart | Revision | Size in bytes | Amiga Forever file | CRC-32 | Role |
|---|---|---|---|---|---|---|
| **Amiga 500** | 1.3 | 34.005 | 262,144 | `amiga-os-130.rom` | `C4F0F55F` or `E0F37258` | Required. The default for this machine. |
| Amiga 500 | 1.2 | 33.180 | 262,144 | `amiga-os-120.rom` | `A6CE1636` | Optional. For a few early games that fail on 1.3. |
| **Amiga 500 Plus** | 2.04 | 37.175 | 524,288 | `amiga-os-204.rom` (name by the pattern) | `C3BDB240` | Required for this machine. |
| **Amiga 1200** | 3.1 | 40.068 | 524,288 | `amiga-os-310-a1200.rom` | `1483A091` | Required. The default for this machine. |
| Amiga 1200 | 3.0 | 39.106 | 524,288 | `amiga-os-300-a1200.rom` (name by the pattern) | `6C9B07D2` | Accepted in place of 3.1. |

Things to know:

- **There are two good Kickstart 1.3 images.** Amiga Forever has shipped both: the original for the Amiga 500 and 2000 (`C4F0F55F`), and a later corrected one first made for the Amiga 3000 (`E0F37258`). Ramona accepts either as Kickstart 1.3.
- **Revision numbers are written two ways.** 34.005 and 34.5 are the same revision, as are 40.068 and 40.68.
- **For the Amiga 1200, use the ROM marked `a1200`.** ROMs older than 3.0 do not support the AGA chipset, and the 3.x ROMs for the A3000 and A4000 are built for different hardware.
- **The "3.X" ROMs are not used.** They are Cloanto's own later versions, and the 512 KB ones expect part of the system to be loaded from disk.

## Which Kickstart a game wants

Ramona chooses the machine, and with it the Kickstart, for each game. If you ever need to choose by hand, this is the rule of thumb:

| Game | Machine | Kickstart |
|---|---|---|
| Most Amiga 500 games, roughly 1987 to 1992 | Amiga 500 | 1.3 |
| A few very early games | Amiga 500 | 1.2 |
| Later games that ask for 1 MB of chip memory or Kickstart 2 | Amiga 500 Plus | 2.04 |
| Games marked AGA or "A1200" | Amiga 1200 | 3.1 |

Many older games do not run on Kickstart 2 or 3. That is why each generation has its own machine and its own ROM, and why having only the newest ROM is not enough.

## AROS ROM

AROS is a free, open-source re-implementation of the AmigaOS programming interface. Its version for the Amiga includes a replacement for the Kickstart ROM. AROS is published by its project under the AROS Public License. You can use it in place of a Kickstart: Ramona recognises it when you add it, and never ships it.

| Where it comes from | What the files are called |
|---|---|
| The AROS project's builds for the Amiga | `aros-amiga-m68k-rom.bin` for the main ROM and `aros-amiga-m68k-ext.bin` for the extension ROM (names to be confirmed) |
| Amiga Forever, in `Shared/rom`, if your edition includes it | Two files named by the usual pattern, with the build date (year, month, day) where the version would be. The second one ends in `-ext.rom`. |

Things to know:

- **It is two files.** The code does not fit into one ROM, so there is a main ROM and an extension ROM. Add both together.
- **It is not the original.** A game that runs with the original Kickstart may not run with AROS. Ramona's game list is tested with the original Kickstarts only.
- **It needs more memory.** For the first release of this Kickstart replacement, in 2011, the requirement was given as 2 MB of chip memory and 1 MB of fast memory. A standard Amiga 500 has less.
- **Builds have dates, not versions.** There is no checksum table for AROS in this guide. Ramona identifies an AROS ROM from its content.
- **Its licence** is the AROS Public License. As with every ROM, whether your use is covered is for you to check.

## Encoded ROMs and `rom.key`

Amiga Forever can store its ROM files in an encoded form. An encoded file can only be used together with the file `rom.key`, which sits in the same folder as the ROMs.

- **Which editions.** According to Cloanto, the Plus Edition installs ROMs that are not encoded and need no key, while the free Express Edition uses encoded ROMs until it is registered or upgraded. Earlier releases shipped encoded ROMs. Cloanto's page does not say which form the Value Edition has.
- **How to tell.** An encoded ROM starts with the text `AMIROMTYPE1`. In Terminal on a Mac: `head -c 11 amiga-os-130.rom; echo`
- **What to do.** If there is a `rom.key` in the folder, add it together with the ROMs. Ramona decodes them on your device. If an encoded ROM arrives without its key, Ramona says so and names the file.

## Checking your files

You can check a ROM file by comparing its CRC-32 checksum with the table above.

- **In Amiga Forever:** menu **Help**, then **Developer**, then **Write Log File**. The report lists the installed ROM files with their checksums.
- **On a Mac, in Terminal:** `crc32 amiga-os-130.rom` (if your Mac has this command).

An encoded file never matches: the checksums are for the decoded content.

The full reference, with every known Kickstart version, is Cloanto's [AmigaOS "Kickstart" ROM versions](https://cloanto.com/amiga/roms/).

## If Ramona does not recognise a file

| What Ramona says | What it means | What to do |
|---|---|---|
| "Encoded ROM, key missing" | The file starts with `AMIROMTYPE1` and no `rom.key` was added. | Add `rom.key` from the same folder. |
| "ROM for another machine" | A valid Kickstart, but for a model that Ramona does not emulate. | Add the file named in the table for the machine you want. |
| "Unrecognised ROM" | It looks like a ROM, but its checksum is not in the table. It may be a modified or damaged copy, or a version not yet in the table. | Check it as described above. You can still choose it from the machine view, at your own discretion. |
| "Not a ROM" | Wrong size or content. | Nothing; the file is ignored. |

If a file from a current Amiga Forever installation is not recognised, please report it with the checksum that Ramona shows. No ROM content is needed for the report.

## Other legal sources

- **Your own Amiga.** A Kickstart can be read out of a real machine with a small transfer program and used with emulators.
- **AROS.** Free, from the AROS project. See [AROS ROM](#aros-rom).
- **Other licensed releases.** Newer Kickstart versions sold by their rights holders may be added to the table later. Ramona 1.0 is tested with 1.3 and 3.1.

Ramona does not link to ROM downloads and cannot help with files from unlicensed sources.

## Verification status

This guide was written before the app exists and without access to an Amiga Forever installation.

Confirmed from the published documentation listed under [Sources](#sources):

- The location of the ROM folder, the menu path to it, and that the installer file cannot be unpacked.
- The naming pattern, and the file names `amiga-os-130.rom`, `amiga-os-310-a1200.rom` and `amiga-os-120.rom`.
- Revisions, sizes and CRC-32 checksums, and that each listed ROM has shipped in Amiga Forever.
- That `rom.key` sits beside the ROMs, that encoded ROMs start with `AMIROMTYPE1`, and which editions use encoding.
- Which Kickstart versions the Value Edition contains.
- That the AROS ROM comes as a main ROM and an extension ROM, and that Amiga Forever names such files with a build date.
- The licence of AROS, and the memory requirement given for its 2011 release.

Still to be confirmed against a real installation (question Q4 in the [PRD](PRD.md#142-open-questions)):

- The names marked "name by the pattern".
- Which of the two Kickstart 1.3 images carries the name `amiga-os-130.rom` in a current release.
- Whether the ROMs of the owner's edition and version are encoded.
- The simplest route for Mac users.
- The names of the two AROS files in the AROS project's own builds, their exact names in Amiga Forever, and which editions include them.
- Whether Ramona will decode encoded ROMs at all (question Q13 in the PRD).

## Sources

In line with the project's [clean-room rule](../CONTRIBUTING.md), this guide uses no material from GPL-licensed emulator projects.

Cloanto and Amiga Forever knowledge base:

- [Location of ROM and operating system files](https://www.amigaforever.com/kb/15-110)
- [Structure and names of emulation and system files](https://www.amigaforever.com/kb/15-101)
- [ROM and operating system files in Amiga Forever](https://www.amigaforever.com/kb/13-114)
- [Use of ROM and operating system files provided in Amiga Forever](https://www.amigaforever.com/kb/13-145)
- [Location of the `rom.key` file](https://www.amigaforever.com/kb/16-128)
- [Model-specific ROM differences](https://www.amigaforever.com/kb/15-127)
- [AmigaOS "Kickstart" ROM versions](https://cloanto.com/amiga/roms/), with the [note on the two 1.3 images](https://cloanto.com/amiga/roms/notes/e0f37258.html)

Other:

- [WHDLoad requirements](https://www.whdload.de/docs/en/need.html), which lists Amiga Forever's ROM file names
- Wikipedia on the [AROS Research Operating System](https://en.wikipedia.org/wiki/AROS_Research_Operating_System) and the [AROS Public License](https://en.wikipedia.org/wiki/AROS_Public_License)
