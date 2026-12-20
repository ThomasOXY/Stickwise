# Set Mix — přechody na časové ose, poslech celého setu, export mixu a bodů na flashku

- **Datum:** 2026-12-20
- **Stav:** návrh ke schválení
- **Podklady:** `docs/research/setflow.md`, `docs/research/reccobeats.md`, `docs/research/dajent.md`, PLAN.md (Fáze 8)

## 1. Záměr a proč

DJ si chce set připravit doma a **slyšet ho celý dřív, než ho zahraje**. Skladby poskládá za sebe, ke každému přechodu vybere techniku, appka z ní vygeneruje křivky (hlasitost, EQ, filtr) a DJ je doladí. Celý set si pak pustí jako souvislý mix.

Z jednoho nastavení vzniknou dva výstupy (uživatel: „obojí“):
1. **Mix jako audio soubor:** přesně to, co DJ slyšel v náhledu.
2. **Podklady pro živé hraní na CDJ:** originální soubory beze změny, set v pořadí na flashce, u každé skladby body (cue; smyčky až později) a poznámky, kde a jak přechod udělat.

Konkurence: Setflow umí techniky, upravitelné křivky a poslech setu, ale nepíše cue, nic nedává na flashku a mix nevyrábí. DaJent i Mixed In Key/DJ.Studio dělají jen kousky. Stickwise jako jediný spojí analýzu, plánování, poslech, mix soubor a bezpečný zápis na flashku, a to offline.

## 2. Cíle, ne-cíle, anti-cíle

**Cíle**
- Časová osa celého setu s překryvy skladeb a možností přehrát set odkudkoli, souvisle, srovnaný na tempo, s key lockem.
- Editor přechodu: technika, délka v taktech, posun začátku (snap na takty/fráze), křivky hlasitosti, 3 pásem EQ a filtru pro odcházející i přicházející skladbu. Body na křivkách jdou upravit a „vrátit podle techniky“.
- Export mixu do souboru, který zní stejně jako náhled (stejný engine).
- Zápis bodů přechodů na flashku: navazuje na dnešní `apply_set_plan` (režimy only/hot/memory) a sync.
- Čtení energie z tagů Mixed In Key při importu; planner ji preferuje před vlastním výpočtem.

**Ne-cíle (v1)**
- Upravené kopie skladeb (DJ edity, předpitchované soubory). Uživatel zvolil „originály + body“. Možná později.
- ReccoBeats nebo jiné online služby: nic se nikam neposílá.
- Stemy a kolize vokálů (Fáze 8 S2, samostatně).
- Živé DJování v appce (ovládání v reálném čase jako na decku). Editor je plánovací, ne performance nástroj.
- Sync rozpracovaného mixu mezi Macy (playlist setu se synchronizuje jako dnes, data přechodů ne).
- MP3 export (licence enkodéru), viz 6.4.

**Anti-cíle (selhání, i kdyby to technicky fungovalo)**
- Náhled zní jinak než exportovaný mix.
- Přehrávání drhne, praská nebo se rozjede tempo při delším poslechu.
- Zápis na flashku rozbije dnešní cue, které si DJ nastavil (musí platit záloha a obnovení jako dnes).
- Automat přepíše přechod, který DJ ručně doladil.
- Originální audio soubory se jakkoli změní.

## 3. Výchozí stav (co už existuje)

- `crates/analysis/src/set_planner.rs`: pořadí (vlastní nebo navržené), energetické křivky, úrovně, techniky `LongBlend`, `BreakdownBlend`, `DropSwap`, `DoubleDrop`, `EchoOut`, výpočet `start_at_ms`, `cue_in_ms`, `bars`, `pitch_percent`, značky `a_marks`/`b_marks`, tipy.
- `app/src-tauri/src/library_cmds.rs`: `plan_set`, `apply_set_plan` (zápis cue s pamětí toho, co planner napsal, `plancues:<id>` v `meta`, zálohy cue v `cue_backups`), `plan_track` (mix-in/out a struktura ze Smart Cue, energie z 3pásmového waveformu).
- `app/src/lib/SetPlanner.svelte`: nastavení, seznam přechodů, náhled přes dva `HTMLAudioElement` s hlasitostními rampami (bez EQ, jen úryvky přechodů).
- `crates/analyzer/src/decode.rs`: dekódování přes symphonia (mp3, aac, m4a, flac, wav, aiff, alac).
- Gridy: ANLZ beat grid + ruční úpravy v tabulce `grids` (bpm + anchor).
- Knihovna SQLite s migracemi (`user_version`), sety = `playlists.is_set`.
- Import tagů (`crates/library/src/folders.rs`) čte Initial Key, Label, komentář; energii, Grouping ani ISRC nečte. Vlastní (ručně zadanou) energii knihovna dnes nemá.
- Licence projektu: **MIT** → žádné GPL závislosti v appce (Rubber Band ne).

