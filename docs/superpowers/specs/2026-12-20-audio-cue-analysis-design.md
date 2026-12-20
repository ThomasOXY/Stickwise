# Analýza tracků ze zvuku pro přesné cue body — návrh

Stav: návrh ke schválení · 2026-12-20 · větev navazuje na `feat/assistant`

## 1. Proč

DJ (uživatel) potřebuje, aby cue body (Mix in, Drop, Breakdown, Build, Outro, Mix out) seděly **ve správné části skladby a na správném taktu**. Hlásí obojí: body ve špatné části (long blend přepnul uprostřed dropu) i body posunuté o dobu/takt. Cue body pohánějí tři věci: Smart Cue (hot cues na flashku), Set Planner (kde začíná a končí přechod) a Set Mix studio (umístění přechodu, křivky). Řekl to jasně: *„tracky fakt musíme analyzovat a nespoléhat se jen na doby… abychom měli ty CUE pointy přesně.“*

## 2. Jak to funguje dnes

- `analysis::smart_cue::analyze` hledá strukturu jen v **náhledovém 3-band waveformu** (z rekordboxu nebo z vlastní analýzy): 150 sloupců/s, tři čísla amplitudy, žádný skutečný zvuk.
- Změny se počítají po **4taktových blocích** a kandidáti leží jen na 4taktové mřížce → drop v taktu 2 nebo 6 se přichytí o 1–2 takty vedle. Fráze (8 taktů) se odhaduje jedním posunem pro celý track.
- „Bas je/není“ = práh nad normalizovanou energií nízkého pásma; „Down/Up“ jen podle rozdílu průměrů → slabé, falešné konce dropu (viz oprava `58fa9a4`).
- **CUE-DETR** (AI v Pythonu, `sidecar/cue_detr.py`, natrénovaný na cue bodech profi DJů) existuje a `with_ai` umí jeho pozice sloučit se strukturou. Spouští se jen ručně; na tracky DJových setů **nikdy neběžel** (`ai=false` u všech 30 tracků setů PEAK TIME a ADRI).
- Vlastní analyzér (`crates/analyzer`) umí dekódovat celý zvuk (symphonia), filtrovat pásma (biquady), najít grid (Beat This!) a tóninu — strukturu z něj nebere.
- Struktura se nikam neukládá: `suggestions_for` ji počítá znovu při každém zavolání (`plan_track`).
- Hodnocení už existuje: `rbx smart-cue <stick> --eval [--detr]` porovná návrhy s DJovými **hot cues na flashce** (tolerance ±1 takt). Na DJových 213 hot cues byl kalibrován práh AI 0,75.
- Nalezeno navíc: 1 track ze 4 671 má analýzu rekordboxu z jiné (delší) verze souboru (grid do 247 s, soubor 213 s) → všechny jeho body jsou posunuté.

## 3. Cíle, ne-cíle, anti-cíle

**Cíle**
1. Struktura tracku spočítaná **z dekódovaného zvuku**, po taktech (ne po 4taktových blocích), s hranicemi přesně na dobách gridu.
2. AI CUE-DETR jako druhý názor: kde je nainstalovaná, běží automaticky pro tracky setů; výsledek se sloučí se strukturou (AI říká *kde* DJ dává cue, struktura *co* to je).
3. Výsledek se ukládá k tracku (cache) a používá ho Smart Cue, Set Planner, Set Mix i asistent; když chybí, platí dnešní výpočet z waveformu.
4. **Měřitelné zlepšení** proti DJovým vlastním cue bodům, s čísly před a po.
5. Nesedící analýza (grid delší/kratší než soubor) se pozná a track se nabídne k nové analýze.

**Ne-cíle**
- Online služby (ReccoBeats apod.), posílání zvuku kamkoli. Vše běží na Macu.
- Změna rozložení/barev hot cue plánu, tónina, BPM, energie (zůstávají, jak jsou).
- Trénování vlastního modelu.

**Anti-cíle (selhání, i kdyby to „fungovalo“)**
- Zpomalené nebo sekající UI: analýza nesmí blokovat plánovač ani studio a nesmí rušit přehrávání.
- Přepsání DJových ručních hot cues, upravených přechodů nebo ručně upraveného gridu.
- Horší výsledek než dnes na DJových cue bodech (měří se, viz 7).

## 4. Přístupy (rozhodnuto: A + B)

| | Popis | Plus | Minus |
|---|---|---|---|
| **A** vlastní analýza ze zvuku (Rust) | dekódovat, rysy po dobách, hranice po taktech, pojmenovat části | rychlé (~1–2 s/track), vždy dostupné, přesné na takt | víc práce na ladění pravidel |
| **B** jen AI CUE-DETR | existující model | už existuje | Python nástroje, ~10 s/track, takt sám neřeší, jen kde-ne-co |
| **A + B** | A jako základ, B navíc, kde je | nejpřesnější, každý track má aspoň A | nejvíc práce |

