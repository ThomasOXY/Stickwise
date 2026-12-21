import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { num } from "./format";
import { gridBeats, normalize, type Grid } from "./grid";
import { t } from "./i18n.svelte";
import {
  api,
  libApi,
  structureApi,
  type Cue,
  type CueSummary,
  type JobEvent,
  type LibraryData,
  type MirrorRequest,
  type OfferRequest,
  type PairRequest,
  type PaletteColor,
  type Playlist,
  type SmartCue,
  type StickData,
  type StickInfo,
  type Track,
  type TrackDetail,
  type VerifyResult,
} from "./api";
import { aiPlan } from "./aiPlan";

export type Selection =
  | { kind: "all" }
  | { kind: "playlist"; id: number }
  | { kind: "history"; id: number }
  | { kind: "player"; player: string };

export type View = "tracks" | "health" | "planner";

/** Where the app is working: the library on this Mac, or a stick. */
export type Source = "library" | "stick";

/** The track loaded on the deck and where it comes from. It stays loaded
 *  (and keeps playing) when the app switches between library and stick. */
export interface DeckTrack {
  track: Track;
  source: Source;
  stickPath: string | null;
}

class AppState {
  source = $state<Source>("library");
  sticks = $state<StickInfo[]>([]);
  stickPath = $state<string | null>(null);
  data = $state<StickData | null>(null);
  library = $state<LibraryData | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);

  selection = $state<Selection | null>(null);
  view = $state<View>("tracks");
  playlistFilter = $state("");
  trackFilter = $state("");

  verify = $state<VerifyResult | null>(null);
  verifying = $state(false);
  verifyProgress = $state<[number, number]>([0, 0]);

  cues = $state<Record<number, CueSummary["hot"]>>({});
  /** Memory cue count per track, for the table. */
  memCount = $state<Record<number, number>>({});
  selectedTrack = $state<number | null>(null);
  /** Tracks selected in the table (several with ⌘/⇧), for the assistant. */
  selectedIds = $state<number[]>([]);
  deck = $state<DeckTrack | null>(null);
  detailOpen = $state(false);
  // Raw: its waveforms are read per pixel; through a deep proxy that is far slower.
  detail = $state.raw<TrackDetail | null>(null);

  jobs = $state<JobEvent[]>([]);
  exportOpen = $state(false);
  syncOpen = $state(false);
  /** Player settings sheet: `undefined` closed, `null` the DJ's profile, else a stick path. */
  /** The stick whose My Settings are open; the DJ's own are in the Settings window. */
  settingsFor = $state<string | undefined>(undefined);
  formatOpen = $state(false);
  /** Sync with Stickwise on other Macs. */
  peerOpen = $state(false);
  /** The playlist the Share sheet is open for. */
  cloudFor = $state<number | null>(null);
  /** Playlists to send, chosen before the sync sheet opened (from a playlist's menu). */
  peerSendPreset = $state<number[] | null>(null);
  /** Another Mac asks to pair, waiting for the DJ's answer. */
  pairRequest = $state<PairRequest | null>(null);
  /** Another Mac offers playlists, waiting for the DJ's answer. */
  offerRequest = $state<OfferRequest | null>(null);
  /** A mirror this Mac started, waiting for the DJ to look over the changes. */
  mirrorRequest = $state<MirrorRequest | null>(null);
  /** Full-screen tool launcher. */
  toolsOpen = $state(false);
  /** The jobs panel from the rail. */
  jobsOpen = $state(false);
  importing = $state(false);
  /** Files dragged in from Finder: over the window, and the playlist they would join. */
  fileDrag = $state(false);
  fileTarget = $state<number | null>(null);
  /** Drops waiting for the one being read. */
  private dropQueue: [string[], number | null][] = [];
  /** Folders dropped from Finder being read into the library. */
  addingFolders = $state(false);
  /** Playlist being renamed in the tree. */
  renaming = $state<number | null>(null);

  /** Stick tracks with cue edits not yet written to the stick. */
  pending = $state<Set<number>>(new Set());
  palette = $state<PaletteColor[]>([]);
  quantize = $state(localStorage.getItem("quantize") !== "off");
  writeOpen = $state(false);
  /** The Set Mix studio is open: full screen, without the app's menus and deck. */
  studio = $state(false);
  /** The studio could not go full screen: leave room for the window buttons. */
  studioWindowed = $state(false);
  /** Smart Cue suggestions for the selected track, shown on the waveform. */
  smart = $state<SmartCue[] | null>(null);
  smartOpen = $state(false);
  /** Beat grid edit mode on the deck, and its click track. */
  gridOpen = $state(false);
  metronome = $state(false);
  private gridUndo: { trackId: number; grid: Grid }[] = [];
  private gridSave: ReturnType<typeof setTimeout> | undefined;
  /** CUE-DETR sidecar installed, and which tracks it has analysed. */
  aiInstalled = $state(false);
  aiAnalyzed = $state<Set<number>>(new Set());
  aiJob = $state<number | null>(null);
  /** Own analysis running, and tracks waiting for the next round. */
  analyzeJob = $state<number | null>(null);
  notice = $state<string | null>(null);
  private undoStack: { trackId: number; cues: Cue[] }[] = [];

  isLibrary = $derived(this.source === "library");
  /** The deck's track comes from what is open now. */
  deckHere = $derived(
    !!this.deck && this.deck.source === this.source && (this.isLibrary || this.deck.stickPath === this.stickPath),
  );
  trackById = $derived(new Map((this.data?.tracks ?? []).map((t) => [t.id, t])));

  /** Track id → "error" | "warning" from the last health check. */
  status = $derived.by(() => {
    const m = new Map<number, "error" | "warning">();
    for (const i of this.verify?.issues ?? []) {
      if (i.severity === "error" || !m.has(i.trackId)) m.set(i.trackId, i.severity);
    }
    return m;
  });

  formatOverride = $derived.by(() => {
    const m = new Map<number, string>();
    for (const i of this.verify?.issues ?? []) {
      if (i.kind === "float") m.set(i.trackId, "WAV 32f");
      if (i.kind === "broken-tag") m.set(i.trackId, "MP3 tag");
    }
    return m;
  });

  errorTracks = $derived(new Set((this.verify?.issues ?? []).filter((i) => i.severity === "error").map((i) => i.trackId)));

  currentPlaylist = $derived.by((): Playlist | undefined => {
    const s = this.selection;
    return s?.kind === "playlist" ? this.data?.playlists.find((p) => p.id === s.id) : undefined;
  });

  currentTrackIds = $derived.by((): number[] => {
    const s = this.selection;
    const d = this.data;
    if (!s || !d) return [];
    if (s.kind === "all") return d.tracks.map((t) => t.id);
    if (s.kind === "playlist") return d.playlists.find((p) => p.id === s.id)?.trackIds ?? [];
    if (s.kind === "history") return d.history.find((p) => p.id === s.id)?.trackIds ?? [];
    return this.verify?.players.find((p) => p.player === s.player)?.unplayable ?? [];
  });

  currentTracks = $derived.by((): Track[] => {
    const q = this.trackFilter.trim().toLowerCase();
    return this.currentTrackIds
      .map((id) => this.trackById.get(id))
      .filter((t): t is Track => !!t)
      .filter((t) => !q || `${t.title} ${t.artist} ${t.album} ${t.genre}`.toLowerCase().includes(q));
  });

  currentTitle = $derived.by(() => {
    const s = this.selection;
    if (!s || !this.data) return "";
    if (s.kind === "all") return t("shell.allLibrary");
    if (s.kind === "playlist") return this.data.playlists.find((p) => p.id === s.id)?.name ?? "";
    if (s.kind === "history") return this.data.history.find((p) => p.id === s.id)?.name ?? "";
    return t("shell.notOnPlayer", { player: s.player });
  });

  /**
   * The playlist under a Finder drag (physical pixels from Tauri): a row of
   * the tree, or the open playlist when over its tracks. Rows of a stick are
   * not library playlists: then it all goes to the top.
   */
  private fileTargetAt(pos: { x: number; y: number }): number | null {
    if (!this.isLibrary) return null;
    const dpr = window.devicePixelRatio || 1;
    const el = document.elementFromPoint(pos.x / dpr, pos.y / dpr);
    const row = el?.closest<HTMLElement>("[data-pid]")?.dataset.pid;
    if (row) return Number(row);
    return el?.closest("[data-tracks]") ? (this.currentPlaylist?.id ?? null) : null;
  }

  async init() {
    await getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      // Drags inside the app carry no files and are left to the page.
      if (p.type === "enter") {
        this.fileDrag = p.paths.length > 0;
        if (this.fileDrag) this.fileTarget = this.fileTargetAt(p.position);
      } else if (p.type === "over") {
        if (this.fileDrag) this.fileTarget = this.fileTargetAt(p.position);
      } else if (p.type === "drop") {
        const target = this.fileTargetAt(p.position);
        this.fileDrag = false;
        this.fileTarget = null;
        if (p.paths.length) this.addFolders(p.paths, target);
      } else {
        this.fileDrag = false;
        this.fileTarget = null;
      }
    });
    await listen<[number, number]>("verify-progress", (e) => (this.verifyProgress = e.payload));
    await listen<JobEvent>("job", (e) => {
      const i = this.jobs.findIndex((j) => j.id === e.payload.id);
      if (i >= 0) this.jobs[i] = e.payload;
      else this.jobs.push(e.payload);
      if (e.payload.id === this.aiJob && e.payload.state !== "running") this.aiFinished(e.payload);
      if (e.payload.id === this.analyzeJob && e.payload.state !== "running") this.analyzeFinished(e.payload);
    });
    await listen<PairRequest>("peer-pair-request", (e) => (this.pairRequest = e.payload));
    await listen<number>("peer-pair-gone", (e) => {
      if (this.pairRequest?.request === e.payload) this.pairRequest = null;
    });
    await listen<OfferRequest>("peer-offer", (e) => (this.offerRequest = e.payload));
    await listen<number>("peer-offer-gone", (e) => {
      if (this.offerRequest?.request === e.payload) this.offerRequest = null;
    });
    await listen<MirrorRequest>("peer-mirror-preview", (e) => (this.mirrorRequest = e.payload));
    await listen<number>("peer-mirror-gone", (e) => {
      if (this.mirrorRequest?.request === e.payload) this.mirrorRequest = null;
    });
    await listen("library-changed", () => this.reloadLibrary());
    this.palette = await api.cuePalette();
    await this.openLibrary();
    await this.refreshSticks();
    setInterval(() => this.refreshSticks(), 2500);
  }

  async refreshSticks() {
    try {
      const list = await api.listSticks();
      this.sticks = list;
      const deckPath = this.deck?.stickPath;
      if (deckPath && !list.some((s) => s.path === deckPath)) this.unloadDeck();
      if (this.source === "stick" && this.stickPath && !list.some((s) => s.path === this.stickPath)) {
        await this.openLibrary();
      }
    } catch (e) {
      this.error = String(e);
    }
  }

  private reset() {
    this.data = null;
    this.verify = null;
    this.selection = null;
    this.cues = {};
    // The deck (its detail, Smart Cue and undo) stays loaded.
    this.detailOpen = false;
    this.selectedTrack = null;
    this.aiAnalyzed = new Set();
    this.view = "tracks";
  }

  /** After a source opened: the deck's track is selected again if it is from here. */
  private reselectDeck() {
    if (this.deckHere && this.deck) this.selectedTrack = this.deck.track.id;
  }

  private unloadDeck() {
    this.deck = null;
    this.detail = null;
    this.smart = null;
    this.smartOpen = false;
    this.undoStack = [];
  }

  /** The library as the same shape the stick views use. */
  private libraryView(d: LibraryData): StickData {
    return {
      info: { path: "library", name: t("shell.libraryName"), totalBytes: 0, freeBytes: 0, filesystem: "" },
      playlists: d.playlists,
      history: [],
      tracks: d.tracks,
      problems: [],
    };
  }

  async openLibrary() {
    this.source = "library";
    this.stickPath = null;
    this.reset();
    this.loading = true;
    try {
      await this.reloadLibrary();
      const firstSet = this.data?.playlists.find((p) => p.isSet);
      this.select(firstSet ? { kind: "playlist", id: firstSet.id } : { kind: "all" });
      this.reselectDeck();
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  }

  /** Re-read the library, keeping the selection. */
  async reloadLibrary() {
    const d = await libApi.data();
    this.library = d;
    if (this.source === "library") {
      this.data = this.libraryView(d);
      if (this.selection?.kind === "playlist" && !d.playlists.some((p) => this.selection?.kind === "playlist" && p.id === this.selection.id)) {
        this.selection = { kind: "all" };
      }
    }
  }

  async open(path: string) {
    if (this.source === "stick" && this.stickPath === path && this.data) return;
    this.source = "stick";
    this.reset();
    this.stickPath = path;
    this.loading = true;
    this.error = null;
    try {
      this.data = await api.openStick(path);
      const first = this.sortedChildren(0).find((p) => !p.isFolder) ?? this.data.playlists.find((p) => !p.isFolder);
      if (first) this.select({ kind: "playlist", id: first.id });
      this.reselectDeck();
      this.loadPending();
      this.runVerify();
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  }

  // ---- library editing ------------------------------------------------

  async importRekordbox(source: string) {
    this.importing = true;
    try {
      const r = await libApi.import(source);
      await this.reloadLibrary();
      this.cues = {};
      this.loadCues(this.currentTrackIds);
      this.notice = [
        t("shell.notice.rekordboxImported", {
          added: num(r.tracksAdded),
          updated: num(r.tracksUpdated),
          playlists: num(r.playlists),
          cues: num(r.cues),
        }),
        r.cuesKept ? t("shell.notice.rekordboxCuesKept", { count: r.cuesKept }) : "",
        r.playlistsKept ? t("shell.notice.rekordboxPlaylistsKept", { count: r.playlistsKept }) : "",
      ]
        .filter(Boolean)
        .join(" ");
    } catch (e) {
      this.error = String(e);
    } finally {
      this.importing = false;
    }
  }

  /**
   * Folders (and audio files) dropped from Finder: each folder becomes a
   * playlist of its name. Dropped on a folder they go inside it; loose
   * files dropped on a playlist are added to it.
   */
  async addFolders(paths: string[], target: number | null) {
    if (paths.length === 0) return;
    if (this.addingFolders) {
      this.dropQueue.push([paths, target]);
      return;
    }
    this.addingFolders = true;
    try {
      if (!this.isLibrary) await this.openLibrary();
      const dest = target != null ? this.library?.playlists.find((p) => p.id === target) : undefined;
      const parent = dest ? (dest.isFolder ? dest.id : dest.parentId) : 0;
      const playlist = dest && !dest.isFolder ? dest.id : null;
      const r = await libApi.addFolders(paths, parent, playlist);
      await this.reloadLibrary();
      const show = r.firstPlaylist ?? (r.loose.length && playlist != null ? playlist : null);
      if (show != null) this.select({ kind: "playlist", id: show });
      else if (r.loose.length) this.select({ kind: "all" });
      const lists = r.playlistsCreated + r.playlistsUpdated;
      const parts = [
        lists ? t("shell.notice.foldersPlaylists", { count: r.playlistsCreated }) : "",
        lists && r.playlistsUpdated ? t("shell.notice.foldersPlaylistsUpdated", { count: r.playlistsUpdated }) : "",
        r.tracksKnown
          ? t("shell.notice.foldersTracksKnown", { count: r.tracksAdded, known: r.tracksKnown })
          : t("shell.notice.foldersTracks", { count: r.tracksAdded }),
      ].filter(Boolean);
      if (lists === 0 && r.tracksAdded + r.tracksKnown === 0) {
        this.error = t("shell.notice.noMusic", { names: r.ignored.join(", ") });
        return;
      }
      this.notice = [
        t("shell.notice.foldersAdded", { list: parts.join(", ") }),
        r.ignored.length ? t("shell.notice.foldersIgnored", { names: r.ignored.join(", ") }) : "",
        r.added.length ? t("shell.notice.foldersAnalyzing") : "",
      ]
        .filter(Boolean)
        .join(" ");
      // New tracks are analysed right away.
      this.analyzeTracks(r.added);
    } catch (e) {
      this.error = String(e);
    } finally {
      this.addingFolders = false;
      const next = this.dropQueue.shift();
      if (next) this.addFolders(...next);
    }
  }

  async createPlaylist(parent: number, kind: "playlist" | "folder" | "set") {
    const name = t(kind === "set" ? "shell.notice.newSet" : kind === "folder" ? "shell.notice.newFolder" : "shell.notice.newPlaylist");
    try {
      const id = await libApi.createPlaylist(parent, name, kind);
      await this.reloadLibrary();
      if (kind !== "folder") this.select({ kind: "playlist", id });
      this.renaming = id;
    } catch (e) {
      this.error = String(e);
    }
  }

  async renamePlaylist(id: number, name: string) {
    this.renaming = null;
    if (!name.trim()) return;
    await libApi.renamePlaylist(id, name.trim()).catch((e) => (this.error = String(e)));
    await this.reloadLibrary();
  }

  async deletePlaylist(id: number) {
    await libApi.deletePlaylist(id).catch((e) => (this.error = String(e)));
    if (this.selection?.kind === "playlist" && this.selection.id === id) this.selection = { kind: "all" };
    await this.reloadLibrary();
  }

  async movePlaylist(id: number, parent: number, index: number) {
    await libApi.movePlaylist(id, parent, index).catch((e) => (this.error = String(e)));
    await this.reloadLibrary();
  }

  /** Siblings `node` moves among: sets with sets, the rest with the rest. */
  private moveGroup(node: Playlist): Playlist[] {
    return this.sortedChildren(node.parentId).filter((p) => p.isSet === node.isSet);
  }

  canShiftPlaylist(id: number, dir: -1 | 1): boolean {
    const node = this.data?.playlists.find((p) => p.id === id);
    if (!node || !this.isLibrary) return false;
    const group = this.moveGroup(node);
    const i = group.findIndex((p) => p.id === id);
    return i + dir >= 0 && i + dir < group.length;
  }

  /** Move a playlist one place up (-1) or down (1) among its siblings. */
  async shiftPlaylist(id: number, dir: -1 | 1) {
    const node = this.data?.playlists.find((p) => p.id === id);
    if (!node || !this.canShiftPlaylist(id, dir)) return;
    const group = this.moveGroup(node);
    const neighbour = group[group.findIndex((p) => p.id === id) + dir];
    await this.placePlaylist(id, neighbour.id, dir > 0);
  }

  /** Move a playlist right before (or after) `target`, into its folder. */
  async placePlaylist(id: number, target: number, after: boolean) {
    const ps = this.data?.playlists ?? [];
    const t = ps.find((p) => p.id === target);
    if (!t || id === target) return;
    // Not into itself or its own subfolders.
    for (let p: Playlist | undefined = t; p; p = ps.find((x) => x.id === p!.parentId)) {
      if (p.id === id) return;
    }
    const rest = this.sortedChildren(t.parentId).filter((p) => p.id !== id);
    const index = rest.findIndex((p) => p.id === target) + (after ? 1 : 0);
    // Shown at once; the library confirms on reload.
    const order = [...rest.slice(0, index).map((p) => p.id), id, ...rest.slice(index).map((p) => p.id)];
    for (const p of ps) {
      const i = order.indexOf(p.id);
      if (p.id === id) p.parentId = t.parentId;
      if (i >= 0) p.sortOrder = i;
    }
    await this.movePlaylist(id, t.parentId, index);
  }

  async setPlaylistTracks(id: number, ids: number[]) {
    await libApi.setTracks(id, ids).catch((e) => (this.error = String(e)));
    await this.reloadLibrary();
  }

  /** Append tracks to a playlist, skipping ones already in it. */
  async addToPlaylist(id: number, ids: number[]) {
    const p = this.data?.playlists.find((x) => x.id === id);
    if (!p || p.isFolder) return;
    const add = ids.filter((t) => !p.trackIds.includes(t));
    if (add.length === 0) return;
    await this.setPlaylistTracks(id, [...p.trackIds, ...add]);
    this.notice = t("shell.notice.addedTo", { name: p.name, count: num(add.length) });
  }

  /** A new set holding `ids`, ready to be named in the tree. */
  async newSetWith(ids: number[]) {
    try {
      const id = await libApi.createPlaylist(0, t("shell.notice.newSet"), "set");
      await libApi.setTracks(id, ids);
      await this.reloadLibrary();
      this.renaming = id;
      this.notice = t("shell.notice.newSetWith", { count: ids.length });
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Remove the rows at `positions` from the selected playlist. */
  async removeFromPlaylist(positions: number[]) {
    const p = this.currentPlaylist;
    if (!p) return;
    const drop = new Set(positions);
    await this.setPlaylistTracks(p.id, p.trackIds.filter((_, i) => !drop.has(i)));
  }

  /** Move the row at `from` to `to` in the selected playlist. */
  async reorder(from: number, to: number) {
    const p = this.currentPlaylist;
    if (!p || from === to) return;
    const ids = [...p.trackIds];
    const [t] = ids.splice(from, 1);
    ids.splice(to > from ? to - 1 : to, 0, t);
    await this.setPlaylistTracks(p.id, ids);
  }

  // ---- cues -----------------------------------------------------------

  async loadPending() {
    if (!this.stickPath) return;
    this.pending = new Set(await api.pendingCues(this.stickPath));
  }

  /** Replace the cues of the selected track: saved in the library, or kept until written to the stick. */
  async setCues(cues: Cue[], undoable = true) {
    const d = this.detail;
    const deck = this.deck;
    if (!d || !deck) return;
    const lib = deck.source === "library";
    const here = this.deckHere;
    if (undoable) {
      this.undoStack.push({ trackId: d.trackId, cues: d.cues });
      if (this.undoStack.length > 100) this.undoStack.shift();
    }
    try {
      const saved = lib
        ? await libApi.saveCues(d.trackId, cues)
        : await api.saveCues(deck.stickPath!, d.trackId, cues);
      if (this.detail === d || this.detail?.trackId === d.trackId) this.detail = { ...this.detail!, cues: saved, edited: !lib };
      // The table and pending list show the source that is open.
      if (!here) return;
      const hot: CueSummary["hot"][number][] = Array(8).fill(null);
      for (const c of saved) if (c.slot >= 1 && c.slot <= 8) hot[c.slot - 1] = c.color;
      this.cues[d.trackId] = hot;
      this.memCount[d.trackId] = saved.filter((c) => c.slot === 0).length;
      if (!lib) this.pending = new Set([...this.pending, d.trackId]);
    } catch (e) {
      this.error = String(e);
    }
  }

  async undo() {
    const last = this.undoStack.pop();
    if (!last || last.trackId !== this.detail?.trackId) {
      if (last) this.undoStack.push(last);
      return;
    }
    await this.setCues(last.cues, false);
  }

  /** Throw away the stick edits of the selected track. */
  async revertCues() {
    const d = this.detail;
    const path = this.deck?.stickPath;
    if (!d || !path) return;
    await api.revertCues(path, d.trackId);
    await this.reloadDeck();
    if (!this.deckHere) return;
    delete this.cues[d.trackId];
    this.pending.delete(d.trackId);
    this.pending = new Set(this.pending);
    this.loadCues([d.trackId]);
  }

  async writeCuesToStick() {
    if (!this.stickPath) return;
    try {
      const r = await api.writeCues(this.stickPath);
      this.notice =
        r.failed.length === 0
          ? t("shell.notice.cuesWritten", { count: r.written, dir: r.backupDir.replace(/^\/Users\/[^/]+/, "~") })
          : t("shell.notice.cuesWrittenFailed", { written: num(r.written), count: num(r.failed.length), names: r.failed.join("; ") });
      await this.loadPending();
      await this.reloadDeck();
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Put back the hot cues a set's plan replaced; returns how many tracks. */
  async restoreSetCues(setId: number) {
    try {
      const n = await invoke<number>("restore_set_cues", { setId });
      this.cues = {};
      this.memCount = {};
      if (this.selectedTrack != null) await this.selectTrack(this.selectedTrack, true);
      this.notice = n ? t("shell.notice.cuesRestored", { count: n }) : t("shell.notice.noCueBackup");
      return n;
    } catch (e) {
      this.error = String(e);
      return 0;
    }
  }

  async loadSmart() {
    const deck = this.deck;
    if (!deck) return;
    const id = deck.track.id;
    try {
      const s = deck.source === "library" ? await libApi.smartCue(id) : await api.smartCue(deck.stickPath!, id);
      if (this.deck === deck) {
        this.smart = s;
        this.smartOpen = true;
      }
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Smart Cue onto hot cues of every track in the current list. */
  async smartCuePlaylist(replace: boolean) {
    const ids = this.currentTrackIds;
    if (ids.length === 0) return;
    try {
      const r = this.isLibrary
        ? await libApi.smartCueApply(ids, replace)
        : await api.smartCueApply(this.stickPath!, ids, replace);
      for (const id of ids) delete this.cues[id];
      await this.loadCues(ids);
      await this.loadPending();
      if (this.deckHere) await this.reloadDeck();
      this.notice = [
        t("shell.notice.smartApplied", { count: r.applied }),
        r.skipped ? t("shell.notice.smartSkipped", { count: r.skipped }) : "",
        r.failed ? t("shell.notice.smartFailed", { count: r.failed }) : "",
        t(this.isLibrary ? "shell.notice.smartToStickSync" : "shell.notice.smartToStickWrite"),
      ]
        .filter(Boolean)
        .join(" ");
    } catch (e) {
      this.error = String(e);
    }
  }

  setQuantize(on: boolean) {
    this.quantize = on;
    localStorage.setItem("quantize", on ? "on" : "off");
  }

  sortedChildren(parent: number): Playlist[] {
    return (this.data?.playlists ?? []).filter((p) => p.parentId === parent).sort((a, b) => a.sortOrder - b.sortOrder);
  }

  select(s: Selection) {
    this.selection = s;
    this.view = "tracks";
    this.trackFilter = "";
    const ids = this.currentTrackIds;
    // The whole library can be large: cue squares load as rows are needed.
    this.loadCues(s.kind === "all" ? ids.slice(0, 300) : ids);
    this.loadAiStatus(s.kind === "all" ? ids.slice(0, 300) : ids);
  }

  async loadAiStatus(ids: number[]) {
    if (!this.isLibrary && !this.stickPath) return;
    try {
      const st = this.isLibrary ? await libApi.aiStatus(ids) : await api.aiStatus(this.stickPath!, ids);
      this.aiInstalled = st.installed;
      this.aiAnalyzed = new Set([...this.aiAnalyzed, ...st.analyzed]);
    } catch {
      /* AI is optional */
    }
  }

  /** Library tracks got a new background analysis: AI marks, the deck and an open Smart Cue follow. */
  async structureChanged(ids: number[]) {
    if (this.isLibrary) await this.loadAiStatus(ids);
    const deck = this.deck;
    if (deck?.source !== "library" || !ids.includes(deck.track.id)) return;
    await this.reloadDeck();
    if (this.smartOpen && this.deck === deck) await this.loadSmart();
  }

  /** Run CUE-DETR on tracks without results (background job). */
  async aiAnalyze(ids: number[]) {
    if (this.aiJob != null || ids.length === 0) return;
    try {
      // The background analysis may have done them since the list was loaded.
      await this.loadAiStatus(ids);
      const pending = this.isLibrary ? await structureApi.pending(ids) : [];
      const plan = aiPlan(ids, this.aiAnalyzed, pending);
      if (plan.kind === "ready") {
        this.notice = t("shell.notice.aiReady");
        if (this.smartOpen) await this.loadSmart();
      } else if (plan.kind === "join") {
        await structureApi.analyze(plan.ids, true);
        this.notice = t("shell.notice.aiJoined");
      } else {
        this.aiJob = this.isLibrary ? await libApi.aiAnalyze(plan.ids) : await api.aiAnalyze(this.stickPath!, plan.ids);
      }
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Library tracks without analysis (and with their file), of `ids`. */
  unanalyzed(ids: number[], again = false): number[] {
    const byId = new Map((this.library?.tracks ?? []).map((t) => [t.id, t]));
    return [...new Set(ids)].filter((id) => {
      const t = byId.get(id);
      return t && !t.missing && (t.analyzed === false || (again && t.ownAnalysis));
    });
  }

  /** Tracks of a playlist, or of everything inside a folder. */
  playlistTracks(id: number): number[] {
    const ps = this.library?.playlists ?? [];
    const p = ps.find((x) => x.id === id);
    if (!p) return [];
    return p.isFolder ? ps.filter((c) => c.parentId === id).flatMap((c) => this.playlistTracks(c.id)) : p.trackIds;
  }

  /** Analyse library tracks in the background: waveforms, beat grid, key. */
  async analyzeTracks(ids: number[], again = false) {
    const todo = this.unanalyzed(ids, again);
    if (todo.length === 0) return;
    try {
      // A running analysis takes them in: one job over all of them.
      const running = this.analyzeJob;
      this.analyzeJob = await libApi.analyze(todo, again);
      if (running === this.analyzeJob) this.notice = t("shell.notice.addedToAnalysis", { count: todo.length });
    } catch (e) {
      this.error = String(e);
    }
  }

  /** The app's own analysis in place of rekordbox's (whose grid belongs to another version of the file). */
  async analyzeOwn(id: number) {
    try {
      const running = this.analyzeJob;
      this.analyzeJob = await libApi.analyze([id], true, true);
      if (running === this.analyzeJob) this.notice = t("shell.notice.addedToAnalysis", { count: 1 });
    } catch (e) {
      this.error = String(e);
    }
  }

  private async analyzeFinished(job: JobEvent) {
    this.analyzeJob = null;
    await this.reloadLibrary();
    if (this.deck?.source === "library") {
      this.deck.track = this.library?.tracks.find((t) => t.id === this.deck!.track.id) ?? this.deck.track;
      await this.reloadDeck();
    }
    if (job.state === "error") this.error = job.message;
    else if (job.state === "done") this.notice = t("shell.notice.analysisDone", { message: job.message });
  }

  private async aiFinished(job: JobEvent) {
    this.aiJob = null;
    await this.loadAiStatus(this.currentTrackIds.concat(this.selectedTrack != null ? [this.selectedTrack] : []));
    if (job.state === "error") this.error = job.message;
    else if (job.state === "done") this.notice = t("shell.notice.aiDone", { message: job.message });
    if (this.smartOpen) await this.loadSmart();
  }

  async loadCues(ids: number[]) {
    const missing = ids.filter((id) => !(id in this.cues));
    if (missing.length === 0 || (!this.isLibrary && !this.stickPath)) return;
    try {
      const list = this.isLibrary ? await libApi.cueSummary(missing) : await api.cueSummary(this.stickPath!, missing);
      for (const c of list) {
        this.cues[c.trackId] = c.hot;
        this.memCount[c.trackId] = c.memory;
      }
    } catch {
      /* the table simply shows no cue squares */
    }
  }

  async runVerify() {
    const path = this.stickPath;
    if (!path || this.verifying) return;
    this.verifying = true;
    this.verifyProgress = [0, this.data?.tracks.length ?? 0];
    try {
      const r = await api.verifyStick(path);
      if (this.stickPath === path) this.verify = r;
    } catch (e) {
      this.error = String(e);
    } finally {
      this.verifying = false;
    }
  }

  /** Select a row and load its track onto the deck. */
  async selectTrack(id: number, reload = false) {
    const track = this.trackById.get(id);
    if (!track || (!this.isLibrary && !this.stickPath)) return;
    this.selectedTrack = id;
    if (!this.deckHere || this.deck!.track.id !== id) {
      this.flushGrid();
      this.deck = { track, source: this.source, stickPath: this.stickPath };
      this.detail = null;
      this.smart = null;
      this.smartOpen = false;
    } else if (!reload && this.detail?.trackId === id) {
      return;
    }
    await this.reloadDeck();
  }

  /** Read the deck track's waveform and cues again from its source. */
  /** The deck's grid can be edited: a library track with a grid. */
  get gridEditable(): boolean {
    return this.deck?.source === "library" && !!this.detail?.grid;
  }

  /** Change the deck's beat grid: shown at once, saved a moment later. */
  setGrid(next: Grid, undoable = true) {
    const d = this.detail;
    const deck = this.deck;
    if (!d?.grid || !deck || deck.source !== "library" || !(next.bpm >= 20 && next.bpm <= 400)) return;
    if (undoable) {
      this.gridUndo.push({ trackId: d.trackId, grid: { bpm: d.grid.bpm, anchorMs: d.grid.anchorMs } });
      if (this.gridUndo.length > 200) this.gridUndo.shift();
    }
    const g = normalize(next);
    const durationMs = (deck.track.duration + 2) * 1000;
    this.detail = { ...d, beats: gridBeats(g, durationMs), grid: { ...g, edited: true } };
    // The tempo shown everywhere follows the grid.
    const bpm = Math.round(g.bpm * 100) / 100;
    deck.track.bpm = bpm;
    const row = this.library?.tracks.find((t) => t.id === d.trackId);
    if (row) row.bpm = bpm;
    const id = d.trackId;
    clearTimeout(this.gridSave);
    this.gridSave = setTimeout(async () => {
      this.gridSave = undefined;
      try {
        await libApi.setGrid(id, g.bpm, g.anchorMs);
        if (this.smartOpen && this.deck?.track.id === id) await this.loadSmart();
      } catch (e) {
        this.error = String(e);
      }
    }, 300);
  }

  /** Save a pending grid change now. */
  async flushGrid() {
    if (this.gridSave === undefined) return;
    clearTimeout(this.gridSave);
    this.gridSave = undefined;
    const d = this.detail;
    if (d?.grid?.edited) await libApi.setGrid(d.trackId, d.grid.bpm, d.grid.anchorMs).catch((e) => (this.error = String(e)));
  }

  undoGrid() {
    const last = this.gridUndo.pop();
    if (!last || last.trackId !== this.detail?.trackId) {
      if (last) this.gridUndo.push(last);
      return;
    }
    this.setGrid(last.grid, false);
  }

  get canUndoGrid(): boolean {
    const last = this.gridUndo[this.gridUndo.length - 1];
    return !!last && last.trackId === this.detail?.trackId;
  }

  /** Back to the analysed grid. */
  async resetGrid() {
    const d = this.detail;
    if (!d || this.deck?.source !== "library") return;
    clearTimeout(this.gridSave);
    this.gridSave = undefined;
    if (d.grid) this.gridUndo.push({ trackId: d.trackId, grid: { bpm: d.grid.bpm, anchorMs: d.grid.anchorMs } });
    try {
      await libApi.resetGrid(d.trackId);
      await this.reloadLibrary();
      const t = this.library?.tracks.find((x) => x.id === d.trackId);
      if (t && this.deck) this.deck.track.bpm = t.bpm;
      await this.reloadDeck();
      if (this.smartOpen) await this.loadSmart();
    } catch (e) {
      this.error = String(e);
    }
  }

  async reloadDeck() {
    const deck = this.deck;
    if (!deck) return;
    const id = deck.track.id;
    try {
      const d = deck.source === "library" ? await libApi.trackDetail(id) : await api.trackDetail(deck.stickPath!, id);
      if (this.deck === deck) this.detail = d;
    } catch (e) {
      this.error = String(e);
    }
  }
}

export const app = new AppState();
