# SetFlow (setflow.app): competitor research

- **Written:** 2026-12-20
- **Pages accessed:** all on 2026-12-20, unless a line says otherwise
- **Method:** setflow.app publishes `/llms.txt` and a full `sitemap.xml` (277 URLs). I fetched the homepage, all 11 help pages, the changelog (v2.0 to v2.102, 108 entries), privacy, terms, and about 25 product and comparison blog posts. Help-page FAQ answers are hidden in the Next.js RSC payload, so I extracted them from there. I grepped the public JS chunks for third-party hosts and APIs. The app itself (`/app/`) sits behind a login and was not opened. Secondary sources: Hacker News (via the official API), Product Hunt, the DJTechTools forum, and web search. No installer was downloaded; SetFlow has none anyway (it is a web app/PWA).
- **Labels:** **[V]** = verified on a primary source (vendor or official). **[S]** = secondary source. **[I]** = my inference, not stated anywhere.

---

## 1. Summary

SetFlow is a **browser-based DJ set generator / set planner** made by a solo UK developer, **Stuart ("Stu") Evans**. You import your own **Rekordbox XML, Traktor NML or `_Serato_` folder**. A **rule-based (explicitly "not AI") algorithm** then picks and orders tracks from your library: Camelot key, BPM tolerance, a target energy curve, and genre families. It builds 8 candidate sets, scores each out of 100 and keeps the best. The set exports back as M3U8/M3U/`.crate`/Rekordbox XML/PDF/TribeXR. [V] ([home](https://www.setflow.app/), [llms.txt](https://www.setflow.app/llms.txt), [AI post](https://www.setflow.app/blog/ai-dj-set-generator))

Since Oct 2026 it has grown a strong **transition layer** (Pro). The **Mix view** decodes your local files in the browser (File System Access API), finds sections, mix-in and mix-out points, and drops. For each pair it plans the start, the bass swap and the drop, plus a mix style, an effect, and EQ and fader curves. It then **plays the blend beat-matched with key lock**, or plays the **whole set as a continuous mix**. **DJ Tutor** animates the moves on a virtual 2-deck controller. [V] ([changelog](https://www.setflow.app/changelog), [Mix view post](https://www.setflow.app/blog/see-every-transition-in-your-dj-set))

**It does not write cue points, render audio or write to USB.** Its own comparison posts list these as gaps. [V] ([vs DJ.Studio](https://www.setflow.app/blog/setflow-vs-dj-studio), [best planners](https://www.setflow.app/blog/best-dj-set-planning-software), [export help](https://www.setflow.app/help/export-dj-set-to-rekordbox-serato-traktor))

**ReccoBeats: not found anywhere** in SetFlow's pages, privacy policy or JS. **Mixed In Key: yes, but only as an imported tag source.** SetFlow reads MIK's "Energy 1–10" and MIK keys out of your library; it does not call MIK. The catalogue it uses for discovery is **Deezer**. Details are in §6.

**Verdict for Stickwise:** SetFlow is the best public reference for **"plan transitions, hear them, learn them"**. It is weak where Stickwise is strong: native app, own analysis (beatgrid/key), writing cues and loops, and safe USB export. The transition model (start/swap/drop + style + FX + per-transition blend length) and the "Play the mix" preview are worth copying, and they are doable natively with far fewer browser limits.

## 2. Company and maturity

| Item | Value | Source |
|---|---|---|
| Maker | **Stuart Evans** (HN `stuartevansuk`, PH `@stuevansuk`). Bylined as "Stu Evans … builds SetFlow" on every blog post | [V] [HN](https://news.ycombinator.com/item?id=46631235), [blog author box](https://www.setflow.app/blog/see-every-transition-in-your-dj-set) |
| Background | "got back into DJing after 15+ years", "Old dads like me with limited time"; built it for himself | [V] [HN Show HN text](https://news.ycombinator.com/item?id=46631235) |
| Location / law | UK: prices in GBP, Terms "governed by the laws of the United Kingdom" | [V] [terms](https://www.setflow.app/terms) |
| Legal entity | None named; the footer says only "© 2026 SetFlow". No company number found | [V] [terms](https://www.setflow.app/terms), [home](https://www.setflow.app/) |
| Team size | Solo dev, by every sign ("Huge credit to the developer") | [I], quote [V] [home](https://www.setflow.app/) |
| Public launch | Show HN **2026-01-15** (1 point, 0 comments). Earliest changelog entry 2026-02-03; v2.0.0 on **2026-02-05** | [V] [HN API](https://hacker-news.firebaseio.com/v0/item/46631235.json), [changelog](https://www.setflow.app/changelog) |
| Release cadence | Very high: **v2.102.0 on 2026-12-16**, often several releases a day in Oct–Dec 2026 ("Shipped weekly") | [V] [changelog](https://www.setflow.app/changelog) |
| Usage claims (homepage counters) | "816,680+ tracks managed, 6,855+ sets generated, 1,624+ DJ libraries" | [V] [home](https://www.setflow.app/) (vendor claim, unaudited) |
| Earlier data report | 294,595 tracks from 440 libraries, 1,760 sets from 322 DJs (as of Aug 2026) | [V] [stats post](https://www.setflow.app/blog/dj-set-statistics-2026) |
| Socials | TikTok `@setflowdjapp`, X `@setflowdjapp` (schema.org `sameAs`), a Google Business page for reviews, and a public "Feature board" | [V] FAQ page JSON-LD, [home](https://www.setflow.app/) |
| Contact | support@setflow.app | [V] [contact](https://www.setflow.app/help/contact) |

## 3. Target users and the problem

- Bedroom and hobby DJs with big libraries and little time, beginners who lack the intuition for what mixes, and anyone who wants a quick starting point. The maker says: "pro DJs mostly already have this skill". [V] ([HN](https://news.ycombinator.com/item?id=46631235))
- Pitch: "Set prep shouldn't outlast the set", "No more midnight prep". The Hobby plan is "for the working weekend DJ". [V] ([home](https://www.setflow.app/))
- The product later turned towards **beginners learning to mix**: DJ Tutor, a "Learn to DJ" path, DDJ-FLX4/400 guides, free bar-counter tools. [V] ([llms.txt](https://www.setflow.app/llms.txt))
- Explicitly built around **live play**, not recorded mixes: "It doesn't record or render anything." [V] ([vs DJ.Studio](https://www.setflow.app/blog/setflow-vs-dj-studio))

## 4. Features

### 4.1 Getting tracks in
- **Import only, from DJ software:** Rekordbox `File → Export Collection in xml format`, Traktor `.nml`, or the whole `_Serato_` folder picked in the browser and parsed client-side ("nothing is sent"). You can import everything or only chosen playlists/crates. [V] ([import help](https://www.setflow.app/help/import-rekordbox-serato-traktor))
- **Fields read:** BPM (a track without BPM is skipped), key (a missing key becomes **8A**), genre, rating, colour, comments, date added, file location, and **cues/loops/fades/beatgrid** (Rekordbox and Traktor only; Serato cues live in the files and aren't read). [V] ([how it builds](https://www.setflow.app/help/how-setflow-builds-a-dj-set), [cues post](https://www.setflow.app/blog/see-your-cue-points-on-a-waveform))
- **Re-import is a merge:** matched by title + artist; your SetFlow edits survive unless the DJ app has a newer change. Since v2.100 (Dec 2026) the installed PWA remembers the library file and offers a one-click "Re-import". [V] ([sync help](https://www.setflow.app/help/keep-your-library-in-sync), [changelog v2.100](https://www.setflow.app/changelog))
- **No streaming tracks** (Beatport Streaming, Spotify, TIDAL), no Spotify login, no catalogue playback. [V] ([FAQ](https://www.setflow.app/help/faq))
- **Limits:** Trial and Hobby hold 500 tracks; Pro is unlimited. Big imports run in batches in the browser tab. [V] ([import help](https://www.setflow.app/help/import-rekordbox-serato-traktor))
- **Local audio via "Connect music folder":** File System Access API, `showDirectoryPicker({id:"setflow-music", mode:"read"})`. Files are matched by **filename, then "artist - title"**, not by full path, so a library exported on another machine still matches. MP3/M4A/WAV/FLAC/Ogg play; AIFF/ALAC can't be decoded by browsers (since v2.70 energy measurement reads AIFF with its own decoder). Files over 150 MB are skipped. [V] ([preview post](https://www.setflow.app/blog/preview-dj-tracks-in-the-browser), [hear help](https://www.setflow.app/help/hear-every-transition), JS chunk `28r2ixhne6715.js`)

### 4.2 Generating and ordering (core, every plan)
- **Brief, not tracks:** filters (collection/crate, genre(s), era, date added, rating min/max), duration, **blend length (Cuts/8/16/32/64 bars)** and **set archetype**. [V] ([build help](https://www.setflow.app/help/build-your-first-dj-set))
  - Blend length changes the track count, because the set is "planned to the minute against your real track lengths". [V] ([build help](https://www.setflow.app/help/build-your-first-dj-set))
  - Archetypes: Warm-Up, Peak Time, Closing/Cool-Down, Journey, Chill, plus Build, Maintain and Reset (8 types). [V] ([home](https://www.setflow.app/), [changelog v2.36](https://www.setflow.app/changelog))
  - FAQ curve values: Journey 3→10→down, Peak 8–10, Warm-Up 2→8, Cool-Down 9→2–3, Chill 3–4. [V] ([FAQ](https://www.setflow.app/help/faq))
- **Scoring rules (published):**
  - **Key:** same key = 100, relative major/minor = 95, ±1 = 90. [V] ([FAQ](https://www.setflow.app/help/faq))
    - "Advanced key moves" (+2, +7, −2, −7, diagonal, same-root) are used at most once in 4 mixes, timed to the energy curve, and forced onto ≤8-bar blends. [V] ([changelog v2.86–2.87](https://www.setflow.app/changelog))
    - With blends over 8 bars, the set keeps to keys that "hold a long blend". [V] ([changelog v2.74](https://www.setflow.app/changelog))
  - **BPM:** ≤2% is "perfect", ≤4% "good", ≤8% "with care"; jumps over 8% are flagged; half/double-time matching is supported. The strictness slider runs ±2–12%. [V] ([how it builds](https://www.setflow.app/help/how-setflow-builds-a-dj-set), [changelog v2.0, v2.46](https://www.setflow.app/changelog))
  - **Genre families:** same family scores 95%, House↔Techno 85%, House↔Trance 60%. Genres are kept in blocks, moving to a related genre before an unrelated one. [V] ([FAQ](https://www.setflow.app/help/faq), [changelog v2.74](https://www.setflow.app/changelog))
  - **Energy priority:** your manual value → MIK rating → measured from audio → Rekordbox colour → genre + BPM guess. Sets made mostly of guessed energy leave energy out of the score. [V] ([vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key), [changelog v2.74](https://www.setflow.app/changelog))
  - **Set shape rules:** tempo rises into the peak and settles after it; after 6 peak tracks in a row it "takes a breath"; Journey sets need 4+ keys; radio edits are avoided in club libraries. [V] ([changelog v2.69, v2.74](https://www.setflow.app/changelog), [FAQ](https://www.setflow.app/help/faq))
- **Best of 8:** builds 8 sets and shows them "digging" live, then keeps the best. The set score (out of 100) is broken into **keys, tempo, energy, genre, tracks**, plus "what cost the most points". [V] ([changelog v2.74](https://www.setflow.app/changelog))
- **Editing:**
  - Lock tracks, Swap (ranked alternatives that fit both neighbours, filterable), Regenerate (avoids the previous tracks), drag-reorder in History. [V] ([home](https://www.setflow.app/), [FAQ](https://www.setflow.app/help/faq))
  - Each slot also gets ranked backup tracks ("Plan B"). [V] ([backup post](https://www.setflow.app/blog/dj-backup-tracks-gig-crates))
- **Manual Builder:** shows "Best next" with a fit score and reasons ("Same key, +1 on the wheel, On the shape, +2 BPM").
  - A **set canvas** draws the target curve across the set length; each track is a block as wide as its length and as tall as its energy.
  - **Build backwards / fill a gap:** suggestions are scored on both the Out and the In mix. [V] ([builder guide](https://www.setflow.app/blog/playlist-builder-guide), [changelog v2.75, v2.78](https://www.setflow.app/changelog))
- **Custom plan (Pro):** draw your own energy curve as 2–6 named sections. [V] ([FAQ](https://www.setflow.app/help/faq))
- **Set Chapters (Pro):** 2–8 chapters, up to 8 h. Each chapter ends on the track the next one starts with. You can rebuild or export a single chapter. [V] ([chapters post](https://www.setflow.app/blog/plan-a-dj-set-in-chapters))
- **Other set sources:**
  - "Build a Set Like This" (Pro): paste a tracklist; it is matched in the browser and the gaps are filled from your library. [V] ([changelog v2.38](https://www.setflow.app/changelog))
  - "Sounds Like" (Pro): drop one audio file; the browser detects its tempo, key and energy, and the set is built around it. [V] ([changelog v2.99](https://www.setflow.app/changelog))
- **Live (Pro):** a "what next" map from the track now playing.
  - Layout: x = time, y = energy, distance = mix quality.
  - Controls: Lift/Hold/Drop steer, a gig-crate filter, Booth mode, and a countdown.
  - **Bridge** plans 0–6 stepping-stone tracks back to a target track after a request. [V] ([Live post](https://www.setflow.app/blog/pick-the-next-track-when-you-dj-live), [changelog v2.93–2.96](https://www.setflow.app/changelog))

### 4.3 Transition design: the Mix view / "Smart Mix Points" (Pro, Oct–Dec 2026)
- **Analysis:** done **in the browser** from your files the first time you open a set: sections (intro/main/breakdown/outro), mix-in run-up, mix-out wind-down, drops, tempo drift ("live edits"), vocal presence, drum pattern (four-on-the-floor vs broken), bass presence.
  - Only the results are uploaded, and the plan is computed **server-side** "from what your computer found", so a phone shows the same plan.
  - Rekordbox beatgrids are followed where present. [V] ([changelog v2.43–2.63, v2.56, v2.84](https://www.setflow.app/changelog))
- **Per-transition model** (what the user can set or see):
  - **Three markers:** Start (incoming plays with its bass cut), **Swap the bass**, **Drop** (incoming takes over). They sit on a bar ruler on the outgoing track's clock. The drop can be **moved ±1 phrase (8 bars)**; "SetFlow's spot" resets it. [V] ([Mix view post](https://www.setflow.app/blog/see-every-transition-in-your-dj-set), [changelog v2.55](https://www.setflow.app/changelog))
  - **Blend length per transition:** Cuts/8/16/32/64 bars. The set default applies to transitions you haven't changed; overrides are outlined and saved with the set. [V] ([changelog v2.48](https://www.setflow.app/changelog))
  - **Mix style per transition**, or one style for the whole set (the default style follows the sub-genre and comes with a stated reason; "Mix it up" varies it):
    - Four-on-the-floor: **Blend, Rolling, Drop swap, Long blend, Second-drop swap, Double drop, Quick switch**. [V] ([changelog v2.88, v2.97, v2.98](https://www.setflow.app/changelog))
    - Non-overlapping: **Cut on the one, Echo out, Brake**. [V] ([changelog v2.97](https://www.setflow.app/changelog))
    - D&B: Rolling, Double drop, Switch, Outro. [V] ([changelog v2.84](https://www.setflow.app/changelog))
    - Each style card shows its cost (how long the outgoing track plays) and why a style can't work. [V] ([changelog v2.97](https://www.setflow.app/changelog))
  - **FX per transition:** filter sweep, echo out, reverb wash, vinyl brake.
    - On a blend, the FX takes the outgoing track out at the swap; on a cut, it fills the gap.
    - Suggested (◆) when keys, tempo, vocals or energy clash, but never applied automatically. [V] ([changelog v2.51](https://www.setflow.app/changelog))
  - **Fine-tune:** run-up length, effects, and **fader and EQ curves** (low/mid/high, filter, echo/reverb, brake slowdown), drawn over the decks ("what you see is what you hear"). Tap a curve point to hear from one bar before it. [V] ([changelog v2.65, v2.88](https://www.setflow.app/changelog))
  - **Automatic safeguards:**
    - Short blends for key clashes, double vocals, live drummers, and broken vs straight drums (blends only over the beatless intro).
    - Moves the drop or swap so the floor never loses bass.
    - Energy-dip check ("fewer, sparser drums", "a softer kick") with a one-click Swap to tracks that keep the energy up. [V] ([changelog v2.44, v2.46, v2.48, v2.53, v2.58, v2.63](https://www.setflow.app/changelog))
- **Playback engine ("Hear the blend" / "Play the mix"):**
  - Beat-matched; **tempo matched with key lock** (MASTER TEMPO-like) since v2.61; follows tempo drift within the blend.
  - A **3-band isolator** per deck (true bass kill), crossing filters, **Auto Gain** loudness matching, fade-in curves.
  - After the blend, the incoming track eases back to its own BPM (a TEMPO step in DJ Tutor; a NO SYNC option gives manual tempo values).
  - "Play the mix" plays the **whole set as a continuous mix**, and the transition panel follows along. [V] ([changelog v2.43–2.61](https://www.setflow.app/changelog), [Mix view post](https://www.setflow.app/blog/see-every-transition-in-your-dj-set))
  - [I] Implemented with Web Audio (`OfflineAudioContext.decodeAudioData` seen in JS chunk `28r2ixhne6715.js`); the time-stretch method is unknown.
- **Simpler "Play set in order"** (every plan): plays the tracks one after another, **each starting at its first Rekordbox/Traktor cue** (cues in the first few seconds are ignored). It does not mix. [V] ([play set post](https://www.setflow.app/blog/play-your-dj-set-in-order-before-the-gig))
- **DJ Tutor:**
  - Shows 2 club-layout decks and a 4-channel mixer whose knobs and faders move with the audio.
  - Badges mark the next control (blue = preset, amber = countdown, green = now), with a bar/beat countdown and a "what to do and why" guide.
  - Runs at half or quarter speed (silently) or full speed. Steps (prep/start/swap/drop/tempo) are clickable. [V] ([DJ Tutor post](https://www.setflow.app/blog/learn-dj-transitions-move-by-move))
- **Track guide:** mix-in/out bar counts, a section map with times and bars, and "what to do at each cue" (Mix in, Drop, Breakdown, Drop 2, Mix out). "Your own cues always come first." [V] ([Mix view post](https://www.setflow.app/blog/see-every-transition-in-your-dj-set))
- **Waveforms:**
  - The player uses a 3-band waveform (<200 Hz / 200 Hz–2.5 kHz / >2.5 kHz) with hot cues A–H, memory cues, loops, fades and 32-bar phrase ticks (only when the grid is steady).
  - The number keys 1–8 jump to hot cues.
  - About a 4 KB waveform summary is cached per track on the device. [V] ([3-band post](https://www.setflow.app/blog/three-band-dj-waveform-in-the-browser), [cues post](https://www.setflow.app/blog/see-your-cue-points-on-a-waveform))
- **Honest limits stated by the vendor:**
  - "works best with house, techno, trance and drum & bass".
  - Everything it finds is a suggestion; it **"never writes to your DJ software"**.
  - It "doesn't write cue points into your exports yet". [V] ([Mix view post](https://www.setflow.app/blog/see-every-transition-in-your-dj-set), [vs DJ.Studio](https://www.setflow.app/blog/setflow-vs-dj-studio))

### 4.4 Export
- Six formats, on every plan (the trial gets 3 exports):
  - Rekordbox `.m3u8`
  - Traktor `.m3u`
  - Serato `.crate` (dropped into `_Serato_/Subcrates/`)
  - Rekordbox `.xml`
  - PDF tracklist (with transition scores, keys, energy)
  - TribeXR (a `rekordbox.xml` with the **energy mapped to Rekordbox colour**)
  [V] ([export help](https://www.setflow.app/help/export-dj-set-to-rekordbox-serato-traktor), [changelog v2.10, v2.0](https://www.setflow.app/changelog))
- **No USB:** "SetFlow doesn't write to a USB itself. Load the set into Rekordbox … then export that playlist to your USB." [V] ([export help](https://www.setflow.app/help/export-dj-set-to-rekordbox-serato-traktor))
- **No cues or loops in exports, no tag write-back, no audio render, no Spotify playlist export.** [V] ([vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key), [vs DJ.Studio](https://www.setflow.app/blog/setflow-vs-dj-studio))
- **Crates:** "Gig crate" = the set plus 2–5× its size in compatible library tracks, exportable. Smart crates (Pro) filter on genre/BPM/energy/key/era/date. [V] ([crates post](https://www.setflow.app/blog/build-and-export-dj-crates))
- Shareable public set pages at `setflow.app/s/…` with Open Graph previews. [V] ([changelog v2.8](https://www.setflow.app/changelog))

### 4.5 Library tools
- **Library Health:** jobs ranked by impact (genres, missing keys, duplicates), a Camelot coverage wheel, tempo sweet spot, energy spread. [V] ([health post](https://www.setflow.app/blog/dj-library-health-dashboard), [changelog v2.59](https://www.setflow.app/changelog))
- **Fix genres / Fix artists:** **an LLM via Anthropic** maps tags to a canonical genre list. Runs are metered: Trial 2, Hobby 3, Pro 10 per month. [V] ([privacy](https://www.setflow.app/privacy), [FAQ](https://www.setflow.app/help/faq))
- **Measure energy:** in the browser, from short snippets; it measures "how busy its drums and percussion are". Claimed speed: about 10 min for 6,000 tracks. Thumbs up/down feedback. Every plan. [V] ([energy post](https://www.setflow.app/blog/dj-track-energy-levels))
- **Gig calendar** with slot-length warnings and post-gig reviews; Set History with tags, scores and search. [V] ([changelog v2.4, v2.92](https://www.setflow.app/changelog))
- **Discover (Pro):** new releases from artists related to the ones in your sets, via the **Deezer catalogue**, 30 s previews, store links (Beatport/Traxsource/Bandcamp). "Fill the gaps" shows thin keys on your Camelot wheel. [V] ([Discover post](https://www.setflow.app/blog/discover-new-tracks-for-your-dj-sets))
- **No own key or BPM detection for library tracks.** "No key detection of its own yet. It uses the keys in your library." [V] ([vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key))
  - Exceptions: browser-side BPM/key estimates for Discover previews and Sounds Like files. [V]

## 5. Platforms, stack, privacy

- **Web app only.** Desktop Chromium is needed for local-file features: Chrome, Edge, Brave, Arc, Opera. [V] ([play set post](https://www.setflow.app/blog/play-your-dj-set-in-order-before-the-gig))
  - Safari and Firefox can pick a folder per visit (Mix view since v2.53). [V] ([changelog](https://www.setflow.app/changelog))
  - Phones can plan, export and view analysed results, but can't play files. [V] ([hear help](https://www.setflow.app/help/hear-every-transition))
  - **Installable PWA** since v2.100 (2026-12-15). [V] ([changelog](https://www.setflow.app/changelog))
  - There are **no native iOS or Android apps**. [V] ([best planners](https://www.setflow.app/blog/best-dj-set-planning-software))
- **Stack (from the maker):** Next.js 16 App Router, React 19, Tailwind 4, PostgreSQL 17 + Drizzle, BetterAuth, Stripe, Resend, Zustand + localStorage, "Self-hosted on VPS". [V] ([HN](https://news.ycombinator.com/item?id=46631235))
  - The page source confirms Next.js with Turbopack chunks. [V]
- **Third parties seen in the public JS:**
  - **PostHog** (EU host `eu.i.posthog.com`, events such as `library_file_remembered`)
  - **Sentry** (`ingest.de.sentry.io`, traces 10%, replays on error)
  [V] (JS chunks `32tmpbdzbrhe8.js`, `3-u4-wpb6oxxm.js`)
  - [I] Neither is named in the privacy policy, which says "no tracking cookies or third-party analytics cookies" (PostHog may be configured cookieless). A mismatch worth knowing about; not a claim of wrongdoing.
- **Privacy policy (Sept 2026)** names these processors:
  - Stripe (payments)
  - **Anthropic** (genre/artist fixes: title, artist and genre)
  - **OpenAI** ("AI set analysis sends details of a generated set to OpenAI to produce its feedback")
  - Only metadata is stored; audio is never uploaded. [V] ([privacy](https://www.setflow.app/privacy))
  - Aggregated stats are published (the data report). [V] ([privacy](https://www.setflow.app/privacy))
- **Cloud vs local:** the library and sets live in SetFlow's Postgres (cloud, cross-device). Audio analysis runs locally in the browser; the mix plan is computed server-side. [V] ([changelog v2.56](https://www.setflow.app/changelog))
- **Terms forbid** reverse-engineering its "algorithms or audio analysis methods" and using its outputs to "build, train or benchmark a competing product". [V] ([terms §4](https://www.setflow.app/terms))
  - [I] Stickwise should take ideas from the public docs only and not scrape or benchmark against SetFlow outputs.

## 6. Data sources: ReccoBeats, Spotify, Mixed In Key

| Source | Used? | Evidence |
|---|---|---|
| **ReccoBeats API** | **No evidence.** There are 0 hits for "recco" in `llms.txt`, the sitemap pages, the ~40 fetched HTML/RSC payloads, the privacy policy and all 29 public JS chunks. It is also not listed as a processor. The library import path doesn't need it (it reads tags from the DJ app). | [V] negative search; [I] unlikely to be used inside the logged-in app, which can't be checked without an account |
| **Spotify (API / audio features)** | **No.** There is no Spotify login and streaming tracks are not supported. "Spotify" appears only in FAQ text and a Rekordbox-vs-Serato comparison table in the JS. | [V] [FAQ](https://www.setflow.app/help/faq), JS chunk `1-8xrtz9t25tr.js` |
| **Deezer** | **Yes, for Discover only:** related-artist lookups and 30 s previews. BPM and key are estimated in the browser from each preview (BPM within 2% on 117 of 120; key exact about 2/3, compatible about 4/5). | [V] [Discover post](https://www.setflow.app/blog/discover-new-tracks-for-your-dj-sets) |
| **Mixed In Key** | **Yes, as a tag source only.** SetFlow reads MIK's "Energy 1–10" from **Label, Grouping or Comments**, and on Traktor the MIK key ("06A") from **Key Text or the start of the comment**. MIK energy ranks above measured energy. SetFlow does not bundle or call MIK, and it recommends MIK for key accuracy. | [V] [vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key), [changelog v2.69, Traktor MIK keys](https://www.setflow.app/changelog) |
| Own analysis | **Yes, in the browser.** Energy (percussion busyness), sections, mix points, drops, tempo drift, vocals, drum pattern, 3-band waveform, D&B grid fixes. Rekordbox grids are used when present. | [V] [changelog](https://www.setflow.app/changelog) |
| LLMs | Anthropic (genre/artist fixes), OpenAI (AI set analysis feedback). The set generator itself is rule-based, "not a machine-learning model". | [V] [privacy](https://www.setflow.app/privacy), [AI post](https://www.setflow.app/blog/ai-dj-set-generator) |

- [I] The ReccoBeats rumour probably comes from a different tool. **Mixgraph**, the closest competitor and also UK-based (NC Digital Limited), uses a large analysed catalogue (about 480k tracks) and a Spotify integration and artwork; its home and privacy pages don't mention ReccoBeats either. [V] ([mixgraph.io](https://www.mixgraph.io/), [mixgraph privacy](https://www.mixgraph.io/privacy))
- ReccoBeats itself is a free music database / recommendation API with Spotify-style audio features (tempo, key, energy, danceability, valence…). Hobby DJ projects on GitHub use it as a keyless BPM/key source. [S] ([reccobeats.com](https://reccobeats.com/), [GitHub PR example](https://github.com/curtwire/AutoVinyl/pull/2))
- [I] For Stickwise, ReccoBeats is irrelevant: Stickwise analyses local audio itself.

## 7. Pricing (as of 2026-12-20)

| Plan | Price (GBP) | Limits / key features | Source |
|---|---|---|---|
| Free trial | £0 for 7 days, no card | 500 tracks, 3 sets of up to 1 h, 3 exports, all 8 set types | [V] [home](https://www.setflow.app/) |
| Hobby | £2.99/mo or £1.49/mo billed annually | 500 tracks, 10 sets/month, 2 h max, manual crates + gig calendar, unlimited exports | [V] [home](https://www.setflow.app/), [FAQ](https://www.setflow.app/help/faq) |
| Pro | £4.99/mo or £2.49/mo billed annually | Unlimited tracks and sets, 8 h, Chapters, Mix view / Smart Mix Points / DJ Tutor, Live, Discover, Sounds Like, smart crates, custom plan, 10 genre-fix runs/month | [V] [home](https://www.setflow.app/) |
| Weekend Pass | £3.99 one-time | 72 h of full Pro, no renewal | [V] [home](https://www.setflow.app/) |

- When the trial ends, the library and sets are locked (kept) until you subscribe. [V] ([FAQ](https://www.setflow.app/help/faq))
- Business model: a cheap subscription plus a pay-per-gig pass. Marketing is heavily SEO-driven: about 75 blog posts, free tools, 24 Camelot key pages and BPM-by-genre pages. [V] ([sitemap](https://www.setflow.app/sitemap.xml))

## 8. Reception

- **Vendor-shown testimonials:** three 5-star Google reviews (Frederik S., Adam S., "Michael, Local Guide"). Themes: "best track matches", "developers are responsive to feedback". [V] ([home](https://www.setflow.app/)). These are curated, so not independent.
- **Hacker News:** Show HN on 2026-01-15, **1 point, 0 comments**. [V] ([HN](https://news.ycombinator.com/item?id=46631235))
- **Changelog:** credits user requests several times ("A DJ asked for this one", "Thanks to the SetFlow DJ who asked for this"). [V] ([changelog](https://www.setflow.app/changelog))
- **Product Hunt:** tagline "Tell me the vibe. I'll build the perfect DJ set."; "Launched 10mo ago" (≈ Feb 2026); **0 upvotes, 3 followers, no reviews**; the only maker is Stuart Evans (profile headline "Building functional Micro SaaS"). "Built with" lists Resend, **Claude Code** and **Coolify**. [S] ([PH product](https://www.producthunt.com/products/setflow), [PH maker](https://www.producthunt.com/@stuevansuk))
  - [I] Coolify fits the "self-hosted on VPS" claim, and Claude Code suggests the solo dev builds with an AI agent, which would explain the release pace.
- **DJTechTools forum thread** ("Setflow.app - Harmonic Mixes with Rekordbox Tracks"): it appears in search results, but the page returned HTTP 404 on 2026-12-20, so it was not read. [S] ([URL](https://forum.djtechtools.com/t/setflow-app-harmonic-mixes-with-rekordbox-tracks/154464))
- Similar indie web tools exist, for example AXIOM (djowe.com), posted on the Algoriddim forum on 2026-07-07 with 4 replies. It is not related to SetFlow. [S] ([Algoriddim community](https://community.algoriddim.com/t/i-built-a-set-building-tool-for-djs-want-to-try-it/42703))
- No Reddit threads or independent reviews were found by search. [S] (web search, 2026-12-20)
- [I] Overall: a small but real user base (≈1.6k libraries claimed) with little independent coverage. The product quality signal is the depth and honesty of the docs and the very fast iteration.

## 9. Relevance for the Stickwise set planner

### Worth copying (concepts, not code)
1. **A transition as a small structured object:** `{ incoming start bar, bass-swap bar, drop bar, blend length (cut/8/16/32/64), style, fx, eq/fader/filter curves }`.
   - The set has one default; each transition may override it.
   - The drop is nudged in phrase (8-bar) steps, with a "reset to suggested" option.
   - This maps cleanly to a Rust struct plus a Svelte editor. [V] model per §4.3
2. **Named mix styles as presets that generate the curves** (Blend, Rolling, Drop swap, Long blend, Double drop, Quick switch, Cut, Echo out, Brake, D&B variants).
   - The default is chosen from genre and track structure, with a stated reason.
   - Each card shows its "cost" (how long the outgoing track plays) and why it's unavailable.
   - Far better UX than raw automation lanes for most DJs; keep raw curves under "Fine-tune".
3. **Two-level preview:** "Hear the blend" (one transition, starting a bar before a curve point) and **"Play the mix"** (the whole set as continuous audio, jumpable).
   - Plus a cheap "play in order from first cue" mode that needs no mix plan.
4. **Mix-quality safeguards as warnings, not silent changes:**
   - key clash → shorter blend or echo
   - two vocals → ≤8 bars
   - live drums → short blend
   - broken vs straight beat → blend only over a beatless intro
   - energy dip at the drop, with the reason ("softer kick")
   - tempo gap over 8%
   - a lime/amber marker per transition in the running order
5. **Set score out of 100, split into keys/tempo/energy/genre/tracks, with "what cost the most points".** Transparent and explainable; easy to compute from the data Stickwise already has.
6. **Energy-curve canvas:** each track a block as wide as its length and as tall as its energy against a target curve; a "next slot" hint.
   - **Fill-a-gap / build-backwards** suggestions scored on both the In and the Out mix.
   - **Bridge** (N stepping stones between two far-apart tracks).
   - **Chapters** for long nights.
7. **Energy source hierarchy with provenance:** manual > MIK tag > measured > colour > genre guess, with a "where this number came from" tooltip.
   - Stickwise should read MIK "Energy N" from comments/grouping, plus its own measured energy. SetFlow's "percussion busyness" heuristic is a cheap, defensible definition.
8. **A key-lock tempo match in preview, with the incoming track easing back to its native BPM after the blend.** SetFlow fixed sour pads by moving from varispeed to key lock (v2.61); do it right from day one.
9. **3-band isolator + Auto Gain in preview** for realistic bass swaps and level matching.
10. **"DJ Tutor"-style teaching overlay** (optional, later): animated EQ and fader moves with bar/beat countdowns, generated from the same transition object.

### Where Stickwise can do better (SetFlow's own admitted gaps)
- **Write the plan to the stick.** SetFlow writes no cues.
  - Stickwise can put **memory/hot cues and loops at the start, swap and drop points** (and the mix-out point on the outgoing track) into the ANLZ/PDB for CDJ, and the Engine DB for Denon, so the plan travels to the booth.
  - DJ.Studio already does hot cues on Rekordbox export; MixReady writes cues. [V] ([best planners](https://www.setflow.app/blog/best-dj-set-planning-software))
  - Use distinct cue colours and names, for example "IN ▶ 32", "SWAP", "DROP".
- **Own analysis:** SetFlow has no key/BPM detection for library tracks and inherits bad tags. Stickwise has beatgrid, key, waveform and AI cues natively, so sections and drops can come from that, with no browser decode limits (AIFF/ALAC, >150 MB, Safari/phone).
- **Render the set to audio** (WAV/MP3) as an optional output for a practice mix or promo. SetFlow says "It doesn't record or render anything".
- **Offline and private by default.** No cloud account, no LLM processors, no analytics SDKs: a clear contrast for privacy-minded DJs.
- **Direct USB export of the set playlist.** SetFlow requires Rekordbox as a middle step.
- **Write tags back (opt-in):** energy, key fixes.

### Gaps and caveats to avoid
- SetFlow's transition planner is tuned to house/techno/trance/D&B; open-format genres get "cut on the one". Stickwise should expect the same limitation and say so.
- Auto-generation from a library is SetFlow's core. For Stickwise, the owner's brief is **manual ordering plus transition design**; auto-suggest ("Best next", Bridge) can be secondary.
- Keep the mix plan deterministic and inspectable (SetFlow's "not AI" stance is a selling point).

## 10. Open questions

- Which time-stretch / key-lock method does SetFlow's browser preview use (WSOLA, a phase vocoder, SoundTouch-wasm)? Not visible in the public chunks; the app bundle is behind the login.
- Exact section/drop detection method (onset/energy novelty? ML?). The Terms forbid reverse engineering; not pursued.
- What exactly does "AI set analysis" (OpenAI) return, and on which plan? It is mentioned only in the privacy policy.
- Is there any plan to write cues into exports? "doesn't write cue points into your exports **yet**" suggests yes. Watch the [changelog](https://www.setflow.app/changelog).
- How many paying users are there? Only cumulative counters are public.
- Where the ReccoBeats rumour came from: not SetFlow per all public evidence. It may be a different set planner (MixReady, KeyMatch, HarmonySet?), not checked here.
