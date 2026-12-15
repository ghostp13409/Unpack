use super::*;
use crate::db::open_memory;
use crate::record::cfg_set;
use crate::record::store::{add_file, create_task, ensure_space, set_space};

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unpack-files-{}", crate::models::new_id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(dir: &Path, name: &str, bytes: &[u8]) -> String {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p.to_string_lossy().to_string()
}

fn read(path: &str) -> Result<FileView, String> {
    read_file(path, &[])
}

// ---- kinds ----

#[test]
fn the_kind_comes_from_the_ending() {
    assert_eq!(classify("notes.MD"), Class::Markdown);
    assert_eq!(classify("page.htm"), Class::Html);
    assert_eq!(classify("main.rs"), Class::Code("rust"));
    assert_eq!(classify("Dockerfile"), Class::Code("dockerfile"));
    assert_eq!(classify("rows.csv"), Class::Table);
    assert_eq!(classify("rows.TSV"), Class::Table);
    assert_eq!(classify("run.log"), Class::Text);
    assert_eq!(classify("chart.PNG"), Class::Image);
    assert_eq!(classify("demo.mp4"), Class::Video);
    assert_eq!(classify("demo.webm"), Class::Video);
    assert_eq!(classify("call.mp3"), Class::Audio);
    assert_eq!(classify("guide.pdf"), Class::Pdf);
    assert_eq!(classify("minutes.docx"), Class::Docx);
    assert_eq!(classify("archive.zip"), Class::Other);
    assert_eq!(classify("noending"), Class::Other);
}

#[test]
fn the_served_type_is_from_a_fixed_list_and_never_a_page_or_a_script() {
    assert_eq!(content_type("a.png"), "image/png");
    assert_eq!(content_type("a.JPG"), "image/jpeg");
    assert_eq!(content_type("a.mp4"), "video/mp4");
    assert_eq!(content_type("a.webm"), "video/webm");
    assert_eq!(content_type("a.mp3"), "audio/mpeg");
    assert_eq!(content_type("a.pdf"), "application/pdf");
    for risky in ["a.html", "a.htm", "a.js", "a.mjs", "a.xhtml", "a.xml", "a.json", "a.ps1", "a.hta", "noending", "a.exe", ""] {
        assert_eq!(content_type(risky), "application/octet-stream", "{risky}");
    }
}

