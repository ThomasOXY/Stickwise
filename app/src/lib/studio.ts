// Entering and leaving the Set Mix studio: the app's menus and deck go away
// and the window goes full screen; leaving puts both back as they were.

import { getCurrentWindow } from "@tauri-apps/api/window";
import { app } from "./state.svelte";

let wasFullscreen: boolean | null = null;

export async function enterStudio() {
  if (app.studio) return;
  app.studio = true;
  try {
    const w = getCurrentWindow();
    wasFullscreen = await w.isFullscreen();
    if (!wasFullscreen) await w.setFullscreen(true);
  } catch {
    wasFullscreen = null; // not in Tauri (or not allowed): stay windowed
  }
}

export async function exitStudio() {
  if (!app.studio) return;
  app.studio = false;
  try {
    if (wasFullscreen === false) await getCurrentWindow().setFullscreen(false);
  } catch {
    // nothing to restore
  }
  wasFullscreen = null;
}
