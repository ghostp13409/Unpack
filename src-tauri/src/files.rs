//! Files for the side panel: what a path is, what the screen gets for it, and the `unpackfile` protocol
//! that serves the bytes of an image, video, audio file or PDF the owner opened.
//!
//! The window never names a path to the protocol. `read_file` stores the path under a random token and gives the
//! window a link with only the token in it; a token nobody was given is a 404.

use crate::record::paths::join_clean;
use crate::record_view::is_network_path;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use tauri::http::{header, Response, StatusCode};

#[derive(Debug, Clone, Serialize)]
pub struct FolderEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileView {
    pub path: String,
    pub name: String,
    pub kind: String,
    /// A link the window can load (video, audio, pdf, a large image); never contains a path.
    pub url: Option<String>,
    /// Folders: what is inside, folders first. Empty otherwise.
    pub entries: Vec<FolderEntry>,
    /// The folder above, `None` at the top.
    pub parent: Option<String>,
    pub language: Option<String>,
    pub text: Option<String>,
    pub data_url: Option<String>,
    pub size: u64,
    pub truncated: bool,
}

const TEXT_MAX: u64 = 1024 * 1024;
const IMAGE_MAX: u64 = 5 * 1024 * 1024;
/// A folder shows at most this many entries.
pub const FOLDER_MAX: usize = 500;

const CODE: [(&str, &str); 24] = [
    ("rs", "rust"),
    ("py", "python"),
    ("js", "javascript"),
    ("mjs", "javascript"),
    ("jsx", "javascript"),
    ("ts", "typescript"),
    ("tsx", "typescript"),
    ("json", "json"),
    ("toml", "toml"),
    ("yaml", "yaml"),
    ("yml", "yaml"),
    ("ps1", "powershell"),
    ("sh", "bash"),
    ("bash", "bash"),
    ("sql", "sql"),
    ("css", "css"),
    ("c", "c"),
    ("h", "cpp"),
    ("cpp", "cpp"),
    ("cs", "csharp"),
    ("java", "java"),
    ("go", "go"),
    ("xml", "xml"),
    ("tf", "hcl"),
];

const IMAGES: [(&str, &str); 8] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
];

const VIDEOS: [(&str, &str); 6] = [
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("webm", "video/webm"),
    ("ogv", "video/ogg"),
    ("mov", "video/quicktime"),
    ("mkv", "video/x-matroska"),
];

const AUDIO: [(&str, &str); 8] = [
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("flac", "audio/flac"),
];

const PLAIN_TEXT: [&str; 3] = ["txt", "log", "ini"];

/// What a file is for the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    Markdown,
    Html,
    Code(&'static str),
    Text,
    Table,
    Image,
    Video,
    Audio,
    Pdf,
    Docx,
    Other,
}

/// The kind of a file from its name; the ending is compared in lower case.
pub fn classify(name: &str) -> Class {
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ext = ext.as_str();
    if matches!(ext, "md" | "markdown") {
        Class::Markdown
    } else if matches!(ext, "html" | "htm") {
        Class::Html
    } else if let Some((_, lang)) = CODE.iter().find(|(e, _)| *e == ext) {
        Class::Code(lang)
    } else if name.eq_ignore_ascii_case("dockerfile") {
        Class::Code("dockerfile")
    } else if matches!(ext, "csv" | "tsv") {
        Class::Table
    } else if PLAIN_TEXT.contains(&ext) {
        Class::Text
    } else if IMAGES.iter().any(|(e, _)| *e == ext) {
        Class::Image
    } else if VIDEOS.iter().any(|(e, _)| *e == ext) {
        Class::Video
    } else if AUDIO.iter().any(|(e, _)| *e == ext) {
        Class::Audio
    } else if ext == "pdf" {
        Class::Pdf
    } else if ext == "docx" {
        Class::Docx
    } else {
        Class::Other
    }
}

/// The type the protocol answers with, from a fixed list by file ending. Never a page or script type.
pub fn content_type(name: &str) -> &'static str {
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    IMAGES
        .iter()
        .chain(VIDEOS.iter())
        .chain(AUDIO.iter())
        .find(|(e, _)| *e == ext)
        .map(|(_, mime)| *mime)
        .unwrap_or(if ext == "pdf" { "application/pdf" } else { "application/octet-stream" })
}

// ---- tokens ----

/// Most paths remembered at once; the oldest is forgotten first.
const TOKENS_KEPT: usize = 300;

