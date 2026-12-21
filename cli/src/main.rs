mod structure_eval;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use pioneer_formats::anlz::{AnlzFile, CueType, Waveform, WaveformKind};
use pioneer_formats::pdb::{Database, table};
use usb_tools::Stick;
use usb_tools::extract;
use usb_tools::{compat, verify};

#[derive(Parser)]
#[command(name = "rbx", version, about = "Stickwise: Pioneer USB tools")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the playlists and tracks of a USB stick (its root or export.pdb).
    Usb { path: PathBuf },
    /// Dump tables and pages of an export.pdb.
    Pdb { file: PathBuf },
    /// Dump an ANLZ0000.DAT / .EXT / .2EX file.
    Anlz { file: PathBuf },
    /// Health check of a stick: files, analysis, formats per player, filesystem.
    Verify {
        usb: PathBuf,
        /// Only check these players (default: all).
        #[arg(long, value_enum)]
        player: Vec<PlayerArg>,
    },
    /// Smart Cue: suggest structure cues; with --eval compare with existing hot cues.
    SmartCue {
        usb: PathBuf,
        /// Only this track id.
        #[arg(long)]
        track: Option<u32>,
        /// Score suggestions against the hot cues already on the stick.
        #[arg(long)]
        eval: bool,
        /// Only print the audio paths of tracks that have hot cues.
        #[arg(long)]
        list_cued: bool,
        /// Also score CUE-DETR results (JSON lines from sidecar/cue_detr.py).
        #[arg(long)]
        detr: Option<PathBuf>,
        /// CUE-DETR score threshold.
        #[arg(long, default_value_t = 0.9)]
        detr_threshold: f32,
    },
    /// Measure structure analysis against the DJ's hot cues in a library
    /// file (run on a copy: opening migrates it).
    StructureEval {
        db: PathBuf,
        /// Tracks with even ids (tuning), odd ids (report) or all.
        #[arg(long, default_value = "all")]
        split: String,
        /// CUE-DETR results (JSON lines from sidecar/cue_detr.py).
        #[arg(long)]
        detr: Option<PathBuf>,
        /// Only this track id, with its points.
        #[arg(long)]
        track: Option<i64>,
    },
    /// Import a rekordbox dump (sidecar/rekordbox_dump.py) into a library file.
    LibraryImport {
        /// Library database file.
        db: PathBuf,
        /// JSON written by rekordbox_dump.py.
        dump: PathBuf,
    },
    /// Sync library playlists onto a stick (or a folder standing in for one).
    Sync {
        /// Library database file.
        db: PathBuf,
        /// Stick root (or any folder).
        stick: PathBuf,
        /// Playlist names to put on the stick (repeatable).
        #[arg(short, long = "playlist")]
        playlists: Vec<String>,
        /// Also write a Denon / Engine DJ library: 2.21.0, 3.0.1 or 3.0.2.
        #[arg(long)]
        engine: Option<String>,
    },
    /// Plan a set from a library playlist (Set Planner, without AI cues).
    Plan {
        db: PathBuf,
        playlist: String,
        #[arg(long, default_value_t = 60.0)]
        minutes: f64,
        /// beginner | advanced | pro
        #[arg(long, default_value = "advanced")]
        level: String,
        /// warmup | peak | journey | closing
        #[arg(long, default_value = "peak")]
        curve: String,
    },
    /// Copy playlists from a stick into folders: <dest>/<folder>/<playlist>/files.
    Extract {
        /// Root of the mounted stick, e.g. /Volumes/DJ.
        usb: PathBuf,
        /// Destination folder.
        dest: PathBuf,
        /// Playlist name to extract (repeatable); default all.
        #[arg(short, long = "playlist")]
        playlists: Vec<String>,
        /// Prefix files with their position in the playlist ("01 - ").
        #[arg(short, long)]
        numbered: bool,
        /// Name files "Artist - Title" instead of keeping the stick's file name.
        #[arg(long)]
        artist_title: bool,
        /// How to store a track that is in several playlists.
        #[arg(long, value_enum, default_value = "clone")]
        dupes: Dupes,
        /// Also extract the players' HISTORY playlists.
        #[arg(long)]
        history: bool,
        /// Do not write .m3u8 files.
        #[arg(long)]
        no_m3u: bool,
        /// Only show what would be copied.
        #[arg(long)]
        dry_run: bool,
    },
    /// USB disks and memory cards, and whether they may be formatted.
    Disks,
    /// Show a Denon / Engine DJ library (stick root or m.db).
    Engine { path: PathBuf },
    /// Show the player settings ("My Settings") of a stick or a folder.
    Settings { dir: PathBuf },
    /// Erase a stick (FAT32 or exFAT, MBR) and prepare it for the players.
    Format {
        /// Whole disk, e.g. `disk6` (see `rbx disks`).
        disk: String,
        /// `fat32` or `exfat`.
        #[arg(long, default_value = "fat32")]
        fs: String,
        #[arg(long)]
        name: String,
        /// The stick's current name, to confirm.
        #[arg(long)]
        confirm: String,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum PlayerArg {
    Nxs,
    Nxs2,
    Cdj3000,
    Cdj3000x,
}

impl From<PlayerArg> for compat::Player {
    fn from(p: PlayerArg) -> Self {
        match p {
            PlayerArg::Nxs => compat::Player::Cdj2000Nxs,
            PlayerArg::Nxs2 => compat::Player::Cdj2000Nxs2,
            PlayerArg::Cdj3000 => compat::Player::Cdj3000,
            PlayerArg::Cdj3000x => compat::Player::Cdj3000X,
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Dupes {
    /// APFS clone: no extra space.
    Clone,
    Copy,
    Symlink,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Usb { path } => usb(&path),
        Cmd::Disks => disks(),
        Cmd::Settings { dir } => settings(&dir),
        Cmd::Format {
            disk,
            fs,
            name,
            confirm,
        } => format_disk(&disk, &fs, &name, &confirm),
        Cmd::Pdb { file } => pdb(&file),
        Cmd::Anlz { file } => anlz(&file),
        Cmd::Verify { usb, player } => verify_cmd(&usb, &player),
        Cmd::Plan {
            db,
            playlist,
            minutes,
            level,
            curve,
        } => plan_cmd(&db, &playlist, minutes, &level, &curve),
        Cmd::Sync {
            db,
            stick,
            playlists,
            engine,
        } => sync_cmd(&db, &stick, &playlists, engine.as_deref()),
        Cmd::Engine { path } => engine_cmd(&path),
        Cmd::LibraryImport { db, dump } => {
            let started = std::time::Instant::now();
            let mut lib = library::Library::open(&db)?;
            let dump: library::RekordboxDump = serde_json::from_slice(&std::fs::read(&dump)?)?;
            let r = lib.import_rekordbox(&dump)?;
            println!(
                "{} ({:.1} s)",
                serde_json::to_string(&r)?,
                started.elapsed().as_secs_f64()
            );
            let lists = lib.playlists()?;
            println!(
                "{} tracks, {} playlists/folders",
                lib.tracks()?.len(),
                lists.len()
            );
            Ok(())
        }
        Cmd::StructureEval { db, split, detr, track } => structure_eval::run(&db, &split, detr.as_deref(), track),
        Cmd::SmartCue {
            usb,
            track,
            eval,
            list_cued,
            detr,
            detr_threshold,
        } => smart_cue_cmd(
            &usb,
            track,
            eval,
            list_cued,
            detr.as_deref(),
            detr_threshold,
        ),
        Cmd::Extract {
            usb,
            dest,
            playlists,
            numbered,
            artist_title,
            dupes,
            history,
            no_m3u,
            dry_run,
        } => {
            let opts = extract::ExtractOptions {
                playlists: Vec::new(),
                history,
                numbered,
                naming: if artist_title {
                    extract::Naming::ArtistTitle
                } else {
                    extract::Naming::Original
                },
                duplicates: match dupes {
                    Dupes::Clone => extract::Duplicates::Clone,
                    Dupes::Copy => extract::Duplicates::Copy,
                    Dupes::Symlink => extract::Duplicates::Symlink,
                },
                m3u: !no_m3u,
            };
            extract_cmd(&usb, &dest, &playlists, opts, dry_run)
        }
    }
}

fn pdb_path(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join("PIONEER/rekordbox/export.pdb")
    } else {
        path.to_path_buf()
    }
}

fn load_db(path: &Path) -> Result<Database> {
    let file = pdb_path(path);
    let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
    Database::parse(&bytes).with_context(|| format!("parsing {}", file.display()))
}

fn print_problems(db: &Database) {
    if db.problems.is_empty() {
        return;
    }
    println!("\n⚠ {} problem(s):", db.problems.len());
    for p in &db.problems {
        println!("  {p}");
    }
}

fn usb(path: &Path) -> Result<()> {
    let db = load_db(path)?;
    println!(
        "{} tracks, {} playlists/folders, {} history playlists",
        db.tracks.len(),
        db.playlists.len(),
        db.history_playlists.len()
    );
    fn walk(db: &Database, parent: u32, depth: usize) {
        for node in db.playlist_children(parent) {
            let indent = "  ".repeat(depth);
            if node.is_folder {
                println!("{indent}📁 {}", node.name);
                walk(db, node.id, depth + 1);
            } else {
                let ids = db.playlist_tracks(node.id);
                println!("{indent}🎵 {} ({} tracks)", node.name, ids.len());
                for (i, id) in ids.iter().enumerate() {
                    match db.track(*id) {
                        Some(t) => println!(
                            "{indent}   {:>3}. {} – {}  [{:.2} BPM, {}]",
                            i + 1,
                            db.artist_name(t.artist_id).unwrap_or("?"),
                            t.title,
                            t.bpm(),
                            db.key_name(t.key_id).unwrap_or("-")
                        ),
                        None => println!("{indent}   {:>3}. <missing track {id}>", i + 1),
                    }
                }
            }
        }
    }
    walk(&db, 0, 0);
    print_problems(&db);
    Ok(())
}

fn pdb(file: &Path) -> Result<()> {
    let db = load_db(file)?;
    let h = db.header.as_ref().unwrap();
    println!(
        "page_len={} next_unused={} sequence={} tables={}",
        h.page_len,
        h.next_unused_page,
        h.sequence,
        h.tables.len()
    );
    for t in &h.tables {
        println!(
            "  {:>2} {:<18} first={:<4} last={:<4} empty={}",
            t.ty,
            table::name(t.ty),
            t.first_page,
            t.last_page,
            t.empty_candidate
        );
    }
    println!("\ntracks:");
    for t in &db.tracks {
        println!(
            "  #{:<4} {:<40} {:>7.2} BPM  {}s  {}  anlz={}",
            t.id,
            t.title,
            t.bpm(),
            t.duration,
            t.file_path,
            t.analyze_path
        );
    }
    println!(
        "\nartists: {:?}",
        db.artists.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
    println!(
        "albums: {:?}",
        db.albums.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
    println!(
        "genres: {:?}",
        db.genres.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
    println!(
        "keys: {:?}",
        db.keys.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
    println!(
        "colors: {:?}",
        db.colors.iter().map(|a| &a.name).collect::<Vec<_>>()
    );
    println!(
        "artwork: {:?}",
        db.artwork.iter().map(|a| &a.path).collect::<Vec<_>>()
    );
    print_problems(&db);
    Ok(())
}

fn fmt_ms(ms: u32) -> String {
    format!("{}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}

fn anlz(file: &Path) -> Result<()> {
    let bytes = std::fs::read(file)?;
    let a = AnlzFile::parse(&bytes)?;
    for s in &a.sections {
        println!(
            "{} header={}B body={}B",
            s.tag_str(),
            s.header.len(),
            s.body.len()
        );
    }
    if let Some(p) = a.path() {
        println!("\npath: {p}");
    }
    if let Some(grid) = a.beat_grid() {
        let grid = grid?;
        let first = grid.beats.first();
        println!(
            "beat grid: {} beats, first at {} ({:.2} BPM, beat {})",
            grid.beats.len(),
            first.map(|b| fmt_ms(b.time_ms)).unwrap_or_default(),
            first.map(|b| b.tempo as f64 / 100.0).unwrap_or(0.0),
            first.map(|b| b.beat_number).unwrap_or(0)
        );
    }
    let slot = |n: u32| match n {
        0 => "mem".to_string(),
        n => ((b'A' + (n - 1) as u8) as char).to_string(),
    };
    for list in a.ext_cue_lists()? {
        println!("PCO2 {:?}:", list.kind);
        for c in &list.cues {
            let lp = match c.cue_type {
                CueType::Loop => format!(" → {}", fmt_ms(c.loop_time_ms)),
                _ => String::new(),
            };
            println!(
                "  {:>3} {:?} {}{lp} color_id={} color={:?} comment={:?}",
                slot(c.hot_cue),
                c.cue_type,
                fmt_ms(c.time_ms),
                c.color_id,
                c.color,
                c.comment
            );
        }
    }
    for list in a.cue_lists()? {
        println!("PCOB {:?}: {} cues", list.kind, list.cues.len());
    }
    for s in &a.sections {
        if WaveformKind::from_tag(s.tag).is_some() {
            let w = Waveform::parse(s)?;
            println!("waveform {:?}: {} columns", w.kind, w.columns());
        }
    }
    Ok(())
}

fn human(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.2} GB", b as f64 / (1u64 << 30) as f64),
        b => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
    }
}

fn extract_cmd(
    usb: &Path,
    dest: &Path,
    names: &[String],
    mut opts: extract::ExtractOptions,
    dry_run: bool,
) -> Result<()> {
    let stick = Stick::open(usb)?;
    for name in names {
        let found: Vec<u32> = stick
            .db
            .playlists
            .iter()
            .filter(|p| !p.is_folder && p.name.eq_ignore_ascii_case(name))
            .map(|p| p.id)
            .collect();
        anyhow::ensure!(!found.is_empty(), "no playlist named {name:?} on the stick");
        opts.playlists.extend(found);
    }
    let plan = extract::plan(&stick, &opts);
    for pl in &plan.playlists {
        println!("📁 {}  ({} tracks)", pl.folder.display(), pl.files.len());
        if dry_run {
            for f in &pl.files {
                println!("    {}", f.file_name);
            }
        }
    }
    println!("{} files, {}", plan.total_files, human(plan.total_bytes));
    if !plan.missing.is_empty() {
        println!("⚠ {} missing on the stick:", plan.missing.len());
        for m in &plan.missing {
            println!("    {m}");
        }
    }
    if dry_run {
        return Ok(());
    }
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let report = extract::execute(&plan, dest, &opts, &cancel, |p| {
        eprint!(
            "\r[{}/{}] {} / {}  {:<60.60}",
            p.files_done,
            p.files_total,
            human(p.bytes_done),
            human(p.bytes_total),
            p.current
        );
    })?;
    eprintln!();
    println!(
        "✓ copied {}, cloned {}, linked {}, already there {}",
        report.copied, report.cloned, report.linked, report.skipped_existing
    );
    if !report.errors.is_empty() {
        println!("⚠ {} errors:", report.errors.len());
        for e in &report.errors {
            println!("    {e}");
        }
        anyhow::bail!("extract finished with errors");
    }
    Ok(())
}

fn verify_cmd(usb: &Path, players: &[PlayerArg]) -> Result<()> {
    let players: Vec<compat::Player> = if players.is_empty() {
        compat::Player::ALL.to_vec()
    } else {
        players.iter().map(|&p| p.into()).collect()
    };
    let stick = Stick::open(usb)?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let r = verify::verify(&stick, &players, &cancel, |i, n| {
        eprint!("\rchecking {i}/{n}")
    });
    eprintln!();
    println!("{} tracks, {} playlists", r.tracks, r.playlists);
    println!("filesystem: {}", r.filesystem.as_deref().unwrap_or("?"));
    for (p, why) in &r.filesystem_issues {
        println!("  ✗ {}: {why}", p.name());
    }
    println!("formats:");
    for (f, n) in &r.formats {
        println!("  {n:>5}  {f}");
    }
    if !r.db_problems.is_empty() {
        println!("\n✗ database problems:");
        for p in &r.db_problems {
            println!("  {p}");
        }
    }
    if !r.apple_double.is_empty() {
        println!(
            "\n⚠ {} macOS '._' files (show up as broken tracks when browsing folders)",
            r.apple_double.len()
        );
    }
    let (warnings, errors): (Vec<_>, Vec<_>) =
        r.issues.iter().partition(|i| i.problem.is_warning());
    if errors.is_empty() {
        println!("\n✓ no track errors");
    } else {
        println!("\n✗ {} track error(s):", errors.len());
        for i in &errors {
            print_issue(i);
        }
    }
    if !warnings.is_empty() {
        println!("\n⚠ {} warning(s):", warnings.len());
        for i in &warnings {
            print_issue(i);
        }
    }
    Ok(())
}

fn print_issue(i: &verify::TrackIssue) {
    let what = match &i.problem {
        verify::Problem::MissingAudio => "audio file missing".to_string(),
        verify::Problem::MissingAnalysis(m) => format!("analysis: {m}"),
        verify::Problem::SizeMismatch { database, actual } => {
            format!("file is {actual} B, database says {database} B (file changed after analysis)")
        }
        verify::Problem::BrokenTag { junk } => format!(
            "broken ID3 tag: {junk} stray bytes before the audio (players may refuse the file)"
        ),
        verify::Problem::WrongExtension { extension, actual } => {
            format!(".{extension} file is really {actual}")
        }
        verify::Problem::Unsupported { players, reason } => format!(
            "{reason} — {}",
            players
                .iter()
                .map(|p| p.name())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        verify::Problem::Unreadable(e) => format!("unreadable: {e}"),
    };
    println!("\n  • {}", i.display);
    if let Some(a) = &i.audio {
        println!("    {}", a.describe());
    }
    println!("    {what}");
    println!("    {}", i.file_path);
    if !i.playlists.is_empty() {
        println!("    playlists: {}", i.playlists.join(", "));
    }
}

fn smart_cue_cmd(
    usb: &Path,
    only: Option<u32>,
    eval: bool,
    list_cued: bool,
    detr: Option<&Path>,
    detr_threshold: f32,
) -> Result<()> {
    // CUE-DETR results by audio path: candidate (time ms, score).
    let mut detr_cues: std::collections::HashMap<String, Vec<(u32, f32)>> = Default::default();
    if let Some(p) = detr {
        for line in std::fs::read_to_string(p)?.lines() {
            let v: serde_json::Value = serde_json::from_str(line)?;
            let (Some(path), Some(c)) = (v["path"].as_str(), v["candidates"].as_array()) else {
                continue;
            };
            detr_cues.insert(
                path.to_string(),
                c.iter()
                    .map(|x| {
                        (
                            (x["time"].as_f64().unwrap_or(0.0) * 1000.0) as u32,
                            x["score"].as_f64().unwrap_or(0.0) as f32,
                        )
                    })
                    .collect(),
            );
        }
    }
    let (mut d_user_hit, mut d_total, mut d_hit, mut d_tracks) = (0, 0, 0, 0);
    let (mut m_plan_total, mut m_plan_hit) = (0, 0);
    use analysis::smart_cue::{
        Input, analyze, bands_from_color, bands_from_three_band, hot_cue_plan,
    };
    use pioneer_formats::anlz::{read_cue_points, tag};
    let stick = Stick::open(usb)?;
    let (mut user_total, mut user_hit, mut sugg_total, mut sugg_hit, mut tracks) = (0, 0, 0, 0, 0);
    let (mut plan_hit, mut plan_total) = (0, 0);
    for t in &stick.db.tracks {
        if only.is_some_and(|id| id != t.id) {
            continue;
        }
        let dat_path = stick.resolve(&t.analyze_path);
        let Ok(dat) = std::fs::read(&dat_path)
            .map_err(anyhow::Error::from)
            .and_then(|b| Ok(AnlzFile::parse(&b)?))
        else {
            continue;
        };
        let ext = std::fs::read(dat_path.with_extension("EXT"))
            .ok()
            .and_then(|b| AnlzFile::parse(&b).ok());
        let two = std::fs::read(dat_path.with_extension("2EX"))
            .ok()
            .and_then(|b| AnlzFile::parse(&b).ok());
        let columns = match (&two, &ext) {
            (Some(f), _) if f.section(tag::WAVE_3BAND_SCROLL).is_some() => {
                bands_from_three_band(&f.section(tag::WAVE_3BAND_SCROLL).unwrap().body)
            }
            (_, Some(f)) if f.section(tag::WAVE_COLOR_SCROLL).is_some() => {
                bands_from_color(&f.section(tag::WAVE_COLOR_SCROLL).unwrap().body)
            }
            _ => continue,
        };
        let beats: Vec<(u32, u16)> = dat
            .beat_grid()
            .and_then(|g| g.ok())
            .map(|g| g.beats.iter().map(|b| (b.time_ms, b.beat_number)).collect())
            .unwrap_or_default();
        let input = Input {
            beats: &beats,
            columns: &columns,
            rate: 150.0,
            bpm: t.bpm() as f32,
        };
        let s = analyze(&input);
        let user: Vec<u32> = read_cue_points(&dat, ext.as_ref())
            .unwrap_or_default()
            .iter()
            .filter(|c| c.slot > 0)
            .map(|c| c.time_ms)
            .collect();
        if (eval || list_cued) && user.is_empty() {
            continue;
        }
        if list_cued {
            println!("{}", stick.audio_path(t).display());
            continue;
        }
        tracks += 1;
        let bar_ms = (4.0 * 60000.0 / t.bpm().max(1.0)) as u32;
        let near = |a: u32, b: u32| a.abs_diff(b) <= bar_ms;
        if let Some(c) = detr_cues.get(&stick.audio_path(t).display().to_string()) {
            // Keep the strongest candidate within a bar, above the threshold.
            let mut picked: Vec<(u32, f32)> = Vec::new();
            let mut sorted: Vec<(u32, f32)> = c
                .iter()
                .copied()
                .filter(|x| x.1 >= detr_threshold)
                .collect();
            sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
            for x in sorted {
                if !picked.iter().any(|p| near(p.0, x.0)) {
                    picked.push(x);
                }
            }
            d_tracks += 1;
            d_total += picked.len();
            d_hit += picked
                .iter()
                .filter(|p| user.iter().any(|&u| near(p.0, u)))
                .count();
            d_user_hit += user
                .iter()
                .filter(|&&u| picked.iter().any(|p| near(p.0, u)))
                .count();
            let cands: Vec<analysis::smart_cue::AiCandidate> = c
                .iter()
                .map(|&(time_ms, score)| analysis::smart_cue::AiCandidate { time_ms, score })
                .collect();
            let merged = analysis::smart_cue::with_ai(&input, &s, &cands, detr_threshold);
            let plan = hot_cue_plan(&merged);
            m_plan_total += plan.len();
            m_plan_hit += user
                .iter()
                .filter(|&&u| plan.iter().any(|x| near(x.time_ms, u)))
                .count();
            if only.is_some() {
                for x in &merged {
                    let mark = if user.iter().any(|&u| near(x.time_ms, u)) {
                        "✓"
                    } else {
                        " "
                    };
                    let ai = if x.ai { "AI" } else { "  " };
                    println!(
                        "  {mark} {ai} {:>8}  bar {:>3}  {:<12} {:.2}",
                        fmt_ms(x.time_ms),
                        x.bar,
                        x.label,
                        x.confidence
                    );
                }
            }
        }
        if eval {
            user_total += user.len();
            user_hit += user
                .iter()
                .filter(|&&u| s.iter().any(|x| near(x.time_ms, u)))
                .count();
            sugg_total += s.len();
            sugg_hit += s
                .iter()
                .filter(|x| user.iter().any(|&u| near(x.time_ms, u)))
                .count();
            let plan = hot_cue_plan(&s);
            plan_total += plan.len();
            plan_hit += user
                .iter()
                .filter(|&&u| plan.iter().any(|x| near(x.time_ms, u)))
                .count();
        }
        if !eval || only.is_some() {
            println!(
                "#{} {} – {}",
                t.id,
                stick.db.artist_name(t.artist_id).unwrap_or(""),
                t.title
            );
            for x in &s {
                let mark = if user.iter().any(|&u| near(x.time_ms, u)) {
                    "✓"
                } else {
                    " "
                };
                println!(
                    "  {mark} {:>8}  bar {:>3}  {:<8} {:.2}",
                    fmt_ms(x.time_ms),
                    x.bar,
                    x.label,
                    x.confidence
                );
            }
            if !user.is_empty() {
                let mut u = user.clone();
                u.sort();
                println!(
                    "    your hot cues: {}",
                    u.iter().map(|&m| fmt_ms(m)).collect::<Vec<_>>().join(", ")
                );
            }
        }
    }
    if eval {
        println!(
            "\n{tracks} tracks with your hot cues: Smart Cue found {user_hit}/{user_total} of your cues ({:.0} %); \
             {sugg_hit}/{sugg_total} suggestions sit on one of your cues ({:.0} %)",
            100.0 * user_hit as f64 / user_total.max(1) as f64,
            100.0 * sugg_hit as f64 / sugg_total.max(1) as f64
        );
        println!(
            "hot cue plan (max 8 per track, {plan_total} cues): covers {plan_hit}/{user_total} of your cues ({:.0} %)",
            100.0 * plan_hit as f64 / user_total.max(1) as f64
        );
        if d_tracks > 0 {
            println!(
                "CUE-DETR (score ≥ {detr_threshold}, {d_tracks} tracks): found {d_user_hit} of your cues; \
                 {d_hit}/{d_total} of its cues sit on one of yours ({:.0} %)",
                100.0 * d_hit as f64 / d_total.max(1) as f64
            );
            println!(
                "Smart Cue + CUE-DETR hot cue plan ({m_plan_total} cues): covers {m_plan_hit}/{user_total} of your cues ({:.0} %)",
                100.0 * m_plan_hit as f64 / user_total.max(1) as f64
            );
        }
    }
    Ok(())
}

fn sync_cmd(db: &Path, stick: &Path, names: &[String], engine: Option<&str>) -> Result<()> {
    use usb_tools::sync::{SyncPlaylist, SyncRequest, SyncTrack, execute, plan};
    let lib = library::Library::open(db)?;
    let lists = lib.playlists()?;
    let chosen: Vec<&library::Playlist> = lists
        .iter()
        .filter(|p| names.iter().any(|n| n == &p.name))
        .collect();
    anyhow::ensure!(!chosen.is_empty(), "no playlist with those names");
    let wanted: std::collections::HashSet<i64> = chosen
        .iter()
        .flat_map(|p| p.track_ids.iter().copied())
        .collect();
    let mut tracks = Vec::new();
    for t in lib.tracks()?.into_iter().filter(|t| wanted.contains(&t.id)) {
        // A grid edited in the app goes over the analysed one.
        let grid = lib.grid(t.id)?.map(|(bpm, anchor_ms)| {
            let tempo = (bpm * 100.0).round() as u16;
            let end = if t.duration > 0.0 { t.duration * 1000.0 } else { 3_600_000.0 };
            analysis::grid::Grid { bpm, anchor_ms }
                .beats(end)
                .into_iter()
                .map(|(time_ms, beat_number)| pioneer_formats::anlz::Beat { beat_number, tempo, time_ms })
                .collect()
        });
        tracks.push(SyncTrack {
            key: t.id,
            audio: PathBuf::from(&t.path),
            cues: lib.cues(t.id)?,
            title: t.title,
            artist: t.artist,
            album: t.album,
            genre: t.genre,
            label: t.label,
            remixer: t.remixer,
            key_name: t.key,
            bpm: t.bpm,
            duration: t.duration,
            bitrate: t.bitrate,
            sample_rate: t.sample_rate,
            sample_depth: t.sample_depth,
            rating: t.rating,
            color: t.color,
            comment: t.comment,
            year: t.year,
            track_number: t.track_number,
            date_added: t.date_added,
            anlz_dat: (!t.anlz.is_empty()).then(|| PathBuf::from(t.anlz)),
            artwork: (!t.artwork.is_empty()).then(|| PathBuf::from(t.artwork)),
            grid,
        });
    }
    let req = SyncRequest {
        stick: stick.to_path_buf(),
        tracks,
        playlists: chosen
            .iter()
            .map(|p| SyncPlaylist {
                key: p.id,
                parent: 0,
                name: p.name.clone(),
                is_folder: false,
                sort: p.sort_order,
                tracks: p.track_ids.clone(),
            })
            .collect(),
        device_name: stick
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        date: "2026-10-14".into(),
        settings: None,
        engine: engine
            .map(|e| engine_library::Schema::parse(e).context("--engine is 2.21.0, 3.0.1 or 3.0.2"))
            .transpose()?,
    };
    let p = plan(&req);
    println!(
        "plan: {} tracks, copy {} ({}), reuse {}, missing {}, no analysis {}",
        p.tracks.len(),
        p.copy_files,
        human(p.copy_bytes),
        p.reuse_files,
        p.missing_audio.len(),
        p.no_analysis.len()
    );
    let backup = std::env::temp_dir().join("rbx-sync-backup");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let r = execute(&req, &p, &backup, &cancel, |x| {
        eprint!(
            "\r{:<9} {}/{} {:<50.50}",
            x.phase, x.done, x.total, x.current
        )
    })?;
    eprintln!();
    println!(
        "done: {} tracks, {} playlists, copied {}, reused {}, warnings {:?}",
        r.tracks, r.playlists, r.copied, r.reused, r.warnings
    );
    Ok(())
}

fn plan_cmd(db: &Path, name: &str, minutes: f64, level: &str, curve: &str) -> Result<()> {
    use analysis::set_planner::{Curve, Level, Params, PlanTrack, camelot, energy, plan};
    use analysis::smart_cue::{Input, Kind, analyze, bands_from_three_band};
    use pioneer_formats::anlz::tag;
    let lib = library::Library::open(db)?;
    let p = lib
        .playlists()?
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| anyhow::anyhow!("no playlist {name}"))?;
    let tracks: std::collections::HashMap<i64, library::Track> =
        lib.tracks()?.into_iter().map(|t| (t.id, t)).collect();
    let mut pool = Vec::new();
    for id in &p.track_ids {
        let t = &tracks[id];
        let dat = std::fs::read(&t.anlz)
            .ok()
            .and_then(|b| AnlzFile::parse(&b).ok());
        let two = std::fs::read(Path::new(&t.anlz).with_extension("2EX"))
            .ok()
            .and_then(|b| AnlzFile::parse(&b).ok());
        let cols = two
            .as_ref()
            .and_then(|f| f.section(tag::WAVE_3BAND_SCROLL))
            .map(|s| bands_from_three_band(&s.body))
            .unwrap_or_default();
        let beats: Vec<(u32, u16)> = dat
            .as_ref()
            .and_then(|d| d.beat_grid())
            .and_then(|g| g.ok())
            .map(|g| g.beats.iter().map(|b| (b.time_ms, b.beat_number)).collect())
            .unwrap_or_default();
        let s = analyze(&Input {
            beats: &beats,
            columns: &cols,
            rate: 150.0,
            bpm: t.bpm as f32,
        });
        let dur = (t.duration * 1000.0) as u32;
        let mix_in = s
            .iter()
            .find(|x| x.kind == Kind::MixIn)
            .map(|x| x.time_ms)
            .unwrap_or(0);
        let mix_out = s
            .iter()
            .find(|x| x.kind == Kind::Outro)
            .or_else(|| s.iter().find(|x| x.kind == Kind::MixOut))
            .map(|x| x.time_ms)
            .unwrap_or(dur.saturating_sub(60_000));
        let at = |k: Kind| {
            s.iter()
                .filter(|x| x.kind == k)
                .map(|x| x.time_ms)
                .collect::<Vec<u32>>()
        };
        pool.push(PlanTrack {
            drops: at(Kind::Drop),
            breaks: at(Kind::Break),
            builds: at(Kind::Build),
            id: t.id,
            bpm: t.bpm,
            camelot: camelot(&t.key),
            energy: energy(&cols, 150.0, mix_in, mix_out, t.bpm),
            duration: t.duration,
            mix_in_ms: mix_in,
            mix_out_ms: mix_out.max(mix_in + 30_000),
        });
    }
    let params = Params {
        minutes,
        level: match level {
            "beginner" => Level::Beginner,
            "pro" => Level::Pro,
            _ => Level::Advanced,
        },
        curve: match curve {
            "warmup" => Curve::WarmUp,
            "closing" => Curve::Closing,
            "journey" => Curve::Journey,
            _ => Curve::PeakTime,
        },
    };
    let started = std::time::Instant::now();
    let r = plan(&pool, &params);
    println!(
        "{} of {} tracks, {:.0} min, planned in {} ms",
        r.order.len(),
        pool.len(),
        r.total_seconds / 60.0,
        started.elapsed().as_millis()
    );
    for (i, id) in r.order.iter().enumerate() {
        let t = &tracks[id];
        let f = pool.iter().find(|x| x.id == *id).unwrap();
        println!(
            "{:>2}. {:>5}  {:>6.1} {:>4} E{:>4.1} (cíl {:.1})  {} – {}",
            i + 1,
            fmt_ms((r.starts[i] * 1000.0) as u32),
            t.bpm,
            t.key,
            f.energy,
            r.target[i],
            t.artist,
            t.title
        );
        if let Some(tr) = r.transitions.get(i) {
            println!(
                "        ↳ {:<16} {:<9} {:+.1} %  start {}  ok={}  A:{:?} B:{:?}",
                tr.technique.name(),
                tr.key_relation,
                tr.pitch_percent,
                fmt_ms(tr.start_at_ms),
                tr.key_ok && tr.tempo_ok,
                tr.a_marks
                    .iter()
                    .map(|m| format!("{} {}", fmt_ms(m.time_ms), m.label))
                    .collect::<Vec<_>>(),
                tr.b_marks
                    .iter()
                    .map(|m| format!("{} {}", fmt_ms(m.time_ms), m.label))
                    .collect::<Vec<_>>()
            );
        }
    }
    Ok(())
}

fn disks() -> Result<()> {
    let home = std::env::var("HOME").unwrap_or_default();
    let protected = [PathBuf::from(home)];
    for d in usb_tools::format::list(&protected)? {
        let vols: Vec<String> = d
            .volumes
            .iter()
            .map(|v| format!("{} ({})", v.name, v.content))
            .collect();
        println!(
            "{:<8} {:>7.1} GB  {:<4} {:<10} {:<28} {}  {}",
            d.id,
            d.size as f64 / 1e9,
            d.bus,
            if d.removable { "removable" } else { "fixed" },
            d.media,
            vols.join(", "),
            d.blocked
                .as_deref()
                .map_or("OK".to_string(), |b| format!("BLOCKED: {b}")),
        );
    }
    Ok(())
}

fn settings(dir: &Path) -> Result<()> {
    use pioneer_formats::setting::{FIELDS, MySettings};
    let dir = if dir.join("PIONEER").is_dir() {
        dir.join("PIONEER")
    } else {
        dir.to_path_buf()
    };
    let (s, found) = MySettings::read_dir(&dir);
    for (f, p) in &found {
        println!("{:<17} {} {}", f.file_name(), p.software, p.version);
    }
    for f in FIELDS {
        let v = s.get(f.key).unwrap_or(0);
        let label = f
            .options
            .iter()
            .find(|(x, _)| *x == v)
            .map_or("?", |(_, l)| l);
        println!("  {:<28} {}", f.label, label);
    }
    Ok(())
}

fn format_disk(disk: &str, fs: &str, name: &str, confirm: &str) -> Result<()> {
    use usb_tools::format::{self, Filesystem};
    let fs = Filesystem::parse(fs).context("--fs is fat32 or exfat")?;
    let name = format::volume_name(name, fs)?;
    let home = std::env::var("HOME").unwrap_or_default();
    let mount = format::format(disk, fs, &name, confirm, &[PathBuf::from(home)], |l| {
        println!("  {l}")
    })?;
    format::prepare(&mount, &name, "2026-10-14")?;
    println!("ready: {}", mount.display());
    Ok(())
}

fn engine_cmd(path: &Path) -> Result<()> {
    let db = if path.is_dir() {
        path.join(usb_tools::engine::DB_DIR).join("m.db")
    } else {
        path.to_path_buf()
    };
    let lib = engine_library::read(&db)?;
    let (a, b, c) = lib.version;
    println!(
        "schema {a}.{b}.{c} ({}), uuid {}, {} tracks, {} playlists",
        lib.schema
            .map_or("unknown to this tool".to_string(), |s| format!(
                "Engine OS {}+",
                s.min_firmware()
            )),
        lib.uuid,
        lib.tracks.len(),
        lib.playlists.len()
    );
    fn tree(lib: &engine_library::ReadLibrary, parent: i64, depth: usize) {
        for p in lib.children(parent) {
            println!("{}{} ({})", "  ".repeat(depth + 1), p.title, p.tracks.len());
            tree(lib, p.id, depth + 1);
        }
    }
    tree(&lib, 0, 0);
    for t in lib.tracks.iter().take(10) {
        let sr = t.track_data.sample_rate.max(1.0);
        let cues: Vec<String> = t
            .cues
            .cues
            .iter()
            .enumerate()
            .filter(|(_, c)| c.is_set())
            .map(|(i, c)| {
                format!(
                    "{}:{:.1}s {}",
                    (b'A' + i as u8) as char,
                    c.sample_offset / sr,
                    c.label
                )
            })
            .collect();
        let grid = &t.beats.default_grid;
        let bpm = match (grid.first(), grid.last()) {
            (Some(f), Some(l)) if l.beat_index > f.beat_index => {
                sr * 60.0 * (l.beat_index - f.beat_index) as f64
                    / (l.sample_offset - f.sample_offset)
            }
            _ => 0.0,
        };
        println!(
            "  {} – {} | key {:?} | grid {} markers {:.2} BPM | overview {} | {}",
            t.artist,
            t.title,
            t.key,
            grid.len(),
            bpm,
            t.overview.as_ref().map_or(0, |o| o.points.len()),
            cues.join(", ")
        );
        println!("    {}", t.path);
    }
    Ok(())
}
