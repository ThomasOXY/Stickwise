# ReccoBeats (and Mixed In Key) for the Stickwise Set Planner

- **Written:** 2026-12-20
- **Pages accessed:** all on 2026-12-20, unless a line says otherwise
- **Method:** I read the ReccoBeats Docusaurus site with plain HTTP. The API reference pages render client-side, so I took the endpoint parameters from the site's own JS bundles, which embed the OpenAPI spec. I made **two unauthenticated GET requests** to `api.reccobeats.com`; the docs say no key is needed. The IDs I used came from ReccoBeats' own doc examples, plus one well-known club track. I read the Mixed In Key (MIK) site, its FAQ, integration tutorials, workflow pages and release notes. I also read setflow.app's home page, `llms.txt`, privacy policy, terms and two blog posts. I signed up for nothing and downloaded or ran no installer. I uploaded no audio.
- **Labels:** **[V]** = verified on a primary source (vendor or official). **[S]** = secondary source. **[I]** = my inference, not stated anywhere.

---

## 1. Summary

- **ReccoBeats** is a **free, unauthenticated REST API** (`https://api.reccobeats.com`) run by what looks like **one developer under the "LatteBits" name**. It offers:
  - a Spotify-mirrored track, album and artist catalogue;
  - Spotify-style **audio features** (danceability, energy, valence, tempo, key, mode, loudness …);
  - **recommendations** from seed tracks;
  - an **upload endpoint** that analyses ≤30 s / ≤5 MB of audio.

  It appeared in early 2025, after Spotify locked new apps out of `/audio-features` and `/recommendations` on 2024-11-27, and it reproduces those endpoints' shape. There is no SLA, no published rate limit and no privacy policy. The ToS allows shutdown "at any time … without prior notice". [V] ([intro](https://reccobeats.com/docs/documentation/introduction), [ToS](https://reccobeats.com/docs/documentation/terms-of-service), [Spotify blog](https://developer.spotify.com/blog/2024-11-27-changes-to-the-web-api))
- **Fit for Stickwise:** weak. Stickwise works on local files with no Spotify IDs.
  - Track matching needs an ISRC, which many DJ files (promos, Bandcamp, edits, bootlegs) lack, or a fuzzy title/artist search.
  - The features are aimed at pop/streaming. Stickwise already computes BPM, key and a 1–10 energy locally (`crates/analysis/src/set_planner.rs:722`).
  - The only uniquely useful bits are **valence/danceability (mood)** and **"next track" discovery outside the user's library**.
  - **Recommendation: skip for v1.** At most, add later as an **opt-in, cached "enrich from internet" action** keyed by ISRC, and never upload audio. [I]
- **Mixed In Key** is the de facto source of **Camelot key + Energy 1–10** in DJ libraries.
  - It writes plain tags: the Initial Key frame, plus a comment such as `"8A - Energy 6"`, or energy in Grouping or Label.
  - **Reading users' existing MIK tags is cheap, high-value and offline.** Setflow does exactly this.
  - **Recommendation: do it.** Parse MIK energy and key on import. Prefer them over the computed energy, with a "source" badge. [V]/[I]
