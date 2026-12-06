//! Everything Lumora can do, in one place. The desktop UI, the command
//! line, and the MCP server are thin wrappers around these functions.
//!
//! Lightroom stays the only writer of its catalog: Lumora drops edit jobs
//! into a bridge folder and the Lumora Lightroom plugin applies them.

use anyhow::{anyhow, bail, Context, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{catalog, features, presets, raw, style};

pub const APP_ID: &str = "studio.lumora.photo";

pub fn app_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join(APP_ID)
}
fn styles_dir() -> PathBuf {
    app_dir().join("styles")
}
pub fn bridge_dir() -> PathBuf {
    app_dir().join("bridge")
}
fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

/// Lightroom Classic loads every plugin in this folder at startup.
pub fn lightroom_modules_dir() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        dirs::data_dir().map(|d| d.join("Adobe").join("Lightroom").join("Modules"))
    } else {
        dirs::home_dir().map(|d| d.join("Library/Application Support/Adobe/Lightroom/Modules"))
    }
}

// ---------------------------------------------------------------------------
// Settings

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LookChoice {
    pub uuid: String,
    pub name: String,
    pub path: PathBuf,
    /// 0..1, like Lightroom's preset Amount slider.
    pub amount: f64,
}

impl LookChoice {
    pub(crate) fn read_preset(&mut self) -> Result<presets::PresetInfo> {
        let preset = presets::read(&self.path).context("could not read the selected look")?;
        if presets::is_legacy_group(&preset.group) {
            bail!("Choose a look from the Lumora collection to continue.");
        }
        if !preset.name.trim().is_empty() {
            self.name = preset.name.trim().to_owned();
        }
        Ok(preset)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub style: Option<String>,
    pub look: Option<LookChoice>,
    pub retouch: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self { style: None, look: None, retouch: vec!["subject".into(), "background".into(), "skin".into(), "teeth".into()] }
    }
}

