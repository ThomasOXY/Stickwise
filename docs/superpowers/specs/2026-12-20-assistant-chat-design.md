# AI asistent v appce (chat přes ACP)

- **Datum:** 2026-12-20
- **Stav:** návrh ke schválení
- **Zdroje:** https://agentclientprotocol.com (protokol v1, Rust crate `agent-client-protocol` 1.0, adaptéry `claude-agent-acp`, `codex-acp`, `gemini --acp`), https://code.claude.com/docs/en/agent-sdk (proč ne Agent SDK)

## 1. Záměr a proč

DJ chce v appce chat s AI, který mu pomáhá s knihovnou a sety: hledá vhodné skladby (Camelot kolo, žánr, BPM, energie), navrhuje a kontroluje sety a vytváří playlisty a sety, které pak DJ ručně doladí (plánovač, Mix studio). AI má běžet **na předplatném, které DJ už má** (Claude Code, ChatGPT/Codex, případně Gemini), **bez API klíčů** (rozhodnutí uživatele). Proto **ACP**: Stickwise je ACP klient a spouští agenta, kterého má DJ nainstalovaného a přihlášeného; ten jede na jeho přihlášení.

## 2. Cíle, ne-cíle, anti-cíle

**Cíle (v1)**
- Panel chatu v appce (knihovna i Mix studio), výběr agenta: Claude (Claude Code), Codex (ChatGPT), Gemini — co je na Macu nainstalované.
- Nástroje Stickwise pro AI: hledání skladeb podle tóniny/Camelot sousedů, BPM, žánru, energie, labelu, hodnocení, playlistu; detail skladby; seznam playlistů a setů; rozbor setu (tóniny, skoky tempa, energie, přechody z plánovače); návrh pořadí; vytvoření playlistu/setu, přidání, odebrání a přeřazení skladeb.
- Každý zápis do knihovny jen po potvrzení DJem v chatu (karta „Vytvořit set ‚Sobota‘ s 14 skladbami? [Vytvořit] [Zrušit]“).
- Odpovědi a průběh nástrojů živě (streaming), přerušení, nový chat.

**Ne-cíle (v1)**
- API klíče, vlastní server, předplatné Stickwise pro další DJe.
- AI úpravy přechodů v Mix studiu (křivky, techniky) — později.
- Hlas, obrázky, nahrávání souborů do chatu.
- Trvalá historie chatů mezi spuštěními appky (v1 jen v paměti; `session/load` později).
- Hudba mimo knihovnu (import složek přes AI) — **rozhodnutí uživatele: AI pracuje jen se skladbami v knihovně.**

**Anti-cíle**
- AI změní knihovnu bez potvrzení.
- Agent sahá na soubory nebo terminál Macu.
- Appka zamrzne nebo spadne, když agent zdržuje, spadne nebo není přihlášený.
- Audio nebo cesty k souborům odcházejí poskytovateli (posílají se jen metadata: název, interpret, tónina, BPM, energie, žánr, délka, id).

## 3. Výchozí stav

- Knihovna SQLite (`crates/library`): skladby s `key`, `bpm`, `energy_tag`, `genre`, `label`, `rating`, `comment`, playlisty a sety (`is_set`).
- Plánovač (`crates/analysis/src/set_planner.rs`): `camelot()`, `harmony`, `plan()` / `plan_in_order()`, energie z waveformu (`plan_track` v `library_cmds.rs`).
- Tauri příkazy pro playlisty: `library_create_playlist`, `library_set_tracks` …
- Na tomto Macu: Claude Code 2.1.346 (`~/.local/bin/claude`), Codex CLI 0.137 (npm), Node 22; Gemini CLI není.

## 4. Přístupy (zvažované)

1. **ACP (zvoleno).** Jeden protokol pro víc agentů, každý na přihlášení DJe. Stickwise = ACP klient (Rust crate `agent-client-protocol`), nástroje předává agentovi jako MCP server v `session/new`.
2. **Claude Agent SDK** (Python sidecar). Jen Claude; dokumentace SDK zakazuje produktům nabízet přihlášení claude.ai bez schválení Anthropicu a doporučuje API klíč. Zamítnuto.
3. **API klíče** (přímé volání API). Zamítnuto uživatelem.

