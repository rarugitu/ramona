# The file of saves

"Export saves" on the Storage view writes one file with everything that you made yourself in Ramona and that cannot be had again from your own files. "Import saves" reads such a file. This page describes the file, version 1 of its format, so that it can also be read with other tools.

## What is in the file, and what is not

The file holds:

- save states, with their pictures and names;
- resume points and quick saves, which are save states of a kind;
- what machines wrote to the disks of games;
- save disks: the disks to save on that were added to a game in Ramona, formatted or blank.

The file never holds a Kickstart ROM, and it never holds a disk image that you imported. A save state names its ROM and its disks by checksum. A disk of a game is in the file only as the sectors that the machine has written and that differ from the image you imported; the image itself is named by its SHA-256 checksum. To use the file you need the same disk images, and for a save state the same Kickstart, in the library of the Ramona that imports it.

The file also leaves out what belongs to the entry in the library and not to a save: the title you gave a game there (the file names its games only so that people can read the list), its settings, whether it is a favourite, your note, and the picture you chose for it. The pictures of the save states are in the file, so a game without a chosen picture shows the picture of its latest save again after an import. An import never replaces a picture you chose.

One file holds the saves of all games or of one game. Both have the same format.

## The container

The file is a ZIP archive of the simplest kind, written by Ramona's own writer: every entry is stored as it is, without compression. System tools open it, and the disk images and pictures in it can be used directly.

Ramona itself reads only what it writes. An archive is refused as a whole if it has a compressed or encrypted entry, a ZIP64 record, a data descriptor, an extra field, a comment, bytes between or after its entries, an entry whose two headers disagree, a wrong CRC-32, a name used twice, or a file that the list of contents does not name. An archive that another tool has repacked is therefore usually refused. Names are UTF-8, use `/` between folders and have at most 200 bytes.

Limits that the reader applies before it reads the content: 1 GiB for the file, 20,000 entries, 16 MiB for the list of contents, 32 MiB for a save state, 512 KiB and 1024 by 1024 pixels for a picture, 901,120 bytes for a disk image.

## The entries

| Entry | Holds |
|---|---|
| `ramona-saves.json` | The list of contents. Everything else is found through it. |
| `README.txt` | A few sentences for someone who opens the archive. |
| `games/<n> <title>/<key> <name>.adf` | A save disk, as an ordinary ADF disk image of 901,120 bytes. |
| `games/<n> <title>/<key>.tracks` | The changed tracks of a disk, in the layout described below. |
| `games/<n> <title>/s<m>.state` | A save state. |
| `games/<n> <title>/s<m>.png` | The picture of that save state, a PNG file. |

The names of folders and files are for people. A reader goes by the list of contents, which names each file.

## The list of contents

`ramona-saves.json` is a JSON text in UTF-8:

```
{
  "format": "ramona-saves",
  "version": 1,
  "app": "0.0.0",
  "created": "2026-01-01T12:00:00.000Z",
  "games": [
    {
      "title": "The title of the game",
      "disks": [
        {
          "key": "d1",
          "name": "Disk 1.adf",
          "kind": "image",
          "sha256": "the SHA-256 of the imported disk image, 64 hexadecimal digits",
          "foreign": false,
          "adf": null,
          "tracks": "games/1 The title of the game/d1.tracks"
        },
        {
          "key": "d2",
          "name": "Save disk.adf",
          "kind": "save-disk",
          "sha256": null,
          "foreign": false,
          "adf": "games/1 The title of the game/d2 Save disk.adf",
          "tracks": null
        }
      ],
      "states": [
        {
          "kind": "slot",
          "name": "Slot 1",
          "created": "2026-01-01T11:58:00.000Z",
          "stateVersion": 1,
          "app": "0.0.0",
          "preset": "a500",
          "drives": 1,
          "rom": { "sha1": "40 hexadecimal digits", "crc32": "8 hexadecimal digits", "len": 262144, "name": "The name of the Kickstart" },
          "disks": [{ "drive": 0, "key": "d1", "crc32": "8 hexadecimal digits", "len": 901120, "stamp": "1:8 hexadecimal digits" }],
          "keys": [99, 100],
          "file": "games/1 The title of the game/s1.state",
          "picture": "games/1 The title of the game/s1.png"
        }
      ]
    }
  ]
}
```