#[test]
fn files_are_classified_by_their_ending() {
    let dir = temp_dir();
    let md = read(&put(&dir, "notes.md", b"# Title\n\ntext")).unwrap();
    assert_eq!((md.kind.as_str(), md.name.as_str(), md.text.as_deref(), md.language, md.size, md.truncated), ("markdown", "notes.md", Some("# Title\n\ntext"), None, 13, false));
    assert_eq!((md.url, md.entries.len(), md.parent), (None, 0, Some(dir.to_string_lossy().to_string())));
    let code = read(&put(&dir, "main.rs", b"fn main() {}")).unwrap();
    assert_eq!((code.kind.as_str(), code.language.as_deref()), ("code", Some("rust")));
    let json = read(&put(&dir, "data.json", b"{}")).unwrap();
    assert_eq!((json.kind.as_str(), json.language.as_deref()), ("code", Some("json")));
    let html = read(&put(&dir, "page.HTML", b"<p>hi</p>")).unwrap();
    assert_eq!((html.kind.as_str(), html.text.as_deref()), ("html", Some("<p>hi</p>")));
    let text = read(&put(&dir, "run.log", b"line one")).unwrap();
    assert_eq!((text.kind.as_str(), text.language, text.text.as_deref()), ("text", None, Some("line one")));
    let table = read(&put(&dir, "rows.csv", b"id,date\n1,2026-01-01\n")).unwrap();
    assert_eq!((table.kind.as_str(), table.text.as_deref(), table.url), ("table", Some("id,date\n1,2026-01-01\n"), None));
    assert_eq!(read(&put(&dir, "rows.tsv", b"a\tb\n")).unwrap().kind, "table");
    let other = read(&put(&dir, "archive.zip", b"PK\x03\x04")).unwrap();
    assert_eq!((other.kind.as_str(), other.text, other.data_url, other.url, other.size), ("other", None, None, None, 4));
    let docker = read(&put(&dir, "Dockerfile", b"FROM scratch")).unwrap();
    assert_eq!((docker.kind.as_str(), docker.language.as_deref()), ("code", Some("dockerfile")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn small_images_come_as_data_urls_and_big_ones_as_links() {
    let dir = temp_dir();
    let png = read(&put(&dir, "chart.png", &[0x89, b'P', b'N', b'G'])).unwrap();
    assert_eq!(png.kind, "image");
    assert_eq!(png.data_url.as_deref(), Some("data:image/png;base64,iVBORw=="));
    assert!(png.text.is_none() && png.url.is_none());
    let svg = read(&put(&dir, "logo.svg", b"<svg/>")).unwrap();
    assert_eq!((svg.kind.as_str(), svg.data_url.as_deref().map(|d| d.starts_with("data:image/svg+xml;base64,"))), ("image", Some(true)));
    let big = read(&put(&dir, "huge.jpg", &vec![0u8; 5 * 1024 * 1024 + 1])).unwrap();
    assert_eq!((big.kind.as_str(), big.data_url), ("image", None));
    assert!(big.url.unwrap().ends_with(&big_token(&dir, "huge.jpg")));
    let _ = std::fs::remove_dir_all(dir);
}

/// The token the file was given (found through the shared map, as the protocol does).
fn big_token(dir: &Path, name: &str) -> String {
    tokens().mint(&dir.join(name))
}

#[test]
fn video_audio_and_pdf_come_as_links_without_content() {
    let dir = temp_dir();
    for (name, kind) in [("demo.mp4", "video"), ("call.mp3", "audio"), ("guide.pdf", "pdf")] {
        let v = read(&put(&dir, name, b"bytes")).unwrap();
        assert_eq!((v.kind.as_str(), v.text, v.data_url, v.size), (kind, None, None, 5), "{name}");
        let url = v.url.unwrap();
        let token = url.rsplit('/').next().unwrap();
        assert_eq!(token.len(), 64, "{url}");
        assert!(!url.contains(name) && !url.contains("unpack-files"), "the link must not carry the path: {url}");
        assert_eq!(tokens().get(token), Some(dir.join(name)));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_link_form_for_the_window() {
    let url = url_for("abc");
    if cfg!(windows) {
        assert_eq!(url, "http://unpackfile.localhost/abc");
    } else {
        assert_eq!(url, "unpackfile://localhost/abc");
    }
}

#[test]
fn a_word_file_gives_its_text() {
    use std::io::Write;
    let dir = temp_dir();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    w.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    w.write_all(b"<w:document><w:body><w:p><w:r><w:t>Plan for Atlas</w:t></w:r></w:p></w:body></w:document>").unwrap();
    let bytes = w.finish().unwrap().into_inner();
    let v = read(&put(&dir, "minutes.docx", &bytes)).unwrap();
    assert_eq!((v.kind.as_str(), v.text.as_deref()), ("text", Some("Plan for Atlas")));
    let broken = read(&put(&dir, "broken.docx", b"not a zip")).unwrap();
    assert_eq!((broken.kind.as_str(), broken.text), ("other", None));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn text_is_cut_at_1_mb() {
    let dir = temp_dir();
    let big = read(&put(&dir, "big.txt", &vec![b'a'; 1024 * 1024 + 10])).unwrap();
    assert!(big.truncated);
    assert_eq!(big.text.as_deref().map(str::len), Some(1024 * 1024));
    assert_eq!(big.size, 1024 * 1024 + 10);
    let exact = read(&put(&dir, "exact.txt", &vec![b'a'; 1024 * 1024])).unwrap();
    assert!(!exact.truncated);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unreadable_paths_are_plain_errors() {
    let dir = temp_dir();
    let missing = dir.join("missing.md").to_string_lossy().to_string();
    assert_eq!(read(&missing).unwrap_err(), format!("Could not find \"{missing}\"."));
    assert_eq!(read("notes.md").unwrap_err(), "Could not find \"notes.md\". Sessions should write full paths.");
    assert!(read("  ").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn network_paths_are_never_touched() {
    for p in ["\\\\host\\share\\a.md", "//host/share/a.md"] {
        assert_eq!(read(p).unwrap_err(), "Files on a network share are not opened here.");
        assert_eq!(read_file(p, &[PathBuf::from("C:/projects")]).unwrap_err(), "Files on a network share are not opened here.");
        assert!(serve_path(Some(Path::new(p)), None, false).status() == StatusCode::NOT_FOUND);
    }
}

// ---- relative paths ----

#[test]
fn a_relative_path_is_looked_for_in_each_folder_in_order() {
    let (first, second) = (temp_dir(), temp_dir());
    std::fs::create_dir_all(second.join("docs")).unwrap();
    put(&second, "docs/plan.md", b"# Plan");
    put(&first, "plan.md", b"# Other");
    let search = [first.clone(), second.clone()];
    assert_eq!(resolve_relative("docs/plan.md", &search), Some(second.join("docs").join("plan.md")));
    assert_eq!(resolve_relative("docs\\plan.md", &search), Some(second.join("docs").join("plan.md")));
    assert_eq!(resolve_relative("plan.md", &search), Some(first.join("plan.md")), "the first folder wins");
    assert_eq!(resolve_relative("nope.md", &search), None);
    assert_eq!(resolve_relative("../x.md", &[]), None);
    let v = read_file("docs/plan.md", &search).unwrap();
    assert_eq!((v.kind.as_str(), v.text.as_deref()), ("markdown", Some("# Plan")));
    assert_eq!(PathBuf::from(&v.path), second.join("docs").join("plan.md"), "the view names the full path");
    let _ = std::fs::remove_dir_all(first);
    let _ = std::fs::remove_dir_all(second);
}

#[test]
fn a_task_looks_in_its_files_then_its_space_then_the_default_folder() {
    let conn = open_memory().unwrap();
    let (reg, space_dir, default_dir) = (temp_dir(), temp_dir(), temp_dir());
    let rec = create_task(&conn, "Platform", "Fix the importer").unwrap();
    let registered = put(&reg, "report.md", b"# Report");
    add_file(&conn, &rec.task.id, &registered, "Report", "").unwrap();
    let space = ensure_space(&conn, "Platform").unwrap();
    set_space(&conn, &space.id, Some(&space_dir.to_string_lossy()), None, None).unwrap();
    cfg_set(&conn, "record.default_folder", &default_dir.to_string_lossy()).unwrap();
    let folders = task_folders(&conn, &rec.task.id);
    assert_eq!(folders, vec![reg.clone(), space_dir.clone(), default_dir.clone()]);
    put(&default_dir, "notes.md", b"# Notes");
    assert_eq!(read_file("notes.md", &folders).unwrap().text.as_deref(), Some("# Notes"));
    assert_eq!(read_file("report.md", &folders).unwrap().text.as_deref(), Some("# Report"));
    assert!(task_folders(&conn, "no-such-task").len() <= 1, "an unknown task still gets the default folder only");
    for d in [reg, space_dir, default_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

// ---- folders ----

#[test]
fn a_folder_lists_folders_first_then_files_by_name() {
    let dir = temp_dir();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("Docs")).unwrap();
    put(&dir, "zeta.txt", b"z");
    put(&dir, "Alpha.md", b"abc");
    put(&dir, "beta.md", b"b");
    let v = read(&dir.to_string_lossy()).unwrap();
    assert_eq!((v.kind.as_str(), v.truncated, v.size, v.text, v.url), ("folder", false, 0, None, None));
    let names: Vec<&str> = v.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Docs", "src", "Alpha.md", "beta.md", "zeta.txt"], "folders first; names with capitals ignored");
    let alpha = &v.entries[2];
    assert_eq!((alpha.is_dir, alpha.size), (false, 3));
    assert!(alpha.modified.as_deref().is_some_and(|m| m.ends_with('Z')));
    assert!(Path::new(&alpha.path).is_file(), "an entry's path opens the entry");
    assert!(v.entries[0].is_dir && v.entries[0].size == 0);
    assert_eq!(v.parent, dir.parent().map(|p| p.to_string_lossy().to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_big_folder_is_cut_at_500_entries() {
    let dir = temp_dir();
    for i in 0..(FOLDER_MAX + 20) {
        std::fs::write(dir.join(format!("file-{i:04}.txt")), b"x").unwrap();
    }
    std::fs::create_dir_all(dir.join("zz-last-folder")).unwrap();
    let v = read(&dir.to_string_lossy()).unwrap();
    assert_eq!((v.entries.len(), v.truncated), (FOLDER_MAX, true));
    assert_eq!(v.entries[0].name, "zz-last-folder", "the cut comes after the order");
    assert_eq!(v.entries[1].name, "file-0000.txt");
    let exact = temp_dir();
    for i in 0..FOLDER_MAX {
        std::fs::write(exact.join(format!("f{i}.txt")), b"x").unwrap();
    }
    let v = read(&exact.to_string_lossy()).unwrap();
    assert_eq!((v.entries.len(), v.truncated), (FOLDER_MAX, false));
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(exact);
}

#[test]
fn names_sort_folders_first_and_ignore_capitals() {
    let mut items = vec![("b.txt".to_string(), false), ("A.txt".to_string(), false), ("src".to_string(), true), ("Docs".to_string(), true), ("a.txt".to_string(), false)];
    sort_names(&mut items);
    let names: Vec<&str> = items.iter().map(|i| i.0.as_str()).collect();
    assert_eq!(names, ["Docs", "src", "A.txt", "a.txt", "b.txt"]);
}

#[test]
fn entry_paths_keep_the_separator_of_the_folder() {
    assert_eq!(join_like("C:/projects/atlas", "a.md"), "C:/projects/atlas/a.md");
    assert_eq!(join_like("C:\\projects\\atlas", "a.md"), "C:\\projects\\atlas\\a.md");
    assert_eq!(join_like("C:\\", "a.md"), "C:\\a.md");
}

// ---- tokens ----

#[test]
fn tokens_are_random_reused_per_path_and_capped() {
    let mut map = TokenMap::new(3);
    let a = map.mint(Path::new("C:/projects/a.mp4"));
    assert_eq!(a.len(), 64);
    assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(map.mint(Path::new("C:/projects/a.mp4")), a, "the same file keeps its token");
    let b = map.mint(Path::new("C:/projects/b.mp4"));
    assert_ne!(a, b);
    map.mint(Path::new("C:/projects/c.mp4"));
    assert_eq!(map.len(), 3);
    map.mint(Path::new("C:/projects/d.mp4"));
    assert_eq!(map.len(), 3);
    assert_eq!(map.get(&a), None, "the oldest is dropped");
    assert_eq!(map.get(&b), Some(PathBuf::from("C:/projects/b.mp4")));
    assert_eq!(map.get("not-a-token"), None);
    assert!(!map.is_empty());
}

// ---- ranges ----

#[test]
fn range_headers_are_read_for_a_file_of_100_bytes() {
    let ask = |h: &str| parse_range(Some(h), 100);
    assert_eq!(parse_range(None, 100), Ask::Whole);
    assert_eq!(ask("bytes=0-9"), Ask::Part(0, 9));
    assert_eq!(ask("bytes=10-"), Ask::Part(10, 99));
    assert_eq!(ask("bytes=90-500"), Ask::Part(90, 99), "the end is held to the file");
    assert_eq!(ask("bytes=-10"), Ask::Part(90, 99));
    assert_eq!(ask("bytes=-500"), Ask::Part(0, 99));
    assert_eq!(ask("bytes=100-"), Ask::Beyond);
    assert_eq!(ask("bytes=-0"), Ask::Beyond);
    assert_eq!(ask("bytes=0-4, 10-14"), Ask::Whole, "several ranges: the plain answer");
    assert_eq!(ask("bytes=9-2"), Ask::Whole);
    assert_eq!(ask("items=0-9"), Ask::Whole);
    assert_eq!(ask("bytes=a-b"), Ask::Whole);
    assert_eq!(ask("bytes=5"), Ask::Whole);
    assert_eq!(parse_range(Some("bytes=0-"), 0), Ask::Beyond);
}

// ---- serving ----

fn header<'a>(r: &'a Response<Vec<u8>>, name: &str) -> Option<&'a str> {
    r.headers().get(name).and_then(|v| v.to_str().ok())
}

#[test]
fn a_token_serves_its_file_whole_or_in_parts() {
    let dir = temp_dir();
    let path = put(&dir, "demo.mp4", b"0123456789");
    let token = read(&path).unwrap().url.unwrap().rsplit('/').next().unwrap().to_string();
    let uri = format!("/{token}");

    let whole = serve(&uri, None, false);
    assert_eq!((whole.status(), whole.body().as_slice()), (StatusCode::OK, b"0123456789".as_slice()));
    assert_eq!((header(&whole, "content-type"), header(&whole, "content-length"), header(&whole, "accept-ranges")), (Some("video/mp4"), Some("10"), Some("bytes")));
    assert_eq!(header(&whole, "x-content-type-options"), Some("nosniff"));

    let part = serve(&uri, Some("bytes=2-5"), false);
    assert_eq!((part.status(), part.body().as_slice()), (StatusCode::PARTIAL_CONTENT, b"2345".as_slice()));
    assert_eq!((header(&part, "content-range"), header(&part, "content-length")), (Some("bytes 2-5/10"), Some("4")));
    let tail = serve(&uri, Some("bytes=-3"), false);
    assert_eq!((tail.body().as_slice(), header(&tail, "content-range")), (b"789".as_slice(), Some("bytes 7-9/10")));
    let open = serve(&uri, Some("bytes=8-"), false);
    assert_eq!(open.body().as_slice(), b"89");

    let beyond = serve(&uri, Some("bytes=50-"), false);
    assert_eq!((beyond.status(), header(&beyond, "content-range")), (StatusCode::RANGE_NOT_SATISFIABLE, Some("bytes */10")));
    let head = serve(&uri, Some("bytes=0-3"), true);
    assert_eq!((head.status(), head.body().len(), header(&head, "content-length")), (StatusCode::PARTIAL_CONTENT, 0, Some("4")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_unknown_token_or_a_path_is_a_404() {
    let dir = temp_dir();
    let path = put(&dir, "demo.mp4", b"abc");
    let wrong = "0".repeat(64);
    for uri in [format!("/{wrong}"), "/".to_string(), "/short".to_string(), path.clone(), format!("/{path}"), format!("/..%2F{wrong}"), format!("/{}", "A".repeat(64))] {
        let r = serve(&uri, None, false);
        assert_eq!(r.status(), StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(header(&r, "x-content-type-options"), Some("nosniff"));
        assert!(r.body().is_empty());
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_went_away_or_became_a_folder_is_a_404() {
    let dir = temp_dir();
    let path = put(&dir, "demo.mp4", b"abc");
    let token = read(&path).unwrap().url.unwrap().rsplit('/').next().unwrap().to_string();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(serve(&format!("/{token}"), None, false).status(), StatusCode::NOT_FOUND);
    assert_eq!(serve_path(Some(&dir), None, false).status(), StatusCode::NOT_FOUND, "a folder is never served");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_served_runs_as_a_page_and_big_files_are_given_in_chunks() {
    let dir = temp_dir();
    let svg = put(&dir, "logo.svg", b"<svg onload=alert(1)/>");
    let r = serve_path(Some(Path::new(&svg)), None, false);
    assert_eq!(header(&r, "content-type"), Some("image/svg+xml"));
    assert_eq!(header(&r, "content-security-policy"), Some("sandbox; script-src 'none'"));
    let pdf = put(&dir, "guide.pdf", b"%PDF-1.7");
    let r = serve_path(Some(Path::new(&pdf)), None, false);
    assert_eq!((header(&r, "content-type"), header(&r, "content-security-policy")), (Some("application/pdf"), None), "the PDF viewer cannot run in a sandbox");
    let html = put(&dir, "page.html", b"<script>alert(1)</script>");
    let r = serve_path(Some(Path::new(&html)), None, false);
    assert_eq!(header(&r, "content-type"), Some("application/octet-stream"));
    let empty = put(&dir, "empty.mp3", b"");
    let r = serve_path(Some(Path::new(&empty)), None, false);
    assert_eq!((r.status(), r.body().len()), (StatusCode::OK, 0));
    assert_eq!(serve_path(Some(Path::new(&empty)), Some("bytes=0-"), false).status(), StatusCode::RANGE_NOT_SATISFIABLE);
    let big = dir.join("big.mp4");
    let f = std::fs::File::create(&big).unwrap();
    f.set_len(CHUNK_MAX + 5).unwrap();
    let r = serve_path(Some(&big), None, true);
    assert_eq!((r.status(), header(&r, "content-range").map(String::from)), (StatusCode::PARTIAL_CONTENT, Some(format!("bytes 0-{}/{}", CHUNK_MAX - 1, CHUNK_MAX + 5))));
    let r = serve_path(Some(&big), Some("bytes=0-"), true);
    assert_eq!(header(&r, "content-length").map(String::from), Some(CHUNK_MAX.to_string()));
    let _ = std::fs::remove_dir_all(dir);
}
