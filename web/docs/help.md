# Help pages

## Getting started

1. Add a Kickstart ROM on the [ROMs view](view:roms). The Kickstart is the start-up software of the Amiga. Ramona does not include one. The [ROM guide](#rom-guide) says which file goes with which machine, and where Amiga Forever keeps it.
2. Add your games on the [Library view](view:library): choose disk images, or drop files or a whole folder on the page.
3. Press "Play". The picture opens on the [Machine view](view:machine). Click it, and the keyboard and the mouse belong to the machine.
4. To leave, press "Quit to the library". Ramona remembers where you were, and the game then offers "Continue".

To see whether a Kickstart works, no disk is needed: press "Start" on the Machine view with empty drives. After a few seconds the Kickstart shows its own picture, which asks for a disk.

Old games can contain flashing images and patterns. If you are sensitive to them, take care: Ramona shows what the game draws and does not soften it.

## Installing Ramona

Ramona works in a browser tab, and installing it is optional. An installed Ramona has its own icon and its own window without the browser's bars, and it starts without a network like the page does.

- **Chrome:** press the install button at the right end of the address bar, or open Chrome's menu and choose "Install page as app" under "Cast, save and share". Other browsers that are built like Chrome have a similar entry in their menu. The app uses the same storage as the tab: your ROMs, games and saves are there.
- **Safari on a Mac:** choose "Add to Dock" in the File menu. It needs macOS Sonoma or later.

**In Safari the app in the Dock has its own storage.** It does not receive what Ramona stored in a Safari tab: ROMs and games have to be added again in the app. So if you want Ramona in the Dock, add it there first and your files afterwards. Saves can be carried over: "Export saves" on the [Storage view](view:storage) of the tab, then "Import saves" in the app.

To remove the app, use the browser's own way of removing web apps. If you are asked whether to delete its data as well, that means your ROMs, games and saves: export the saves first if you want to keep them.

## Choosing a machine

Ramona has an Amiga 500, an Amiga 500 Plus and an Amiga 1200.

- Games start on the Amiga 500. If one does not start or does not look right, "Try it on the Amiga 500 Plus" below the picture starts it on the other machine, and the library remembers that. The offer is there when the Kickstart of the other machine is stored. The machine of a game is in its details too.
- The Amiga 500 Plus needs Kickstart 2.04. The [ROM guide](#rom-guide) names the file.
- The Amiga 500 Plus has a battery-backed clock. It has the date and the time of your computer. The Amiga 500 has no clock.
- The Amiga 1200 is for games marked AGA or "A1200". It needs Kickstart 3.1. It is new and little tried: expect games that do not work yet. It has no hard disk and no card slot.
- The finest pictures of the Amiga 500 Plus and the Amiga 1200 (Super High Resolution) are shown with two pixels as one. Pictures for special monitors are cut to the size of a television picture.

## Importing games

Ramona reads ADF files, which are images of Amiga disks, ADZ files, which are compressed ADF files, ZIP archives that contain ADF files, and RP9 packages. Other formats are left out, and the report after an import says which files and why.

An RP9 package comes from Amiga Forever and holds one title. Ramona takes its floppy disks, and, if the package has them, its title, its machine and its picture. Many RP9 titles are on a hard disk instead, which Ramona does not have: those are left out, and the report says so.

An ADF file holds the ordinary data of a disk and nothing else. Many original games came on disks with a copy protection that an ADF cannot hold, so an image made from such a disk may not start, or may stop later. IPF files do hold it, and Ramona does not read them yet. If a game fails, try another image of it before you blame the machine.

- The disks of one game are put together by their file names, such as "Game (Disk 1 of 2).adf". If that goes wrong, open the details of a game: disks can be moved, split off, and games merged.
- Ramona keeps copies in this browser. Your own files are not changed and are not needed again.
- What a game writes to a disk is stored beside the image, and the image stays as it was. "Restore original disk" deletes what was written.
- Each game remembers its own machine, Kickstart, memory, drives and controls. They are in the details of the game.

## Disks to save on

Some games want a separate disk to save on. Open the details of the game and go to "A disk to save on". There are two kinds:

- **A formatted disk** is ready for use: it is empty, and it has the name you give it. Take it for the Workbench and for games that save ordinary files. The name can have up to 30 characters, and none of : / # ?
- **A blank disk** has nothing on it, like a disk fresh from the box. Take it for a game that formats its save disk itself. If a game or the Workbench says that the disk is not a DOS disk, it wants a formatted one.

During play, put the disk into a drive under "Disks" in the overlay when the game asks for it. "Download as ADF" saves the whole disk as a file, and "Export saves" includes it.

## Fast loading

Ramona loads as slowly as a real machine. "Fast loading from disks" makes the waiting shorter: while the machine reads a disk, it runs as fast as your device can. It is off until you switch it on, for each game by itself: in the details of the game, under "Sound, controls and picture" on the Machine view, or under "Settings" in the overlay, also during play.

- While the machine loads, everything in it runs fast. Music sounds hurried and broken, and animation and clocks in the game run ahead.
- The speed below the picture shows how fast it is, and goes back to about 100 % when loading is over.
- Switch it off for a game that loads while you play, because the game then speeds up under your hands, and for one that stops or goes wrong while loading.

## Faster than a real Amiga

"Speed 1×" on the Machine view and in the overlay runs the machine at twice or four times the speed of a real one, for long loading and waiting. Each press goes on to the next speed, and after 4× comes 1× again. The [keyboard map](#keyboard) has a shortcut for it as well.

- Everything in the machine runs faster: music, animation, clocks in the game, and your opponents too.
- Above 1× there is no sound.
- A device that is not fast enough runs the machine as fast as it can. The speed below the picture says how fast that is.
- Every game starts at 1×, also when you continue it. The speed is not remembered.

## Smooth movement

The picture of a European Amiga changes 50 times a second, and most screens show 60 pictures a second. So every few pictures one is shown for longer, and smooth scrolling can look slightly uneven. Nothing is wrong with the game or with your computer: Ramona keeps the speed and the sound right and accepts this. On a screen that can be set to 50 or 100 Hz the movement is even.

## Your library

Press "Details" on a game for everything about it.

- **Picture:** a game shows the picture of its latest save. Under "Details" you can choose the picture of another save, or a picture file of your own, and go back to the automatic one. During play, "Use the picture on the screen" under "Saves" takes what you see.
- **Favourites and notes:** mark a game with "Favourite", and "Show favourites only" hides the rest. Your note for a game, such as which key starts it, is found by the search and shown under "Controls" during play.
- **A setup of your own:** "Save this setup" at the end of the [Machine view](view:machine) makes a new entry of the machine, the controls and the disks in the first two drives as they are now. The new entry has disks of its own, so the two do not mix.
- **Screenshots:** "Save a screenshot" above the picture, and under "Saves" in the overlay, saves the picture as a PNG file.

## Unrecognised ROMs

If a file looks like a Kickstart ROM and Ramona does not know it, the report on the [ROMs view](view:roms) shows its size and its SHA-1 checksum. You can keep it, and then choose it under "Kickstart" on the Machine view or in the details of a game. Ramona never chooses such a ROM by itself, and cannot say whether a machine works with it.

## Controls

- The mouse is in port 1 and the joystick in port 2, both at once. "Controller port 1" and "Controller port 2" under "Sound, controls and picture" change that: each port can have the mouse, nothing, or a joystick with a profile. "Port 2 is played with" says whether that joystick is the keyboard, a gamepad, or both.
- Click the picture to play with the mouse. Esc gives the mouse back, and does not reach the game then. To send Esc to the game all the same, use its shortcut in the [keyboard map](#keyboard) or the button "Esc" of "Show Amiga keys below the picture". A game that needs no mouse can have "Nothing" in port 1: then the picture does not take the mouse at all.
- The joystick is on the arrow keys with the space bar as the fire button. Other layouts, and keys of your own choice, are in a profile.
- A gamepad is the joystick too. Connect it and press one of its buttons: browsers report a gamepad only then.
- A profile says what a gamepad and the keyboard do. "Automatic" suits most games. There are ready ones for platform games, for games played with the mouse, for pinball games on the keyboard, and for two joysticks in one gamepad. You make your own on the [Profiles view](view:profiles).
- Many games jump with "up". "One more key for up" puts it on a key of your choice, and a button of the gamepad can be "up" as well.
- Some games use a second fire button. It is on the End key and on the two shoulder buttons of a gamepad. If your keyboard has no End key, or another key is handier, "Key for the second fire button" changes it. The four buttons on the right of a gamepad all stay the ordinary fire button.
- A gamepad moves the mouse too: the right stick is the pointer, the left trigger the left mouse button and the right trigger the right one. In a profile of your own you can set "Right stick" to "Nothing" for games that need no mouse, and "Speed of the mouse" makes the pointer slower or faster.
- You can play without the keyboard. The start button of a gamepad (Options on a PlayStation controller, Menu or Start on others) opens the overlay. The directional pad or the left stick then moves from button to button, the lower button (A or cross) chooses, and the right button (B or circle) goes back, as Esc does. The start button leads back to the game. While the overlay has the gamepad, the game gets none of its buttons.
- A PlayStation controller works in every browser through the standard layout. With one connected, Ramona names its buttons as the controller does: cross, circle, square, triangle, L1, R1, L2, R2, Create, L3 and R3. Its touchpad, light bar and motion sensors are not used: browsers do not pass them to a page.
- A game remembers its controls. "Controls" in the overlay shows how the game you play is controlled now.
- During play, move the pointer to the lower part of the picture, or touch the picture, for the overlay with pause, saves, disks and settings.
- The lights below the picture show which disk drive is working, in full screen too.

The [keyboard map and the shortcuts](#keyboard) have a section of their own.

## Profiles

The [Profiles view](view:profiles) lists your profiles and the ones that come with Ramona. Those of Ramona stay as they are: "Make a copy to change" gives you one of your own. "New profile" starts like "Standard". Every change is stored at once and counts in every game that uses the profile, also in the one that is on.

- **Gamepad:** each button, the directional pad and both sticks can be the joystick, the mouse, a key of the Amiga such as F1, or nothing. "Each direction on its own" turns the directional pad or a stick into four buttons. Press something on the gamepad and its line is marked.
- **Joystick on the keyboard:** the keys that are the joystick, one more key for "up", and the key for the second fire button.
- **Key mapping:** "Add a key", press a key of your keyboard, and choose the Amiga key it stands for. "Nothing" switches the key off.
- **Automatic choice:** a profile can be the one that "Automatic" means for the keyboard, for PlayStation controllers or for other gamepads.

Choose the profile for "Controller port 1" and "Controller port 2" on the Machine view, or in the details of a game, which then remembers it. "Two joysticks in one gamepad" uses both ports, so the mouse is not connected then.

## Troubleshooting

**The machine shows its Kickstart picture and not the game.** The disk is not in DF0, or the machine cannot start from it. Put in the first disk of the game on the Machine view, and reset.

**A game starts and then stops or looks wrong.** Ramona is a preview and does not run everything. Some things are worth a try: the other machine, the other television standard, another amount of memory, or a single disk drive. All of them are set on the Machine view while the machine is off.

**There is no sound.** Browsers allow sound only after a click or a key press on the page: click the picture. Then look at "Mute" and the volume on the Machine view. Above 1× there is no sound: "Speed" goes back to 1× after 4×.

**The keyboard does nothing.** Click the picture: the machine has the keyboard only while the picture is marked with a frame. Arrow keys and space bar belong to the joystick until you turn the joystick keys off.

**A key does not arrive.** Some keys belong to the browser or the system. The [keyboard map](#keyboard) shows a shortcut for them, and "Show Amiga keys below the picture" offers them as buttons.

**Music and animation run too fast while a game loads.** "Fast loading from disks" is on for this game. The section "Fast loading" above says where to switch it off.

**It runs too slowly.** The speed is shown below the picture. Close other busy tabs and programs, and keep the device out of its energy-saving mode.

**Games or saves are gone.** They are kept in this browser, on this device, for this address. A private window, another browser and another device each have a storage of their own. The [Storage view](view:storage) says whether the browser has agreed to keep the data, and "Export saves" makes a copy outside the browser.

- If Ramona finds that something is missing, it says at the next start what it was. If the browser cleared everything, nothing is left that could tell, and the library is simply empty.
- Add the Kickstart again, then import the same disk images again. Saves that are still in the browser return to their games.
- If you have an exported file, use "Import saves" on the Storage view.
- Ramona reminds you in the library when several saves are in no exported file. The Storage view has the switch for it.

**Something else is wrong.** "Copy diagnostics" on this page copies a text that helps with a report. Nothing is sent by itself.

## Legal notes

- Ramona contains no Kickstart, no Workbench and no game, and links to none.
- The Kickstart ROMs are copyrighted software. The [ROM guide](#rom-guide) says which file is which. Whether you may use a file here depends on the agreement it came with: please check it. Ramona cannot judge that for you.
- The same holds for games and other disks: import only files that you have the right to use. What you import is your own decision.
- Ramona is not affiliated with, or endorsed by, the owners of the Amiga trademarks, Cloanto or Hyperion Entertainment.
