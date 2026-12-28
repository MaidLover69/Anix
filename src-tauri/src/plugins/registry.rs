//! Installed plugins and the repositories they come from.
//!
//! A repository is a JSON index: an array of plugin manifests, `{ "name": …, "plugins": [ … ] }`,
//! or a single manifest. The link to it may be a Google Drive share link, or the address of a
//! page that redirects to one; the shared file is then downloaded directly. Everything
//! downloaded is kept under the app's data directory (`plugins/state.json` and
//! `plugins/payloads/`), so installed plugins work offline and across restarts.

use crate::clients::http::http_client;
use crate::clients::net_guard::{check_proxied_target, check_public_url, public_http_client};
use crate::plugins::engine::{EngineLimits, EngineSpec, PluginRuntime};
use crate::plugins::provider::{read_settings, PluginProvider, ProviderSettings};
use crate::plugins::userconfig::{self, ConfigOption, SavedConfig, UserConfig};
use crate::providers::languages::Languages;
use crate::providers::AnimeProvider;
use crate::web_session::{app_session, SiteSession};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

pub const PLUGIN_TYPE: &str = "onlinestream-provider";
/// Emitted to the frontend whenever the set or state of plugins changes.
pub const EVENT_PLUGINS_CHANGED: &str = "plugins-changed";

pub const MAX_INDEX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PLUGINS_PER_REPO: usize = 200;
const MAX_ID_CHARS: usize = 64;
const MAX_TEXT_CHARS: usize = 600;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// Set to `1` to let a repository link be a `file://` directory (for developing plugins
/// before they are published). The directory holds `index.json`; a plugin's code is read from
/// `src/<id>/<file named like the end of payloadURI>` when that file exists.
pub const DEV_REPOS_ENV: &str = "ANIX_DEV_PLUGIN_REPOS";
/// The name the variable had before the app was renamed; still honoured.
pub const LEGACY_DEV_REPOS_ENV: &str = "ANILILI_DEV_PLUGIN_REPOS";
const STATE_FILE: &str = "state.json";
const MAX_REPO_NAME_CHARS: usize = 80;
const DRIVE_REPO_NAME: &str = "Google Drive";

/// Where Google Drive is. The defaults are its real hosts; tests point them at a local server.
#[derive(Debug, Clone, PartialEq)]
pub struct DriveEndpoints {
    /// The hosts (`host`, or `host:port` for a port that is not the default) whose links are
    /// links to shared files.
    pub share_hosts: Vec<String>,
    /// The address a shared file is downloaded from, as `<download_base>/download?id=…`.
    pub download_base: String,
}

impl Default for DriveEndpoints {
    fn default() -> Self {
        Self {
            share_hosts: vec!["drive.google.com".to_string(), "docs.google.com".to_string()],
            download_base: "https://drive.usercontent.google.com".to_string(),
        }
    }
}

/// `host` or `host:port`, in lower case.
fn authority(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    match url.port() {
        Some(port) => format!("{}:{}", host, port),
        None => host,
    }
}

impl DriveEndpoints {
    fn is_download_host(&self, url: &Url) -> bool {
        Url::parse(&self.download_base).is_ok_and(|base| authority(&base) == authority(url))
    }

    fn is_share_host(&self, url: &Url) -> bool {
        let authority = authority(url);
        self.share_hosts.iter().any(|host| host.eq_ignore_ascii_case(&authority))
    }

    /// True for any address on Google Drive.
    pub fn owns(&self, url: &Url) -> bool {
        self.is_share_host(url) || self.is_download_host(url)
    }

