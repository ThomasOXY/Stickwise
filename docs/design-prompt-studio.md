# Design prompt — Stickwise "Mix Studio" (for Pencil.dev)

Design the **Mix Studio** screen of **Stickwise**, a macOS app for club DJs (a rekordbox replacement). In the studio a DJ prepares a whole DJ set before a gig: the tracks of the set play one after another, and between every two tracks there is a **transition** (the outgoing track A fades out while the incoming track B comes in). The DJ listens to the whole set, picks a transition, and fine-tunes it by shaping **automation curves** — volume, low / mid / high EQ, filter and echo — for both decks, exactly like moving the knobs of a DJ mixer over time. The result is played as one continuous mix and later written to a USB stick for Pioneer CDJs.

The user is a working DJ, not a music producer: the screen must feel like **DJ gear** (CDJ-3000 / DJM mixer, rekordbox, DJ.Studio), not like a dense DAW. The waveforms and the curves of the transition being edited are the hero; everything else stays quiet.

Window: **full screen on a 16" MacBook Pro, 1728 × 1117 pt**, dark appearance. The app's sidebar, library header and player are hidden while the studio is open. UI copy is **English** (the app is localised; keep labels short so Czech and German fit).

## What the screen must contain

1. **Toolbar (one row, ~44 px).** Left to right:
   - "← Plan" (back to the set planner).
   - Transition navigator: ‹ 3 / 11 › and the pair "Darude – Sandstorm (Em) → Ne-Yo – Closer (Am)" (A name in deck-A colour, B in deck-B colour, key pills); an "edited" badge when the DJ changed it.
   - Technique selector: Long blend · Breakdown blend · Drop swap · Double drop · Echo out.
   - Length in bars: 8 / 16 / 32 / 64 (only for Long blend; otherwise show the real length, e.g. "16 bars").
   - Tempo of B against the set: "+1.6 %" (key lock); over 8 BPM apart: a warning "own tempo".
   - Transport: Play / Pause the set (primary), Play transition, Loop, Undo, Redo, Reset to technique.
   - View: zoom − / fit set / +, waveform style switch **3Band / RGB / Blue**, track height control, info (what will be written to the USB stick), close.
2. **Set overview (thin, ~28 px).** The whole set as a mini timeline: track blocks alternating on two rows, transitions highlighted (selected one in amber, edited ones with a dot, over-8-BPM ones in warning yellow), the play head, and a box showing which part of the set is visible below. Click = jump.
3. **Arrangement (the main area).** A continuous, horizontally scrollable and zoomable timeline of the whole set:
   - A **ruler** with time (0:00, 0:30 …) and bar / 16-bar phrase ticks, the play head with a cap, and a small label per transition showing its technique (selected one filled amber).
   - **Two deck rows, A and B** (compact, adjustable height, default ~72 px). Tracks alternate between the rows: track 1 on A, 2 on B, 3 on A … Each track is a block with a slim title bar ("3 · Darude – Sandstorm (ZANS Edit) · Em · 128.0") and its waveform inside. Where A and B overlap is the transition, tinted; the selected transition is outlined and its two tracks are framed in their deck colours.
   - Dragging a track's title bar sideways moves where it comes in (snaps to bars).
4. **Automation lanes (the editing area), directly under the deck rows, on the same time axis.** Header row: "Automation" + knob picker (Volume · Low · Mid · High · Filter · Echo, each with its colour dot) + a short hint. Then **two lanes, A and B** (deck colours), showing the selected knob's curve for the selected transition:
   - Curves with filled area under them, draggable round handles, dashed guides with small value labels (EQ: +6 / 0 dB / kill; filter: HP / off / LP; volume and echo: 100 % / 0 %), the other deck's curve faint behind.
   - The editable region spans the transition plus 8 bars before and after; outside it the lanes are visibly inactive.
   - When the transition is too small to edit at the current zoom: a clear call to action "Zoom to the selected transition".
5. **Status line** (one line, can sit in the automation header or under the toolbar): warnings (e.g. "Ring My Bell → Red Light: the track is stretched by 3.6 %") and the selected knob's live value for A and B at the play head ("Low · A kill · B 0.0 dB").

Interaction to communicate visually: trackpad scroll pans, pinch / ⌘-scroll zooms around the pointer, drag empty space to pan, click selects a transition and moves the play head, double-click plays from there, Space plays/pauses, ← → previous / next transition.