/// Random token to path. A path asked for again keeps its token.
pub struct TokenMap {
    cap: usize,
    order: VecDeque<String>,
    paths: HashMap<String, PathBuf>,
}

impl TokenMap {
    pub fn new(cap: usize) -> TokenMap {
        TokenMap { cap, order: VecDeque::new(), paths: HashMap::new() }
    }

    pub fn mint(&mut self, path: &Path) -> String {
        if let Some((token, _)) = self.paths.iter().find(|(_, p)| p.as_path() == path) {
            return token.clone();
        }
        // Two random UUIDs: 64 hex characters, from the system's random source.
        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        self.paths.insert(token.clone(), path.to_path_buf());
        self.order.push_back(token.clone());
        while self.order.len() > self.cap {
            if let Some(old) = self.order.pop_front() {
                self.paths.remove(&old);
            }
        }
        token
    }

    pub fn get(&self, token: &str) -> Option<PathBuf> {
        self.paths.get(token).cloned()
    }

    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

static TOKENS: LazyLock<Mutex<TokenMap>> = LazyLock::new(|| Mutex::new(TokenMap::new(TOKENS_KEPT)));

fn tokens() -> std::sync::MutexGuard<'static, TokenMap> {
    TOKENS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the window loads a token from: `http://unpackfile.localhost/<token>` on Windows, `unpackfile://localhost/<token>` elsewhere.
pub fn url_for(token: &str) -> String {
    if cfg!(any(windows, target_os = "android")) { format!("http://unpackfile.localhost/{token}") } else { format!("unpackfile://localhost/{token}") }
}

fn make_url(path: &Path) -> String {
    url_for(&tokens().mint(path))
}

// ---- reading a path ----

fn stamp(t: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `dir` and `name` joined with the separator `dir` already uses.
fn join_like(dir: &str, name: &str) -> String {
    let sep = if dir.contains('\\') { '\\' } else { '/' };
    if dir.ends_with(['/', '\\']) { format!("{dir}{name}") } else { format!("{dir}{sep}{name}") }
}

/// Folders first, then by name with capitals ignored.
pub fn sort_names(items: &mut [(String, bool)]) {
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())).then_with(|| a.0.cmp(&b.0)));
}

/// What is in a folder: folders first, then files, at most `FOLDER_MAX`; `true` when there were more.
pub fn list_folder(dir: &str) -> Result<(Vec<FolderEntry>, bool), String> {
    let read = std::fs::read_dir(dir).map_err(|e| format!("Could not open that folder: {e}"))?;
    let mut items: Vec<(String, bool)> = read
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let is_dir = e.file_type().map(|t| t.is_dir() || (t.is_symlink() && e.path().is_dir())).unwrap_or(false);
            (name, is_dir)
        })
        .collect();
    sort_names(&mut items);
    let truncated = items.len() > FOLDER_MAX;
    items.truncate(FOLDER_MAX);
    // Details only for the entries shown: a folder with a hundred thousand files must stay quick.
    let entries = items
        .into_iter()
        .map(|(name, is_dir)| {
            let path = join_like(dir, &name);
            let meta = std::fs::metadata(&path).ok();
            FolderEntry {
                size: if is_dir { 0 } else { meta.as_ref().map(|m| m.len()).unwrap_or(0) },
                modified: meta.and_then(|m| m.modified().ok()).map(stamp),
                name,
                path,
                is_dir,
            }
        })
        .collect();
    Ok((entries, truncated))
}

/// The first folder in `search` that holds `given`.
pub fn resolve_relative(given: &str, search: &[PathBuf]) -> Option<PathBuf> {
    search.iter().map(|folder| join_clean(folder, given)).find(|p| p.exists())
}

fn parent_of(path: &Path) -> Option<String> {
    path.parent().map(|p| p.to_string_lossy().to_string()).filter(|p| !p.is_empty())
}