    /// The id of the shared file a Drive link points at: `/file/d/<id>/view`, `/open?id=<id>`,
    /// `/uc?id=<id>` and the download host's `/download?id=<id>`.
    pub fn file_id(&self, url: &Url) -> Option<String> {
        if !self.owns(url) {
            return None;
        }
        let parts: Vec<&str> = url.path_segments().map(|p| p.filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        let in_path = parts
            .windows(3)
            .find(|window| window[0] == "file" && window[1] == "d")
            .map(|window| window[2].to_string());
        let in_query = url.query_pairs().find(|(name, _)| name == "id").map(|(_, value)| value.into_owned());
        in_path.or(in_query).filter(|id| {
            !id.is_empty() && id.len() <= 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
    }

    /// The address that answers with the file itself instead of Drive's page about it.
    pub fn direct_url(&self, id: &str) -> String {
        format!("{}/download?id={}&export=download&confirm=t", self.download_base.trim_end_matches('/'), id)
    }
}

/// Why Drive sent a page (or something else that is not the list) instead of the shared file.
fn drive_refusal(data: &[u8], came_from: &Url) -> String {
    let text = String::from_utf8_lossy(&data[..data.len().min(64 * 1024)]).to_ascii_lowercase();
    let host = came_from.host_str().unwrap_or_default().to_ascii_lowercase();
    let reason = if host.starts_with("accounts.google.") || text.contains("servicelogin") || text.contains("sign in") {
        "it asks to sign in, so the file is not shared with \"Anyone with the link\""
    } else if text.contains("you need access") || text.contains("access denied") || text.contains("request access") {
        "the file is not shared with \"Anyone with the link\""
    } else if text.contains("quota") || text.contains("too many users") {
        "too many people have downloaded the file recently; try again later"
    } else if text.contains("virus") {
        "it asks to confirm the download because it could not scan the file for viruses"
    } else if text.trim_start().starts_with('<') {
        "it answered with a web page instead of the plugin list"
    } else {
        "what it sent is not a plugin list (it is not JSON)"
    };
    format!("Google Drive did not return the file: {}", reason)
}

/// A downloaded index: its entries and the name it gives itself, if any.
fn parse_index(data: &[u8]) -> Result<(Vec<Value>, Option<String>), String> {
    // Editors on Windows put a byte order mark in front of the text.
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    match serde_json::from_slice::<Value>(data) {
        Ok(Value::Array(entries)) => Ok((entries, None)),
        Ok(Value::Object(mut index)) if !index.contains_key("type") && index.get("plugins").is_some_and(Value::is_array) => {
            let name = index
                .get("name")
                .and_then(Value::as_str)
                .map(|name| name.split_whitespace().collect::<Vec<_>>().join(" "))
                .map(|name| name.chars().take(MAX_REPO_NAME_CHARS).collect::<String>())
                .filter(|name| !name.is_empty());
            match index.remove("plugins") {
                Some(Value::Array(entries)) => Ok((entries, name)),
                _ => Ok((Vec::new(), name)),
            }
        }
        Ok(entry @ Value::Object(_)) => Ok((vec![entry], None)),
        Ok(_) => Err("the link does not hold a plugin list (a JSON array of manifests)".to_string()),
        Err(_) => Err("the link does not hold a plugin list (it is not JSON)".to_string()),
    }
}

/// What a repository link led to.
struct Index {
    /// The address the index was read from, against which relative links in it resolve.
    url: Url,
    entries: Vec<Value>,
    /// The index's own `name`.
    name: Option<String>,
}
const PAYLOAD_DIR: &str = "payloads";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PluginRepo {
    pub url: String,
    pub name: String,
    pub plugin_count: usize,
    pub updated_at_ms: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub icon: Option<String>,
    pub lang: String,
    pub repo_url: String,
    pub enabled: bool,
    /// `ready`, `disabled` or `error`.
    pub status: String,
    pub error: Option<String>,
    pub supports_dub: bool,
    /// ISO 639-1 codes of the subtitle languages it serves (with Japanese audio): the
    /// manifest's `languages.sub`, or its `lang`.
    pub sub_languages: Vec<String>,
    /// ISO 639-1 codes of the audio languages it serves dubs in: the manifest's
    /// `languages.dub`, or its `lang` when it has a dub.
    pub dub_languages: Vec<String>,
    /// The countries it works in, as its repository tested them; `None` when not known.
    pub regions: Option<Regions>,
    /// The countries where playback was really checked; empty when none.
    pub tested_in: Vec<String>,
    /// `hard` (burned into the video), `soft` or `both`; `None` when not known.
    pub subtitles: Option<String>,
    pub servers: Vec<String>,
    /// The plugin has settings of its own; see `get_plugin_config`.
    pub configurable: bool,
    /// The last refresh could not install what its repository lists now (the manifest or code
    /// could not be read or used), so the installed version is kept as it was.
    pub stale: bool,
    /// The repository marked it as broken for now (`"paused": "<reason>"` in its manifest), with
    /// that reason. It stays installed; automatic lookups skip it while other plugins are left.
    pub paused: Option<String>,
}

/// One setting of a plugin as the settings form shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PluginConfigField {
    pub name: String,
    pub label: String,
    /// `text`, `switch` (value `"true"` or `"false"`) or `select`.
    #[serde(rename = "type")]
    pub kind: String,
    pub default: String,
    /// What is in effect: the saved value, or the default.
    pub value: String,
    /// The choices of a `select` field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<ConfigOption>>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PluginConfig {
    pub fields: Vec<PluginConfigField>,
    /// The plugin does not load until its settings were saved once.
    pub requires_config: bool,
    /// Settings were saved for the plugin's current configuration version.
    pub configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredRepo {
    url: String,
    name: String,
    #[serde(default)]
    updated_at_ms: i64,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredPlugin {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    lang: String,
    /// The manifest's `languages`, normalised; `None` when it declares none.
    #[serde(default)]
    languages: Option<Languages>,
    /// The manifest's `regions`, normalised (`regions_from_manifest`).
    #[serde(default)]
    regions: Option<Regions>,
    /// The manifest's `testedIn`, normalised (`tested_in_from_manifest`).
    #[serde(default)]
    tested_in: Vec<String>,
    /// The manifest's `subtitles`, normalised (`subtitles_from_manifest`).
    #[serde(default)]
    subtitles: Option<String>,
    #[serde(default)]
    typescript: bool,
    repo_url: String,
    #[serde(default = "enabled_by_default")]
    enabled: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    supports_dub: bool,
    #[serde(default)]
    servers: Vec<String>,
    /// The manifest's `userConfig`.
    #[serde(default)]
    user_config: Option<UserConfig>,
    /// What the user saved for it.
    #[serde(default)]
    saved_config: Option<SavedConfig>,
    /// Changes whenever the payload on disk changes.
    #[serde(default)]
    revision: u64,
    /// See `PluginInfo::stale`.
    #[serde(default)]
    stale: bool,
    /// See `PluginInfo::paused`.
    #[serde(default)]
    paused: Option<String>,
}

impl StoredPlugin {
    fn effective_languages(&self) -> Languages {
        Languages::effective(self.languages.as_ref(), &self.lang, self.supports_dub)
    }
}

/// Where a plugin works, from its manifest's `regions`: ISO 3166-1 alpha-2 codes, upper case.
/// Serialised as the manifest writes it: `{"only": […]}` or `{"except": […]}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Regions {
    /// Works only in these countries.
    Only(Vec<String>),
    /// Works everywhere except these countries.
    Except(Vec<String>),
}

/// A `regions` list longer than this is not read at all (249 countries exist).
pub const MAX_REGION_CODES: usize = 250;

/// Every officially assigned ISO 3166-1 alpha-2 code.
const ISO_3166_ALPHA2: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ \
BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ \
CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET \
FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU \
ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY \
MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM \
PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW \
SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ \
UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW";

/// The number of codes `regions` accepts (a test checks the list against it).
pub fn known_region_count() -> usize {
    ISO_3166_ALPHA2.split_whitespace().count()
}

/// The manifest's `regions`, normalised: exactly one of `only` / `except` with a list of at most
/// `MAX_REGION_CODES` entries; codes trimmed and upper-cased, unknown ones and repeats dropped.
/// Anything else (both keys, no valid code, wrong types) is `None`: not known, never an error.
pub fn regions_from_manifest(manifest: &Value) -> Option<Regions> {
    let regions = manifest.get("regions")?.as_object()?;
    let (codes, kind): (&Value, fn(Vec<String>) -> Regions) = match (regions.get("only"), regions.get("except")) {
        (Some(codes), None) => (codes, Regions::Only),
        (None, Some(codes)) => (codes, Regions::Except),
        _ => return None,
    };
    let valid = country_codes(codes);
    (!valid.is_empty()).then(|| kind(valid))
}

/// The manifest's `testedIn`, cleaned like a `regions` list; anything else is empty.
pub fn tested_in_from_manifest(manifest: &Value) -> Vec<String> {
    manifest.get("testedIn").map(country_codes).unwrap_or_default()
}

/// Known country codes of a list of at most `MAX_REGION_CODES` entries: trimmed, upper case, once each.
fn country_codes(codes: &Value) -> Vec<String> {
    let Some(codes) = codes.as_array().filter(|codes| codes.len() <= MAX_REGION_CODES) else {
        return Vec::new();
    };
    let mut valid: Vec<String> = Vec::new();
    for code in codes.iter().filter_map(Value::as_str) {
        let code = code.trim().to_ascii_uppercase();
        if code.len() == 2 && ISO_3166_ALPHA2.split_whitespace().any(|known| known == code) && !valid.contains(&code) {
            valid.push(code);
        }
    }
    valid
}

/// The manifest's `subtitles`: `hard`, `soft` or `both` (any case); anything else is `None`.
pub fn subtitles_from_manifest(manifest: &Value) -> Option<String> {
    let kind = manifest.get("subtitles")?.as_str()?.trim().to_ascii_lowercase();
    matches!(kind.as_str(), "hard" | "soft" | "both").then_some(kind)
}

/// The manifest's `paused` reason, trimmed and kept short; `None` when it is missing or blank.
fn paused_reason(manifest: &Value) -> Option<String> {
    const MAX_CHARS: usize = 200;
    let reason = manifest.get("paused")?.as_str()?.trim();
    (!reason.is_empty()).then(|| reason.chars().take(MAX_CHARS).collect())
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct State {
    #[serde(default)]
    repos: Vec<StoredRepo>,
    #[serde(default)]
    plugins: Vec<StoredPlugin>,
}

/// How a registry reaches the outside; the defaults are what the app uses.
#[derive(Clone)]
pub struct RegistryOptions {
    /// Accept `http://` links and loopback hosts (tests).
    pub allow_insecure: bool,
    /// Let plugin `fetch` reach loopback and private addresses (tests).
    pub allow_private_network: bool,
    pub session: Arc<dyn SiteSession>,
    pub limits: EngineLimits,
    pub drive: DriveEndpoints,
}

impl Default for RegistryOptions {
    fn default() -> Self {
        Self {
            allow_insecure: false,
            allow_private_network: false,
            session: app_session(),
            limits: EngineLimits::default(),
            drive: DriveEndpoints::default(),
        }
    }
}

/// Why a plugin's status could not be read.
enum LoadFailure {
    /// The plugin does not start or answer: it is marked with the reason.
    Broken(String),
    /// It is shared with a lookup that kept it busy; nothing is learned.
    Busy,
}

struct Loaded {
    revision: u64,
    /// A lookup has taken this entry's provider, so it may be keeping the runtime busy.
    handed_out: bool,
    /// Its status (error, dub support, servers) was read from the running plugin, not taken from
    /// the stored state. A plugin a lookup started first is not checked yet.
    checked: bool,
    runtime: Arc<PluginRuntime>,
    provider: Arc<PluginProvider>,
}

struct Inner {
    dir: PathBuf,
    options: RegistryOptions,
    state: RwLock<State>,
    loaded: Mutex<HashMap<String, Loaded>>,
    /// Serialises everything that changes the state or the files.
    changes: tokio::sync::Mutex<()>,
    notifier: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    revisions: AtomicU64,
}

#[derive(Clone)]
pub struct PluginRegistry {
    inner: Arc<Inner>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Plugin ids are used as file names and provider keys.
pub fn valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn clipped(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT_CHARS).collect()
}

fn text_field(manifest: &Value, name: &str) -> String {
    manifest.get(name).and_then(Value::as_str).map(clipped).unwrap_or_default()
}

/// The link with a scheme, as it is fetched.
fn with_scheme(link: &str) -> String {
    let link = link.trim();
    if link.contains("://") {
        link.to_string()
    } else {
        format!("https://{}", link)
    }
}

fn same_repo(a: &str, b: &str) -> bool {
    let tidy = |link: &str| {
        with_scheme(link)
            .trim_end_matches('/')
            .trim_end_matches(".git")
            .to_ascii_lowercase()
    };
    tidy(a) == tidy(b)
}

/// `owner/repo` of a link to a GitHub repository page (not to a file in it).
fn github_repository(url: &Url) -> Option<(String, String)> {
    let host = url.host_str()?.to_ascii_lowercase();
    if host != "github.com" && host != "www.github.com" {
        return None;
    }
    let mut parts = url.path_segments()?.filter(|part| !part.is_empty());
    let owner = parts.next()?.to_string();
    let repo = parts.next()?.trim_end_matches(".git").to_string();
    let rest: Vec<&str> = parts.collect();
    let is_file = rest.first().is_some_and(|kind| matches!(*kind, "blob" | "raw"));
    (!repo.is_empty() && !is_file).then_some((owner, repo))
}

/// Where the index of a repository link may be, in the order to try.
pub fn index_candidates(link: &str) -> Result<Vec<String>, String> {
    index_candidates_with(link, &DriveEndpoints::default())
}

/// `index_candidates` with Google Drive at `drive`.
pub fn index_candidates_with(link: &str, drive: &DriveEndpoints) -> Result<Vec<String>, String> {
    let url = Url::parse(&with_scheme(link)).map_err(|_| "That is not a valid link.".to_string())?;
    if url.host_str().is_none_or(str::is_empty) {
        return Err("That is not a valid link.".to_string());
    }
    // A link to a file shared on Google Drive is read as a direct download of that file.
    if let Some(id) = drive.file_id(&url) {
        return Ok(vec![drive.direct_url(&id)]);
    }
    if let Some((owner, repo)) = github_repository(&url) {
        let mut branches: Vec<String> = Vec::new();
        let parts: Vec<&str> = url.path_segments().map(|p| p.filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        if parts.len() >= 4 && parts[2] == "tree" {
            branches.push(parts[3].to_string());
        }
        for branch in ["main", "master"] {
            if !branches.iter().any(|known| known == branch) {
                branches.push(branch.to_string());
            }
        }
        return Ok(branches
            .into_iter()
            .map(|branch| format!("https://raw.githubusercontent.com/{}/{}/{}/index.json", owner, repo, branch))
            .collect());
    }
    // A link to a file on github.com is read from the raw host.
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if host == "github.com" || host == "www.github.com" {
        let parts: Vec<&str> = url.path_segments().map(|p| p.filter(|s| !s.is_empty()).collect()).unwrap_or_default();
        if parts.len() >= 5 && matches!(parts[2], "blob" | "raw") {
            return Ok(vec![format!(
                "https://raw.githubusercontent.com/{}/{}/{}",
                parts[0],
                parts[1],
                parts[3..].join("/")
            )]);
        }
    }
    Ok(vec![url.to_string()])
}

fn repo_name(link: &str) -> String {
    let Ok(url) = Url::parse(&with_scheme(link)) else {
        return link.trim().to_string();
    };
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let parts: Vec<&str> = url.path_segments().map(|p| p.filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    if matches!(host.as_str(), "github.com" | "www.github.com" | "raw.githubusercontent.com") && parts.len() >= 2 {
        return format!("{}/{}", parts[0], parts[1].trim_end_matches(".git"));
    }
    match parts.last() {
        Some(last) if parts.len() > 1 => format!("{}/…/{}", host, last),
        Some(last) => format!("{}/{}", host, last),
        None => host,
    }
}

/// What a repository's index asks for, downloaded before the registry lock is taken.
struct Fetched {
    wanted: Vec<Wanted>,
    problems: Vec<String>,
    /// Every id the index lists, in its order: the wanted ones, and those whose manifest could
    /// not be read this time (their installed copies stay).
    listed: Vec<String>,
    /// Code downloaded for wanted plugins that were not up to date when the download started.
    payloads: HashMap<String, Result<(String, bool), String>>,
}

/// What one index entry asks to be installed.
struct Wanted {
    id: String,
    manifest: Value,
    /// The address the manifest came from, against which a relative `payloadURI` resolves.
    base: Url,
}

impl PluginRegistry {
    /// Opens the registry kept in `dir`, creating it when missing. A state file that cannot be
    /// read is moved aside and the registry starts empty.
    pub fn open(dir: PathBuf, options: RegistryOptions) -> Self {
        let state_path = dir.join(STATE_FILE);
        let state = match std::fs::read_to_string(&state_path) {
            Ok(text) => match serde_json::from_str::<State>(&text) {
                Ok(mut state) => {
                    state.plugins.retain(|plugin| valid_plugin_id(&plugin.id));
                    state
                }
                Err(e) => {
                    tracing::warn!("plugin state {} is unreadable ({}); starting empty", state_path.display(), e);
                    let _ = std::fs::rename(&state_path, state_path.with_extension("json.corrupt"));
                    State::default()
                }
            },
            Err(_) => State::default(),
        };
        let highest = state.plugins.iter().map(|plugin| plugin.revision).max().unwrap_or(0);
        Self {
            inner: Arc::new(Inner {
                dir,
                options,
                state: RwLock::new(state),
                loaded: Mutex::new(HashMap::new()),
                changes: tokio::sync::Mutex::new(()),
                notifier: RwLock::new(None),
                revisions: AtomicU64::new(highest.max(now_ms() as u64)),
            }),
        }
    }

    /// The registry of the running app, in the data directory.
    pub fn open_default() -> Self {
        let dir = crate::db::get_app_dir()
            .map(|dir| dir.join("plugins"))
            .unwrap_or_else(|e| {
                tracing::error!("plugin storage is unavailable: {}", e);
                std::env::temp_dir().join("anix-plugins")
            });
        Self::open(dir, RegistryOptions::default())
    }

    /// Called after every change; the app emits `plugins-changed` from it.
    pub fn set_notifier(&self, notifier: Arc<dyn Fn() + Send + Sync>) {
        *self.inner.notifier.write().unwrap_or_else(|p| p.into_inner()) = Some(notifier);
    }

    fn notify(&self) {
        let notifier = self.inner.notifier.read().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(notifier) = notifier {
            notifier();
        }
    }

    fn state(&self) -> State {
        self.inner.state.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn payload_path(&self, plugin: &StoredPlugin) -> PathBuf {
        let extension = if plugin.typescript { "ts" } else { "js" };
        self.inner.dir.join(PAYLOAD_DIR).join(format!("{}.{}", plugin.id, extension))
    }

    fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if let Err(e) = std::fs::write(&tmp, data) {
            // A write cut short by a full disk would otherwise leave a partial file for good.
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
    }

    fn store(&self, state: State) {
        let path = self.inner.dir.join(STATE_FILE);
        match serde_json::to_vec_pretty(&state) {
            Ok(data) => {
                if let Err(e) = Self::write_atomic(&path, &data) {
                    tracing::error!("could not save plugin state to {}: {}", path.display(), e);
                }
            }
            Err(e) => tracing::error!("could not serialise plugin state: {}", e),
        }
        *self.inner.state.write().unwrap_or_else(|p| p.into_inner()) = state;
    }

    pub fn list_repos(&self) -> Vec<PluginRepo> {
        let state = self.state();
        state
            .repos
            .iter()
            .map(|repo| PluginRepo {
                url: repo.url.clone(),
                name: repo.name.clone(),
                plugin_count: state.plugins.iter().filter(|p| p.repo_url == repo.url).count(),
                updated_at_ms: repo.updated_at_ms,
                error: repo.error.clone(),
            })
            .collect()
    }

    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        self.state()
            .plugins
            .iter()
            .map(|plugin| PluginInfo {
                id: plugin.id.clone(),
                name: if plugin.name.is_empty() { plugin.id.clone() } else { plugin.name.clone() },
                version: plugin.version.clone(),
                author: plugin.author.clone(),
                description: plugin.description.clone(),
                icon: plugin.icon.clone(),
                lang: plugin.lang.clone(),
                repo_url: plugin.repo_url.clone(),
                enabled: plugin.enabled,
                status: if !plugin.enabled {
                    "disabled"
                } else if plugin.error.is_some() {
                    "error"
                } else {
                    "ready"
                }
                .to_string(),
                error: plugin.error.clone(),
                supports_dub: plugin.supports_dub,
                sub_languages: plugin.effective_languages().sub,
                dub_languages: plugin.effective_languages().dub,
                regions: plugin.regions.clone(),
                tested_in: plugin.tested_in.clone(),
                subtitles: plugin.subtitles.clone(),
                servers: plugin.servers.clone(),
                configurable: plugin.user_config.as_ref().is_some_and(|config| !config.fields.is_empty()),
                stale: plugin.stale,
                paused: plugin.paused.clone(),
            })
            .collect()
    }

    /// How a site is named to the user: by the installed plugins whose requests met its
    /// anti-bot page, with the host, as in `"AnimeKai (anikai.to)"`.
    pub fn site_label(&self, site_key: &str, host: &str) -> String {
        let ids = crate::plugins::net::plugins_for_site(site_key);
        let names: Vec<String> = self
            .state()
            .plugins
            .iter()
            .filter(|plugin| ids.contains(&plugin.id))
            .map(|plugin| if plugin.name.is_empty() { plugin.id.clone() } else { plugin.name.clone() })
            .collect();
        crate::web_session::label_with_owners(host, &names)
    }

    // ------------------------------------------------------------------ loading

    fn spec_for(&self, plugin: &StoredPlugin) -> Result<EngineSpec, String> {
        let path = self.payload_path(plugin);
        let source = std::fs::read_to_string(&path)
            .map_err(|e| format!("the downloaded plugin file is missing ({})", e))?;
        let (source, preferences) =
            userconfig::apply(&source, plugin.user_config.as_ref(), plugin.saved_config.as_ref())
                .map_err(|e| e.message().to_string())?;
        Ok(EngineSpec {
            id: plugin.id.clone(),
            source,
            typescript: plugin.typescript,
            preferences,
            limits: self.inner.options.limits,
            session: self.inner.options.session.clone(),
            allow_private_network: self.inner.options.allow_private_network,
            log: None,
        })
    }

    /// A plugin prepared from its stored settings; its engine starts on first use and its status
    /// has not been read yet.
    fn lazy_entry(&self, plugin: &StoredPlugin) -> Result<Loaded, String> {
        let spec = self.spec_for(plugin)?;
        let runtime = Arc::new(PluginRuntime::new(spec));
        let settings = ProviderSettings {
            episode_servers: plugin.servers.clone(),
            supports_dub: plugin.supports_dub,
        };
        let provider = Arc::new(
            PluginProvider::new(&plugin.id, runtime.clone(), settings, &plugin.revision.to_string())
                .with_languages(plugin.effective_languages())
                .with_paused(plugin.paused.is_some()),
        );
        Ok(Loaded { revision: plugin.revision, handed_out: false, checked: false, runtime, provider })
    }

    /// Starts the plugin's engine and reads its settings. The outcome is what the stored
    /// `error`, `supports_dub` and `servers` should be.
    async fn load(&self, plugin: &StoredPlugin) -> Result<ProviderSettings, LoadFailure> {
        // One runtime per plugin: the entry is looked up or made under one lock, so a lookup that
        // comes while the engine starts shares it instead of making its own. A runtime a lookup
        // may be using (`shared`) can leave the status read unanswered; that is not the plugin
        // being broken, unlike an answer that is an error.
        let (runtime, shared) = {
            let mut loaded = self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner());
            match loaded.get(&plugin.id).filter(|l| l.revision == plugin.revision) {
                Some(known) => (known.runtime.clone(), true),
                None => {
                    let entry = self.lazy_entry(plugin).map_err(LoadFailure::Broken)?;
                    let runtime = entry.runtime.clone();
                    loaded.insert(plugin.id.clone(), entry);
                    (runtime, false)
                }
            }
        };
        let starting = runtime.clone();
        tokio::task::spawn_blocking(move || starting.engine().map(|_| ()))
            .await
            .map_err(|e| LoadFailure::Broken(format!("the plugin could not be started: {}", e)))?
            .map_err(LoadFailure::Broken)?;
        let settings = match read_settings(&runtime).await {
            Ok(settings) => settings,
            // Asked now, not at the start: a lookup can take the provider while the plugin loads.
            Err((reason, true)) if shared || self.handed_out(&plugin.id) => {
                tracing::debug!("plugin {} is busy, its status stays as stored: {}", plugin.id, reason);
                return Err(LoadFailure::Busy);
            }
            Err((reason, _)) => return Err(LoadFailure::Broken(reason)),
        };
        let languages = Languages::effective(plugin.languages.as_ref(), &plugin.lang, settings.supports_dub);
        let provider = Arc::new(
            PluginProvider::new(&plugin.id, runtime.clone(), settings.clone(), &plugin.revision.to_string())
                .with_languages(languages),
        );
        self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner()).insert(
            plugin.id.clone(),
            Loaded {
                revision: plugin.revision,
                handed_out: false,
                checked: true,
                runtime,
                provider,
            },
        );
        Ok(settings)
    }

    fn handed_out(&self, id: &str) -> bool {
        let loaded = self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner());
        loaded.get(id).is_some_and(|l| l.handed_out)
    }

    fn unload(&self, id: &str) {
        self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner()).remove(id);
    }

    /// Loads one stored plugin and writes the outcome into it.
    async fn refresh_status(&self, plugin: &mut StoredPlugin) {
        match self.load(plugin).await {
            Ok(settings) => {
                plugin.error = None;
                plugin.supports_dub = settings.supports_dub;
                plugin.servers = settings.episode_servers;
            }
            // A lookup is using the runtime and it did not answer in time: keep the stored status.
            Err(LoadFailure::Busy) => {}
            Err(LoadFailure::Broken(reason)) => {
                tracing::warn!("plugin {} is unusable: {}", plugin.id, reason);
                self.unload(&plugin.id);
                plugin.error = Some(reason);
            }
        }
    }

    /// Loads every enabled plugin whose status has not been read yet, and reads it (a plugin a
    /// lookup already started is not started again). Run once at startup, in the background; a
    /// plugin that fails to load is marked with the reason.
    ///
    /// The plugins start without the registry lock, so a switch flipped or a repository added
    /// during launch is not held up by them; the outcome is then written only into plugins that
    /// still run the same code.
    pub async fn load_all(&self) {
        let is_checked = |plugin: &StoredPlugin| {
            let loaded = self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner());
            loaded.get(&plugin.id).is_some_and(|l| l.revision == plugin.revision && l.checked)
        };
        let pending: Vec<StoredPlugin> =
            self.state().plugins.into_iter().filter(|plugin| plugin.enabled && !is_checked(plugin)).collect();
        let mut started = Vec::with_capacity(pending.len());
        for mut plugin in pending {
            // Checked meanwhile (a second `load_all`, a refresh): not started twice.
            if is_checked(&plugin) {
                continue;
            }
            self.refresh_status(&mut plugin).await;
            started.push(plugin);
        }

        let _changing = self.inner.changes.lock().await;
        let mut state = self.state();
        let mut changed = false;
        for done in started {
            let current = state
                .plugins
                .iter_mut()
                .find(|p| p.id == done.id && p.revision == done.revision && p.enabled);
            let Some(plugin) = current else {
                // Switched off, removed or updated meanwhile: drop the copy started here.
                let mut loaded = self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner());
                if loaded.get(&done.id).is_some_and(|l| l.revision == done.revision) {
                    loaded.remove(&done.id);
                }
                continue;
            };
            let outcome = (done.error, done.supports_dub, done.servers);
            if (plugin.error.clone(), plugin.supports_dub, plugin.servers.clone()) != outcome {
                (plugin.error, plugin.supports_dub, plugin.servers) = outcome;
                changed = true;
            }
        }
        if changed {
            self.store(state);
        }
        drop(_changing);
        self.notify();
    }