pub fn load_config() -> Config {
    let mut config: Config = std::fs::read(config_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if let Some(look) = &mut config.look {
        let folder = look.path.parent().and_then(Path::file_name).and_then(|name| name.to_str()).unwrap_or("");
        if presets::is_legacy_group(folder) {
            config.look = lumora_look_replacement(look);
        }
    }
    config
}

fn lumora_look_replacement(previous: &LookChoice) -> Option<LookChoice> {
    let path = presets::settings_dir()?.join("Lumora Looks").join(previous.path.file_name()?);
    let preset = presets::read(&path).ok()?;
    if preset.group != "Lumora Looks" {
        return None;
    }
    Some(LookChoice { uuid: preset.uuid, name: preset.name.trim().to_owned(), path, amount: previous.amount })
}

pub fn save_config(c: &Config) -> Result<()> {
    std::fs::create_dir_all(app_dir())?;
    std::fs::write(config_path(), serde_json::to_vec_pretty(c)?)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Styles

#[derive(Debug, Clone, Serialize)]
pub struct StyleSummary {
    pub id: String,
    pub name: String,
    pub photo_count: usize,
    pub source_catalog: String,
    pub created: String,
    /// Per slider: (label, typical miss of a plain average, typical miss of the model).
    pub accuracy: Vec<(String, f32, f32)>,
    pub retouch_learned: Vec<String>,
}

fn summarize(id: &str, m: &style::StyleModel) -> StyleSummary {
    StyleSummary {
        id: id.into(),
        name: m.name.clone(),
        photo_count: m.photo_count,
        source_catalog: m.source_catalog.clone(),
        created: m.created.clone(),
        accuracy: m
            .sliders
            .iter()
            .zip(style::SLIDERS)
            .filter(|(s, _)| !s.targets.is_empty())
            .map(|(s, sl)| (sl.label.to_string(), s.baseline_mae, s.cv_mae))
            .collect(),
        retouch_learned: m.retouch.keys().cloned().collect(),
    }
}

pub fn list_styles() -> Vec<StyleSummary> {
    let mut out: Vec<StyleSummary> = std::fs::read_dir(styles_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()?.to_str()? != "json" { return None; }
            let id = p.file_stem()?.to_str()?.to_string();
            let m: style::StyleModel = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
            m.is_compatible().then(|| summarize(&id, &m))
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn load_style(id: &str) -> Result<style::StyleModel> {
    let p = styles_dir().join(format!("{}.json", slug(id)));
    let bytes = std::fs::read(&p).with_context(|| format!("style \"{id}\" not found"))?;
    parse_style(&bytes)
}

fn parse_style(bytes: &[u8]) -> Result<style::StyleModel> {
    let model: style::StyleModel = serde_json::from_slice(bytes).context("Reading the style model JSON")?;
    if !model.is_compatible() {
        bail!("This style model has an unsupported version or invalid training data.");
    }
    Ok(model)
}

pub fn import_style(path: &Path) -> Result<StyleSummary> {
    let model = parse_style(&std::fs::read(path)?)?;
    save_new_style(&model)
}

fn save_new_style(model: &style::StyleModel) -> Result<StyleSummary> {
    let base = slug(&model.name);
    if base.is_empty() { bail!("Give the style a name."); }
    let directory = styles_dir();
    std::fs::create_dir_all(&directory)?;
    let temporary = directory.join(format!(".{}.tmp", new_job_id()?));
    std::fs::write(&temporary, serde_json::to_vec(model)?)?;
    let result = (1..).find_map(|index| {
        let id = if index == 1 { base.clone() } else { format!("{base}-{index}") };
        match std::fs::hard_link(&temporary, directory.join(format!("{id}.json"))) {
            Ok(()) => Some(Ok(summarize(&id, model))),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
            Err(error) => Some(Err(error.into())),
        }
    }).unwrap_or_else(|| Err(anyhow!("Could not find a free model name.")));
    let _ = std::fs::remove_file(temporary);
    result
}

pub fn delete_style(id: &str) -> Result<()> {
    std::fs::remove_file(styles_dir().join(format!("{}.json", slug(id))))?;
    Ok(())
}

fn slug(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub stage: String,
    pub done: usize,
    pub total: usize,
}

/// Learn a style from an edited Lightroom catalog. Reads only: the catalog
/// is opened read-only and photos are read from their embedded previews.
pub fn train_style(catalog_path: &Path, name: &str, progress: &(dyn Fn(Progress) + Sync)) -> Result<StyleSummary> {
    let mut photos: Vec<_> = catalog::photos(catalog_path)?
        .into_iter()
        .filter(|p| p.exists && p.settings.get("ProcessVersion").is_some())
        .collect();
    if photos.len() < 20 {
        bail!(
            "Found {} edited photos with their original files. Lumora needs at least 20 (a few hundred is better). \
             If the photos live on an external drive, plug it in first.",
            photos.len()
        );
    }
    photos.sort_by(|a, b| a.capture_time.cmp(&b.capture_time));
    let total = photos.len();
    let workers = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let done = AtomicUsize::new(0);
    progress(Progress { stage: "Looking at your photos".into(), done: 0, total });
    let samples: Vec<style::Sample> = workers.install(|| photos
        .par_iter()
        .filter_map(|p| {
            let r = match raw::load(&p.path, 256) {
                Ok(l) => Some(style::Sample {
                    features: features::extract(&l.image, &l.info),
                    settings: p.settings.clone(),
                }),
                Err(error) => {
                    eprintln!("lumora: skipped training photo {}: {error:#}", p.path.display());
                    None
                }
            };
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 10 == 0 || n == total {
                progress(Progress { stage: "Looking at your photos".into(), done: n, total });
            }
            r
        })
        .collect());
    if samples.len() < 20 {
        bail!("Only {} of {total} photos could be read. At least 20 readable edited photos are required.", samples.len());
    }
    progress(Progress { stage: "Learning your style".into(), done: total, total });
    let mut model = style::train(name, &samples);
    if model.photo_count < 20 {
        bail!("Fewer than 20 photos have usable image features.");
    }
    model.source_catalog = catalog_path.to_string_lossy().into();
    model.created = now_iso();
    if !model.is_compatible() { bail!("The training data produced an invalid model."); }
    let saved = save_new_style(&model)?;
    let mut cfg = load_config();
    if cfg.style.is_none() {
        cfg.style = Some(saved.id.clone());
        save_config(&cfg)?;
    }
    Ok(saved)
}

// ---------------------------------------------------------------------------
// Looks

#[derive(Debug, Clone, Serialize)]
pub struct LookSummary {
    pub uuid: String,
    pub name: String,
    pub group: String,
    pub kind: String,
    pub path: PathBuf,
    pub has_table: bool,
    /// One of the starter looks Lumora installs, rather than a preset
    /// found in the photographer's own Lightroom presets.
    pub builtin: bool,
}

pub fn list_looks() -> Vec<LookSummary> {
    presets::list()
        .into_iter()
        .filter(|p| p.group != "Lumora" && !presets::is_legacy_group(&p.group))
        .map(|p| LookSummary {
            builtin: p.path.parent().and_then(|d| d.file_name()).is_some_and(|n| n == "Lumora Looks"),
            uuid: p.uuid,
            name: p.name.trim().to_string(),
            group: p.group.trim().to_string(),
            kind: p.kind,
            path: p.path,
            has_table: p.has_table,
        })
        .collect()
}

/// The folder Lumora scans for looks: Lightroom's own presets folder.
pub fn presets_folder() -> Option<PathBuf> {
    presets::settings_dir()
}

pub fn look_params(path: &Path) -> Result<Map<String, Value>> {
    Ok(presets::read(path)?.params)
}

// ---------------------------------------------------------------------------
// Editing

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EditOptions {
    pub style: Option<String>,
    /// None = use the saved choice; Some(None) = no look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Option<LookChoice>>,
    pub retouch: Option<Vec<String>>,
    /// Put the edited photos in this Lightroom collection and show it
    /// (used for the test batch).
    #[serde(default)]
    pub collection: Option<String>,
    #[serde(default)]
    pub replace_existing: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PhotoEdit {
    pub path: PathBuf,
    /// Final develop settings for Lightroom (style + look blended).
    pub settings: Map<String, Value>,
    /// Style-only prediction, for previews and explanations.
    pub correction: Map<String, Value>,
    pub error: Option<String>,
}

pub struct Resolved {
    pub model: style::StyleModel,
    pub style_id: String,
    pub look: Option<LookChoice>,
    pub look_preset: Option<presets::PresetInfo>,
    pub retouch: Vec<String>,
}

pub fn resolve(opts: &EditOptions) -> Result<Resolved> {
    let cfg = load_config();
    let style_id = opts
        .style
        .clone()
        .or(cfg.style.clone())
        .or_else(|| list_styles().first().map(|s| s.id.clone()))
        .ok_or_else(|| anyhow!("No style yet. Train one from an edited Lightroom catalog first."))?;
    let model = load_style(&style_id)?;
    let mut look = match &opts.look {
        Some(l) => l.clone(),
        None => cfg.look.clone(),
    };
    let look_preset = look.as_mut().map(LookChoice::read_preset).transpose()?;
    let retouch = opts.retouch.clone().unwrap_or(cfg.retouch.clone());
    Ok(Resolved { model, style_id, look, look_preset, retouch })
}

pub fn predict(paths: &[PathBuf], r: &Resolved) -> Vec<PhotoEdit> {
    paths
        .par_iter()
        .map(|p| match raw::load(p, 256) {
            Ok(l) => {
                let photo_features = features::extract(&l.image, &l.info);
                let mut correction = r.model.predict(&photo_features);
                let mut settings = match (&r.look, &r.look_preset) {
                    (Some(look), Some(preset)) => presets::blend(&correction, &preset.params, look.amount),
                    _ => correction.clone(),
                };
                if let Some(exposure) = features::ExposureAdjustment::from_features(&photo_features) {
                    exposure.apply(&mut correction);
                    exposure.apply(&mut settings);
                }
                PhotoEdit { path: p.clone(), settings, correction, error: None }
            }
            Err(e) => {
                eprintln!("lumora: skipped photo {}: {e:#}", p.display());
                PhotoEdit { path: p.clone(), settings: Map::new(), correction: Map::new(), error: Some(e.to_string()) }
            }

        })
        .collect()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobStatus {
    pub id: String,
    pub state: String, // "waiting" | "done" | "missing"
    pub applied: Option<usize>,
    pub skipped: Option<usize>,
    pub failed: Option<usize>,
    pub applied_paths: Option<Vec<String>>,
    pub message: Option<String>,
    /// While Lightroom works on the job: "Applying edits" or "Detecting masks".
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub done: Option<usize>,
    #[serde(default)]
    pub total: Option<usize>,
}

/// Queue edits for Lightroom. The plugin's watcher applies them within a
/// second or two while Lightroom is open; otherwise they wait.
fn queue_job(edits: &[PhotoEdit], r: &Resolved, opts: &EditOptions) -> Result<JobStatus> {
    let id = new_job_id()?;
    let mut lua = String::from("return {\n  version = 1,\n");
    lua += &format!("  id = {},\n", lua_str(&id));
    let rejected = edits.iter().filter(|e| e.error.is_some()).count();
    lua += &format!("  rejected = {rejected},\n");
    let lightroom = lightroom_state();
    if opts.replace_existing && !lightroom.can_replace_edits {
        bail!("Update the Lumora plug-in and restart Lightroom Classic before replacing edits.");
    }
    if let Some(catalog) = lightroom.catalog {
        lua += &format!("  catalog = {},\n", lua_str(&catalog));
    }
    lua += &format!("  legacy_keyword = {},\n", lua_str(crate::LEGACY_APP_NAME));
    if opts.replace_existing {
        lua += &format!("  replace_defaults = {},\n", lua_table(&presets::replacement_defaults()));
    }
    if let (Some(look), Some(preset)) = (&r.look, &r.look_preset) {
        // Lightroom assigns presets its own UUIDs, so the plugin also needs
        // the group and name to find them.
        lua += &format!(
            "  look = {{ uuid = {}, name = {}, group = {}, amount = {} }},\n",
            lua_str(&look.uuid),
            lua_str(&look.name),
            lua_str(&preset.group),
            look.amount
        );
    }
    lua += "  retouch = {";
    for id in &r.retouch {
        if let Some(x) = presets::RETOUCH.iter().find(|x| x.id == id) {
            lua += &format!(
                " {{ uuid = {}, group = [[Lumora]], name = {} }},",
                lua_str(&presets::retouch_uuid(id)),
                lua_str(&format!("Lumora - {}", x.label))
            );
        }
    }
    lua += " },\n  photos = {\n";
    for e in edits.iter().filter(|e| e.error.is_none()) {
        lua += &format!("    {{ path = {}, settings = {} }},\n", lua_str(&e.path.to_string_lossy()), lua_table(&e.settings));
    }
    lua += "  },\n";
    if let Some(c) = opts.collection.as_deref() {
        lua += &format!("  collection = {},\n", lua_str(c));
    }
    lua += "}\n";
    write_job(&id, &lua)?;
    Ok(JobStatus { id, state: "waiting".into(), ..Default::default() })
}

pub fn job_status(id: &str) -> JobStatus {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return JobStatus { id: id.into(), state: "missing".into(), ..Default::default() };
    }
    read_job_status(&bridge_dir(), id)
}

fn read_job_status(bridge: &Path, id: &str) -> JobStatus {
    // The plugin renames a job to .running while it works on it.
    let jobs = bridge.join("jobs");
    let waiting = jobs.join(format!("{id}.lua")).exists();
    let running = jobs.join(format!("{id}.running")).exists();
    let done = bridge.join("done").join(format!("{id}.json"));
    if let Some(v) = status_json(&done) {
        return JobStatus {
            id: id.into(),
            state: if v.get("error").and_then(Value::as_bool) == Some(true) { "failed" }
                else if v.get("canceled").and_then(Value::as_bool) == Some(true) { "canceled" } else { "done" }.into(),
            failed: v.get("failed").and_then(Value::as_u64).map(|n| n as usize),
            applied_paths: v.get("applied_paths").and_then(Value::as_array)
                .map(|paths| paths.iter().filter_map(|p| p.as_str().map(String::from)).collect()),
            applied: v.get("applied").and_then(Value::as_u64).map(|n| n as usize),
            skipped: v.get("skipped").and_then(Value::as_u64).map(|n| n as usize),
            message: v.get("message").and_then(Value::as_str).map(String::from),
            ..Default::default()
        };
    }
    let progress = status_json(&bridge.join("progress").join(format!("{id}.json")));
    let num = |k: &str| progress.as_ref().and_then(|p| p.get(k)).and_then(Value::as_u64).map(|n| n as usize);
    JobStatus {
        id: id.into(),
        state: if running { "running" } else if waiting { "waiting" } else { "missing" }.into(),
        stage: progress.as_ref().and_then(|p| p.get("stage")).and_then(Value::as_str).map(String::from),
        done: num("done"),
        total: num("total"),
        ..Default::default()
    }
}

/// Edit photos end to end: predict, then queue for Lightroom.
pub fn edit(paths: &[PathBuf], opts: &EditOptions) -> Result<(JobStatus, Vec<PhotoEdit>)> {
    let r = resolve(opts)?;
    let edits = predict(paths, &r);
    if edits.iter().all(|e| e.error.is_some()) {
        bail!("Couldn't read any of those photos: {}", edits.first().and_then(|e| e.error.clone()).unwrap_or_default());
    }
    Ok((queue_job(&edits, &r, opts)?, edits))
}

/// Queue an action for these photos: "undo" (back to the Before Lumora
/// snapshot), "cleanup" (keep the edits, drop the snapshot) or "check"
/// (re-run mask detection, drop masks that found nothing).
pub fn queue_action(action: &str, paths: &[PathBuf]) -> Result<JobStatus> {
    if !matches!(action, "undo" | "cleanup" | "check") {
        bail!("unknown action {action}");
    }
    let id = new_job_id()?;
    let mut lua = format!("return {{\n  version = 1,\n  id = {},\n  action = {},\n  photos = {{\n", lua_str(&id), lua_str(action));
    for p in paths {
        lua += &format!("    {},\n", lua_str(&p.to_string_lossy()));
    }
    lua += "  },\n}\n";
    write_job(&id, &lua)?;
    Ok(JobStatus { id, state: "waiting".into(), ..Default::default() })
}

fn new_job_id() -> Result<String> {
    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    Ok(format!("{now}-{}-{}", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)))
}

fn write_job(id: &str, lua: &str) -> Result<()> {
    let jobs = bridge_dir().join("jobs");
    std::fs::create_dir_all(&jobs)?;
    // Write then rename, so the plugin never reads a half-written job.
    let tmp = jobs.join(format!("{id}.tmp"));
    std::fs::write(&tmp, lua)?;
    std::fs::rename(&tmp, jobs.join(format!("{id}.lua")))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Lightroom link

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LightroomState {
    pub connected: bool,
    pub catalog: Option<String>,
    pub selected: Vec<String>,
    pub seconds_ago: Option<u64>,
    pub plugin_installed: bool,
    #[serde(default)]
    pub can_replace_edits: bool,
}

const HEARTBEAT_TIMEOUT: u64 = 45;
const SELECTION_TIMEOUT: u64 = 30;

fn status_json(path: &Path) -> Option<Value> {
    let read = |file: &Path| serde_json::from_slice::<Value>(&std::fs::read(file).ok()?).ok();
    read(path).or_else(|| {
        let mut previous = path.as_os_str().to_os_string();
        previous.push(".previous");
        read(Path::new(&previous)).or_else(|| read(path))
    })
}

fn seconds_since(value: Option<&Value>, now: u64) -> Option<u64> {
    let time = value?.get("time")?.as_u64()?;
    (time <= now.saturating_add(5)).then(|| now.saturating_sub(time))
}

fn read_lightroom_state(bridge: &Path, installed: bool, now: u64) -> LightroomState {
    let heartbeat = status_json(&bridge.join("heartbeat.json"));
    let selection = status_json(&bridge.join("state.json"));
    let ago = seconds_since(heartbeat.as_ref(), now);
    let connected = ago.is_some_and(|age| age < HEARTBEAT_TIMEOUT);
    let selection = selection.as_ref().filter(|v| {
        connected && seconds_since(Some(v), now).is_some_and(|age| age < SELECTION_TIMEOUT)
    });
    LightroomState {
        connected,
        catalog: selection.and_then(|v| v.get("catalog")?.as_str()).map(String::from),
        selected: selection.and_then(|v| v.get("selected")?.as_array())
            .map(|items| items.iter().filter_map(|s| s.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        seconds_ago: ago,
        plugin_installed: installed,
        can_replace_edits: connected && heartbeat.as_ref().and_then(|v| v.get("can_replace_edits")?.as_bool()) == Some(true),
    }
}

pub fn lightroom_state() -> LightroomState {
    let installed = lightroom_modules_dir().is_some_and(|d| d.join("Lumora.lrplugin/Info.lua").is_file());
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
    read_lightroom_state(&bridge_dir(), installed, now)
}

/// Where Lightroom writes the plugin's LrLogger file.
pub fn plugin_log_path() -> Option<PathBuf> {
    if cfg!(target_os = "windows") {
        dirs::data_local_dir().map(|d| d.join("Adobe/Lightroom/Logs/LrClassicLogs/Lumora.log"))
    } else {
        dirs::home_dir().map(|d| d.join("Library/Logs/Adobe/Lightroom/LrClassicLogs/Lumora.log"))
    }
}

fn lightroom_running() -> bool {
    let out = if cfg!(target_os = "windows") {
        std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq Lightroom.exe", "/NH"]).output()
    } else {
        std::process::Command::new("pgrep").args(["-f", "MacOS/Adobe Lightroom Classic$"]).output()
    };
    out.map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains(if cfg!(target_os = "windows") { "lightroom.exe" } else { "" }) && !o.stdout.is_empty())
        .unwrap_or(false)
}

/// Everything needed to tell why an edit didn't reach Lightroom, for
/// `lumora doctor` and bug reports.
pub fn doctor() -> Value {
    let lr = lightroom_state();
    let plugin_dir = lightroom_modules_dir().map(|d| d.join("Lumora.lrplugin"));
    let outdated: Vec<&str> = match &plugin_dir {
        Some(dir) => PLUGIN_FILES
            .iter()
            .filter(|(name, body)| std::fs::read_to_string(dir.join(name)).ok().as_deref() != Some(*body))
            .map(|(name, _)| *name)
            .collect(),
        None => vec![],
    };
    let plugin_app = plugin_dir
        .as_ref()
        .and_then(|d| std::fs::read_to_string(d.join("Config.lua")).ok())
        .and_then(|t| t.split("app = [[").nth(1).and_then(|r| r.split("]]").next()).map(String::from));
    let list = |dir: &str, ext: &str| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(bridge_dir().join(dir))
            .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == ext)).collect())
            .unwrap_or_default();
        v.sort();
        v
    };
    let waiting: Vec<String> = list("jobs", "lua").iter().filter_map(|p| p.file_stem()?.to_str().map(String::from)).collect();
    let running: Vec<String> = list("jobs", "running").iter().filter_map(|p| p.file_stem()?.to_str().map(String::from)).collect();
    let recent: Vec<Value> = list("done", "json")
        .iter()
        .rev()
        .take(5)
        .map(|p| {
            let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let mut v = std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).unwrap_or(Value::Null);
            if let Value::Object(o) = &mut v {
                o.insert("id".into(), Value::String(id));
            }
            v
        })
        .collect();
    let log_tail: Vec<String> = plugin_log_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| t.lines().rev().take(15).map(String::from).collect::<Vec<_>>().into_iter().rev().collect())
        .unwrap_or_default();
    serde_json::json!({
        "lightroom_running": lightroom_running(),
        "connected": lr.connected,
        "heartbeat_seconds_ago": lr.seconds_ago,
        "catalog": lr.catalog,
        "selected": lr.selected.len(),
        "plugin_installed": lr.plugin_installed,
        "plugin_outdated_files": outdated,
        "plugin_calls_app": plugin_app,
        "this_app": std::env::current_exe().ok(),
        "jobs_waiting": waiting,
        "jobs_running": running,
        "recent_jobs": recent,
        "config": load_config(),
        "plugin_log": plugin_log_path(),
        "plugin_log_tail": log_tail,
    })
}