/// The folders a task's relative paths are looked for in, best first: the folders of the files registered for it,
/// the folder its latest conversation ran in, its space's folder, then the default folder.
pub fn task_folders(conn: &rusqlite::Connection, task_id: &str) -> Vec<PathBuf> {
    use crate::record::store;
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !out.contains(&p) {
            out.push(p);
        }
    };
    if let Ok(files) = store::list_files(conn, task_id) {
        for f in files.iter().rev() {
            if let Some(dir) = Path::new(&f.path).parent() {
                add(dir.to_path_buf());
            }
        }
    }
    let rec = store::resolve_task(conn, task_id).ok();
    if let Ok(sessions) = store::sessions_for_task(conn, task_id) {
        let ran_in = sessions
            .iter()
            .filter_map(|s| s.claude_session_id.as_deref())
            .filter(|c| !c.is_empty())
            .find_map(|c| crate::record::hooks::conversation_file(c).and_then(|f| crate::record::hooks::conversation_cwd(&f)));
        if let Some(dir) = ran_in {
            add(PathBuf::from(dir));
        }
    }
    if let Some(folder) = rec.and_then(|r| r.space).and_then(|s| s.folder) {
        add(PathBuf::from(folder));
    }
    if let Some(folder) = crate::record::cfg_get(conn, "record.default_folder") {
        add(PathBuf::from(folder));
    }
    out
}

fn not_found(given: &str, relative: bool) -> String {
    if relative { format!("Could not find \"{given}\". Sessions should write full paths.") } else { format!("Could not find \"{given}\".") }
}

fn cut_text(mut text: String) -> (String, bool) {
    if text.len() as u64 <= TEXT_MAX {
        return (text, false);
    }
    let mut end = TEXT_MAX as usize;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, true)
}

/// Reads a path for the side panel. A path that is not full is looked for in each folder of `search`, in order.
pub fn read_file(path: &str, search: &[PathBuf]) -> Result<FileView, String> {
    use base64::Engine;
    let given = path.trim();
    if is_network_path(given) {
        return Err("Files on a network share are not opened here.".to_string());
    }
    if given.is_empty() {
        return Err("Give the full path of the file.".to_string());
    }
    let (full, shown): (PathBuf, String) = if Path::new(given).is_absolute() {
        (PathBuf::from(given), given.to_string())
    } else {
        let found = resolve_relative(given, search).ok_or_else(|| not_found(given, true))?;
        let shown = found.to_string_lossy().to_string();
        (found, shown)
    };
    let meta = std::fs::metadata(&full).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { not_found(given, false) } else { format!("Could not open that file: {e}") })?;
    let name = full.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| shown.clone());
    let mut view = FileView { path: shown.clone(), name: name.clone(), kind: "other".to_string(), url: None, entries: Vec::new(), parent: parent_of(&full), language: None, text: None, data_url: None, size: meta.len(), truncated: false };
    if meta.is_dir() {
        let (entries, truncated) = list_folder(&shown)?;
        view.kind = "folder".to_string();
        view.entries = entries;
        view.truncated = truncated;
        view.size = 0;
        return Ok(view);
    }
    let size = meta.len();
    let load_text = |view: &mut FileView, kind: &str, language: Option<&str>| -> Result<(), String> {
        let mut bytes = Vec::new();
        std::fs::File::open(&full).and_then(|f| f.take(TEXT_MAX).read_to_end(&mut bytes)).map_err(|e| format!("Could not read that file: {e}"))?;
        view.kind = kind.to_string();
        view.language = language.map(String::from);
        view.text = Some(String::from_utf8_lossy(&bytes).to_string());
        view.truncated = size > TEXT_MAX;
        Ok(())
    };
    match classify(&name) {
        Class::Markdown => load_text(&mut view, "markdown", None)?,
        Class::Html => load_text(&mut view, "html", None)?,
        Class::Code(lang) => load_text(&mut view, "code", Some(lang))?,
        Class::Text => load_text(&mut view, "text", None)?,
        Class::Table => load_text(&mut view, "table", None)?,
        Class::Image => {
            view.kind = "image".to_string();
            if size <= IMAGE_MAX {
                let bytes = std::fs::read(&full).map_err(|e| format!("Could not read that file: {e}"))?;
                view.data_url = Some(format!("data:{};base64,{}", content_type(&name), base64::engine::general_purpose::STANDARD.encode(bytes)));
            } else {
                view.url = Some(make_url(&full));
            }
        }
        Class::Video => {
            view.kind = "video".to_string();
            view.url = Some(make_url(&full));
        }
        Class::Audio => {
            view.kind = "audio".to_string();
            view.url = Some(make_url(&full));
        }
        Class::Pdf => {
            view.kind = "pdf".to_string();
            view.url = Some(make_url(&full));
        }
        Class::Docx => {
            // A Word file that cannot be read stays "other"; the owner can still open it with its own program.
            if let Ok(crate::ingest::Extracted::Text { text, .. }) = crate::ingest::extract_file(&full) {
                let (text, truncated) = cut_text(text);
                view.kind = "text".to_string();
                view.text = Some(text);
                view.truncated = truncated;
            }
        }
        Class::Other => {}
    }
    Ok(view)
}