    /// The providers lookups run against: every enabled plugin without an error, in repository
    /// and index order. A plugin not loaded yet is prepared from its stored settings and starts
    /// on first use.
    pub fn providers(&self) -> Vec<Arc<dyn AnimeProvider>> {
        let state = self.state();
        let mut loaded = self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner());
        let mut providers: Vec<Arc<dyn AnimeProvider>> = Vec::new();
        for plugin in state.plugins.iter().filter(|p| p.enabled && p.error.is_none()) {
            let languages = plugin.effective_languages();
            if let Some(known) = loaded.get_mut(&plugin.id).filter(|l| l.revision == plugin.revision) {
                // A refreshed manifest can change the languages without changing the code.
                let paused = plugin.paused.is_some();
                if known.provider.languages() != languages.clone().declared() || known.provider.paused() != paused {
                    known.provider = Arc::new(known.provider.relabelled(languages, paused));
                }
                known.handed_out = true;
                providers.push(known.provider.clone());
                continue;
            }
            let Ok(entry) = self.lazy_entry(plugin) else {
                continue;
            };
            providers.push(entry.provider.clone());
            loaded.insert(plugin.id.clone(), entry);
        }
        providers
    }

    /// The engine of a loaded plugin, for tools and tests.
    pub fn runtime(&self, id: &str) -> Option<Arc<PluginRuntime>> {
        let loaded = self.inner.loaded.lock().unwrap_or_else(|p| p.into_inner());
        loaded.get(id).map(|l| l.runtime.clone())
    }

    // ------------------------------------------------------------------ downloading

    fn check_link(&self, url: &Url) -> Result<(), String> {
        match url.scheme() {
            "https" => Ok(()),
            "http" if self.inner.options.allow_insecure => Ok(()),
            _ => Err(format!("only https links are accepted ({})", url.host_str().unwrap_or("no host"))),
        }
    }

    async fn download(&self, url: &Url, limit: usize, what: &str) -> Result<Vec<u8>, String> {
        self.download_from(url, limit, what).await.map(|(_, data)| data)
    }

    /// Downloads `url`, following redirects. Also returns the address the data came from.
    async fn download_from(&self, url: &Url, limit: usize, what: &str) -> Result<(Url, Vec<u8>), String> {
        self.check_link(url)?;
        let host = url.host_str().unwrap_or("the server").to_string();
        // Links come from the user and from other repositories: public hosts only, on every
        // redirect hop too. Tests with loopback servers use `allow_insecure`.
        let client = if self.inner.options.allow_insecure {
            http_client()
        } else {
            check_public_url(url)?;
            check_proxied_target(url).await?;
            public_http_client()
        }
        .map_err(|e| e.reason())?;
        let mut response = client
            .get(url.clone())
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await
            .map_err(|e| crate::error::AppError::from(e).reason())?;
        let came_from = response.url().clone();
        self.check_link(&came_from)?;
        if !response.status().is_success() {
            return Err(format!("HTTP {} from {}", response.status().as_u16(), host));
        }
        let mut data: Vec<u8> = Vec::new();
        loop {
            let chunk = response
                .chunk()
                .await
                .map_err(|e| crate::error::AppError::from(e).reason())?;
            let Some(chunk) = chunk else { break };
            if data.len() + chunk.len() > limit {
                return Err(format!("the {} is larger than {} KB", what, limit / 1024));
            }
            data.extend_from_slice(&chunk);
        }
        Ok((came_from, data))
    }

    /// Downloads the index behind a repository link: the first candidate address that answers
    /// with JSON. A single manifest counts as an index of one.
    async fn fetch_index(&self, link: &str) -> Result<Index, String> {
        if link.trim().starts_with("file://") {
            return self.read_local_index(link.trim());
        }
        let drive = &self.inner.options.drive;
        let candidates = index_candidates_with(link, drive)?;
        let mut last_error = "the link could not be read".to_string();
        for candidate in candidates {
            let url = Url::parse(&candidate).map_err(|_| "That is not a valid link.".to_string())?;
            let mut on_drive = drive.owns(&url);
            let drive_error = |reason: String| format!("Google Drive did not return the file: {}", reason);
            let (mut came_from, mut data) = match self.download_from(&url, MAX_INDEX_BYTES, "plugin list").await {
                Ok(downloaded) => downloaded,
                Err(reason) if on_drive => return Err(drive_error(reason)),
                Err(reason) => {
                    last_error = reason;
                    continue;
                }
            };
            // The link redirected to Drive's page about a shared file: that page is not the
            // file, so the file is asked for directly.
            if let Some(id) = drive.file_id(&came_from).filter(|id| drive.file_id(&url).as_ref() != Some(id)) {
                let direct = Url::parse(&drive.direct_url(&id)).map_err(|_| "That is not a valid link.".to_string())?;
                if direct != came_from {
                    (came_from, data) = self
                        .download_from(&direct, MAX_INDEX_BYTES, "plugin list")
                        .await
                        .map_err(drive_error)?;
                }
            }
            on_drive |= drive.owns(&came_from);
            return match parse_index(&data) {
                Ok((entries, name)) => Ok(Index { url: came_from, entries, name }),
                Err(_) if on_drive => Err(drive_refusal(&data, &came_from)),
                Err(reason) => Err(reason),
            };
        }
        Err(format!("the plugin list could not be downloaded: {}", last_error))
    }

    /// How a repository is shown: by the name its index gives itself, else after its link.
    fn repo_display_name(&self, link: &str, index_name: Option<&str>) -> String {
        if let Some(name) = index_name {
            return name.to_string();
        }
        let drive = &self.inner.options.drive;
        match Url::parse(&with_scheme(link)) {
            Ok(url) if drive.owns(&url) => DRIVE_REPO_NAME.to_string(),
            _ => repo_name(link),
        }
    }

    /// True when both links are the same repository: the same address, or the same Drive file.
    fn same_repo(&self, a: &str, b: &str) -> bool {
        let drive = &self.inner.options.drive;
        let file = |link: &str| Url::parse(&with_scheme(link)).ok().and_then(|url| drive.file_id(&url));
        same_repo(a, b) || matches!((file(a), file(b)), (Some(a), Some(b)) if a == b)
    }

    /// A repository in a local directory; see `DEV_REPOS_ENV`.
    fn read_local_index(&self, link: &str) -> Result<Index, String> {
        let allowed = crate::env_var_os(DEV_REPOS_ENV, LEGACY_DEV_REPOS_ENV).is_some_and(|value| value == "1");
        if !allowed {
            return Err("only https links are accepted".to_string());
        }
        let dir = Url::parse(link)
            .ok()
            .and_then(|url| url.to_file_path().ok())
            .ok_or_else(|| "that is not a local directory".to_string())?;
        let index_path = if dir.is_dir() { dir.join("index.json") } else { dir.clone() };
        let root = index_path.parent().map(Path::to_path_buf).unwrap_or(dir);
        let text = std::fs::read_to_string(&index_path).map_err(|e| format!("{}: {}", index_path.display(), e))?;
        let (mut entries, name) = parse_index(text.as_bytes())?;
        for entry in entries.iter_mut() {
            let id = entry.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
            let file = entry
                .get("payloadURI")
                .and_then(Value::as_str)
                .and_then(|uri| uri.split(['?', '#']).next())
                .and_then(|uri| uri.rsplit('/').next())
                .unwrap_or_default()
                .to_string();
            if !valid_plugin_id(&id) || file.is_empty() || file.contains("..") {
                continue;
            }
            if let Ok(source) = std::fs::read_to_string(root.join("src").join(&id).join(&file)) {
                if let Some(object) = entry.as_object_mut() {
                    object.insert("payload".to_string(), Value::String(source));
                }
            }
        }
        let index_url = Url::from_file_path(&index_path).map_err(|_| "that is not a local directory".to_string())?;
        Ok(Index { url: index_url, entries, name })
    }

    /// Turns index entries into what to install. Entries of other extension types are left
    /// out silently; malformed ones are reported in the second value. The third is every id
    /// the index lists, including those whose manifest could not be read.
    async fn wanted_from(&self, index_url: &Url, entries: Vec<Value>) -> (Vec<Wanted>, Vec<String>, Vec<String>) {
        let mut wanted: Vec<Wanted> = Vec::new();
        let mut problems: Vec<String> = Vec::new();
        let mut listed: Vec<String> = Vec::new();
        for entry in entries {
            if wanted.len() >= MAX_PLUGINS_PER_REPO {
                problems.push(format!("only the first {} plugins are used", MAX_PLUGINS_PER_REPO));
                break;
            }
            if !entry.is_object() {
                problems.push("an entry is not a manifest object".to_string());
                continue;
            }
            if entry.get("type").and_then(Value::as_str) != Some(PLUGIN_TYPE) {
                continue;
            }
            let id = entry.get("id").and_then(Value::as_str).unwrap_or_default().trim().to_string();
            if !valid_plugin_id(&id) {
                problems.push(format!(
                    "'{}' is not a usable plugin id (letters, digits, '-' and '_' only)",
                    id.chars().take(40).collect::<String>()
                ));
                continue;
            }
            if listed.contains(&id) {
                problems.push(format!("{} is listed twice", id));
                continue;
            }
            listed.push(id.clone());

            let has_payload = entry.get("payload").and_then(Value::as_str).is_some_and(|p| !p.trim().is_empty())
                || entry.get("payloadURI").and_then(Value::as_str).is_some_and(|p| !p.trim().is_empty());
            let has_version = entry.get("version").and_then(Value::as_str).is_some_and(|v| !v.trim().is_empty());
            let manifest_uri = entry.get("manifestURI").and_then(Value::as_str).unwrap_or_default().trim().to_string();

            // An entry that carries the code location and a version is the manifest; otherwise
            // its own manifest is fetched.
            if has_payload && (has_version || manifest_uri.is_empty()) {
                wanted.push(Wanted {
                    id,
                    manifest: entry,
                    base: index_url.clone(),
                });
                continue;
            }
            if manifest_uri.is_empty() {
                problems.push(format!("{} names neither a payload nor a manifest", id));
                continue;
            }
            let fetched = async {
                let url = index_url
                    .join(&manifest_uri)
                    .map_err(|_| "its manifest link is invalid".to_string())?;
                let data = self.download(&url, MAX_MANIFEST_BYTES, "manifest").await?;
                let manifest: Value =
                    serde_json::from_slice(&data).map_err(|_| "its manifest is not JSON".to_string())?;
                if manifest.get("id").and_then(Value::as_str).map(str::trim) != Some(id.as_str()) {
                    return Err("its manifest is for a different plugin id".to_string());
                }
                if manifest.get("type").and_then(Value::as_str) != Some(PLUGIN_TYPE) {
                    return Err("its manifest is not a streaming provider".to_string());
                }
                Ok::<_, String>((url, manifest))
            }
            .await;
            match fetched {
                Ok((url, mut manifest)) => {
                    // A community plugin's own manifest does not say where it works or how its
                    // subtitles come; the repository that lists it does, in its index entry.
                    if let Some(object) = manifest.as_object_mut() {
                        for key in ["regions", "subtitles", "testedIn"] {
                            match entry.get(key) {
                                Some(value) => object.insert(key.to_string(), value.clone()),
                                None => object.remove(key),
                            };
                        }
                    }
                    wanted.push(Wanted {
                        id,
                        manifest,
                        base: url,
                    })
                }
                Err(reason) => problems.push(format!("{}: {}", id, reason)),
            }
        }
        (wanted, problems, listed)
    }

    /// Downloads (or takes inline) the payload a manifest names.
    async fn fetch_payload(&self, wanted: &Wanted) -> Result<(String, bool), String> {
        let manifest = &wanted.manifest;
        let language = text_field(manifest, "language").to_ascii_lowercase();
        let payload_uri = manifest.get("payloadURI").and_then(Value::as_str).unwrap_or_default().trim();
        let typescript = match language.as_str() {
            "typescript" => true,
            "javascript" | "" => false,
            other => return Err(format!("plugins written in '{}' are not supported", other)),
        };
        if let Some(inline) = manifest.get("payload").and_then(Value::as_str).filter(|p| !p.trim().is_empty()) {
            if inline.len() > MAX_PAYLOAD_BYTES {
                return Err(format!("the plugin code is larger than {} KB", MAX_PAYLOAD_BYTES / 1024));
            }
            return Ok((inline.to_string(), typescript));
        }
        if payload_uri.is_empty() {
            return Err("the manifest names no plugin code".to_string());
        }
        let url = wanted
            .base
            .join(payload_uri)
            .map_err(|_| "the link to the plugin code is invalid".to_string())?;
        let data = self.download(&url, MAX_PAYLOAD_BYTES, "plugin code").await?;
        let source = String::from_utf8(data).map_err(|_| "the plugin code is not UTF-8 text".to_string())?;
        if source.trim().is_empty() {
            return Err("the plugin code is empty".to_string());
        }
        Ok((source, typescript))
    }

    fn describe(&self, stored: &mut StoredPlugin, manifest: &Value) {
        stored.name = text_field(manifest, "name");
        stored.version = text_field(manifest, "version");
        stored.author = text_field(manifest, "author");
        stored.description = text_field(manifest, "description");
        stored.lang = text_field(manifest, "lang");
        stored.languages = Languages::from_manifest(manifest);
        stored.regions = regions_from_manifest(manifest);
        stored.tested_in = tested_in_from_manifest(manifest);
        stored.subtitles = subtitles_from_manifest(manifest);
        stored.icon = manifest
            .get("icon")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|icon| icon.starts_with("https://") || icon.starts_with("data:image/"))
            .map(String::from);
        stored.user_config = UserConfig::from_manifest(manifest);
        stored.paused = paused_reason(manifest);
    }

    /// True when `plugin` already runs the code `manifest` names: code that comes with the
    /// manifest is compared itself; otherwise the version decides.
    fn up_to_date(&self, plugin: &StoredPlugin, manifest: &Value) -> bool {
        let inline = manifest.get("payload").and_then(Value::as_str).filter(|p| !p.trim().is_empty());
        let stored = std::fs::read_to_string(self.payload_path(plugin)).ok();
        plugin.version == text_field(manifest, "version")
            && stored.is_some()
            && inline.is_none_or(|source| stored.as_deref() == Some(source))
    }

    /// Downloads what one repository's index asks for: its manifests, and the code of plugins
    /// that are new or changed. Runs without the registry lock, so a slow site never holds up
    /// a switch the user flips meanwhile.
    async fn fetch_repo(&self, repo_url: &str, index_url: &Url, entries: Vec<Value>) -> Fetched {
        let (wanted, problems, listed) = self.wanted_from(index_url, entries).await;
        let installed = self.state().plugins;
        let mut payloads = HashMap::new();
        for want in &wanted {
            let current = installed.iter().find(|p| p.id == want.id);
            if current.is_some_and(|p| p.repo_url != repo_url || self.up_to_date(p, &want.manifest)) {
                continue;
            }
            payloads.insert(want.id.clone(), self.fetch_payload(want).await);
        }
        Fetched {
            wanted,
            problems,
            listed,
            payloads,
        }
    }

    /// Brings the plugins of one repository in line with what `fetch_repo` downloaded, in the
    /// current state. Returns the notes for the repository's `error` (problems that left a
    /// plugin out or on its old version).
    async fn sync_repo(&self, state: &mut State, repo_url: &str, fetched: Fetched) -> Vec<String> {
        let Fetched {
            wanted,
            mut problems,
            listed,
            mut payloads,
        } = fetched;

        // Plugins the index no longer lists go away. One that is listed but whose manifest
        // could not be read this time stays as it is, with the user's switch and settings.
        let listed: Vec<&str> = listed.iter().map(String::as_str).collect();
        let gone: Vec<StoredPlugin> = state
            .plugins
            .iter()
            .filter(|p| p.repo_url == repo_url && !listed.contains(&p.id.as_str()))
            .cloned()
            .collect();
        for plugin in &gone {
            self.unload(&plugin.id);
            let _ = std::fs::remove_file(self.payload_path(plugin));
        }
        state.plugins.retain(|p| !(p.repo_url == repo_url && !listed.contains(&p.id.as_str())));
        for plugin in state.plugins.iter_mut().filter(|p| p.repo_url == repo_url) {
            if !wanted.iter().any(|w| w.id == plugin.id) {
                plugin.stale = true;
            }
        }

        for want in &wanted {
            let existing = state.plugins.iter().position(|p| p.id == want.id);
            if let Some(at) = existing {
                if state.plugins[at].repo_url != repo_url {
                    problems.push(format!(
                        "{} is already installed from {}",
                        want.id, state.plugins[at].repo_url
                    ));
                    continue;
                }
            }
            let up_to_date = existing.is_some_and(|at| self.up_to_date(&state.plugins[at], &want.manifest));
            if up_to_date {
                // Same version: only the description may have changed.
                let at = existing.unwrap_or_default();
                let mut plugin = state.plugins[at].clone();
                plugin.stale = false;
                let config_before = plugin.user_config.clone();
                self.describe(&mut plugin, &want.manifest);
                if plugin.user_config != config_before {
                    // Its settings decide what code runs, so the plugin is started again.
                    plugin.revision = self.inner.revisions.fetch_add(1, Ordering::SeqCst) + 1;
                    self.unload(&plugin.id);
                    if plugin.enabled {
                        self.refresh_status(&mut plugin).await;
                    }
                }
                state.plugins[at] = plugin;
                continue;
            }

            let mut plugin = existing.map(|at| state.plugins[at].clone()).unwrap_or_else(|| StoredPlugin {
                id: want.id.clone(),
                repo_url: repo_url.to_string(),
                enabled: true,
                ..StoredPlugin::default()
            });
            // Downloaded before the lock was taken. Fetched here only when the state changed
            // meanwhile and nothing was downloaded for it.
            let payload = match payloads.remove(&want.id) {
                Some(payload) => payload,
                None => self.fetch_payload(want).await,
            };
            match payload {
                Ok((source, typescript)) => {
                    // The new code is saved before the old file goes, so a full disk or a
                    // read-only folder never costs the version that works.
                    let old_path = self.payload_path(&plugin);
                    let new_path = self.payload_path(&StoredPlugin { typescript, ..plugin.clone() });
                    if let Err(reason) = Self::write_atomic(&new_path, source.as_bytes()) {
                        if let Some(at) = existing {
                            problems.push(format!("{} could not be updated: the plugin could not be saved: {}", want.id, reason));
                            state.plugins[at].stale = true;
                            // A pause shipped with the new version applies to the old code; a lifted one does not, as only the new code was fixed.
                            state.plugins[at].paused = paused_reason(&want.manifest).or(state.plugins[at].paused.take());
                            continue;
                        }
                        self.describe(&mut plugin, &want.manifest);
                        plugin.typescript = typescript;
                        plugin.error = Some(format!("the plugin could not be saved: {}", reason));
                    } else {
                        if existing.is_some() && old_path != new_path {
                            let _ = std::fs::remove_file(&old_path);
                        }
                        plugin.stale = false;
                        self.describe(&mut plugin, &want.manifest);
                        plugin.typescript = typescript;
                        plugin.revision = self.inner.revisions.fetch_add(1, Ordering::SeqCst) + 1;
                        self.unload(&plugin.id);
                        if plugin.enabled {
                            self.refresh_status(&mut plugin).await;
                        } else {
                            plugin.error = None;
                        }
                    }
                }
                Err(reason) if existing.is_some() => {
                    // The installed version keeps working.
                    problems.push(format!("{} could not be updated: {}", want.id, reason));
                    if let Some(at) = existing {
                        state.plugins[at].stale = true;
                        state.plugins[at].paused = paused_reason(&want.manifest).or(state.plugins[at].paused.take());
                    }
                    continue;
                }
                Err(reason) => {
                    self.describe(&mut plugin, &want.manifest);
                    plugin.error = Some(reason);
                }
            }
            match existing {
                Some(at) => state.plugins[at] = plugin,
                None => state.plugins.push(plugin),
            }
        }

        // Plugins keep the order of the index within their repository.
        let order: HashMap<&str, usize> = listed.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let repo_order: HashMap<String, usize> =
            state.repos.iter().enumerate().map(|(i, r)| (r.url.clone(), i)).collect();
        state.plugins.sort_by_key(|p| {
            (
                repo_order.get(&p.repo_url).copied().unwrap_or(usize::MAX),
                if p.repo_url == repo_url { order.get(p.id.as_str()).copied().unwrap_or(usize::MAX) } else { 0 },
            )
        });
        problems
    }

    // ------------------------------------------------------------------ changes

    /// Adds a repository by link and installs every streaming plugin its index lists.
    pub async fn add_repo(&self, link: &str) -> Result<PluginRepo, String> {
        let link = link.trim().to_string();
        if link.is_empty() {
            return Err("Enter the link of a plugin repository.".to_string());
        }
        let already = "This repository has already been added.".to_string();
        if self.state().repos.iter().any(|repo| self.same_repo(&repo.url, &link)) {
            return Err(already);
        }
        // Downloads happen before the lock is taken; see `fetch_repo`.
        let Index { url: index_url, entries, name } = self
            .fetch_index(&link)
            .await
            .map_err(|reason| format!("Could not add the repository: {}.", reason))?;
        let fetched = self.fetch_repo(&link, &index_url, entries).await;

        let _changing = self.inner.changes.lock().await;
        let mut state = self.state();
        if state.repos.iter().any(|repo| self.same_repo(&repo.url, &link)) {
            return Err(already);
        }
        state.repos.push(StoredRepo {
            url: link.clone(),
            name: self.repo_display_name(&link, name.as_deref()),
            updated_at_ms: now_ms(),
            error: None,
        });
        let problems = self.sync_repo(&mut state, &link, fetched).await;
        if !state.plugins.iter().any(|p| p.repo_url == link) && problems.is_empty() {
            return Err("Could not add the repository: it lists no streaming plugins.".to_string());
        }
        if let Some(repo) = state.repos.iter_mut().find(|repo| repo.url == link) {
            repo.error = (!problems.is_empty()).then(|| problems.join("; "));
        }
        self.store(state);
        drop(_changing);
        self.notify();
        self.list_repos()
            .into_iter()
            .find(|repo| repo.url == link)
            .ok_or_else(|| "The repository could not be saved.".to_string())
    }

    pub async fn remove_repo(&self, link: &str) -> Result<(), String> {
        let link = link.trim();
        let _changing = self.inner.changes.lock().await;
        let mut state = self.state();
        let Some(url) = state
            .repos
            .iter()
            .find(|repo| repo.url == link)
            .or_else(|| state.repos.iter().find(|repo| self.same_repo(&repo.url, link)))
            .map(|repo| repo.url.clone())
        else {
            return Ok(());
        };
        for plugin in state.plugins.iter().filter(|p| p.repo_url == url) {
            self.unload(&plugin.id);
            let _ = std::fs::remove_file(self.payload_path(plugin));
        }
        state.plugins.retain(|p| p.repo_url != url);
        state.repos.retain(|repo| repo.url != url);
        self.store(state);
        drop(_changing);
        self.notify();
        Ok(())
    }

    /// Downloads every repository's index again and installs new versions. A repository that
    /// cannot be reached keeps its plugins and gets the reason as its `error`.
    ///
    /// Everything is downloaded first, without the registry lock; the lock is taken only to
    /// apply the results to the state as it is then, so a switch flipped or a repository added
    /// or removed meanwhile is kept.
    pub async fn refresh_repos(&self) -> Vec<PluginRepo> {
        let links: Vec<String> = self.state().repos.iter().map(|repo| repo.url.clone()).collect();
        let mut outcomes = Vec::new();
        for link in links {
            let outcome = match self.fetch_index(&link).await {
                Ok(index) => Ok((self.fetch_repo(&link, &index.url, index.entries).await, index.name)),
                Err(reason) => Err(reason),
            };
            outcomes.push((link, outcome));
        }

        let _changing = self.inner.changes.lock().await;
        let mut state = self.state();
        for (link, outcome) in outcomes {
            // A repository removed meanwhile stays removed.
            if !state.repos.iter().any(|repo| repo.url == link) {
                continue;
            }
            let outcome = match outcome {
                Ok((fetched, name)) => Ok((self.sync_repo(&mut state, &link, fetched).await, name)),
                Err(reason) => Err(reason),
            };
            if let Some(repo) = state.repos.iter_mut().find(|repo| repo.url == link) {
                match outcome {
                    Ok((problems, name)) => {
                        if let Some(name) = name {
                            repo.name = name;
                        }
                        repo.updated_at_ms = now_ms();
                        repo.error = (!problems.is_empty()).then(|| problems.join("; "));
                    }
                    Err(reason) => repo.error = Some(reason),
                }
            }
        }
        self.store(state);
        drop(_changing);
        self.notify();
        self.list_repos()
    }

    /// The plugin's own settings with the values in effect; no fields for a plugin without any.
    pub fn plugin_config(&self, id: &str) -> Result<PluginConfig, String> {
        let state = self.state();
        let plugin = state
            .plugins
            .iter()
            .find(|plugin| plugin.id == id)
            .ok_or_else(|| format!("No plugin named '{}' is installed.", id))?;
        let Some(config) = &plugin.user_config else {
            return Ok(PluginConfig {
                fields: Vec::new(),
                requires_config: false,
                configured: false,
            });
        };
        // Values saved for another configuration version are not in effect.
        let saved = plugin.saved_config.as_ref().filter(|saved| saved.version == config.version);
        let values: HashMap<String, String> = config.values(saved).into_iter().collect();
        Ok(PluginConfig {
            fields: config
                .fields
                .iter()
                .map(|field| PluginConfigField {
                    name: field.name.clone(),
                    label: field.label.clone(),
                    kind: field.kind.clone(),
                    default: field.default.clone(),
                    value: values.get(&field.name).cloned().unwrap_or_default(),
                    options: (!field.options.is_empty()).then(|| field.options.clone()),
                })
                .collect(),
            requires_config: config.requires_config,
            configured: saved.is_some(),
        })
    }

    /// Saves the user's values for the plugin's settings and starts the plugin again with them.
    /// Fields left out of `values` take their defaults; values of unknown fields are ignored.
    pub async fn set_plugin_config(&self, id: &str, values: &HashMap<String, Value>) -> Result<(), String> {
        let _changing = self.inner.changes.lock().await;
        let mut state = self.state();
        let Some(at) = state.plugins.iter().position(|p| p.id == id) else {
            return Err(format!("No plugin named '{}' is installed.", id));
        };
        let mut plugin = state.plugins[at].clone();
        let Some(config) = plugin.user_config.clone() else {
            return Err("This plugin has no settings.".to_string());
        };
        plugin.saved_config = Some(config.saved_from(values));
        plugin.revision = self.inner.revisions.fetch_add(1, Ordering::SeqCst) + 1;
        self.unload(id);
        if plugin.enabled {
            self.refresh_status(&mut plugin).await;
        }
        state.plugins[at] = plugin;
        self.store(state);
        drop(_changing);
        self.notify();
        Ok(())
    }

    pub async fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        let _changing = self.inner.changes.lock().await;
        let mut state = self.state();
        let Some(at) = state.plugins.iter().position(|p| p.id == id) else {
            return Err(format!("No plugin named '{}' is installed.", id));
        };
        if state.plugins[at].enabled != enabled {
            let mut plugin = state.plugins[at].clone();
            plugin.enabled = enabled;
            if enabled {
                self.refresh_status(&mut plugin).await;
            } else {
                self.unload(id);
            }
            state.plugins[at] = plugin;
            self.store(state);
        }
        drop(_changing);
        self.notify();
        Ok(())
    }
}