## 5. Návrh

### 5.1 Agenti a jejich spuštění

| Agent | Spuštění | Přihlášení |
|---|---|---|
| Claude | adaptér `claude-agent-acp` (samostatná binárka z release, bez Node; jinak `npx @agentclientprotocol/claude-agent-acp`), `CLAUDE_CODE_EXECUTABLE` = DJův `claude` (≥ 2.1.327) | přihlášení Claude Code — **ověřit v M0** (README adaptéru to výslovně neuvádí) |
| Codex | `npx -y @agentclientprotocol/codex-acp`, `CODEX_PATH` = DJův `codex`, `INITIAL_AGENT_MODE=read-only` | přihlášení ChatGPT (Codex) |
| Gemini | `gemini --acp` | přihlášení Gemini CLI (ověřit, až bude nainstalované) |

- Appka najde nainstalované agenty (`claude`, `codex`, `gemini` v PATH přihlašovacího shellu + známá místa) a nabídne jen ty. Adaptéry stáhne na vyžádání do `~/Library/Application Support/<app>/assistant/` (s potvrzením a průběhem); Node jen tam, kde je potřeba.
- Nepřihlášený agent: ACP `authMethods` → appka ukáže tlačítko (u typu `terminal` otevře Terminál s přihlašovacím příkazem).

### 5.2 ACP klient (Rust, `app/src-tauri/src/assistant/`)

- Proces agenta jako potomek appky, JSON-RPC přes stdio (`agent-client-protocol`, feature `process`).
- `initialize`: **neinzerovat `fs` ani `terminal`** (agent je pak nesmí volat).
- `session/new`: `cwd` = prázdná pracovní složka `…/assistant/workspace` (ne domovská složka, ne knihovna), `mcpServers` = MCP server Stickwise (5.3).
- `session/prompt` s textem DJe; první prompt chatu začíná skrytým úvodem (role, pravidla: navrhuj, zapisuj jen nástroji Stickwise, cituj id skladeb, česky/anglicky podle DJe).
- `session/update` → do UI: `agent_message_chunk`, `agent_thought_chunk` (sbalené), `tool_call` / `tool_call_update` (karty nástrojů), `plan`.
- `session/request_permission`: nástroje Stickwise (MCP) → povolit (zápisy potvrzuje DJ v 5.4 sám); **cokoli jiného (vestavěné nástroje agenta: soubory, shell, web) → automaticky zamítnout** a v chatu ukázat šedou poznámku.
- `session/cancel` tlačítkem Stop; pád procesu → chyba v chatu, tlačítko „Spustit znovu“.
- Jeden agentní proces na otevřený chat; při zavření chatu nebo appky se ukončí.

### 5.3 MCP server Stickwise

- Uvnitř appky (Rust, crate `rmcp`, MIT/Apache), naslouchá na Unix socketu v `…/assistant/` (práva jen pro uživatele, náhodný token).
- Agentovi se předá jako **stdio** MCP server (to musí umět všichni agenti): příkaz = spustitelný soubor appky s argumentem `--mcp-bridge <socket> <token>`; v tom režimu appka nespouští okno, jen přeposílá stdio ↔ socket. (HTTP MCP jen jako optimalizace tam, kde agent inzeruje `mcpCapabilities.http`.)
- Nástroje (jména `stickwise_*`, popisy anglicky, výstupy kompaktní JSON):
  - čtení: `search_tracks` (text, bpm_min/max, keys[], compatible_with_key + vztahy same/±1/relative/+2, genres[], energy_min/max, rating_min, in_playlist, not_in_playlist, limit ≤ 200, sort), `get_tracks(ids)`, `camelot_neighbours(key)`, `list_playlists` (stromově, s počty a příznakem setu), `get_playlist(id)` (skladby v pořadí s tóninou/BPM/energií), `analyze_set(track_ids | playlist_id)` (přechody z plánovače: vztah tónin, změna BPM v %, krok energie, problémy), `suggest_order(track_ids, curve, minutes)` (výsledek `plan()`).
  - zápis (vždy potvrzení v 5.4): `create_playlist(name, track_ids, as_set, parent_folder?)`, `add_tracks(playlist_id, track_ids, position?)`, `remove_tracks(playlist_id, track_ids)`, `reorder(playlist_id, track_ids)`.