const PLUGIN_FILES: &[(&str, &str)] = &[
    ("Info.lua", include_str!("../../lightroom/Lumora.lrplugin/Info.lua")),
    ("Bridge.lua", include_str!("../../lightroom/Lumora.lrplugin/Bridge.lua")),
    ("Init.lua", include_str!("../../lightroom/Lumora.lrplugin/Init.lua")),
    ("Shutdown.lua", include_str!("../../lightroom/Lumora.lrplugin/Shutdown.lua")),
    ("EditSelected.lua", include_str!("../../lightroom/Lumora.lrplugin/EditSelected.lua")),
    ("ApplyNow.lua", include_str!("../../lightroom/Lumora.lrplugin/ApplyNow.lua")),
];

const STARTER_LOOKS: &[(&str, &str)] = &[
    ("golden-film.xmp", include_str!("../../looks/golden-film.xmp")),
    ("soft-pastel.xmp", include_str!("../../looks/soft-pastel.xmp")),
    ("warm-negative.xmp", include_str!("../../looks/warm-negative.xmp")),
    ("clean-bright.xmp", include_str!("../../looks/clean-bright.xmp")),
    ("moody-matte.xmp", include_str!("../../looks/moody-matte.xmp")),
    ("teal-and-amber.xmp", include_str!("../../looks/teal-and-amber.xmp")),
    ("faded-vintage.xmp", include_str!("../../looks/faded-vintage.xmp")),
    ("sage-film.xmp", include_str!("../../looks/sage-film.xmp")),
    ("golden-hour-film.xmp", include_str!("../../looks/golden-hour-film.xmp")),
    ("classic-bandw.xmp", include_str!("../../looks/classic-bandw.xmp")),
    ("vintage-bandw.xmp", include_str!("../../looks/vintage-bandw.xmp")),
    ("soft-bandw.xmp", include_str!("../../looks/soft-bandw.xmp")),
    ("earthy-moody.xmp", include_str!("../../looks/earthy-moody.xmp")),
    ("light-and-airy.xmp", include_str!("../../looks/light-and-airy.xmp")),
    ("vivid-slide.xmp", include_str!("../../looks/vivid-slide.xmp")),
];

