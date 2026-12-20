# Dajent (DaJent): competitor research

- **Written:** 2026-12-20
- **Pages accessed:** all on 2026-12-20, unless a line says otherwise
- **Method:** dajent.co publishes `/llms.txt` and a Markdown copy of every page (`/<path>.md`), so almost every claim below comes from the vendor's own text. I also read the electron-updater release feed (metadata only), the beehiiv newsletter, UCSB press pages, and public counts on Discord, Instagram and TikTok. YouTube was blocked by a consent wall. No installer was downloaded or run.
- **Labels:** **[V]** = verified on a primary source (vendor or official). **[S]** = secondary source. **[I]** = my inference, not stated anywhere.

---

## 1. Summary

DaJent is a cloud-first "DJ library management / set-prep" product from **DaJent LLC**, a small, young US startup. It is a desktop app (Electron, macOS and Windows) plus a web app. It analyses your tracks for BPM, key, energy, mood/vibe, structure and hot cues, lets you tag in your own words, and builds sets along an energy curve. It also has an LLM chat assistant called "Crew", music discovery ("Crate Digger"), and a feature that finds the cheapest legal store for a track ("Acquire"). Output goes to rekordbox (written directly into the rekordbox database, no XML), to Serato (`.crate` files plus cues in the audio files), and to **Pioneer CDJ USB in PDB/ANLZ format**. [V] ([home](https://www.dajent.co/index.md), [llms.txt](https://www.dajent.co/llms.txt), [downloads](https://www.dajent.co/downloads/))

**Verdict for Stickwise:** a **direct competitor on the "analysis + rekordbox-compatible USB export without rekordbox" pitch**. The philosophy is very different: cloud, subscription, LLM agent, discovery and buying, Windows and Serato. It is still tiny (Discord has 52 members) but has a marketing engine behind it. It is worth borrowing ideas from. Integration options are minimal: there is no public API.

## 2. Company

| Item | Value | Source |
|---|---|---|
| Legal entity | DaJent LLC, a Delaware LLC | [V] [about](https://www.dajent.co/about.md) |
| Registered address | 8 The Green STE B, Dover, DE 19901 (a registered-agent address) | [V] [contact](https://www.dajent.co/contact.md) |
| Team base | Santa Barbara, California | [V] [about](https://www.dajent.co/about.md) |
| People | **Octavio Gzain, Michael Luk, Julie Vang**, named as "the DaJent team" in UCSB New Venture Competition photos. Julie Vang signs the newsletters. Roles and titles are not published. | [V] [UCSB TMP finalists](https://tmp.ucsb.edu/news/ucsbs-2026-new-venture-competition-finalists-announced), [UCSB TMP winners](https://tmp.ucsb.edu/news/ai-legal-timekeeping-startup-wins-ucsbs-27th-annual-new-venture-competition), [newsletter](https://dajent-newsletter.beehiiv.com/) |
| Origin | UCSB Technology Management "New Venture Competition" 2025/26. The program starts in October; the fair was 2026-04-23; DaJent took **2nd place and a $7,500 prize** at the finals on 2026-05-20. | [V] [UCSB TMP](https://tmp.ucsb.edu/news/ai-legal-timekeeping-startup-wins-ucsbs-27th-annual-new-venture-competition) |
| Founded | 2026, per Slashdot | [S] [Slashdot](https://slashdot.org/software/p/DaJent/) |
| Funding | Nothing public beyond the NVC prize. The privacy policy mentions "financing" only in boilerplate. | [V]/[I] |
| Contact | hello@dajent.co, Discord, Instagram @dajent.co, TikTok @dajent.co, YouTube channel, beehiiv newsletter | [V] [links](https://www.dajent.co/links/) |

The founders page lists "founders residency" beta DJs: Andy Q, DJ Truman, DJSuze, Brian S, Pedro V (Colombia), Chedarness, Kai and Ryan Y, nearly all from Santa Barbara. [V] ([founders](https://www.dajent.co/founders/)) [I] The site's "Andy Q" may be the Andy Quach pictured on the CoListable NVC team; unconfirmed.

## 3. Target users and the problem

- **Target user:** gigging and semi-pro DJs (bars, weddings, clubs), plus beginners. Plus is pitched "for DJs who gig at most once a week" and Pro "for DJs who gig multiple times a week". [V] ([pricing](https://www.dajent.co/pricing.md))
- **Problem pitch:** "10 hours of prep for 2 hours of music"; discovery rabbit holes across Beatport, Juno and Bandcamp; "80% of your library buried". [V] ([home](https://www.dajent.co/index.md), [founders](https://www.dajent.co/founders/))
- **Positioning:** "You pick every track. DaJent never auto-mixes." The "taste profile" learns from what you keep, cut and play. [V] ([home](https://www.dajent.co/index.md))
- **Explicit non-goals:** live mixing, streaming or renting music, production, mastering, **stem separation**, automatic track selection. [V] ([llms.txt](https://www.dajent.co/llms.txt))
  - This contradicts the privacy policy and terms, which list "stems" among the derived outputs. [V] ([privacy](https://www.dajent.co/privacy.md), [terms](https://www.dajent.co/terms.md)) [I] Stems were probably planned or prototyped and then dropped; the legal text is stale.

## 4. Features

The four-step pitch is "Discover → Acquire → Curate → Perform". [V] ([home](https://www.dajent.co/index.md))

### Library and import
- Import a folder of files, or "your whole rekordbox or Serato library". [V] ([home FAQ](https://www.dajent.co/index.md))
- **Direct rekordbox import:** "Import straight from your Rekordbox database: no more exporting an XML file", added in v1.0.8 (late Aug 2026). [V] ([newsletter 2026-08-29](https://dajent-newsletter.beehiiv.com/p/dajent-update-now-play-next))
  - [I] This means reading rekordbox 6/7 `master.db`. That fits the bundled **SQLite3 Multiple Ciphers** (SQLCipher-compatible) library. [V] ([open-source](https://www.dajent.co/open-source.md))
- **Serato import:** "Pull your crates, tracks and cues in from your live Serato library". [V] ([downloads](https://www.dajent.co/downloads/))
- **Watched folders:** new files are imported and analysed automatically (desktop only). [V] ([downloads](https://www.dajent.co/downloads/))
- **Duplicate scan** across the whole library (v1.0.8). [V] ([newsletter](https://dajent-newsletter.beehiiv.com/p/dajent-update-now-play-next))
- **Custom tags and mass edit** of tags, BPM, key and energy (Sept 2026). [V] ([newsletter 2026-09-22](https://dajent-newsletter.beehiiv.com/p/new-tools-more-time-starting-now))
- **MusicBrainz** lookups to enrich metadata. [V] ([privacy §5](https://www.dajent.co/privacy.md))
- **YouTube** account connection: import and sync playlists and video metadata. [V] ([privacy §5a](https://www.dajent.co/privacy.md))
- A YouTube tutorial is titled "How to Import Your Music from Rekordbox & Serato"; per search snippets it shows four import paths. [S] ([YouTube](https://www.youtube.com/watch?v=NkYUuvei9Bs), not watched because of the consent wall)

### Analysis
- **BPM, key, energy (1–10), genre, "vibes"** (Vocal, Instrumental, Hypnotic, Percussive, Melodic, Psychedelic, Deep), mood, waveforms, beatgrids, embeddings. [V] ([energy guide](https://www.dajent.co/blog/dj-energy-levels-guide.md), [privacy](https://www.dajent.co/privacy.md))
- **Song structure:** intro, build, drop, break, outro ("six section kinds"). The model was **trained on the Raveform dataset** (Kim et al., TISMIR 2026, CC BY 4.0); DaJent owns the weights. [V] ([open-source](https://www.dajent.co/open-source.md))
- **Auto hot cues:**
  - July 2026: "Auto-detected cue points from an energy-step classifier, capped to the roughly six that actually matter". [V] ([newsletter 2026-07-30](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-one))
  - Now: up to 8 hot cues on an 8-pad layout, snapped to the grid, exported to rekordbox as hot cues A–H plus memory cues and loops. [V] ([hot cues post](https://www.dajent.co/blog/how-to-set-hot-cues.md))
- **Manual beat-grid editor.** [V] ([newsletter 2026-07-30](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-one))
- **ML backbone:** the privacy policy lists "Audio-analysis machine-learning models (MuQ-based)". [V] ([privacy §5](https://www.dajent.co/privacy.md))
  - [I] MuQ is a self-supervised music representation model (Tencent AI Lab, 2025); that detail is from my background knowledge.
  - The desktop app bundles PyTorch wheels, ONNX Runtime, numpy, scipy, soundfile, soxr and FFmpeg. [V] ([open-source](https://www.dajent.co/open-source.md))
- **Where analysis runs:** in the cloud (subscriptions), or **locally** on the desktop with a Library Pass ("Mass tags up to 10,000 songs on your own machine"). Local analysis needs an Apple-silicon Mac on macOS 15+, or Windows 10/11, with 16 GB RAM. [V] ([pricing](https://www.dajent.co/pricing.md))

### Sets and recommendations
- **Set builder / "Set Spine Builder":** lay tracks along an energy curve on a canvas, drag the arc, and "steer the recommendations". A target line is compared with each track's actual energy. Filters cover genre, BPM and date. [V] ([newsletter](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-one), [energy guide](https://www.dajent.co/blog/dj-energy-levels-guide.md))
- **Transition preview:** hear two songs blended inside DaJent. [V] ([newsletter 2026-07-30](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-one))
- **Crate Digger:** recommendations from your own library, and discovery from SoundCloud, Spotify and DJ pools, "tuned to your taste profile". [V] ([comparison post](https://www.dajent.co/blog/best-dj-library-management-software.md))
- **Acquire:** finds legal stores (Beatport, Juno, Bandcamp) with prices, "one click". [V] ([home](https://www.dajent.co/index.md))
- **Crew:** an in-app LLM chat assistant ("The Agent for DJs"), metered per week. A "full gig prep" counts much more than a quick question, and actions such as an export or a cart only count once you confirm them. **The model provider is Google Gemini API**; conversations are traced in LangSmith and analysed in PostHog. [V] ([pricing FAQ](https://www.dajent.co/pricing.md), [privacy §2, §5](https://www.dajent.co/privacy.md), [Instagram bio](https://www.instagram.com/dajent.co/))

### Export (the most relevant part for Stickwise)

**rekordbox**
- "Playlists go straight into your Rekordbox library … No exporting an XML". [V] ([downloads](https://www.dajent.co/downloads/))
- [I] This writes into `master.db` directly, which is riskier than XML.

**CDJ USB**
- Written "in Rekordbox's own format: cues, beat grids and all". [V] ([downloads](https://www.dajent.co/downloads/))
- "rekordbox-compatible PDB/ANLZ format for Pioneer CDJs". [V] ([llms.txt](https://www.dajent.co/llms.txt))
- Contents: hot cues, memory cues, loops, beat grids, **3-band waveforms**, genre, key, rating, artwork and comments. [V] ([newsletter 2026-07-30](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-one))
- USB export "**Works through Chrome**, or through our newly released desktop app". [V] (same newsletter)
  - [I] In the browser this probably uses the File System Access API.
- v1.0.8: "USB exports are safer now: repeat exports won't scramble your covers, keys, or folder structure". So they had the same corruption and consistency bugs Stickwise is built to avoid. [V] ([newsletter 2026-08-29](https://dajent-newsletter.beehiiv.com/p/dajent-update-now-play-next))
- Plan limits: no USB export on Free. Plus and the Pass export only "from the machine that holds your files". Pro exports "from any machine", using cloud copies of the audio. [V] ([pricing](https://www.dajent.co/pricing.md))

**Energy and tags in the export**
- Energy 1–10 becomes rekordbox **star rating, two points per star**. [V] ([energy guide](https://www.dajent.co/blog/dj-energy-levels-guide.md))
- Vibe tags can go into the rekordbox **comments** field. [V] (same)

**Serato**
- Playlists go out "as real `.crate` files, with your DaJent cues embedded into the files themselves. Your own cues are never overwritten." **Serato write-back is Mac only.** [V] ([downloads](https://www.dajent.co/downloads/), [pricing](https://www.dajent.co/pricing.md))

**Not mentioned anywhere I read**
- **OneLibrary / `exportLibrary.db`**
- **Denon Engine (`m.db`)**
- **MYSETTING.DAT** and other player settings
- **Traktor export.** The beta-era founders page tagline says "rekordbox · serato · traktor", and the terms name Traktor as third-party software, but no Traktor feature is described. [V] ([founders](https://www.dajent.co/founders/), [terms §10](https://www.dajent.co/terms.md))
- VirtualDJ, Engine DJ, Apple Music/iTunes: no export mentioned. [V] (absent from all pages listed in §12)

### Other
- **Mobile:** no app-store app found. The web app ships a PWA manifest. Its source has a code comment: "gym vertical Phase 1 — the mobile class player … /coach". [V] (HTML source of [beta.dajent.co/signup](https://beta.dajent.co/signup)) [I] They are exploring a fitness-instructor ("coach") product on the same platform.
- **Cloud sync:** "Cloud-synced across every device · one account, no per-device licences". [V] ([home](https://www.dajent.co/index.md))
- **Refer-a-friend** and an **affiliate program** (30% recurring for 12 months, run by PromoteKit). [V] ([affiliates](https://www.dajent.co/affiliates.md), [terms](https://www.dajent.co/terms.md))

## 5. Platforms and tech stack

| Layer | Finding | Source |
|---|---|---|
| Desktop shell | **Electron 45.0.0** (Chromium 156) | [V] [open-source](https://www.dajent.co/open-source.md) |
| Auto-update | electron-updater feeds `latest-mac.yml` / `latest.yml` on Supabase Storage (`app-releases` bucket), with a Cloudflare R2 mirror | [V] feed URLs in [downloads](https://www.dajent.co/downloads/) JS; [latest-mac.yml](https://jzpstpehdxoieaqksmnb.supabase.co/storage/v1/object/public/app-releases/latest-mac.yml) |
| Current version | **2.0.7-a**, released 2026-12-13 (mac and win) | [V] same feeds |
| Artifacts | `DaJent-2.0.7-a-arm64.dmg` **≈1.44 GB**; `DaJent-2.0.7-a-x64.dmg` ≈148 MB; `DaJent-Setup-2.0.7-a.exe` ≈1.60 GB; minimum macOS 13 (`minimumSystemVersion: 22.0.0`) | [V] same feeds |
| Size gap | [I] The Intel Mac build is about 10× smaller, so it likely ships without the local Python/PyTorch engine. This fits the "Apple silicon, macOS 15+" requirement for local analysis. | [I] |
| Analysis engine | Bundled **Python** interpreter with numpy 1.26.4, scipy 1.16.3, python-soundfile / libsndfile, python-soxr, **lxml** (rekordbox XML), PyTorch wheels and ONNX Runtime; separate `ffmpeg` / `ffprobe` 9.0.2, LGPL build | [V] [open-source](https://www.dajent.co/open-source.md) |
| Other bundled | **Kotlin stdlib + Okio** ([I] role unknown; maybe a JVM or KMP component such as a format writer), **SQLite3 Multiple Ciphers** ([I] for the encrypted rekordbox `master.db`), OpenSSL | [V] [open-source](https://www.dajent.co/open-source.md) |
| Web app | `beta.dajent.co`: Vite-style SPA (`/assets/index-*.js`), Cloudflare Turnstile, PWA manifest, `noindex` | [V] page source |
| Marketing site | Astro (`/_astro/*` bundles), hosted on **Vercel** | [V] response headers, page source |
| Backend | **Supabase** (Postgres, auth, storage) on AWS us-west-2; **Cloudflare R2**; Stripe; PostHog; LangSmith; **Google Gemini API**; MusicBrainz | [V] [privacy §5](https://www.dajent.co/privacy.md) |
| Signing | macOS signed and notarized. Windows: the downloads page says the installer is signed, while a fallback text in the page says unsigned builds show SmartScreen. | [V] [downloads](https://www.dajent.co/downloads/) |
| Dev process | [I] Comments in the site and app HTML are long, explanatory and reference `feature_plans/.../SPEC.md`. That points to heavy AI-assisted development. | [I] |

## 6. Privacy and data flow
- **Cloud-first:**
  - Cloud-analysed songs keep their **audio on DaJent's servers** (Supabase / AWS US).
  - Locally analysed songs stay local; you choose which to upload.
  - [V] ([pricing FAQ](https://www.dajent.co/pricing.md), [privacy](https://www.dajent.co/privacy.md))
- **Uses your data to improve models:** "de-identified and aggregated" analysis data and embeddings. [V] ([privacy §4](https://www.dajent.co/privacy.md))
- **Crew chats:** sent to Google Gemini. With "Help improve DaJent" on (the default), they are also sent to PostHog (kept 30 days) and LangSmith (kept 14 days). [V] ([privacy](https://www.dajent.co/privacy.md))
- **Ad tracking:**
  - **Meta Pixel and Conversions API**, plus the **OpenAI Ads pixel**, run "for every visitor … in every region", outside the cookie banner. Opt-out is via "Do Not Sell or Share" or GPC.
  - Analytics are **on by default in the app** in all regions, including the EU, "during our closed beta".
  - [V] ([privacy §2, §9](https://www.dajent.co/privacy.md), [cookies](https://www.dajent.co/cookies.md))
- **Crash reports and support diagnostics** can include file paths, track titles and drive names. [V] ([privacy §2](https://www.dajent.co/privacy.md))
- **Unfinished GDPR text:** the policy still contains an unfilled placeholder: "[[EU/UK REPRESENTATIVE — appoint if required under Art. 27; leave blank until assessed with counsel]]". [V] ([privacy §12](https://www.dajent.co/privacy.md))
- Privacy policy, terms and refund policy are all v1.12, effective 2026-12-12. [V]

## 7. Pricing and business model (as read 2026-12-20)

Source for all of this: [V] [pricing](https://www.dajent.co/pricing.md). Two separate axes: a weekly "crew" subscription, and a one-time "Pass" sized by library.

| Plan | Price | Key limits |
|---|---|---|
| Free | $0, no card | Active pool of 100 songs, +25 per month up to 350; 1 set of 30 tracks; 1 custom tag; 5 Crew questions a week; **no USB export**; metadata export only for songs in sets |
| Plus | $14.99/mo or $149/yr ("25% off" $20 / $199) | Pool 500 → 1,500 (all at once on yearly); 10 sets × 100 tracks; 5 custom tags; about 2 gig preps + about 20 questions a week; USB export from the machine holding the files |
| Pro | $24.99/mo or $249/yr ("16% off" $30 / $299) | Pool 1,500 → 4,500; unlimited sets and tags; 3× Plus Crew usage; priority analysis; **USB export from any machine** |
| Library Pass | $149 once (was $200) | Up to 10,000 songs analysed **locally, forever**; 3,000 in the cloud; bulk export to rekordbox, or Serato on Mac; 2 months of Plus included; +1,000 songs for $9.99 |
| Limitless Pass | $229 once (was $300) | Up to 100,000 songs; otherwise the same, with 2 months of Pro |

- **Trial:** 7 days on Plus and Pro, card required. [V]
- **Subscription → Pass:** stay 12 months on monthly, or renew yearly once, and you get the Pass for free. [V]
- **Refunds:** 14-day money-back on yearly plans and the Pass, **minus $0.01 per song analysed**. Monthly plans are not refunded. [V] ([cancellation & refund](https://www.dajent.co/cancellation-refund/))
- **Weekly Crew cap:** resets Monday 00:00 UTC; at the cap, Crew becomes read-only. [V] ([pricing FAQ](https://www.dajent.co/pricing.md))
- **Price history:**
  - At launch (Sept 2026): Free was "50-song first import, 25 songs analyzed every 30 days"; Plus $14.99 (from $19.99), with a 1,500-song import and USB export; Pro $24.99 (from $29.99).
  - Beta users were offered Pro at $15/mo "forever" until 2026-09-30.
  - An earlier **$49 Library Pass** existed and is now upgraded to the $149 one.
  - [V] ([newsletter 2026-09-04](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-six), [newsletter 2026-09-22](https://dajent-newsletter.beehiiv.com/p/new-tools-more-time-starting-now), [pricing FAQ](https://www.dajent.co/pricing.md))
- **Inconsistency:** the terms still say the free tier is capped "currently around 200 songs". [V] ([terms §3, §11](https://www.dajent.co/terms.md))
- [S] Slashdot shows the old "regular" prices ($20/$30/mo, $200/$300 Passes). ([Slashdot](https://slashdot.org/software/p/DaJent/))

## 8. Release history and maturity

All dates are 2026.

| Date | Event | Source |
|---|---|---|
| Oct 2025 – May 2026 | UCSB NVC program; 2nd place on 05-20 | [V] [UCSB](https://tmp.ucsb.edu/news/ai-legal-timekeeping-startup-wins-ucsbs-27th-annual-new-venture-competition) |
| 05-31 | First blog post (comparison) | [V] [blog](https://www.dajent.co/blog.md) |
| ~Jun–Jul | Closed beta, "founders residency"; "reached capacity at 400 users" | [V] [about](https://www.dajent.co/about.md) |
| 07-30 | Newsletter 1: rekordbox / CDJ USB export (the "biggest push of the last two months"), Set Spine Builder, transition preview, smart cues and grid editor, desktop app released (unlisted /downloads) | [V] [newsletter](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-one) |
| 08-21 | Set builder performance fixes | [V] [newsletter](https://dajent-newsletter.beehiiv.com/p/your-dajent-set-builder-finally-fast) |
| 08-29 | **v1.0.8** (mandatory): rekordbox DB import, safer USB re-export, duplicate scan | [V] [newsletter](https://dajent-newsletter.beehiiv.com/p/dajent-update-now-play-next) |
| 08-31 | **Public launch**, waitlist removed | [V] same |
| 09-04 | Paid plans live | [V] [newsletter](https://dajent-newsletter.beehiiv.com/p/dajent-newsletter-six) |
| 09-11 | In-app support tickets | [V] [newsletter](https://dajent-newsletter.beehiiv.com/p/big-week-big-dajent-moves) |
| 09-22 | Custom tags, mass edit | [V] [newsletter](https://dajent-newsletter.beehiiv.com/p/new-tools-more-time-starting-now) |
| Oct–Dec | SEO blog posts (competitor "alternatives" pages); pricing reworked into a Pass plus weekly-crew model | [V] [blog](https://www.dajent.co/blog.md) |
| 12-13 | **v2.0.7-a** current build (mac and win) | [V] release feeds |

- **No public changelog.** The newsletter (last post 2026-09-22) is the only release-notes channel. [V]
- **User-count claims:** "shaped by 400 DJs"; "interviewed 50+ actively gigging DJs"; "40+ semi-pro DJs"; and on the older founders page, "Designed with 35 working DJs · 50 spots left". The numbers do not agree. [V] ([home](https://www.dajent.co/index.md), [about](https://www.dajent.co/about.md), [comparison](https://www.dajent.co/blog/best-dj-library-management-software.md), [founders](https://www.dajent.co/founders/))
- **Status wording conflicts:** the site says "publicly available", but the privacy policy still says "during our closed beta". The app lives at `beta.dajent.co`. The founders page still advertises the Aug 31 launch. [V]
- **Roadmap hints:**
  - Serato write-back on Windows ("Mac only for now"). [V] ([pricing](https://www.dajent.co/pricing.md))
  - A "gym vertical" with a mobile class player. [V] (code comment) / [I]
  - Affiliate links in Acquire "if any … become affiliate links". [V] ([terms §10](https://www.dajent.co/terms.md))

## 9. Reception

All counts read 2026-12-20.

- **Discord:** "DaJent" server, **≈52 members, 4 online**. [V] (Discord invite API, `discord.gg/fmYksC3shp`)
- **Instagram:** 13K followers, 50 posts. Bio: "The Agent for DJs". [V] ([instagram.com/dajent.co](https://www.instagram.com/dajent.co/))
- **TikTok:** ≈7.7K followers, ≈237K likes, 281 videos. [V] ([tiktok.com/@dajent.co](https://www.tiktok.com/@dajent.co)) [I] Social reach is mostly marketing content; the small Discord points to a small active user base.
- **Reddit and Product Hunt:** no threads or listings found by search. [S] (searches 2026-12-20)
- **Slashdot / SourceForge:** listing exists, no user reviews. [S] ([Slashdot](https://slashdot.org/software/p/DaJent/))
- **CrateCleaner** (a competitor's comparison page) lists DaJent among 16 apps: "newer apps built around tagging and building sets"; Mac, Windows and web; rekordbox and Serato. [S] ([cratecleaner.com](https://cratecleaner.com/compare/best-dj-library-management-software/))
- **Praise:** only vendor-curated material: newsletter shout-outs to DJ RaeRae, DJ Fran and @iamdjsuze. [V] ([newsletter](https://dajent-newsletter.beehiiv.com/p/dajent-update-now-play-next))
- **Complaints:** no independent ones found. Vendor-admitted problems:
  - slow set builder (3 causes fixed)
  - USB re-exports scrambling covers, keys and folder structure
  - import bugs
  - [V] ([newsletters](https://dajent-newsletter.beehiiv.com/))
- **Bottom line:** independent reception is essentially non-existent so far.

## 10. Relevance for Stickwise

### Overlap
- Track analysis: BPM, key, beatgrid, waveform, structure / phrase sections, **AI hot cues** (theirs: Raveform-trained sections model + energy-step classifier; ours: CUE-DETR).
- **Writing CDJ-ready USB (PDB + ANLZ) without rekordbox**, including 3-band waveforms, artwork, cues, loops, rating and comments.
- Reading the rekordbox library directly (they read `master.db`; Stickwise has its own library plus rekordbox import).
- An energy- and structure-aware library and set prep.

### Differences

| | Stickwise | DaJent |
|---|---|---|
| Architecture | Local-first, native Tauri + Rust, small app | Cloud-first Electron + Python, ≈1.4 GB app; audio in AWS |
| Platforms | macOS | macOS, Windows, web (Chrome USB export) |
| USB targets | Pioneer PDB/ANLZ, **OneLibrary planned**, **Denon Engine `m.db`**, **MYSETTING.DAT** | PDB/ANLZ only (no OneLibrary, Denon or settings mentioned) |
| USB safety | Core design goal: safe export, clone/repair, extract-to-folders | Had re-export bugs; no safety or repair tooling advertised |
| DJ software round-trip | rekordbox | rekordbox (writes `master.db` directly) + **Serato `.crate` + cues in files** |
| Sync | Mac-to-Mac LAN sync (Bonjour), playlist sharing via own PHP host | Cloud account sync, "USB export from any machine" (Pro) |
| AI | On-device analysis | Gemini chat agent, taste profile, discovery, store-price search |
| Business | (personal / own tool) | Freemium + subscription + one-time Pass, affiliates, Meta/OpenAI ad tracking |

### Ideas worth borrowing
1. **Energy 1–10 → rekordbox stars at 2 points per star**, and **vibe tags into the comments field** on export. Then the energy shows on CDJs with no extra format work. [V] ([energy guide](https://www.dajent.co/blog/dj-energy-levels-guide.md))
2. **Energy-curve set builder:** a target arc you drag, plotted against each track's actual energy, with filters live while browsing. Maps onto PLAN.md Phase 8 "Set Planner".
3. **Transition preview** (hear an A→B blend before export).
4. **Watched import folders** with automatic analysis.
5. **Duplicate scan** across the library.
6. **Cue pad template:** structure-derived cues on a fixed 8-pad layout (A–H), plus memory cues and a safety loop per track. "Never overwrite the user's own cues" as an explicit rule.
7. **Repeat-export idempotency** as a marketing point ("re-export won't scramble covers, keys, folders"). Stickwise's safe-export design is a stronger story; say it as plainly.
8. **Pricing ideas,** if Stickwise is ever sold: a one-time "Pass" sized by library next to an optional subscription; "subscribe 12 months → own it"; refund minus $0.01 per analysed track.
9. **Distribution and SEO:**
   - `/llms.txt` plus a Markdown copy of every page.
   - Honest "X alternatives" comparison posts ("we make DaJent, so read this with that in mind").
   - A JSON-LD Organization block.
   - An affiliate program aimed at DJ educators.
10. **Support diagnostics bundle:** an optional file with app version, logs and import results attached to a support ticket.

### Threats
- They are marketing the same unique selling point ("rekordbox-compatible USB, no rekordbox") to the same audience, with an energetic, marketing-led team. They also offer Windows, web and Serato, which Stickwise doesn't.
- If they add OneLibrary or Denon, the feature gap narrows.
- Current weaknesses that keep Stickwise differentiated:
  - privacy (audio uploads, ad pixels, analytics on by default)
  - app size and Python engine
  - subscription lock-in
  - USB export paywalled on Free
  - no Denon, OneLibrary or player settings
  - early maturity (export bugs; placeholder legal text)

### Integration possibilities
- **No public API** ("There is no public API"). [V] ([llms.txt](https://www.dajent.co/llms.txt))
- **Indirect interop through shared formats:**
  - Stickwise can read a DaJent-written USB (`rbx usb`, `rbx pdb`, `rbx anlz`).
  - Stickwise can import from rekordbox `master.db` or XML after DaJent writes there.
  - [I] A Stickwise "verify / repair stick" could act as a validator for USBs made by third-party tools like DaJent, a possible selling point.
- **Partnership contact** for "anything involving the rekordbox/Serato export path": hello@dajent.co. [V] ([contact](https://www.dajent.co/contact.md)) I don't recommend sharing format knowledge; we would be helping a competitor.

## 11. Open questions / not verified
- Exactly which PDB/ANLZ tags they write (PWV3/4/5, PWV6/7 for CDJ-3000, PSSI phrase?). Do they write **OneLibrary `exportLibrary.db`** for newer players? Not stated. (Only checkable by inspecting a stick they wrote.)
- Do they write `master.db` safely (backups, rekordbox closed)? Unknown.
- Purpose of the bundled **Kotlin/Okio** component (format writer? a reused library?).
- Real active-user and paying-user numbers. The only hard number is the 52-member Discord.
- Founder roles and any outside funding.
- Whether stem separation exists (legal text says yes, product text says no).
- YouTube tutorial content: not readable (consent wall from this location).
- Whether the "gym / coach" vertical is a real product direction.
- Accuracy of their BPM, key and cue analysis: no independent tests found.

## 12. Primary pages read (all 2026-12-20)
`https://www.dajent.co/` + `.md` variants of: `/`, `/pricing`, `/about`, `/contact`, `/affiliates`, `/open-source`, `/blog` and all 8 posts, `/privacy`, `/terms`, `/cookies`; HTML of `/downloads/`, `/founders/`, `/links/`, `/cancellation-refund/`; `/llms.txt`, `/robots.txt`, `/sitemap-0.xml`; `beta.dajent.co/signup` (HTML source); release feeds `latest-mac.yml` / `latest.yml`; newsletter posts at `dajent-newsletter.beehiiv.com/p/…` (2026-07-30 to 2026-09-22); UCSB TMP press pages; Discord invite API; Instagram and TikTok public profile metadata.