// ---- the unpackfile protocol ----

/// One answer is never longer than this, so a big video is never read whole into memory.
const CHUNK_MAX: u64 = 16 * 1024 * 1024;

/// What a `Range` header asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// No usable range: the start of the file.
    Whole,
    /// From the first to the last byte, both included.
    Part(u64, u64),
    /// Starts past the end.
    Beyond,
}

/// Reads `Range: bytes=a-b`, `bytes=a-` or `bytes=-n` for a file of `len` bytes. Anything else asks for the whole file.
pub fn parse_range(header: Option<&str>, len: u64) -> Ask {
    let Some(spec) = header.map(str::trim).and_then(|h| h.strip_prefix("bytes=")) else { return Ask::Whole };
    if spec.contains(',') {
        return Ask::Whole;
    }
    let Some((from, to)) = spec.split_once('-') else { return Ask::Whole };
    let (from, to) = (from.trim(), to.trim());
    let last = len.saturating_sub(1);
    if from.is_empty() {
        let Ok(n) = to.parse::<u64>() else { return Ask::Whole };
        return if n == 0 || len == 0 { Ask::Beyond } else { Ask::Part(len.saturating_sub(n), last) };
    }
    let Ok(start) = from.parse::<u64>() else { return Ask::Whole };
    let end = if to.is_empty() { Some(last) } else { to.parse::<u64>().ok().map(|e| e.min(last)) };
    match end {
        _ if start >= len => Ask::Beyond,
        Some(end) if end >= start => Ask::Part(start, end),
        _ => Ask::Whole,
    }
}

/// The token in a request path (`/<64 hex characters>`), nothing else.
fn token_of(uri_path: &str) -> Option<&str> {
    let t = uri_path.strip_prefix('/').unwrap_or(uri_path);
    (t.len() == 64 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(t)
}

fn plain(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(status).header("X-Content-Type-Options", "nosniff").body(Vec::new()).unwrap_or_default()
}

/// Answers one request of the `unpackfile` protocol. `head` leaves the body out.
pub fn serve(uri_path: &str, range: Option<&str>, head: bool) -> Response<Vec<u8>> {
    let path = token_of(uri_path).and_then(|t| tokens().get(t));
    serve_path(path.as_deref(), range, head)
}

fn serve_path(path: Option<&Path>, range: Option<&str>, head: bool) -> Response<Vec<u8>> {
    let Some(path) = path else { return plain(StatusCode::NOT_FOUND) };
    if is_network_path(&path.to_string_lossy()) {
        return plain(StatusCode::NOT_FOUND);
    }
    let Ok(meta) = std::fs::metadata(path) else { return plain(StatusCode::NOT_FOUND) };
    if !meta.is_file() {
        return plain(StatusCode::NOT_FOUND);
    }
    let len = meta.len();
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mime = content_type(&name);
    let (status, start, end) = match parse_range(range, len) {
        Ask::Beyond => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header("X-Content-Type-Options", "nosniff")
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Vec::new())
                .unwrap_or_default();
        }
        Ask::Part(start, end) => (StatusCode::PARTIAL_CONTENT, start, end.min(start + CHUNK_MAX - 1)),
        Ask::Whole if len == 0 => (StatusCode::OK, 0, 0),
        Ask::Whole => {
            let end = (len - 1).min(CHUNK_MAX - 1);
            (if end + 1 == len { StatusCode::OK } else { StatusCode::PARTIAL_CONTENT }, 0, end)
        }
    };
    let count = if len == 0 { 0 } else { end - start + 1 };
    let mut body = Vec::new();
    if !head && count > 0 {
        let read = std::fs::File::open(path).and_then(|mut f| {
            f.seek(SeekFrom::Start(start))?;
            f.take(count).read_to_end(&mut body)
        });
        if read.is_err() {
            return plain(StatusCode::NOT_FOUND);
        }
    }
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, count)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff");
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    // Nothing but a PDF is shown as a page of its own, and nothing that is served may run a script.
    if mime != "application/pdf" {
        builder = builder.header("Content-Security-Policy", "sandbox; script-src 'none'");
    }
    builder.body(body).unwrap_or_default()
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