DJ vybral **A + B**. ReccoBeats zamítnuto: vrací jen souhrnná čísla bez časů, mashupy/edity na Spotify nejsou, upload max 30 s bez zásad ochrany soukromí.

## 5. Návrh

### 5.1 Strukturní analýza ze zvuku (A)
- Nový modul, např. `analyzer::structure` (dekódování a pásma už v crate jsou), čistá funkce nad vzorky + gridem → `Vec<Suggestion>` stejného typu jako dnes (`Kind`, `time_ms`, `bar`, `label`, `confidence`), aby zbytek appky nic neměnil.
- Grid v pořadí: DJem upravený (`grids`) → vlastní analýza → rekordbox ANLZ.
- **Rysy po dobách** z celého signálu (mono, plná vzorkovací frekvence): energie kopáku/basů (< ~150 Hz) a zvlášť sub, střed, výšky, síla nástupů (spectral flux / onsety), hlasitost (RMS/LUFS-like). Z dob se skládají takty.
- **Hranice po taktech**: novelty z podobnosti taktů (např. Footeho checkerboard nad maticí podobnosti) + změna přítomnosti basu/kopáku; kandidát na **každém taktu**, fráze 8/16 taktů jen jako měkký bonus, ne tvrdá mřížka.
- **Pojmenování**: Drop = návrat basu/kopáku po jeho absenci nebo výrazný skok energie; Breakdown = bas pryč aspoň frázi; Build = stoupající nástupy/výšky bez basu před dropem; Outro = trvalý pokles na konci; Mix in/Mix out podle pravidel z `58fa9a4` (nikdy uvnitř posledního dropu) a délky blendu.
- Přesnost: bod leží na downbeatu taktu, kde změna začíná (ne o blok vedle).

### 5.1a Jednička taktu (fáze gridu)
- Body leží na downbeatech gridu, takže posun „o dobu“ dnes pochází hlavně ze **špatně umístěné jedničky** v gridu. Analýza ze zvuku porovná, kde takty doopravdy začínají (kopák/bas, změny částí), s jedničkou gridu.
- **Rozhodnutí DJe: jen navrhnout.** Když zvuk jasně ukazuje jinou jedničku, track dostane návrh „jednička asi o N dob vedle — posunout?“ (u tracku v knihovně a v plánovači/studiu u tracků setu). Posune se až po potvrzení; uloží se jako DJem upravený grid (vratné stávajícím „Vrátit grid“). Do té doby se cue body řídí stávajícím gridem.
- Tempo a polohy dob se nemění nikdy; DJem upravený grid se nemění nikdy a návrh se u něj neukazuje.

### 5.2 AI CUE-DETR (B)
- Když jsou nainstalované nástroje (`sidecar`), spustit CUE-DETR pro tracky setů spolu s A; výsledek už cache-uje `Sidecar` (`cue-detr/<key>.json`).
- Sloučení přes `with_ai` (práh 0,75), ale **strukturu bere z A** místo z waveformu.
- Bez nástrojů appka funguje jen s A; nabídka instalace je stávající (Smart Cue AI).
- *Moje volba:* `hot_cue_plan` zůstává, jak je — když má track výsledek AI, rozložení hot cues bere AI body (jako dnes po ručním spuštění Smart Cue AI). Na flashku se nic nezapisuje bez DJovy akce (zápis cue bodů / sync), takže automatické spuštění AI rozložení nezmění potají.

### 5.3 Ukládání a zneplatnění
- Výsledek A per track v `<app data>/structure/<klíč>.json`; klíč = cesta + velikost + mtime souboru + verze algoritmu + otisk gridu. Změna gridu, souboru nebo algoritmu → přepočet.
- `suggestions_for` (a tím `plan_track`) čte cache; když chybí, vrátí dnešní výsledek z waveformu a zařadí track do fronty analýzy.

### 5.4 Kdy se analyzuje
- **Automaticky na pozadí** pro tracky setu při otevření plánovače / studia a při „Použít plán“ (moje volba: tam DJ cue body potřebuje hned).
- **Ručně** „Analyzovat strukturu“ pro výběr / playlist / celou knihovnu (4 671 tracků × ~1–2 s ≈ 1,5–2,5 h, s AI výrazně déle) jako job s průběhem a zrušením (moje volba).
- Běží na pozadí s nízkou prioritou; během přehrávání studia se zpomalí nebo pozastaví, aby nesekal zvuk ani obraz.
- Po dokončení se otevřený plánovač/studio obnoví (neupravené přechody se přepočítají jako dnes při `regenerate`; upravené zůstávají).
- *Moje volba:* „Použít plán“ počká, než doběhne analýza tracků setu (s průběhem a možností přeskočit = použít dnešní výsledek). Cue body zapsané plánem se později **nikdy nepřepisují potichu**; když analýza doběhne až po použití, plánovač nabídne „Použít znovu s přesnější analýzou“.
- *Moje volba:* jen tracky knihovny. Smart Cue nad flashkou (audio z USB, grid flashky) zůstává beze změny.