/// Install (or update) the Lightroom plugin, the retouch presets, and
/// Lumora's starter looks.
/// Lightroom picks both up the next time it starts.
pub fn install_plugin() -> Result<PathBuf> {
    let dir = lightroom_modules_dir().ok_or_else(|| anyhow!("can't find Lightroom's plugin folder"))?.join("Lumora.lrplugin");
    std::fs::create_dir_all(&dir)?;
    for (name, body) in PLUGIN_FILES {
        std::fs::write(dir.join(name), body)?;
    }
    let exe = std::env::current_exe()?;
    std::fs::create_dir_all(bridge_dir().join("jobs"))?;
    std::fs::create_dir_all(bridge_dir().join("done"))?;
    std::fs::write(
        dir.join("Config.lua"),
        format!(
            "return {{ bridge = {}, app = {} }}\n",
            lua_str(&bridge_dir().to_string_lossy()),
            lua_str(&exe.to_string_lossy())
        ),
    )?;
    write_retouch_presets(None)?;
    let looks = presets::settings_dir().ok_or_else(|| anyhow!("no presets folder"))?.join("Lumora Looks");
    std::fs::create_dir_all(&looks)?;
    for (name, body) in STARTER_LOOKS {
        std::fs::write(looks.join(name), body)?;
    }
    Ok(dir)
}