## Problems with the current build (fix these)

- The automation lanes stretch to fill the whole screen height, so each lane is ~330 px tall and mostly empty, while the actual editable region is a narrow strip — the curve work, which is the point of the screen, is hard to see.
- The waveforms (especially RGB) are visually loud and compete with the curves; the selected transition does not stand out enough from the rest of the set.
- The ruler labels are crowded; the transition label ("Breakdo…") gets truncated.
- There is no clear hierarchy between "navigate the set" (top) and "edit this transition" (bottom).

Propose a layout where **the selected transition is unmistakable**: for example, keep the deck rows compact, give the automation lanes a sensible fixed height (~120–160 px each) aligned under the transition, dim everything outside the selected transition's region, and consider a magnified "transition focus" band while editing. Show how the screen looks both **zoomed out** (whole set, choosing a transition) and **zoomed in** (editing one transition).

## Visual system (keep — these are the app's real tokens)

- Background `#0B0C0E`; surfaces `#131418` / `#1A1C21` / `#24272D`; border `#2C3037`; hairline `rgba(255,255,255,0.05)`.
- Text `#ECEDEF`, secondary `#A2A7AF`, tertiary `#696E77`.
- Accent / CUE amber `#F2A33A` — primary action, play head, selection, **deck A**. Deck **B** aqua `#3FCFD4`.
- Status: success `#3FCF8E`, warning `#E9C552`, danger `#F0585C`.
- Knob colours: Volume `#ECEDEF`, Low `#E8423C`, Mid `#E6D23F`, High `#3E7BF2`, Filter `#9B5CF0`, Echo `#4CC768`.
- Waveforms: rekordbox/CDJ styles — 3Band (blue low, amber mid, white high), RGB, Blue.
- Key pills use Camelot colours (e.g. Dm red, Am orange, Em yellow).
- Type: Inter for UI (13 px body, 11 px labels), **Barlow Condensed SemiBold** with tabular figures for every readout (time, BPM, bars, %, dB) — like a CDJ screen. Sentence case.
- Radius 8 px controls, 12 px panels; depth from surface colour, not drop shadows.

**Avoid:** generic SaaS cards, gradients and glow everywhere, all-caps everything, tiny low-contrast text on the waveforms, decorative icons, a busy toolbar wrapping to two lines.

## Real content

Set **ADRI**: 12 tracks, 33:18 as a mix (49:15 back to back), 126–140 BPM, keys Dm → G.

1. Pitbull – IKYWM (Genova Remix) · Dm · 130.0
2. Justin Timberlake – Sexy Back (Luke Alexander Remix) · Am · 128.0
3. Darude – Sandstorm (ZANS Edit) · Em · 128.0
4. Ne-Yo – Closer (Cinquino Edit) · Am · 129.0
5. David Guetta, Kid Cudi – Memories (Andrea Casta Private Extended Remix) · B♭m · 130.0
6. ANOTR ft. Emily Warren – Silver Lines (Aurelios Remix) · F♯ · 126.0
7. Get Lucky (Twin Diplomacy Extended Remix) · B · 128.0
8. RIØD & Marshall Jefferson – Move Your Body (Ibiza) · E · 128.0
9. Enur, LST CNTRL – Calabria (LST CNTRL Afro House Edit) · F · 126.0
10. Justin Bieber – Beauty and a Beat (Moonlght Remix) · C · 134.0
11. AITCH – Ring My Bell (Jake Dile & DJ Baur Edit) · C · 135.0
12. Sophie and the Giants – Red Light (Aurelios & Filippide Remix) · G · 140.0

Selected transition: **3 → 4** (Sandstorm → Closer), Breakdown blend, 16 bars, B at −0.8 % (key lock), edited. Knob **Low**: A holds 0 dB, then cuts to kill where B's bass comes in; B starts at kill and comes up to 0 dB on bar 17. Use one transition with a stretch warning (e.g. 11 → 12, "the track is stretched by 3.6 %") to show the warning style.

## Deliverables

1. Mix Studio, zoomed out (whole set visible, transition 3 → 4 selected).
2. Mix Studio, zoomed in on transition 3 → 4 while dragging a point on the Low curve of deck B (show the value tooltip).
3. A detail sheet of the components: toolbar, track block with title bar, transition label states (normal / selected / edited / warning), automation lane with guides and handles, knob picker, waveform style switch.
