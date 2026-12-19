// The picture of a game in the library (requirement LIB-12).
//
// Without a choice, the picture of the latest saved state stands for the
// game, so it follows the play. The user can choose a picture instead: the
// machine's picture of this moment, or the picture of any saved state. The
// choice is a copy with a place of its own in the storage (`game-pictures`
// in `database.ts`): it stays when the state is saved over or deleted, and
// it goes with its game.
//
// A cover from a picture file of the user's (LIB-16) takes the same place.
//
// The file of exported saves does not hold it: that file holds saves, and
// the picture belongs to the entry in the library, like its title. The
// pictures of the states are in the file with their states, so the
// automatic picture comes back with an import.

import { gameById, setGamePicture } from './library.ts';
import type { StoredGame } from './library-model.ts';
import { sessionOwner, statePicture, stateRecords } from './saves.ts';
import type { StateRecord } from './saves-model.ts';
import { encodePicture, makeCover, makePicture } from './state-picture.ts';
import { texts } from './texts.ts';

/** One field of the machine's picture: four bytes per pixel. */
export interface Field {
  pixels: ArrayBuffer;
  width: number;
  height: number;
}

/** What the Machine view's screen can give. */
export interface PictureSource {
  /** The latest field, or `null` while the machine is off. */
  field(): Field | null;
  /** The picture as it is shown, or `null` while the machine is off. */
  picture(): HTMLCanvasElement | null;
}

let source: PictureSource | null = null;

/** The Machine view says here where the picture on the screen comes from. */
export function setPictureSource(screen: PictureSource): void {
  source = screen;
}

/** The game whose picture can be chosen during play: the one the session belongs to, or `null`. */
export function pictureGame(): StoredGame | null {
  return gameById(sessionOwner());
}

/** "Use this picture" during play: the picture on the screen stands for the game. */
export async function useScreenPicture(): Promise<boolean> {
  const game = pictureGame();
  const field = source?.field() ?? null;
  if (game === null || field === null) return false;
  const data = await makePicture(field.pixels, field.width, field.height);
  return data !== null && setGamePicture(game.id, { data, kind: 'moment', state: null });
}

/** "Use this picture" on a saved state: its picture stands for its game. */
export async function useStatePicture(stateId: string): Promise<boolean> {
  const record = stateRecords.get().find((candidate) => candidate.id === stateId);
  const data = record === undefined ? null : await statePicture(stateId);
  if (record === undefined || data === null) return false;
  return setGamePicture(record.owner, { data, kind: 'moment', state: { id: record.id, createdAt: record.createdAt } });
}

/** A picture from a file of the user's stands for the game (requirement LIB-16). */
export async function useCover(gameId: string, file: File): Promise<boolean> {
  const data = await makeCover(file);
  return data !== null && setGamePicture(gameId, { data, kind: 'cover', state: null });
}

/** The picture on the screen as a PNG file with a name (requirement PLAY-9), or `null` while the machine is off. */
export async function screenshotFile(now: Date = new Date()): Promise<{ name: string; data: ArrayBuffer } | null> {
  const canvas = source?.picture() ?? null;
  const data = canvas === null ? null : await encodePicture(canvas);
  return data === null ? null : { name: texts.machine.screenshotName(pictureGame()?.title ?? null, now), data: data.buffer };
}

/** Back to the picture of the latest saved state. */
export function useAutomaticPicture(gameId: string): Promise<boolean> {
  return setGamePicture(gameId, null);
}

/** Whether the picture of this state, as it is now, is the one the user chose. */
export function isChosenState(game: StoredGame | null, record: Pick<StateRecord, 'id' | 'createdAt'>): boolean {
  const state = game?.picture?.state ?? null;
  return state !== null && state.id === record.id && state.createdAt === record.createdAt;
}