- **Setflow** reads MIK keys and energy from tags and measures energy in the browser from the audio. I found **no sign that it uses ReccoBeats**. [V] ([setflow vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key), [privacy](https://www.setflow.app/privacy))

---

## 2. ReccoBeats

### 2.1 Who runs it, history

| Item | Value | Source |
|---|---|---|
| Operator | "LatteBits" (schema.org Organization in the page head); footer "Copyright © 2025 LatteBits" | [V] [reccobeats.com](https://reccobeats.com/) |
| Team size | Docs are written in first person singular ("you can reach me at"). The changelog of 2026-05-25 says "I've officially returned to actively maintaining … after wrapping up some other projects". | [V] [intro](https://reccobeats.com/docs/documentation/introduction), [changelog](https://reccobeats.com/docs/changelog) |
| Developer identity | The LatteBits logo is hosted in GitHub user `c4phesua`'s repo `open-resource`. That profile links a LinkedIn page. | [V] [page head](https://reccobeats.com/), [GitHub API](https://api.github.com/users/c4phesua) |
| Funding / monetisation | Free; a Ko-fi "Buy me a coffee" button and Google AdSense script on the site | [V] [reccobeats.com](https://reccobeats.com/) |
| Sister product | **Lowkey Audio Engine** by LatteBits, advertised on the ReccoBeats home page. It is an offline desktop app for AI key detection, in-track **key-modulation timestamps**, 1–10 "global energy" and BPM, and it writes ID3 tags. Windows v1.0.2 is out; macOS is "coming soon". It costs a one-time $19 (early adopter; list price $39), sold via Lemon Squeezy, and needs online licence activation. | [V] [reccobeats.com](https://reccobeats.com/), [Lowkey](https://lattebits.com/lowkey/), [pricing](https://lattebits.com/lowkey/pricing.html), [download](https://lattebits.com/lowkey/download.html) |
| First seen | Earliest Wayback capture of reccobeats.com: **2025-02-24**. The earliest example timestamp in the docs is 2025-01-12. The changelog starts 2025-05-19. | [V] [Wayback CDX](https://web.archive.org/cdx/search/cdx?url=reccobeats.com&limit=3), [req/resp](https://reccobeats.com/docs/documentation/request-and-response), [changelog](https://reccobeats.com/docs/changelog) |
| Spotify context | On **2024-11-27** Spotify cut new or dev-mode apps off from Related Artists, **Recommendations, Audio Features, Audio Analysis**, featured playlists and 30 s previews. | [V] [Spotify blog](https://developer.spotify.com/blog/2024-11-27-changes-to-the-web-api) |
| "Born as a replacement"? | ReccoBeats never says so itself. But it launched about 2–3 months later, mirrors Spotify IDs and URLs, copies Spotify's feature names, ranges and description wording, and adds the same key/mode integers (2025-08-13). Spotify community threads point people to it as the workaround. | [I], [S] [Spotify community](https://community.spotify.com/t5/Spotify-for-Developers/Depending-on-deprecated-Audio-Features-API-for-my-Thesis-Help/td-p/6741862) |

**Changelog highlights** [V] ([changelog](https://reccobeats.com/docs/changelog)):

| Date | Change |
|---|---|
| 2025-05-19 | New recommendation system |
| 2025-05-24 | key/mode/tempo/popularity filters for recommendations |
| 2025-06-09 | Get audio features |
| 2025-06-17 | Negative seeds, `featureWeight` |
| 2025-07-29 | Multi audio-features endpoint |
| 2025-08-13 | key/mode and href added to features |
| 2025-12-10/13 | **ISRC accepted** in multi-track and multi-features |
| 2026-03-09 | Upload analysis accepts AAC/M4A/MP4 |
| 2026-05-25 | ToS published; maintainer "returned" |
| 2026-07-22 | **Track search API** |

### 2.2 Endpoints

- **Base URL:** `https://api.reccobeats.com`, all paths under `/v1`. [V] ([intro](https://reccobeats.com/docs/documentation/introduction))
- **Spec source:** parameters below come from the OpenAPI spec embedded in the docs' JS bundles. [V] ([API reference](https://reccobeats.com/docs/apis/reccobeats-api))

| Method + path | Input | Notes |
|---|---|---|
| `GET /v1/track?ids=` | 1–40 ids: **ReccoBeats UUID, Spotify ID or ISRC** | Track metadata |
| `GET /v1/track/{id}` | ReccoBeats UUID only | |
| `GET /v1/track/{id}/audio-features` | ReccoBeats UUID only | |
| `GET /v1/audio-features?ids=` | 1–40 ids: **UUID, Spotify ID or ISRC** | **The useful one for us** |
| `GET /v1/track/search` | `searchText` (title, 3–1000 chars, required), `artist`, `artistId`, `page`, `size` ≤50, `sort` asc/desc by popularity | Added 2026-07-22 |
| `GET /v1/track/recommendation` | See the parameter list below | |
| `GET /v1/track/{id}/album` | | Paged |
| `GET /v1/album`, `/v1/album/{id}`, `/v1/album/{id}/track`, `/v1/album/search` | | Catalogue |
| `GET /v1/artist`, `/v1/artist/{id}`, `/v1/artist/{id}/track`, `/v1/artist/{id}/album`, `/v1/artist/search` | | Catalogue |
| `POST /v1/analysis/audio-features` | multipart field `audioFile` | See 2.3 |

`GET /v1/track/recommendation` parameters:
- `size` 1–100, required.
- `seeds`: 1–5 UUIDs or Spotify IDs, required.
- `negativeSeeds`: 1–5.
- Optional target features: `acousticness`, `danceability`, `energy`, `instrumentalness`, `liveness`, `speechiness`, `valence` (all 0–1), `key` −1..11, `mode` 0/1, `loudness` −60..2, `tempo` 0–250, `popularity` 0–100.
- `featureWeight` 1–5.

General request rules:
- Array params can be repeated (`ids=a&ids=b`) or comma-separated. [V] ([request & response](https://reccobeats.com/docs/documentation/request-and-response))
- Errors come back as JSON `{timestamp, error, path, status}`, with internal codes such as 4002 (bad request), 4041 (not found) and 4291 (rate limit). [V] ([request & response](https://reccobeats.com/docs/documentation/request-and-response))
  - [I] The exception names (`MissingServletRequestParameterException`, `ConstraintViolationException`) show a Spring Boot backend behind Cloudflare.
- The docs list **login-type error codes** (4011 "Incorrect username or password", 4031 "Account is inactive"), and `/v3/api-docs` returns 401. [V] ([request & response](https://reccobeats.com/docs/documentation/request-and-response))
  - [I] Accounts or auth may have existed once or be planned.

**Real response shapes** (my two GETs, 2026-12-20) [V]:

```jsonc
// GET /v1/audio-features?ids=00aqkszH1FdUiJJWvX6iEl,USUM72104140
{"content":[
 {"id":"87c7acab-…","href":"https://open.spotify.com/track/7bGF2hNOP6SROacsxo1fCk","isrc":"USUM72104140",
  "acousticness":0.0201,"danceability":0.594,"energy":0.568,"instrumentalness":6.71E-6,"key":9,
  "liveness":0.347,"loudness":-6.745,"mode":1,"speechiness":0.0335,"tempo":113.988,"valence":0.237},
 {"id":"8212bab8-…","href":"https://open.spotify.com/track/00aqkszH1FdUiJJWvX6iEl","isrc":"USUM72104140",
  "acousticness":0.0217,"danceability":0.606,"energy":0.57,…,"tempo":114.033,"valence":0.258}]}

// GET /v1/track/search?searchText=Cola&artist=CamelPhat&size=2
{"content":[{"id":"fd7089d2-…","trackTitle":"Cola","artists":[{"id":"…","name":"CamelPhat","href":"https://open.spotify.com/artist/…"},
  {"name":"Elderbrook",…}],"durationMs":223869,"isrc":"GBCPZ1711555","ean":null,"upc":null,
  "href":"https://open.spotify.com/track/0aL5jEWqfIwNDB3tdzyzH4","availableCountries":"AR,AU,…","popularity":74}, …],
 "page":0,"size":2,"totalElements":73,"totalPages":37}
```

Observations from those two calls:
- **One ISRC can return several rows**, one per Spotify release of the same recording, with slightly different values: tempo 113.988 vs 114.033, valence 0.237 vs 0.258. [V]
  - [I] The features are computed by ReccoBeats' own model on each Spotify item's audio, not copied from Spotify. Stickwise would need to pick or average.
- The features response has **no title, artist or duration**. A second call (`/v1/track?ids=`) is needed to confirm the match. [V]
- No `X-RateLimit-*` headers were returned; `cache-control: no-store`. [V]
- The docs' track example still includes Spotify `popularity` and `availableCountries`. [V] ([track resource](https://reccobeats.com/docs/documentation/Resources/track))

### 2.3 Upload analysis (`POST /v1/analysis/audio-features`)

[V] ([audio feature extraction doc](https://reccobeats.com/docs/documentation/Analysis/audio-features-extraction), [changelog](https://reccobeats.com/docs/changelog))

- **Request:** multipart field `audioFile`.
- **File size:** **max 5 MB**.
- **Formats:** MP3, OGG/Vorbis, AIFF/AIFC, WAV, plus AAC, M4A and MP4 since 2026-03-09.
- **Length:** **max 30 s of audio; anything longer is truncated**. The doc suggests splitting long tracks and averaging the results. Recommended sample rate is 44.1 kHz.
- **Returns:** acousticness, danceability, energy, instrumentalness, liveness, loudness, speechiness, tempo, valence.
  - The doc's example shows **no key/mode** for uploads.
- **Errors:** 400 "Unsupported file type", 415 for a missing Content-Type.
- **Privacy:** **No statement on whether uploaded files are stored or used for training.** The sitemap has no privacy policy page; the only legal page is the ToS. [V] ([sitemap](https://reccobeats.com/sitemap.xml))
  - [I] For Stickwise this means sending users' copyrighted audio to an anonymous third party with no data-handling promise. **Do not use.**

### 2.4 Auth, rate limits, pricing, terms

- **Auth:** none. **Price:** free, "for both personal and commercial projects". [V] ([ToS](https://reccobeats.com/docs/documentation/terms-of-service), last updated 2026-05-25)
- **Rate limits:** "configured internally", not published. Exceeding them returns 429 with `Retry-After`. Spamming "may lead to temporary blocking"; the operator may "rate-limit, block, or terminate access to any IP address without notice". [V] ([rate limiting](https://reccobeats.com/docs/documentation/rate-limiting), [ToS](https://reccobeats.com/docs/documentation/terms-of-service))
  - [I] Every Stickwise user hits it from their own IP, so per-IP limits are less of a problem than for a server. Bulk-enriching a 20k-track library would still need throttling: 40 IDs per call ≈ 500 calls.
- **Caching:** the docs actively **recommend caching** ("cache recommendations to reduce the number of requests"). The ToS says nothing against storing results. [V] ([rate limiting](https://reccobeats.com/docs/documentation/rate-limiting))
- **Attribution:** none required. [V] ([ToS](https://reccobeats.com/docs/documentation/terms-of-service))
- **Data origin warning:** "core foundational metadata … is aggregated from Spotify data … You are responsible for ensuring that your application's use of this metadata complies with all applicable third-party terms." Audio features, clustering and recommendations are "generated entirely by our custom, homemade service". [V] ([ToS](https://reccobeats.com/docs/documentation/terms-of-service))
  - [I] Metadata scraped from Spotify carries Spotify-ToS risk for the *integrator*. Using only the derived features (energy, valence) keyed by ISRC is the lower-risk subset.
- **Warranty:** AS-IS, no warranty; liability excluded; "We reserve the right to modify, suspend, or shut down the API … at any time … without prior notice." [V] ([ToS](https://reccobeats.com/docs/documentation/terms-of-service))

### 2.5 Reliability, maturity, accuracy

- **Maturity:** one maintainer, about 22 months old. There was a maintenance gap before 2026-05-25 ("returned … after wrapping up other projects"). [V] ([changelog](https://reccobeats.com/docs/changelog))
- **Docs quality:** the extraction doc's cURL example still points at `http://localhost:3000`. [V] ([audio feature extraction doc](https://reccobeats.com/docs/documentation/Analysis/audio-features-extraction))
- **User reports:** in Spotify community threads, users report both "saved me on a mobile project" and "just never works reliably sadly". [S] ([Spotify community](https://community.spotify.com/t5/Spotify-for-Developers/Depending-on-deprecated-Audio-Features-API-for-my-Thesis-Help/td-p/6741862))
- **Adoption:** the CRAN R package `taylor` ships a `get_reccobeats_audio_features()` wrapper. [S] ([rdrr.io](https://rdrr.io/cran/taylor/man/get_reccobeats_audio_features.html)) API directories (apis.io, API Evangelist) list it. [S] ([apis.io](https://apis.io/providers/reccobeats/))
- **Accuracy vs Spotify:** **no published benchmark** from ReccoBeats or anyone else that I found.
  - The model, training data and whether it analyses full tracks or 30 s previews are all undisclosed.
  - The documented upload limit is 30 s. [I] So the catalogue features probably also come from short excerpts, which is a poor fit for 7-minute club tracks with long intros.
  - The two ISRC rows above differing by about 0.04 BPM and 0.02 valence shows per-item model variance, not a lookup. [I]
- **Catalogue coverage:** the catalogue is Spotify-derived. [I] Beatport-only, Bandcamp-only, promo-pool and white-label tracks will be missing. A mainstream club track (CamelPhat "Cola") was present (73 search hits). [V]

---

## 3. Fit for Stickwise

### 3.1 What Stickwise already has (local, offline)

- **Set planner:** `crates/analysis/src/set_planner.rs`. It orders tracks along energy curves (WarmUp/PeakTime/Closing/Journey), scores Camelot, tempo and energy jumps, and plans transitions (mix-in/out, drops, breaks).
- **Energy 1–10:** computed from the 3-band waveform between mix-in and mix-out, from loudness, bass, brightness and tempo (`set_planner.rs:722`). Wiring: `app/src-tauri/src/library_cmds.rs:1221` (`plan_track`). It defaults to 5.0 when there is no ANLZ.
- **Tag import:** `crates/library/src/folders.rs:105-128` reads the comment, `ItemKey::InitialKey` (converted from Open Key to Camelot), Label and BPM via `lofty` 0.25. **It does not read Grouping, ISRC or any MIK energy.**
- **Key parsing:** `set_planner::camelot()` accepts "8A", "08B" (MIK zero-padded) and musical names.

### 3.2 Matching local files to ReccoBeats

1. **ISRC from tags.** This is the best key; `/v1/audio-features?ids=` accepts ISRC directly, 40 per call.
   - Tag frames: ID3 `TSRC`, Vorbis `ISRC`, MP4 `----:com.apple.iTunes:ISRC`; lofty `ItemKey::Isrc`.
   - [I] Beatport, Traxsource and Juno downloads usually carry ISRC. Bandcamp, promos and rips often don't.
   - Expect duplicates per ISRC (see 2.2). Take the median, or the row whose `durationMs` (from `/v1/track`) is closest to the file.
2. **Fallback search:** `GET /v1/track/search?searchText=<title>&artist=<artist>`, then verify duration within ±2 s and fuzzy-match the artists.
   - [I] Remix and edit naming ("Extended Mix" vs radio edit) will cause false matches, and Spotify often only carries radio edits, so durations will differ. The match rate for DJ libraries is likely low.
3. **Spotify ID:** Stickwise has none.
4. **Upload:** rejected, because of privacy and the 30 s limit (2.3).

### 3.3 What would help a planner, and what we can do ourselves

| Field | Planner use | Do it locally instead? |
|---|---|---|
| tempo, key/mode | Ordering | **Already local**: beatgrid and key analysis on the full track. Better than a 30 s guess. |
| energy (0–1) | Energy curve | **Already local** (waveform energy 1–10). MIK tags are better still (§4). |
| loudness | Gain matching | Local (LUFS from decoded audio) [I] |
| **valence** (mood), **danceability** | "Dark vs uplifting" axis, extra transition cost term | Hard to do well locally. Needs an ML model, e.g. Essentia/MusiCNN-style mood classifiers [I]. **This is ReccoBeats' only real value-add for library tracks.** |
| instrumentalness / speechiness | Avoid vocal-on-vocal clashes | Local vocal-activity detection is feasible (stems/VAD) [I] |
| `/track/recommendation` | "What to play next" **outside** the library: discovery or a shopping list | Not possible locally. Results are Spotify tracks (pop-skewed) and not ownable files. Weak fit for a USB-export tool. |

### 3.4 Recommendation

- **Skip ReccoBeats for the Set Planner MVP.** [I]
  - The planner's core inputs (BPM, key, energy, structure) are already local and full-track.
  - The service is a single-maintainer free API with no SLA or privacy policy, and it can shut down without notice.
  - Its data is pop/Spotify-skewed, and DJ-library match rates would be low.
- **If we revisit**, make it an **optional "Online enrichment" toggle, off by default**: [I]
  - send ISRC only, never audio;
  - batch 40, throttle, back off on 429/`Retry-After`;
  - cache permanently in the library DB with source = `reccobeats` and a fetch date;
  - use only valence and danceability as an extra "mood" dimension;
  - never overwrite local BPM, key or energy;
  - degrade gracefully when the API is gone.
- **Better investment:** read MIK tags (§4.5) now. Later, consider a **local mood model** (ONNX, run in the existing analysis pipeline) for valence-like data that works offline and on every track. [I]

---

## 4. Mixed In Key

### 4.1 Products relevant to set planning

- **Mixed In Key 12 / 12 Pro:** current version as of 2026-12. It is a one-time purchase; the 30-day money-back guarantee was confirmed on the MIK 11 Pro FAQ. [V] ([learn-more](https://mixedinkey.com/learn-more/), [Pro](https://mixedinkey.com/pro/), [holiday sale](https://mixedinkey.com/holiday-sale-2026/))
- **Standard edition:**
  - key detection in Camelot ("8A") or musical notation;
  - BPM;
  - **Energy Level 1–10**, which MIK calls "Unique Energy Level ratings";
  - up to **8 automatic cue points**;
  - tag editing, playlists.
  - [V] ([learn-more](https://mixedinkey.com/learn-more/), [Serato integration](https://mixedinkey.com/integration/serato-integration/))
- **Pro edition (11 Pro FAQ):**
  - mashup suggestions;
  - two deck players to test transitions;
  - "mixout ideas";
  - stem separation;
  - pitch shift and looping;
  - idea filters by energy, BPM or playlist.
  - [V] ([MIK Pro FAQ](https://mixedinkey.com/faq/mixed-in-key-pro/))
- **Pro edition (12 Pro adds):**
  - **"Dynamic Playlist"**: load a track and it pulls records from your collection that fit its key and energy, updating as you pick.
  - **"DJ Mix"** for testing transitions.
  - Chord-progression comparison with MIDI export.
  - 4-stem decks.
  - **Camelot key, optionally with energy, burned into cover art** so it is readable on the CDJ. This option is in both Standard and Pro.
  - [V] ([Pro](https://mixedinkey.com/pro/))
- **"DJ Mix Mode":** MIK's set-planning workflow ("find possible next songs, build a harmonic section"). MIK itself frames Pro as giving ideas, "not lock[ing] you into one order". [V] ([plan a DJ set workflow](https://mixedinkey.com/workflows/plan-a-dj-set-with-harmonic-mixing/))
- **MIK 11 (late 2024)** added nested playlists, advanced filtering by key, tempo, genre or energy, a song info panel and "Snap Cue". [S] ([Mixdown](https://mixdownmag.com.au/news/mixed-in-key-announces-version-11-packed-with-new-features-fordjs-and-music-producers/), [Magnetic](https://magneticmag.com/2025/01/mixed-in-key-11-review/))
- **Mashup 2.5:** an older standalone mashup/mix tool, still in the Complete Collection. [V] ([holiday sale](https://mixedinkey.com/holiday-sale-2026/), [Mashup FAQ](https://mixedinkey.com/faq/mashup/))
- **Mixed In Key Studio Edition:** for producers (keys of samples and loops), not set planning. [V] ([MIK FAQ](https://mixedinkey.com/faq/mixed-in-key/))
- **DJ.Studio:**
  - a timeline "DAW for DJs" with a "harmonize" auto-ordering by BPM, key and energy;
  - reads the MIK library and, "with your MIK VIP Code", MIK energy segments and cue points;
  - sold separately: Pro US$129, Pro+Stems US$149 (sale);
  - MIK Pro exports favourite mashups to DJ.Studio (11.1.0, 2025-09-15).
  - [V] ([MIK DJ.Studio page](https://mixedinkey.com/dj-studio/), [Pro release notes](https://mixedinkey.com/release-notes/mixed-in-key-pro/))
  - [I] DJ.Studio is the closest "MIK-family" equivalent of the Stickwise set planner, and a direct competitor for "listen to the set".

### 4.2 Pricing

- **12 Pro:** "50% off" in the Holiday Sale. Current USD list prices are rendered by the JS shop (Paddle) and were not visible in static HTML. [V] ([holiday sale](https://mixedinkey.com/holiday-sale-2026/))
- **MIK 11 (Setflow's check, 2026-11-19, Black Friday):** Standard £40, Pro £49. [S] ([Setflow vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key))
- **MIK 11 Pro regular price:** £49 / €58 / $58. [S] ([We Are Crossfader](https://wearecrossfader.co.uk/?p=226851))
- **Licences:** Pro installs on up to 3 computers, and one purchase covers Mac and Windows. [V] ([MIK Pro FAQ](https://mixedinkey.com/faq/mixed-in-key-pro/))

### 4.3 How MIK writes its data

- **Configured at:** *Settings → Tag Options*. [V] ([add key & BPM tags](https://mixedinkey.com/workflows/add-key-and-bpm-tags/), [fix missing tags](https://mixedinkey.com/workflows/fix-missing-key-or-bpm-tags/), [sort by energy](https://mixedinkey.com/workflows/sort-songs-by-energy-level/))
- **What to write:** Only Key | Only Energy Level | Key + Energy Level | Key + Tempo | Key + Tempo + Energy Level | "Update custom Initial Key".
- **Where to write key text:** in front of artist | in front of song name | end of song name | **in front of comment** | overwrite comment.
- **Energy-specific placements:** "Write Energy Level in front of grouping" and "Overwrite Label with Energy". Fields named: Comments, Grouping, Label, custom field.
- **Notation:** Camelot in comment tags is optional; zero padding ("05A") is optional. [S]/[V] ([MIK workflow pages via search](https://mixedinkey.com/workflows/add-key-and-bpm-tags/))
- **Defaults for rekordbox:** key goes to the dedicated **Key** column **and** **Comments**. [V] ([rekordbox integration](https://mixedinkey.com/integration/rekordbox-integration/))
- **Canonical comment format** as shown in DJ apps: **`"2A – Energy 7"` / `"1B – Energy 7"`**. The Serato troubleshooting steps say to enable "Key + Energy", saved "Before Comments", plus the "Initial Key" checkbox. [V] ([Serato integration](https://mixedinkey.com/integration/serato-integration/))
  - [I] The separator varies: "-" or an en dash "–", with spaces. Parse with a regex, not a fixed string.
- **Hidden energy frame:** an ID3 **`TXXX:EnergyLevel`** (value e.g. "6") is reported in the jaudiotagger issue tracker and the dBpoweramp forum. MIK doesn't document it. [S] ([jaudiotagger #191](https://bitbucket.org/ijabz/jaudiotagger/issues/191/add-support-for-all-the-fields-beatunes), [dBpoweramp forum](https://forum.dbpoweramp.com/showthread.php?p=131389))
  - **To verify** on a real MIK-tagged file.
- **Cue points:**
  - Serato: written into the file's Serato tags. Each cue is labelled with its energy, e.g. "Energy 7" for the drop.
  - Traktor: written into `collection.nml`.
  - rekordbox: via a **rekordbox XML** (MIK writes an "MIK Cue Points" playlist into the user's exported XML; the user imports it into the collection). This needs rekordbox 6+.
  - **WAV:** MIK "analyzes, but it doesn't tag the files" (MIK 10 FAQ, both platforms).
  - [V] ([Serato integration](https://mixedinkey.com/integration/serato-integration/), [Traktor integration](https://mixedinkey.com/integration/traktor-integration/), [rekordbox cue points](https://mixedinkey.com/rekordbox-cue-points/), [MIK FAQ](https://mixedinkey.com/faq/mixed-in-key/))
- **Who reads it:**
  - rekordbox: "Reload Tags", then the Key + Comments columns.
  - Serato: Key + Comments.
  - Traktor: Comments + "Key Text".
  - Engine DJ has an MIK integration page. Its body didn't render statically, so details are unknown.
  - [V] ([rekordbox integration](https://mixedinkey.com/integration/rekordbox-integration/), [Serato integration](https://mixedinkey.com/integration/serato-integration/), [Traktor integration](https://mixedinkey.com/integration/traktor-integration/), [Engine DJ integration](https://mixedinkey.com/integration/engine-dj/))
  - rekordbox, Traktor and Serato have no portable energy field, which is why the MIK 1–10 scale in text fields became the convention. [S] ([Setflow vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key))

### 4.4 API / SDK / licensing

- I found no public MIK API, SDK or algorithm licensing programme on mixedinkey.com.
- The only third-party integration I saw is DJ.Studio's, gated by an MIK VIP code. [V] ([MIK DJ.Studio page](https://mixedinkey.com/dj-studio/))
- MIK calls its key algorithm "patented". [V] ([rekordbox integration](https://mixedinkey.com/integration/rekordbox-integration/))
- [I] Integration = **read the tags the user's MIK wrote**. That is clean, needs no licence and is what Setflow does.

### 4.5 How Stickwise should read MIK data (suggested)

[I] All of this extends `crates/library/src/folders.rs` (lofty 0.25):

1. **Key:**
   - Keep `ItemKey::InitialKey`. MIK may write "8A", "08A" or musical keys; `set_planner::camelot()` handles all three.
   - When InitialKey is empty, also accept a **leading Camelot token in the comment** (`^\s*0?([1-9]|1[0-2])[AB]\b`).
2. **Energy (new `mik_energy: Option<u8>` column):** check these in order:
   1. ID3 `TXXX` with description `EnergyLevel`, via lofty's `Id3v2Tag` user-text lookup (verify the API name). For MP4/Vorbis, check `ENERGYLEVEL`-style freeform keys on a sample file.
   2. Comment matching `(?i)\benergy\s*(10|[1-9])\b`.
   3. Grouping (`ItemKey::ContentGroup`, `TIT1`) with the same regex, or a bare `^\s*(10|[1-9])\s*$`.
   4. Label (`ItemKey::Label`, `TPUB`) with the same regex, or a bare number. Only accept a bare number when other MIK evidence exists, e.g. a Camelot token in the comment, so real record labels aren't misread.
3. **Planner priority**, the same as Setflow's ([Setflow vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key)):
   1. user-set energy;
   2. MIK energy;
   3. computed energy (`set_planner::energy`).
   - Show the source in the UI. Never overwrite the user's tags.
4. **rekordbox import path:** when the library comes from rekordbox XML or `master.db`, the MIK text lives in the track's Comments (and Grouping/Label) there too, so apply the same parser.
5. **Optional later:** read Serato cue markers written by MIK (`GEOB "Serato Markers2"`) to pick up MIK's 8 cues with their "Energy N" labels.
6. **Tests:** fixture files tagged in each MIK mode: comment-prefix, grouping, label, TXXX.

---

## 5. Does Setflow use ReccoBeats or MIK? (quick check)

- **MIK: yes, reads tags.**
  - "BPM, key and genre arrive intact, Mixed In Key keys and energy included — zero re-analysis." [V] ([setflow.app](https://www.setflow.app/))
  - It reads "Energy 1–10" from **Label, Grouping or Comments**.
  - On Traktor it prefers MIK's key ("06A") from Key Text or the start of the comment.
  - Energy priority: user > MIK > measured.
  - It writes no tags back.
  - [V] ([Setflow vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key), [track energy levels](https://www.setflow.app/blog/dj-track-energy-levels))
- **Own energy measurement:** "Library Health" listens to short snippets **in the browser**, measuring "how busy its drums and percussion are", and "audio is never uploaded". Before this, energy came from MIK, track colour or a genre and tempo guess. [V] ([Setflow vs MIK](https://www.setflow.app/blog/setflow-vs-mixed-in-key), [terms](https://www.setflow.app/terms), [track energy levels](https://www.setflow.app/blog/dj-track-energy-levels))
- **ReccoBeats: no evidence.**
  - None of the home page, `llms.txt`, privacy policy, terms or the MIK comparison mentions ReccoBeats or Spotify audio features.
  - The privacy policy lists only Stripe, **Anthropic** (genre/artist fixes) and **OpenAI** (AI set analysis) as data recipients.
  - [V] ([privacy](https://www.setflow.app/privacy), [llms.txt](https://www.setflow.app/llms.txt))
  - [I] The claim that Setflow uses ReccoBeats is probably a mix-up with web tools that start from Spotify playlists. Treat it as unconfirmed.

---

## 6. Open questions

1. What is the exact MIK 12 tag layout: the `TXXX:EnergyLevel` frame, MP4/FLAC equivalents, the comment separator ("-" vs "–"), and what "Overwrite Label with Energy" writes (bare "6" or "Energy 6")? → Inspect 3–4 MIK-tagged files from the owner's library (read-only), one per Tag Options mode.
2. Does MIK 12's "Key + energy" cover-art option overwrite embedded artwork? It would interact with Stickwise's artwork export (commit `febcf1f`). [I]
3. What share of the owner's library has ISRC tags? This decides whether ReccoBeats is even matchable. → A one-off count via lofty.
4. Are ReccoBeats' catalogue features computed on 30 s previews or full tracks? What are the real rate limits? → Unknown; only the maintainer can answer (contact email on site).
5. Is ReccoBeats' Spotify-sourced metadata a legal risk for a shipped commercial app (Spotify Developer Terms)? → Needs legal reading before any integration. [I]
6. Could Lowkey (same maintainer) become a commercial competitor in "local key + modulation + energy, ID3 writer"? Its macOS build isn't out yet. Track it. [I]
7. How does Engine DJ show MIK energy (Comments only?), and does Stickwise's Engine export (`crates/engine-library/src/write.rs`) carry comments through? → Check before promising "MIK energy on Denon".