## 4. Rozhodnuto s uživatelem

| Otázka | Rozhodnutí |
|---|---|
| K čemu set slouží | Obojí: mix soubor i živé hraní na CDJ |
| Co jde na flashku | Originální soubory + body (cue a poznámky; smyčky později) |
| Jak podrobně ladit přechody | Technika vygeneruje křivky, DJ je doladí body |
| Zvukové jádro | Rust (jeden engine pro poslech i export) |
| Mixed In Key | Číst energii z tagů |
| Tempo po přechodu | A je master, B se přizpůsobí a dohraje v tom tempu; platí do rozdílu 8 BPM |

## 5. Přístupy (zvažované)

1. **Jádro v Rustu (zvoleno).** Dekódování, stretch s key lockem, EQ, filtr, echo a mix běží v Rustu; poslech přes CoreAudio (cpal), export stejnou funkcí rychleji než v reálném čase. UI jen kreslí a posílá změny. Nejvíc práce, ale jistota „náhled = export“, žádné problémy s pamětí u 2h setu.
2. **Web Audio v okně appky (jako Setflow).** Rychlejší na stavbu. Key lock jen přes `HTMLMediaElement.preservesPitch`, ten offline render neumí → export jen v reálném čase; dekódované buffery dlouhého setu zahltí paměť. Zamítnuto.
3. **Web Audio náhled + Rust export.** Dva enginy = riziko, že export zní jinak. Zamítnuto (anti-cíl).

## 6. Návrh

### 6.1 Datový model

Nové tabulky v knihovně (migrace přes `user_version`, stejně jako dnešní migrace v `crates/library/src/peer.rs`):

- `set_mix(set_id PK → playlists.id ON DELETE CASCADE, updated TEXT, settings JSON)`: nastavení mixu (výchozí tempo chování, normalizace hlasitosti, limiter on/off).
- `set_transitions(set_id, position, from_track, to_track, technique TEXT, start_at_beat REAL, cue_in_beat REAL, bars INTEGER, tempo_mode TEXT, curves JSON, edited INTEGER, PRIMARY KEY(set_id, position))`.

Pravidla:
- **Pozice v taktech/dobách, ne v ms.** `start_at_beat` = doba v odcházející skladbě (A), kde začíná B; `cue_in_beat` = doba v B, odkud hraje. Body křivek jsou v dobách relativně k začátku přechodu. Přechod tak přežije úpravu gridu i změnu tempa. Převod doba ↔ ms jde přes grid skladby (ANLZ beaty, popř. ruční grid z tabulky `grids`).
- **Křivky:** pro každý deck (A, B) lane `volume` (0–1), `low`, `mid`, `high` (−∞ až +6 dB, 0 dB = neutrál), `filter` (−1 = LPF naplno … 0 = vypnuto … +1 = HPF naplno), `echo` (send 0–1, jen kde technika echo používá). Bod = `(beat, value, shape)`, kde `shape` ∈ `linear | hold | smooth` (smooth = S-křivka).
- **`edited`:** jakmile DJ cokoli v přechodu změní, je `edited = 1`. Automat (nový návrh pořadí / přegenerování) takový přechod nepřepíše; nabídne jen „obnovit podle techniky“ ručně. Změní-li se pořadí tak, že pár A→B zanikne, ručně upravený přechod se nemaže hned: zůstane uložený podle páru (from, to) a při návratu páru se použije znovu (detail úložiště nechám builderovi).
- Technika generuje výchozí křivky deterministicky z (technika, bars, struktura skladeb). Generátor žije v Rustu vedle `set_planner.rs`, aby ho používal planner, editor i export.
- **Pořadí a kdy se ukládá (moje rozhodnutí):** mix vždy sleduje **pořadí playlistu setu**. Dnešní tok zůstává: „navrhnout pořadí“ → „použít“ přepíše playlist (vynechané skladby na konec, ty se do mixu nedostanou: mix končí poslední skladbou, která má přechod, a vynechané se v časové ose ukážou šedě mimo set). Při otevření zobrazení Mix se pro každý sousední pár v playlistu bez uloženého přechodu vygeneruje a uloží automatický přechod. Ruční změna pořadí v playlistu přegeneruje jen neupravené přechody.
- **Délka přechodu a počet decků (moje rozhodnutí):** skutečná délka přechodu = od `start_at_beat` do místa, kde volume křivka A klesne na 0. Generátor techniky ji určuje sám (drop swap, echo out mají vlastní délky; `bars` je jen délka blendu u technik, které ho mají, a v UI se zobrazuje skutečná délka). Po konci přechodu A přestane hrát. **Engine má dva decky**; přechod N+1 nesmí začít dřív, než skončí přechod N (validace v editoru: posun začátku je omezený, při konfliktu varování). Tři skladby naráz v1 nejsou.

