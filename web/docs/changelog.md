# What's new

Versions before 1.0 are previews: expect things that do not work, and save states that a later version cannot load.

## Version 0.1.2

Nothing in the app has changed. This version checks that an update keeps your ROMs and games.

## Version 0.1.1

Corrections, most of them for saves and for the library.

- An exported file of saves can always be imported again. If something cannot be put in the file, Ramona says so.
- Two disks of a file of saves no longer end up on one disk of the library.
- If you remove a game and keep its saves, the disks it saved on come back with it when you import it again. The "Storage" view lists them until then. This holds for games removed from this version on.
- Ramona can be open in two tabs: they no longer overwrite each other's library.
- "Undo load" works only in the game the load was in, and no longer replaces the machine of another one.
- When there is too little memory for a file, the machine goes on and only the file is refused.
- On the first visit, "Ready for offline use" is true for the page that is open, too.
- AltGr types characters instead of opening the overlay or saving.
- Disk images with names in the old character set of ZIP archives show them correctly, and damaged or hostile archives no longer hold up the page.
- Keys, joysticks and buttons that are held stay held when the machine is turned off and on.
- The Amiga itself: notes begin without a small click, the right edge of an NTSC picture is even, very short raster lines no longer stop the picture, and two errors of the Amiga 1200's processor are gone.
- A disk image saved while the disk is in the drive no longer has sectors that a game has replaced by a format of its own.

## Version 0.1.0

The first public preview. Only a few games have been tried on it so far.

- An Amiga 500 with 256 or 512 KB of chip memory, up to 1.5 MB of slow memory, PAL or NTSC, and up to four disk drives. It starts from a Kickstart ROM that you add.
- An Amiga 500 Plus with the Enhanced Chip Set and 1 MB of chip memory, for a Kickstart 2.04 that you add. A game can be tried on the other machine with one button. Its battery-backed clock shows the date and the time of your computer.
- A first version of the Amiga 1200 with the AGA chips and 2 MB of chip memory, for a Kickstart 3.1 that you add. It is little tried, and has no hard disk and no card slot.
- Fast loading from disks, switched on for each game by itself.
- The machine at twice or four times its speed, without sound, for long loading and waiting. Every game starts at the speed of a real Amiga.
- Disks to save on: formatted, with a name of your choice, or blank.
- A library for your games: import ADF and ADZ files, ZIP archives, RP9 packages with floppy disks, and whole folders. What a game writes to its disks is stored beside the image you imported.
- Entries of your own: save the setup of the Machine view as a new entry, mark favourites, write a note for a game, and choose its picture from any save, from the screen or from a file.
- Save states: quick save, named slots, and a resume point that is written when you leave a game. Saves can be exported to a file, and Ramona reminds you when several are in no file; the reminder can be switched off.
- An overlay over the picture, also in full screen, with pause, saves, disks, sound and settings.
- The picture without its border, or with it, in the right proportions, and interlaced pictures put together from both fields.
- Keyboard, mouse, a joystick from the keyboard in several layouts, and gamepads. Each game remembers what is in the two ports, and "up" can be on a key or a button of its own. Games that use a second fire button have one, on the End key and on the shoulder buttons of a gamepad. A gamepad also moves the mouse with its right stick, and its start button opens the overlay, which it then works, so that a game can be played without the keyboard. The buttons of a PlayStation controller go by their own names. Control profiles have a view of their own, "Profiles": they say what each part of a gamepad does, which keys are the joystick, and which keys stand for other keys of the Amiga. A few come with Ramona, you can make your own, and each controller port of a game has one. "Controls" in the overlay shows how the game is controlled. Amiga keys below the picture for what a browser keeps for itself.
- The lights of the disk drives are visible in full screen too, below the picture.
- A picture can be saved to a file with "Save a screenshot".
- ROM files can be dropped on any view. If a game lacks its Kickstart, "Play" shows which file is missing.
- A ROM that Ramona does not know can be kept and chosen by hand.
- Ramona can be installed as an app. Help says how, and what is different in Safari.
- If stored games, ROMs or saves have gone from the browser, Ramona says which.
- Everything works with no network after the first visit, and nothing is sent anywhere.
- A newer version is looked for in the background and starts when you agree, or the next time you open Ramona.