### 5.5 Nesedící analýza
- Když grid ANLZ končí o víc než ~8 s jinde než soubor (nebo waveform), track je označen „analýza nesedí“ a nabídne se vlastní analýza (vč. gridu). Bez potvrzení se ANLZ nepřepisuje.

## 6. Omezení
- macOS, Rust; dekódování symphonia (už v `analyzer`); žádné nové síťové závislosti.
- Audio soubory a DJova flashka/rekordbox knihovna jsou **jen ke čtení** (zápis na flashku jen s výslovným OK — platí dál).
- Paměť: dekódovat po částech nebo uvolnit vzorky hned po výpočtu rysů (track 7 min ≈ 75 MB f32 stereo).
- Commity a release notes anglicky.

## 7. Ověření
- Rozšířit `rbx smart-cue --eval` (nebo nový příkaz) tak, aby běžel i nad knihovnou appky a porovnal **čtyři varianty**: dnešní waveform, A, AI, A+AI, proti DJovým hot cues (flashka THOMASOXY / její záloha, jen čtení; 213 cue bodů).
- Metriky: podíl DJových cue bodů trefených **±1 takt** a **±1 doba**; podíl návrhů, které na DJův bod padnou; u Mix out: kolikrát padne dovnitř dropu (cíl 0 na setech PEAK TIME a ADRI).
- *Moje volba (měřítko úspěchu):* základ = dnešní waveform bez AI. **A samo** musí být lepší než waveform na ±1 takt i ±1 doba (pro uživatele bez AI nástrojů); **A+AI** musí být lepší než dnešní waveform+AI. „Výrazně lépe“ na ±1 doba = aspoň o 10 procentních bodů.
- *Moje volba (data):* DJových 213 hot cues nemá popisky — slouží jen k tomu, *kde* body leží. Tracky se rozdělí napůl (podle id): na jedné půlce se ladí, na druhé se hlásí výsledná čísla. „Mix out uvnitř dropu“ se ověřuje poslechem DJe na setech PEAK TIME a ADRI, ne automaticky.
- Čísla před/po se zapíšou do tohoto dokumentu.

### 7a. Výsledky měření (2026-12-20, `rbx structure-eval`, kopie knihovny, 65 tracků s DJovými hot cues, 210 bodů)

Strop: 89–93 % DJových cue bodů leží na downbeatu (±½ doby), 100 % na některé době.

| | sudé (ladění) ±1 takt | ±1 doba | liché (hlášení) ±1 takt | ±1 doba | vše ±1 doba | mix out v dropu (vše) |
|---|---|---|---|---|---|---|
| W dnes | 62,9 % | 45,4 % | 70,8 % | 55,8 % | 51,0 % | 7 |
| A ze zvuku | 74,2 % | 57,7 % | 77,0 % | 59,3 % | 58,6 % | 4 |
| W + AI | 84,6 % | 71,4 % | 87,6 % | 75,2 % | 73,5 % | 7 |
| A + AI | 84,6 % | 73,6 % | 90,3 % | 77,9 % | 76,0 % | 2 |

- A samo: lepší na ±1 takt (+11,3 / +6,2) i ±1 doba (+12,3 / +3,5). **Cíl „±1 doba o ≥ 10 bodů“ splněn na sudé, na liché ne (+3,5).**
- A + AI je lepší než W + AI na obou půlkách; mix out uvnitř dropu 7 → 2.
- Pravidlo „změna v posledním taktu fráze → začátek fráze“ vzniklo z diagnózy liché půlky (15 bodů přesně o takt dřív), takže lichá půlka už není čistě nezávislá — čísla na ní jsou mírně optimistická.
- AI (CUE-DETR) běžela na všech 64 trackách jednou (`sidecar/cue_detr.py`, práh 0,75).
- Unit testy struktury na syntetických signálech (známé takty dropu/breaku) a regresní testy z `58fa9a4`.
- Ruční: DJ poslechne přechody setu PEAK TIME po „Použít plán“.

## 8. Nechávám na builderovi
- Přesná sada rysů, velikost oken, prahy, váhy novelty — ladit podle měření v 7.
- Rozdělení kódu mezi `analyzer` a `analysis`, formát cache, podoba jobu a UI tlačítek ve stávajícím designu.
- Jak přesně tlumit analýzu při přehrávání (priorita vlákna, pauza).

## 9. Rozhodnutí DJe
- Přístup A + B (2026-12-20).
- Jednička taktu: jen navrhnout, posun až po potvrzení (2026-12-20).