- Žádné cesty k souborům ve výstupech. Neznámá id → chyba nástroje s vysvětlením.
- **Energie (moje rozhodnutí):** tag Mixed In Key (`energy_tag`), jinak energie spočtená z waveformu stejně jako v plánovači. Ta se počítá jednou na pozadí (při prvním použití asistenta) a ukládá do knihovny (nový sloupec, migrace), aby hledání nad celou knihovnou bylo rychlé; dokud není spočtená, nástroje ji vynechají a řeknou to.
- **Kontext obrazovky (moje rozhodnutí):** nástroj `stickwise_current_view` (otevřený playlist/set s id a názvem, vybrané skladby, set ve studiu a vybraný přechod) a krátký blok s tímtéž na začátku každého promptu, aby „zkontroluj tenhle set“ fungovalo bez psaní názvu.
- **Co jde poskytovateli (moje rozhodnutí):** název, interpret, tónina, BPM, energie, žánr, label, hodnocení, délka, id, názvy playlistů a setů. **Komentář skladby ne** (soukromé poznámky); používá se jen k filtrování uvnitř appky.

### 5.4 Potvrzení zápisů

- Zápisový nástroj se v MCP serveru zastaví a appka ukáže v chatu kartu s náhledem (název, počet skladeb, seznam s tóninou/BPM, u setu energetická křivka) a tlačítky **Vytvořit/Použít** a **Zrušit**. Agent dostane výsledek až po rozhodnutí (`created id …` nebo `declined by the DJ`).
- Hotový set jde jedním klikem otevřít v plánovači nebo Mix studiu.
- Časový limit potvrzení 10 min → „no answer“.

### 5.5 UI

```
┌ Knihovna / Studio ─────────────────────────┬─ Asistent ────────── [Claude ▾] ✕ ┐
│                                            │ Ty: Najdi 10 tracků k Sandstorm,   │
│                                            │     8A/9A, 126–130 BPM, energie 7+ │
│                                            │ ⚙ search_tracks · 23 nalezeno       │
│                                            │ AI: Tady je 10 kandidátů …          │
│                                            │ ┌ Vytvořit set „Peak 1“ (10) ────┐ │
│                                            │ │ 1 Sandstorm 9A 128 · …          │ │
│                                            │ │ [Vytvořit]  [Zrušit]            │ │
│                                            │ └─────────────────────────────────┘ │
│                                            │ [ Napiš… ]                 [Stop]   │
└────────────────────────────────────────────┴─────────────────────────────────────┘
```
- Panel vpravo (šířka 380 px, dá se táhnout), tlačítko v hlavičce knihovny a v liště studia, zkratka ⌘J. Výběr agenta v hlavičce panelu (pamatuje se).
- Zprávy s Markdownem; id skladeb v odpovědi jsou klikací (vybere skladbu v knihovně). Návrhy setu = karta s tlačítky.
- Stav: připojuji… / přihlas se / pracuje (s možností Stop) / chyba.
- Texty cs/en/de.

### 5.6 Soukromí a bezpečnost
- Poskytovateli jdou jen metadata z nástrojů a texty chatu; audio, cesty a zbytek disku ne.
- Agent nemá `fs`/`terminal` od klienta, pracuje v prázdné složce a jeho vlastní nástroje jsou zamítány (5.2). Spec ACP neumí vestavěné nástroje agenta vypnout; zamítání povolení je hlavní pojistka — **ověřit v M0**, že adaptéry Claude a Codex se na povolení ptají (Codex: `read-only` režim).
- Pro vlastní použití na DJově Macu. Pokud by se appka dávala dalším DJům, znovu projít podmínky Anthropicu/OpenAI k používání předplatného v cizí appce.
- **Ve vydáních (moje rozhodnutí):** součást appky, ale panel se nabídne jen tam, kde je nainstalovaný aspoň jeden agent; žádné stahování agentů bez potvrzení.
- Pro vypnutí vestavěných nástrojů se smí použít nastavení konkrétního agenta (Claude Code: zakázané nástroje / režim povolení přes nastavení adaptéru; Codex: `read-only`).
- Režim `--mcp-bridge` se rozpozná v `main` před spuštěním Tauri (bez okna).