### 6.2 Tempo a tónina

- **Rozhodnutí uživatele:** A je master. B se přizpůsobí aktuálnímu tempu A (tomu, ve kterém A právě hraje, i když už je sama posunutá z předchozího přechodu) a **dohraje celá v tomto tempu** (`tempo_mode = hold`, výchozí). Tempo setu se tak mění jen tam, kde DJ chce, a náhled jde na CDJ zahrát 1:1 (pitch fader se po přechodu nechá).
- **Pravidlo 8 BPM:** platí, pokud je rozdíl mezi aktuálním tempem setu a vlastním BPM skladby B nejvýš 8 BPM. **Moje rozhodnutí pro rozdíl nad 8 BPM:** B se nenatahuje, hraje ve vlastním tempu a od ní dál platí její tempo jako nové tempo setu (`tempo_mode = native`). Generátor pro takový přechod zvolí techniku bez souběhu beatů (echo out, popř. tvrdý střih), protože dvě skladby s takovým rozdílem nejdou smysluplně srovnat. DJ může u přechodu ručně přepnout na `hold` (vynutit natažení) nebo zpět.
- Volitelně (nízká priorita, builder může vynechat): `ramp`: po přechodu plynulý návrat B na vlastní tempo během N taktů. Na CDJ to nejde zahrát přesně, proto ne jako výchozí.
- Tempo na flashce: poznámka u „Mix in“ B říká, na kolik procent dát pitch (např. „B −3,2 %“), počítáno vůči aktuálnímu tempu setu.
- Key lock vždy zapnutý (tónina se při změně tempa nemění). Posun tóniny (key shift) v1 není.
- Varování v UI: stretch nad ±6 % (u `hold`), Camelot konflikt (z dnešního planneru).
- Stretch knihovna: **signalsmith-stretch** (MIT) nebo jiná MIT/Apache knihovna stejné kvality. Rubber Band ne (GPL/komerční licence).

### 6.3 Zvukové jádro (`crates/mix-engine`, nový)

Jedna deterministická renderovací funkce: `render(dokument setu, od_vzorku, počet) → stereo f32`. Používá ji poslech i export.

Řetězec na deck: dekodér (symphonia, stereo, streamovaně) → převzorkování na výstupní frekvenci (rubato) → time-stretch → normalizace hlasitosti skladby → 3pásmový izolátor (Linkwitz-Riley výhybky cca 250 Hz a 2,5 kHz, jako DJM) → filtr (jedno kolečko LPF/HPF s mírnou rezonancí) → echo (synchronní s tempem, feedback; jen send) → fader (volume křivka). Decky se sečtou → master limiter (ochrana před clipem v překryvech).