/// Retouch presets use the active style's learned values when it has them.
pub fn write_retouch_presets(style_id: Option<&str>) -> Result<PathBuf> {
    let id = style_id.map(String::from).or(load_config().style);
    let learned = id.and_then(|i| load_style(&i).ok()).map(|m| m.retouch).unwrap_or_default();
    presets::write_retouch_presets(&learned)
}

// ---------------------------------------------------------------------------
// Helpers

fn lua_str(s: &str) -> String {
    let mut level = 0;
    while s.contains(&format!("]{}]", "=".repeat(level))) {
        level += 1;
    }
    let eq = "=".repeat(level);
    format!("[{eq}[{s}]{eq}]")
}

fn lua_value(v: &Value) -> String {
    match v {
        Value::Null => "nil".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lua_str(s),
        Value::Array(a) => format!("{{ {} }}", a.iter().map(lua_value).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => lua_table(o),
    }
}

fn lua_table(m: &Map<String, Value>) -> String {
    let body: Vec<String> = m
        .iter()
        .map(|(k, v)| {
            if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit()) {
                format!("{k} = {}", lua_value(v))
            } else {
                format!("[{}] = {}", lua_str(k), lua_value(v))
            }
        })
        .collect();
    format!("{{ {} }}", body.join(", "))
}

