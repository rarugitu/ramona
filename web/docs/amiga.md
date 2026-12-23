# About the Amiga

For anyone who never had an Amiga: the machines that Ramona plays, what their lights and plugs were for, and a little history.

## The machines Ramona has

The Amiga was a family of home computers made by Commodore from 1985 to 1994. Ramona has three of them.

| Machine | Came out | Processor | Chipset | Memory in Ramona |
|---|---|---|---|---|
| Amiga 500 | 1987 | 68000, about 7 MHz | OCS | 512 KB chip memory and 512 KB slow memory |
| Amiga 500 Plus | 1991 | 68000, about 7 MHz | ECS | 1 MB chip memory |
| Amiga 1200 | 1992 | 68EC020, about 14 MHz | AGA | 2 MB chip memory |

**The Amiga 500** was the Amiga that most families had, above all in Europe: a keyboard with the whole computer inside, plugged into a television or a monitor. Its graphics and stereo sound were far ahead of most home computers of the time, and it became one of the great game machines. Most owners added 512 KB of memory to the 512 KB it came with, because many games needed it. Ramona's Amiga 500 has that extra memory as standard.

**The Amiga 500 Plus** looks the same. Inside it has the newer ECS chips, 1 MB of chip memory, a battery-backed clock and Kickstart 2.04. It was sold only for a short time. A few older games do not run on it, which is why Ramona starts games on the Amiga 500 first.

**The Amiga 1200** came in a slimmer case, with a faster processor and the AGA chips, which show up to 256 colours at once instead of 32. Games made for it are often marked "AGA" or "A1200". It had room for a small hard disk inside and a card slot on the side. Ramona's Amiga 1200 has neither.

The [Machine view](view:machine) shows which machine a game uses, and "Choosing a machine" in the help says when to pick which.

## Lights and switches

### The power light

At the top right of the case, the Amiga has a power light. It is lit while the machine is on.

On the Amiga 1200, and on all but the earliest Amiga 500 boards, this light has a second job. The sound passes through a filter that softens the high notes, and programs can switch it off. Commodore's Amiga Hardware Reference Manual says that one control bit does both things: it bypasses the filter and "controls the brightness" of the power light. The Amiga 1200 schematics show the same. So on a real Amiga:

- **Bright light:** the filter is on. This is the normal state.
- **Dim light:** a program has switched the filter off, and the sound is brighter and sharper. Some games and music programs do this on purpose.

The [Machine view](view:machine) shows the power light with one of three words:

- **on:** the machine is running, and the light is bright.
- **dim:** the machine is running, and a program has switched the filter off.
- **off:** the machine is not running.

Ramona shows the light as the machine sets it. Ramona's sound does not change with it, because Ramona does not apply this filter.

### The other lights

- **The drive light,** next to the power light, is lit while the disk drive reads or writes: never take a disk out then. Ramona shows a light for each drive below the picture and on the Machine view.
- **The Caps Lock light** is in the Caps Lock key. It is lit while Caps Lock is on, and it blinks if the keyboard finds a fault when the machine starts. Ramona does not show it.
- **The hard-disk light** of the Amiga 1200 is lit while its hard disk is busy. Ramona has no hard disk, so it has no such light.

### Power and reset

All three machines have a separate power supply, a box on a cable, and the on/off switch is on that box. In Ramona, "Start" on the Machine view does the same.