- **Normalizace hlasitosti:** změřit hlasitost každé skladby (LUFS integrovaná) jednou a uložit k analýze; mix srovná skladby na společnou cílovou hlasitost. Měření může běžet při analýze nebo líně při prvním přehrání.
- **Determinismus a seek:** render od libovolného místa musí znít stejně jako při souvislém přehrání (pre-roll stretcheru a filtrů před bodem seeku). Test: render celého setu vs. render po kouscích od náhodných bodů, rozdíl pod prahem.
- **Poslech v reálném čase:** vlastní vlákno, cpal výstup (CoreAudio), renderer plní ring buffer s předstihem (např. 0,5–1 s). Pozice přehrávání → UI přes Tauri eventy (~30 Hz). Změna křivky během přehrávání se projeví nejpozději po délce bufferu (zahodit předrenderovaný úsek).
- **Výstupní zařízení:** výchozí systémové. Výběr zařízení a cue/předposlech do sluchátek v1 nejsou.
- **Paměť:** streamování po blocích, žádné dekódování celého setu do paměti.
- **Dekodér:** dnešní `crates/analyzer/src/decode.rs` dekóduje celý soubor do mona (pro analýzu). Engine potřebuje nový streamovací stereo dekodér se seekem (symphonia); analýzu neměnit.

### 6.4 Export mixu

- **WAV** 44,1 kHz / 24 bit (bez ztráty) a **M4A/AAC 256 kb/s** přes vestavěný macOS `afconvert` z WAVu (bez nových licencí). MP3 v1 ne (LAME = LGPL; případně později přes systémové řešení).
- Spolu s mixem **tracklist**: `.txt` (čas – interpret – název) a `.cue` sheet.
- Rozsah: celý set nebo vybraný úsek (od–do) pro rychlý poslech/sdílení úryvku.
- Běží jako úloha v `JobsPanel` s průběhem a zrušením; render rychleji než reálný čas. Cíl: 2h set na Apple Silicon do ~3 minut (orientační, ověřit).
- Soubor se zapisuje vedle a po dokončení přejmenuje (žádné napůl zapsané mixy).

### 6.5 Body na flashku

Z každého (ručně upraveného nebo automatického) přechodu se odvodí značky. Nahrazují dnešní `a_marks`/`b_marks`, zápis přes stávající `apply_set_plan` logiku (režimy `only` / `hot` / `memory`, zálohy, `plancues:<id>`).

- **A (odcházející):** „Mix out → <B>“ na začátku přechodu; bod „Bass swap“, kde se basy prohazují (z křivek: místo, kde `low` A klesne a `low` B stoupne); u echo-out bod „Echo out“.
- **B (přicházející):** „Mix in“ na `cue_in`. Smyčky (např. prodloužení intra smyčkou) **v1 nejsou** ani v enginu, ani v editoru, ani na flashce (moje rozhodnutí; žádná z pěti technik smyčku nepotřebuje).
- **Body jsou per skladba, ne per set (moje rozhodnutí, stejně jako dnes):** formát flashky má jednu sadu cue na skladbu. Je-li skladba ve dvou setech, platí body setu, na který se naposledy dalo „Použít“. Zůstává dnešní záloha a obnovení cue a body se synchronizují mezi Macy jako ostatní cue. Při víc bodech než volných padech jdou zbylé do memory cue (dnešní režimy).
- **Denon (moje rozhodnutí):** body jdou i do Engine knihovny přes dnešní sync (8 hot cue, memory cue na volné pady), poznámky se zkrátí na limit Engine stejně jako u Pioneeru.
- **Poznámka v komentáři cue** (krátce, displej CDJ má omezenou délku): co udělat, např. „Bass swap · filtr A ↓ · B +2,1 %“. Přesná pravidla zkracování nechám builderovi; musí se vejít do pole komentáře v `export.pdb`/ANLZ.
- Pořadí setu = playlist na flashce v tomto pořadí (jako dnes).
- **Volitelně tahák:** PDF/TXT k vytištění se seznamem přechodů (čas, takt, technika, tempo). Nízká priorita, builder může dát do poslední fáze.

### 6.6 Energie z Mixed In Key

- Import (`crates/library/src/folders.rs`, i import z rekordboxu, kde je komentář k dispozici) nově čte energii z: komentáře ve tvaru `8A - Energy 6` / `8A – Energy 6` (pomlčka i en-dash), pole Grouping, pole Label, a skrytého `TXXX:EnergyLevel`, pokud existuje.
- Nový sloupec `tracks.energy_tag` (0 = neznámá, 1–10). Planner: `energy_tag` > vypočtená energie. (Ruční zadání energie v appce dnes neexistuje; až přibude, bude mít přednost.)
- Formát ověřen čtením (2026-12-20): 155 skladeb v knihovně uživatele má komentář `9A - Energy 7` / `G#m - Energy 6` (Camelot nebo klasický zápis tóniny); MP3 nesou navíc `TXXX:EnergyLevel` se stejnou hodnotou (WAV ne). Grouping/Label se u nich nepoužívá.
- Skladby už v knihovně se při dalším importu znovu nečtou → jednorázový průchod tagů existujících skladeb (na pozadí, jen čtení souborů).
- Malé a nezávislé, může jít jako první krok.