/// An installed plugin whose repository now lists another version of it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PluginUpdate {
    pub id: String,
    pub installed: String,
    pub available: String,
    /// What changed in the available version: the manifest's optional `changelog`.
    pub changelog: Option<String>,
}

/// Longest release note kept from a manifest.
const MAX_CHANGELOG_CHARS: usize = 2000;

/// A manifest's `changelog`, trimmed; `None` when it has none.
pub fn changelog_of(manifest: &Value) -> Option<String> {
    let text: String = manifest.get("changelog")?.as_str()?.trim().chars().take(MAX_CHANGELOG_CHARS).collect();
    (!text.is_empty()).then_some(text)
}

impl PluginRegistry {
    /// What `refresh_repos` would move to another version, found the same way but without
    /// installing anything. Repositories that cannot be read are left out.
    pub async fn available_updates(&self) -> Vec<PluginUpdate> {
        let state = self.state();
        let mut updates = Vec::new();
        for repo in &state.repos {
            let Ok(index) = self.fetch_index(&repo.url).await else {
                continue;
            };
            let (wanted, _, _) = self.wanted_from(&index.url, index.entries).await;
            for want in wanted {
                let Some(plugin) = state.plugins.iter().find(|p| p.id == want.id && p.repo_url == repo.url) else {
                    continue;
                };
                let available = text_field(&want.manifest, "version");
                if plugin.version != available {
                    updates.push(PluginUpdate {
                        id: plugin.id.clone(),
                        installed: plugin.version.clone(),
                        available,
                        changelog: changelog_of(&want.manifest),
                    });
                }
            }
        }
        updates
    }
}