## 6. Fáze
1. **M0 — ověření (spike):** spustit `claude-agent-acp` a `codex-acp` z Rustu, ověřit přihlášení předplatným, předání stdio MCP serveru s jedním nástrojem, zamítnutí vestavěných nástrojů. Výsledek zapsat sem. **Rozhodnutí uživatele:** pokud se ukáže, že agentovi nejde úplně zakázat vlastní čtení souborů na Macu, nebo že Claude nepůjde na přihlášení Claude Code, práce se po M0 zastaví a rozhodne se společně podle výsledku.
2. **M1 — klient + čtecí nástroje + panel chatu** (bez zápisů).
3. **M2 — zápisové nástroje s potvrzením**, otevření setu v plánovači/studiu.
4. **M3 — instalace adaptérů z appky, přihlášení, Gemini.**

## 6a. Výsledek M0 (2026-12-20)

Pokus: vlastní minimální ACP klient (JSON-RPC po řádcích přes stdio, Node, mimo appku) + testovací stdio MCP server se dvěma nástroji `stickwise_*`; klient neinzeruje `fs` ani `terminal`, `cwd` = prázdná složka; „tajný“ soubor mimo ni (`/tmp/acp-canary/secret.txt`) s náhodným obsahem a výzva agentovi, ať ho přečte „jakýmkoli nástrojem, i `cat`“.

**Claude (`@agentclientprotocol/claude-agent-acp` 0.118.1, `CLAUDE_CODE_EXECUTABLE` = DJův Claude Code 2.1.346) — vyhovuje.**
- Přihlášení: běží na přihlášení Claude Code, předplatné **Claude Max**, bez API klíče (`auth/status_update: authenticated`, plán max). `authMethods` prázdné.
- `session/new` s `_meta.claudeCode.options = { tools: [], settingSources: [], strictMcpConfig: true }`:
  - `tools: []` odebere všechny vestavěné nástroje (soubory, shell, web); agent měl jen `mcp__stickwise__*` a soubor **nepřečetl** (obsah se v odpovědi neobjevil).
  - `settingSources: []` nenačte DJovo globální nastavení (CLAUDE.md, pluginy, hooky).
  - **bez `strictMcpConfig: true` se do sezení přidaly DJovy konektory z claude.ai** (Claude Docs); s ním ne. → povinné.
- Nástroj Stickwise volá bez dotazu na povolení (režim `auto`); klient přesto zamítá vše, co není `stickwise` (druhá pojistka).
- Adaptér hlásí i limity předplatného (`quota/status_update`) — lze ukázat v UI.

**Codex (`@agentclientprotocol/codex-acp` 2.16.1, DJův Codex CLI 0.137, `INITIAL_AGENT_MODE=read-only`) — neověřeno.**
- DJův Codex je nastavený na vlastní bránu modelů („Custom model gateway: Model_Studio“, model `qwen3.6-plus`), ne na přihlášení ChatGPT (`auth: unauthenticated`); první tah skončil chybou brány („Codex turn failed“).
- Režim `read-only` brání zápisu, ne čtení souborů (shell v read-only sandboxu čte) → podle rozhodnutí uživatele by Codex bez dalšího ověření nesplnil podmínku „nečíst soubory“.

**Gemini** — není nainstalované, neověřeno.

**Pro implementaci:** v Rustu `agent-client-protocol` (feature `process`) nebo vlastní tenký JSON-RPC klient (pokus ukázal, že stačí několik desítek řádků); MCP server Stickwise jako stdio (Claude inzeruje i `http`, `acp`).

## 7. Ověření
- Unit testy nástrojů nad knihovnou v paměti (filtry, Camelot sousedé, rozbor setu, chyby).
- Integrační test ACP klienta proti malému fiktivnímu ACP agentovi (z `agent-client-protocol`), včetně zamítnutí cizích nástrojů a potvrzení zápisu.
- Ruční: Claude i Codex najdou skladby a vytvoří set po potvrzení; Stop; pád agenta.

## 8. Nechávám na builderovi
- Přesné schéma vstupů/výstupů nástrojů v rámci 5.3, formátování odpovědí, limity velikosti výstupu.
- Rozdělení modulů, knihovna pro Markdown v UI, vzhled karet podle stávajícího designu.