### 6.7 UI

Rozšíření dnešního `SetPlanner.svelte` (ne nová samostatná appka). Dnešní nastavení a automatický návrh zůstávají jako první krok; nové je zobrazení „Mix“.

```
┌ Set: Sobota Klub X ─────────────────────── ▶ 00:41:12 / 01:58:30 ──┐
│ energie  ▁▂▃▄▅▆▇▇▆▅▆▇█▇▅                                           │
│ A ████ Track 1 ██████▒▒▒▒        ████ Track 3 ████▒▒▒             │
│ B           ▒▒▒▒█████ Track 2 ██████▒▒▒▒         ▒▒▒█ Track 4 ██  │
│              ↑ přechod 1 (long blend, 32 t.)  ↑ přechod 2 (⚠ 7 %) │
├─ Přechod 2: Track 2 → Track 3 ──────────────────────────────────────┤
│ Technika [Long blend ▾]  Délka [16][32][64] t.  Tempo [drž A ▾]    │
│ A  ▃▅▇▇▆▅▄▃▂▁   waveform na gridu                                  │
│ B        ▁▂▃▅▇▇▆▅                                                   │
│ hlasitost A ‾‾‾‾‾╲___   B ___╱‾‾‾‾                                  │
│ basy      A ‾‾‾‾|___    B ___|‾‾‾     (body jdou chytit a táhnout)  │
│ filtr / středy / výšky …                                            │
│ [▶ Přehrát přechod] [⟲ Podle techniky] [Smyčka přechodu]           │
└──────────────────────────────────────────────────────────────────────┘
```

- **Celý set:** vodorovná osa, skladby střídavě na dvou řádcích (A/B), překryvy viditelně, zoom, kliknutí = přehrát odtud, playhead, energetická křivka (cíl vs. skutečnost z dnešního planneru).
- **Editor přechodu:** obě waveformy srovnané na grid, výběr techniky, délka v taktech, tažení začátku (snap na takt, s Shiftem na frázi 16/32 taktů), lane pro každou křivku obou decků, body přidat/posunout/smazat (snap na dobu), „podle techniky“, přehrát přechod (8 taktů před až 8 po), opakované přehrávání přechodu dokola (pro doladění).
- **Rozhodnutí o vzhledu (2026-12-20, klikací prototyp, větev `prototype/set-mix-editor`): varianta A „DAW timeline“.**
  - Nahoře pás celého setu (skladby střídavě na dvou řádcích, přechody zvýrazněné, vybraný orámovaný, upravený s tečkou, přechod nad 8 BPM žlutě), pod ním **zoom**. Klik do pásu = výběr přechodu a pozice.
  - Vlevo velká plocha editoru: hlavička „Přechod N / M · A název (tónina) → B název (tónina)“ a štítek „upraveno“; **waveformy A a B pod sebou** srovnané na takty (okno 8 taktů před až 8 po přechodu), fráze silnější čárou; tažení waveformy A posouvá začátek (snap na takt, Shift = 16taktová fráze).
  - Pod nimi **přepínač křivky** (Hlasitost / Basy / Středy / Výšky / Filtr / Echo) a **dvě velké lane** (A a B) pro vybranou křivku, druhý deck slabě v pozadí; pod tím **miniatury všech šesti křivek** obou decků, klik = přepnutí.
  - Body: tažení (snap na dobu, Shift = ¼ doby), dvojklik do prázdna přidá, dvojklik na bod mění tvar (lineární / držet / S-křivka), Alt-klik smaže.
  - Vpravo **panel**: technika, délka (cut / 8 / 16 / 32 / 64), tempo (B → tempo A v %, key lock; nad 8 BPM varování), začátek (takt A, takt B), tabulka **„teď“** (hodnoty všech knobů A a B na pozici přehrávání), transport (Přehrát přechod, Smyčka, Podle techniky, Zpět) a **„Na flashce“** (které body se zapíšou).
  - Klávesy: mezerník přehrát/pauza, L smyčka, ⌘Z zpět.