There is no reset button. To restart the machine you hold **Ctrl and both Amiga keys** together. Ramona has a shortcut for this in the [keyboard map](#keyboard).

### Plugs and slots

- **Mouse and joystick ports:** two 9-pin sockets at the back. Port 1 usually has the mouse, port 2 the joystick.
- **External floppy port:** for extra disk drives.
- **Parallel port:** mostly for printers, also for sound samplers.
- **Serial port:** for modems, MIDI interfaces and other devices.
- **Video:** an RGB socket for a monitor. The Amiga 500 needed an adapter for a colour television; the Amiga 1200 has an aerial socket for one.
- **Audio:** two sockets, left and right, for stereo sound.
- **Trapdoor:** a flap underneath for memory cards, and on the Amiga 1200 also for cards with a faster processor. The Amiga 500 has another expansion connector on its left side, behind a cover.
- **Amiga 1200 only:** a card slot on the left side, and a connector inside for a small hard disk.

Ramona has the mouse and joystick ports, up to four disk drives, and the memory of each machine. It has no hard disk and no card slot, and nothing is connected to the parallel and serial ports.

## ROM, Kickstart, Workbench and ADF

**A ROM** (read-only memory) is a chip whose contents were fixed at the factory. It keeps them without power.

**Kickstart** is the start-up software of the Amiga, kept in a ROM inside the machine. It also holds the core of the Amiga's system: running several programs at once, graphics, windows and disks. When you switch on, Kickstart checks the machine and then shows a picture of its own that asks for a disk. The very first Amiga, the Amiga 1000, still loaded its Kickstart from a floppy disk at every start.

**Workbench** is the Amiga's desktop: windows, icons, drawers for files, and a mouse pointer. It comes on a floppy disk and starts from there. Its version goes with the Kickstart: 1.3 for the Amiga 500, 2.04 for the Amiga 500 Plus, 3.0 or 3.1 for the Amiga 1200.

**Compared with a computer today:** a modern computer has a small start-up program in a chip and its whole operating system on its drive. On the Amiga, much of the operating system is in the chip.

**Why games do not need Workbench:** when a disk is in the first drive (DF0), Kickstart starts it directly. Most games came on their own disks, started straight from them and took over the whole machine. Workbench was for programs and for your own files.

Ramona includes no Kickstart. You bring your own, for example from Amiga Forever, which Cloanto sells with licensed Kickstart ROMs. Check the agreement that came with your file. The [ROM guide](#rom-guide) says which file goes with which machine, and you add it on the [ROMs view](view:roms).

**An ADF file** is an image of an Amiga floppy disk: everything on the disk, in one file. A standard Amiga disk holds 880 KB, so most ADF files have exactly that size. An **ADZ** file is a compressed ADF, and a **ZIP** archive can hold several ADF files. Ramona reads all three on the [Library view](view:library).

## The keyboards

On all three machines the keyboard is part of the computer: the computer is inside the keyboard case. The Amiga 500 and the Amiga 500 Plus have the same case and keyboard. The Amiga 1200 has a lower case and a keyboard of its own.

The layout is the same on all three:

- **Ten function keys,** F1 to F10, in a row at the top, with Esc at the left.
- **Del and Help,** two keys of their own above the four arrow keys.
- **Two Amiga keys,** one on each side of the space bar. Programs use them for shortcuts, and Ctrl with both Amiga keys restarts the machine.
- **A numeric keypad** on the right.
- **International keyboards** have two keys more than the American ones: one beside the left Shift key and one beside Return, with the letters or signs of each country.

Ramona's [keyboard map](#keyboard) shows the keyboard of the Amiga 500. A key of your keyboard acts as the Amiga key in the same place, and the same map works for all three machines.

## What you could connect

**The mouse.** Every Amiga computer came with a two-button mouse, and Workbench needs it. Many games are played with it, above all puzzle, strategy and adventure games. Ramona has the mouse.

**The joystick.** The most common game controller, with the same 9-pin plug as Atari and Commodore 64 joysticks. It is digital: it knows the directions and the fire button, not how far the stick is pushed. Ramona has the joystick, played with the keyboard or a gamepad.

**A second joystick.** Two players could each have a joystick, one in place of the mouse. Sports and racing games were loved for that.

**The CD32 pad.** The game pad of the Amiga CD32, with more buttons. Some games on the computers use it too. Uncommon.

**Paddles and analog joysticks,** which say how far they are turned or pushed. Rare.

**Light pens and light guns,** which tell the machine where on the screen they point. Rare.

**Four-player adapters.** A small plug for the parallel port with two more joystick sockets. Only a few games used one.

**External floppy drives.** Very common. A second drive saves swapping disks, and up to four drives can be connected. Ramona has up to four drives.

**Memory expansions.** Very common, above all the half-megabyte card for the trapdoor of the Amiga 500. Ramona gives each machine its memory.

**Hard disks and accelerators** (cards with a faster processor). Common with serious users, rarer with players. Ramona has neither.

**Printers, modems and MIDI interfaces.** Printers went on the parallel port, modems and MIDI interfaces for music keyboards on the serial port. Fairly common; many musicians used Amigas. Ramona has none of them.

**Genlocks, video digitisers and sound samplers.** A genlock puts Amiga pictures over a video, for example titles on a home video, which made the Amiga popular for video work. Digitisers and samplers turn pictures from a camera, or sound, into files. Ramona has none of them.

## OCS, ECS, AGA, CD32 and friends

**A chipset** is the group of custom chips that does the Amiga's graphics, sound and disk work, so that the processor does not have to. They share part of the memory, the chip memory, with the processor. There are three:

- **Agnus** (on the Amiga 1200: **Alice**) fetches the data for the picture, the sound and the disk from memory, and contains the Copper and the Blitter.
- **Denise** (on the Amiga 1200: **Lisa**) turns that data into the picture, with its colours and its moving objects (sprites).
- **Paula** plays the four sound channels and reads and writes the disk.

**The Copper** is a tiny helper processor that changes the chips' settings at chosen points of the picture, for example a different colour on every line. **The Blitter** copies and combines blocks of picture data very quickly, and draws lines and fills shapes.

There were three generations:

- **OCS** (Original Chip Set), from 1985: up to 32 colours at once out of 4096, more in special modes. The Amiga 500.
- **ECS** (Enhanced Chip Set), from about 1990: more chip memory and finer picture modes, used more by programs than by games. The Amiga 500 Plus.
- **AGA** (Advanced Graphics Architecture), from 1992: up to 256 colours at once out of more than 16 million. The Amiga 1200.

**The CDTV** (1991) was an Amiga 500 in a living-room case with a CD drive and a remote control. **The Amiga CD32** (1993) was a games console with a CD drive, built like an Amiga 1200. Ramona has neither.

**The 68000** is the Motorola processor of the first Amigas: 32 bits inside, 16 bits to memory. **The 68EC020** is a lower-cost version of Motorola's faster 68020, used in the Amiga 1200 and the CD32.

## A short history

- **1982:** A small company in California, soon called Amiga Corporation, starts work on a new computer. Its chips are designed by a team led by Jay Miner.
- **1984:** Commodore buys Amiga Corporation.
- **1985:** The Amiga 1000 is presented in New York in July.
- **1987:** The Amiga 500 for homes and the Amiga 2000 for offices and studios. The Amiga 500 becomes the best-selling Amiga by far.
- **1990:** The Amiga 3000.
- **1991:** The Amiga 500 Plus and the CDTV.
- **1992:** The Amiga 600, the Amiga 1200 and the Amiga 4000.
- **1993:** The Amiga CD32, Commodore's last Amiga.
- **1994:** Commodore goes bankrupt in April.

Since then, the Amiga's name, rights and software have passed through several companies, among them Escom in 1995 and Gateway 2000 in 1997. Today Cloanto sells Amiga Forever, which includes licensed Kickstart ROMs and Workbench disks, and Hyperion Entertainment publishes newer versions of AmigaOS.

## Are the schematics open?

Commodore printed the schematics of its machines, the drawings of how the parts are wired, in its service manuals and technical documentation, and scans are easy to find today. They are still copyrighted works of Commodore, though, and were never released under an open-source licence.

Ramona uses published documentation, schematics included, as a source of facts only: what is connected to what, and how the machine behaves. Ramona's code is written from scratch and copies none of it.

## Further reading

The published books and manuals that Ramona's authors used. Most are long out of print.

**From Commodore**

- **Amiga Hardware Reference Manual,** third edition (Commodore-Amiga, Addison-Wesley, 1991). The custom chips, the ports and the keyboard. Ramona's main source.
- **Amiga ROM Kernel Reference Manual: Devices,** third edition (Commodore-Amiga, Addison-Wesley, 1991). How the system uses disks and other devices.
- **The AmigaDOS Manual,** third edition (Commodore-Amiga, Bantam, 1991). How AmigaDOS stores files on a disk.
- **Service Manual A500 Plus** (Commodore, 1991). The Amiga 500 Plus and its memory card, with the schematic of the board.
- **Amiga 1200 schematics** (Commodore, 1992). How the Amiga 1200 is wired.

**Books**

- **Amiga Disk Drives Inside and Out,** by Grote, Gelfand and Abraham (Abacus, 1988). Amiga floppy disks and how data is written on them.
- **Amiga Intern,** by Kuhnert, Maelger and Schemmel (Abacus, 1992). The system and the hardware, for programmers.
- **Amiga Hardware ... auf einen Schlag,** by J. Schimanski (1996, in German). A thick hardware book, one of the few printed sources on the AGA chips.
- **Amiga Spiele selber programmieren, Band 2,** by Niki Laber (Verlag Gabriele Lechner, 1996, in German). Writing games, with examples for the AGA chips.

**From Hyperion Entertainment**

- **Native Developer Kit 3.2.** The include files and notes for programmers of today's AmigaOS: names and addresses of the AGA registers.

**From the chip makers**

- **M68000 8-/16-/32-Bit Microprocessors User's Manual,** ninth edition (Motorola, 1993), and the **MC68000 data sheet** (Motorola, 1983). The Amiga 500's processor, down to the time each instruction takes.
- **M68000 Family Programmer's Reference Manual** (Motorola, 1992). Every instruction of the 68000 family.
- **MC68020/MC68EC020 Microprocessors User's Manual,** first edition (Motorola, 1992). The Amiga 1200's processor.
- **1982 MOS Technology Data Catalog** (MOS Technology, 1982). The data sheet of the 6526, from which the Amiga's 8520 port and timer chips were derived.
- **MSM6242B data sheet** (OKI Semiconductor, 2002). The clock chip of the Amiga 500 Plus.

**Shared by programmers**

- **How to Code,** issue 7 (1993). A text that Amiga demo programmers shared freely, with notes on the AGA chips.