fn now_iso() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    // Civil date from days since epoch (Howard Hinnant's algorithm).
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_look_uses_the_decoded_xmp_name_for_lightroom() {
        let mut look = LookChoice {
            uuid: "922E74E53B74E38BE1A1FDEC7EA08322".into(),
            name: "Teal &amp; Amber".into(),
            path: Path::new(env!("CARGO_MANIFEST_DIR")).join("../looks/teal-and-amber.xmp"),
            amount: 0.75,
        };
        let preset = look.read_preset().unwrap();
        assert_eq!(preset.group, "Lumora Looks");
        assert_eq!(preset.uuid, look.uuid);
        assert_eq!(preset.name, "Teal & Amber");
        assert_eq!(look.name, "Teal & Amber");
        assert_eq!(look.amount, 0.75);
    }

    #[test]
    fn legacy_builtin_groups_are_hidden_without_hiding_user_groups() {
        assert!(presets::is_legacy_group(crate::LEGACY_APP_NAME));
        assert!(presets::is_legacy_group(&format!(" {} looks ", crate::LEGACY_APP_NAME)));
        assert!(!presets::is_legacy_group("Lumora Looks"));
        assert!(!presets::is_legacy_group("My imported looks"));
    }

    #[test]
    fn heartbeat_and_selection_expire_independently() {
        let folder = std::env::temp_dir().join(format!("lumora-test-{}", new_job_id().unwrap()));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("heartbeat.json"), br#"{"time":100}"#).unwrap();
        std::fs::write(folder.join("state.json"), br#"{"time":80,"catalog":"test.lrcat","selected":["test.nef"]}"#).unwrap();
        let recent = read_lightroom_state(&folder, true, 105);
        let stale_selection = read_lightroom_state(&folder, true, 115);
        let stale_heartbeat = read_lightroom_state(&folder, true, 145);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(recent.connected);
        assert_eq!(recent.selected, ["test.nef"]);
        assert!(stale_selection.connected && stale_selection.selected.is_empty());
        assert!(!stale_heartbeat.connected);
    }

    #[test]
    fn replacing_edits_requires_a_current_compatible_heartbeat() {
        let folder = std::env::temp_dir().join(format!("lumora-test-{}", new_job_id().unwrap()));
        std::fs::create_dir(&folder).unwrap();
        let heartbeat = folder.join("heartbeat.json");
        std::fs::write(&heartbeat, br#"{"time":100}"#).unwrap();
        assert!(!read_lightroom_state(&folder, true, 105).can_replace_edits);
        std::fs::write(&heartbeat, br#"{"time":100,"can_replace_edits":true}"#).unwrap();
        assert!(read_lightroom_state(&folder, true, 105).can_replace_edits);
        assert!(!read_lightroom_state(&folder, true, 145).can_replace_edits);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn status_reads_the_last_complete_file_during_replacement() {
        let folder = std::env::temp_dir().join(format!("lumora-test-{}", new_job_id().unwrap()));
        std::fs::create_dir(&folder).unwrap();
        let heartbeat = folder.join("heartbeat.json");
        std::fs::write(folder.join("heartbeat.json.previous"), br#"{"time":100}"#).unwrap();
        let previous = read_lightroom_state(&folder, true, 105);
        std::fs::write(heartbeat, br#"{"time":104}"#).unwrap();
        let current = read_lightroom_state(&folder, true, 105);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(previous.connected);
        assert_eq!(previous.seconds_ago, Some(5));
        assert_eq!(current.seconds_ago, Some(1));
    }

    #[test]
    fn only_a_receipt_confirms_a_running_job() {
        let folder = std::env::temp_dir().join(format!("lumora-test-{}", new_job_id().unwrap()));
        std::fs::create_dir_all(folder.join("jobs")).unwrap();
        std::fs::create_dir(folder.join("done")).unwrap();
        std::fs::write(folder.join("jobs/123.running"), "").unwrap();
        let running = read_job_status(&folder, "123");
        std::fs::write(folder.join("done/123.json"), br#"{"applied":1,"failed":1,"applied_paths":["test.nef"]}"#).unwrap();
        let confirmed = read_job_status(&folder, "123");
        std::fs::write(folder.join("done/123.json"), br#"{"error":true}"#).unwrap();
        let failed = read_job_status(&folder, "123");
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(running.state, "running");
        assert_eq!(confirmed.state, "done");
        assert_eq!(confirmed.applied, Some(1));
        assert_eq!(confirmed.failed, Some(1));
        assert_eq!(failed.state, "failed");
    }
}