- **Undo/redo** pro editor přechodů (dnešní cue editor má undo, stejný princip).
- **Studio (2026-12-20, po prvním vyzkoušení; nahrazuje rozložení varianty A):** uživatel chce intuitivnější ovládání, volný pohyb po celém setu a po stopách, fullscreen bez menu a kompaktní informace.
  - Zobrazení Mix = **studio přes celou obrazovku**: skryje se Rail, Sidebar, hlavička knihovny i Deck; okno přejde do nativního fullscreenu macOS. ✕ nebo Esc studio zavře a vrátí okno i menu, jak byly.
  - **Jedna spojitá časová osa celého setu**: dva řádky (deck A/B), na nich střídavě waveformy všech skladeb v čase setu, překryvy = přechody; nad nimi pravítko s časem a takty, nahoře tenký přehled celého setu s rámečkem viditelné části (klik = skok).
  - **Pohyb**: trackpad / kolečko posouvá do stran, pinch nebo ⌘ + kolečko zoomuje kolem kurzoru, tažení prázdného místa posouvá, `+`/`−` zoom, `0` celý set. Při přehrávání se pohled posouvá s kurzorem.
  - **Výběr a úpravy na místě**: klik na překryv nebo skladbu vybere přechod; křivka vybraného knobu (přepínač v liště) se kreslí přímo přes waveformy v rozsahu přechodu (deck A v řádku odcházející skladby, B v řádku přicházející), body se upravují stejně jako dřív. Tažením celé přicházející skladby do stran se posouvá začátek jejího přechodu (takty, Shift = fráze).
  - **Jedna horní lišta**: zpět na Plán, název setu, ◀ přechod N/M ▶ a A → B s tóninami, technika (rozbalovací), délka (u dlouhého blendu), tempo v %, knob (Hlasitost/Basy/…), ▶ set, ▶ přechod, smyčka, zpět/znovu, podle techniky, zoom, fullscreen, ✕. Hodnoty vybraného knobu A/B u kurzoru; „Na flashce“ v bublince.
  - Mezerník hraje/pauzuje od kurzoru; klik do pravítka = skok.
- Ukládá se průběžně (žádné „Uložit“).
- Lokalizace cs/en/de přes stávající i18n.

## 7. Fáze dodávky

1. **M0 — Energie z MIK** (6.6). Malé, nezávislé.
2. **M1 — Jádro + souvislý poslech.** `mix-engine`, datový model, generátor křivek z techniky, přehrání celého setu z automatického návrhu (bez editoru). Nahradí dnešní HTMLAudio náhled.
3. **M2 — Editor přechodů.** Časová osa, editor křivek, `edited`, undo.
4. **M3 — Export mixu.** WAV/M4A, tracklist, úloha s průběhem.
5. **M4 — Body z upravených přechodů na flashku** (6.5), tahák.

Každá fáze je samostatně použitelná a vydatelná.

## 8. Ověření

- Unit testy generátoru křivek a převodu doba ↔ ms (konstantní i ručně upravený grid).
- Test determinismu render celek vs. kousky (6.3).
- Test izolátoru: sinusovky v pásmech, zeslabení podle nastavení.
- Poslech skutečného setu (≥ 1 h) bez výpadků; počítadlo podtečení bufferu v debug logu.
- Export 2h setu: délka, žádný clip (limiter), čas renderu.
- Zápis bodů: kontrola přes `rbx anlz` / rekordcrate jako dnes; ruční cue DJe zůstanou (záloha/obnovení).
- MIK: parser na vzorcích tagů ze skutečných souborů (jen čtení).

## 9. Nechávám na builderovi

- Přesná volba MIT/Apache stretch knihovny a její integrace (Rust crate vs. vlastní binding), pokud splní kvalitu key locku.
- Konkrétní filtrové topologie, frekvence výhybek v rozumném rozmezí, tvar S-křivky, rezonance filtru.
- Velikost bufferu a protokol UI ↔ engine (eventy, příkazy).
- Úložiště ručně upravených přechodů při změně pořadí (6.1, poslední bod).
- Zkracování poznámek na CDJ (6.5) v mezích formátu.
- Jak přesně měřit LUFS a kde cachovat výsledek.
- Rozložení komponent ve Svelte, pokud odpovídá skice a stávajícímu designu (Pencil).