- `format` is always `ramona-saves`. `version` is the version of this format. Ramona reads the version first and refuses a file of a version it does not know, before it looks at anything else.
- `app` is the version of Ramona that wrote the file, and `created` the time of writing.
- A game has a `title`, which is `null` for the save states of a machine that ran without a game, and for saves whose game was no longer in the library.
- A disk has a `key` that is unique in its game, and a `name`. Its `kind` is `image` for a disk that was imported and `save-disk` for a disk to save on that was made in Ramona, formatted or blank.
- A disk of the kind `image` has the `sha256` of the imported disk image and may have `tracks`. It never has an `adf`.
- A disk of the kind `save-disk` has an `adf`, and `tracks` only for tracks that an ADF file cannot hold. Its `sha256` is `null`.
- `foreign` is `true` for a disk that is listed only because a save state had it in a drive although it belongs to another game. Such a disk has no content in this game.
- A state has a `kind`: `slot`, `quick` or `resume`. A game has at most one `quick` and one `resume`, 101 states and 64 disks. `stateVersion` is the version of the save state format, `preset` the machine, `drives` the number of its disk drives.
- The `rom` of a state names the Kickstart: `sha1` is the checksum Ramona's library knows it by, `crc32` and `len` are what the save state itself records.
- The `disks` of a state list the drives that held a disk, each with the `key` of a disk of the same game and the CRC-32 and length of its image as the save state records them.
- The `stamp` of such a disk says in short which changed tracks Ramona had stored for the disk when the state was saved. It is the empty text if there were none, `null` if that is not known, and otherwise the number of changed tracks, a colon, and a CRC-32 as 8 hexadecimal digits. The CRC-32 runs over the changed tracks in rising order, each whole: first the 8 bytes with which its record of form 1 or 2 begins (see below), up to the count of bytes, and then its data of form 1 or 2. A track of which the file holds only the changed sectors is made whole with the imported image first. If the stamp equals the stamp of what is stored for the disk when the state is loaded, the load changes nothing on the disk, and Ramona loads without asking.
- The `keys` of a state are the raw key codes (0 to 127) of the keys that were held down on the emulated keyboard when the state was saved. A quick save by shortcut is made with Control and Alt held. After loading, Ramona lets go of those that the user does not hold.

A game that is larger than that is in the list more than once, with the same title, and each time with the disks that its states there need. The same disk image is then named each time, and its changed tracks stand with the first. A save disk is repeated whole. An import puts all of it with the same game.

Importing matches a game by the SHA-256 checksums of its disk images, never by its title.

## Changed tracks

A disk has 160 tracks: 80 cylinders with two sides each. Track number = cylinder × 2 + side.

A `.tracks` file holds the tracks of one disk that differ from the imported image. Numbers are little-endian. It starts with:

| Bytes | Holds |
|---|---|
| 8 | the letters `RAMONATR` |
| 4 | the version of this layout: 2 |
| 4 | the number of records that follow |

Then one record per track, in rising order of track, each track at most once:

| Bytes | Holds |
|---|---|
| 2 | the track, 0 to 159 |
| 1 | the form: 1 for a whole track of sectors, 2 for bit cells, 3 for the changed sectors of a track |
| 1 | zero |
| 4 | form 1: zero; form 2: how many bit cells there are, at most 200,000, and none for a track without any; form 3: which sectors follow, as bits: bit 0 for the first sector of the track, up to bit 10 for the last |
| 4 | the number of bytes that follow |
| … | the data |

Changed sectors (form 3) are the sectors that the third field names, 512 bytes each, in rising order. Sector number s of a track stands in an ADF file at the offset track × 5,632 + s × 512. A whole track of sectors (form 1) is 5,632 bytes: its 11 sectors, exactly as they stand in an ADF file at the offset track × 5,632. A track of bit cells (form 2) is a track that is not in the standard format, as some games write for their own saves or as copy protection: the cells as they lie on the track, the first one in the top bit of the first byte.

To get the disk as the game left it, take the imported image and replace the sectors that the file holds. Tracks of bit cells have no place in an ADF file.

Version 1 of this layout had no form 3: it held every changed track of sectors whole. Ramona still reads it. A version of Ramona that knows only version 1 refuses a file with version 2 and says that it is too new.

## What is stored in which form, and why

**Save disks are whole ADF files.** A save disk was made in Ramona, so everything on it is yours, and an ADF file is the form that other programs can use. If a game wrote a track in a format of its own to a save disk, the ADF file has zeroes there and the track is in a `.tracks` file beside it.

**Disks of games are changed sectors only.** A disk of a game is mostly the game, and the game is not yours to pass on in a file of saves. The machine writes a disk track by track, so Ramona compares each written track with the image you imported and puts only the sectors that differ into the file. It needs the imported image to become a disk again.

Two cases are different. A track that is not in the standard format has no sectors to compare, so it is stored whole, as bit cells. And if you removed a game from the library but kept what it wrote, its image is gone and nothing tells which sectors differ: such tracks are stored whole, as form 1.

**Save states are Ramona's own.** A `.state` file is the state of the emulated machine in the format of Ramona's emulation core, with a version number and a checksum of its own. It is of use only to Ramona, and during the previews before version 1.0 a later version of Ramona may refuse it. A save state holds the memory of the machine at that moment, which includes whatever the game had loaded into it. It also holds, whole, the tracks that the machine had written to the disks in its drives.

## What importing does

- Ramona reads and checks the whole file first. If anything is wrong, nothing is imported. Otherwise everything is stored in one step.
- Each game of the file is matched to a game of the library by the checksums of its disk images.
- Nothing that is already there is overwritten. What is identical is not stored twice. A save state that differs from the ones a game has is added as a slot, marked as imported. Changed tracks that differ from what a disk already holds become a second disk of the game with the same image, with "imported" in its name, so that both remain.
- Saves whose game is not in the library are listed and kept. They go to their game by themselves when its disk images are imported. The save disks of a game that you removed while you kept its saves wait in the same way, and are in an exported file until then. Sectors that the file does not hold are taken from those images then.
