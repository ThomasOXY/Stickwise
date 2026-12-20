// Entering and leaving the Set Mix studio: the app's menus and deck go away
// and the window goes full screen; leaving puts both back as they were.
// Enter and exit run one after the other, so quick toggles cannot leave the
// window full screen without the studio (or the other way round).

import { getCurrentWindow } from "@tauri-apps/api/window";
import { app } from "./state.svelte";

let wasFullscreen: boolean | null = null;
let queue: Promise<void> = Promise.resolve();

function run(job: () => Promise<void>) {
  queue = queue.then(job, job);
  return queue;
}

export function enterStudio() {
  if (app.studio) return queue;
  app.studio = true;
  return run(async () => {
    if (!app.studio) return; // left again before this ran
    try {
      const w = getCurrentWindow();
      wasFullscreen = await w.isFullscreen();
      if (!app.studio) return;
      if (!wasFullscreen) await w.setFullscreen(true);
      app.studioWindowed = false;
    } catch {
      wasFullscreen = null; // not allowed: stay windowed
      app.studioWindowed = true;
    }
  });
}

export function exitStudio() {
  if (!app.studio) return queue;
  app.studio = false;
  return run(async () => {
    if (app.studio) return; // entered again before this ran
    try {
      if (wasFullscreen === false) await getCurrentWindow().setFullscreen(false);
    } catch {
      // nothing to restore
    }
    wasFullscreen = null;
    app.studioWindowed = false;
  });
}
