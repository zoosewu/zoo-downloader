//! File naming: everything that turns untrusted input into a path under the download directory.
//!
//! `PathBuf::join` replaces the base on absolute paths and happily follows `..`, so every
//! name must pass through `sanitize` before it touches the filesystem.

use std::path::{Path, PathBuf};

const FALLBACK: &str = "download";

/// Pick the requested name (or the URL's last path segment, percent-decoded) and make it
/// a single safe path component.
pub fn filename_for(requested: Option<&str>, url: &str) -> String {
    let raw = requested
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| last_path_segment(url))
        .unwrap_or_default();
    sanitize(&raw)
}

/// The file name a `Content-Disposition` header proposes, unsanitized: `filename*` (RFC 6266 /
/// RFC 8187, percent-encoded with a charset) wins over `filename`. Raw UTF-8 in a quoted
/// `filename`, which servers send although the RFC says not to, is accepted.
pub fn from_content_disposition(header: &[u8]) -> Option<String> {
    let header = String::from_utf8_lossy(header);
    let (mut plain, mut extended) = (None, None);
    for param in split_params(&header).into_iter().skip(1) {
        let Some((key, value)) = param.split_once('=') else { continue };
        match key.trim().to_ascii_lowercase().as_str() {
            "filename" => plain = Some(unquote(value.trim())),
            "filename*" => extended = decode_extended(value.trim()),
            _ => {}
        }
    }
    extended.or(plain).filter(|name| !name.trim().is_empty())
}

/// Split on `;` outside quoted strings.
fn split_params(header: &str) -> Vec<&str> {
    let (mut parts, mut start, mut quoted, mut escaped) = (Vec::new(), 0, false, false);
    for (i, c) in header.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&header[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&header[start..]);
    parts
}

fn unquote(value: &str) -> String {
    let Some(inner) = value.strip_prefix('"').map(|v| v.strip_suffix('"').unwrap_or(v)) else {
        return value.to_string();
    };
    // Only \" and \\ are taken as escapes: servers put raw Windows paths in here, and their
    // backslashes must survive for `sanitize` to cut the path down to its last component.
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&next @ ('"' | '\\'))) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// `charset'language'percent-encoded`; UTF-8 and ISO-8859-1 are the charsets in use.
fn decode_extended(value: &str) -> Option<String> {
    let mut parts = value.splitn(3, '\'');
    let (charset, _language, encoded) = (parts.next()?, parts.next()?, parts.next()?);
    let bytes: Vec<u8> = percent_encoding::percent_decode_str(encoded).collect();
    if charset.eq_ignore_ascii_case("utf-8") {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    } else if charset.eq_ignore_ascii_case("iso-8859-1") {
        Some(bytes.iter().map(|&b| b as char).collect())
    } else {
        None
    }
}

fn last_path_segment(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let segment = parsed.path_segments()?.next_back().filter(|s| !s.is_empty())?;
    Some(
        percent_encoding::percent_decode_str(segment)
            .decode_utf8_lossy()
            .into_owned(),
    )
}

/// Reduce `raw` to one filename component that cannot escape its directory.
pub fn sanitize(raw: &str) -> String {
    // Keep only the last component under either separator style.
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");

    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    // Windows silently drops trailing dots and spaces, which can turn "x.." into "x".
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();

    if cleaned.is_empty() || cleaned.chars().all(|c| c == '.') {
        return FALLBACK.to_string();
    }
    if is_windows_reserved(&cleaned) {
        return format!("_{cleaned}");
    }
    cleaned
}

fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
}

/// Where a download goes: `base` (the folder it was added with), moved by its category's
/// `folder` (a full path replaces `base`, a relative one goes inside it), then the folders of
/// a share (`a/b`). Every part from a site or a category is made a safe name, so only a full
/// category path the user typed leads outside `base`.
pub fn place(base: &Path, category: Option<&str>, subfolder: &str) -> PathBuf {
    let category = category.map(str::trim).filter(|c| !c.is_empty());
    let root = match category {
        Some(c) if Path::new(c).is_absolute() => PathBuf::from(c),
        Some(c) => inside(base.to_path_buf(), c),
        None => base.to_path_buf(),
    };
    inside(root, subfolder)
}

/// `dir` plus the relative `folder` (`a/b`), each part made a safe name.
fn inside(dir: PathBuf, folder: &str) -> PathBuf {
    folder
        .split(['/', '\\'])
        .filter(|part| !matches!(part.trim(), "" | "." | ".."))
        .fold(dir, |dir, part| dir.join(sanitize(part)))
}

/// In-progress file for a task. The task id keeps two downloads of the same name apart.
pub fn part_path(dir: &Path, name: &str, task_id: &str) -> PathBuf {
    let short: String = task_id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    dir.join(format!("{name}.{short}.part"))
}

/// First of `name`, `stem (1).ext`, `stem (2).ext`, ... that does not exist in `dir`.
pub fn available_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = split_extension(name);
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("unbounded search always finds a free name")
}

/// "a.tar.gz" -> ("a.tar", ".gz"); ".hidden" and "noext" have no extension.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// The name the user typed, with the extension of the file's own name when it has none.
pub fn keep_extension(name: &str, original: &str) -> String {
    let ext = extension(original);
    let last = ext.rfind('.').map_or("", |i| &ext[i..]);
    let same = name.to_ascii_lowercase().ends_with(&last.to_ascii_lowercase());
    if ext.is_empty() || same || !extension(name).is_empty() { name.to_string() } else { format!("{name}{ext}") }
}

/// The URL's own file name, unless it names the script that serves the file (`get.php`).
pub fn file_in_url(url: &str) -> Option<String> {
    const SCRIPTS: [&str; 8] = [".php", ".asp", ".aspx", ".ashx", ".jsp", ".cgi", ".do", ".action"];
    let name = sanitize(&last_path_segment(url)?);
    (!SCRIPTS.contains(&extension(&name).to_ascii_lowercase().as_str())).then_some(name)
}

/// `.mp4`, `.tar.gz`, `.7z.001`: what says which kind of file `name` is, or `""`. A dot alone
/// does not make one: "v1.2", "S01E02.1080p" and "vol. 2" have none. The add dialog follows the
/// same rule (src/utils/filename.ts; both are tested on test-fixtures/keep-extension.json).
fn extension(name: &str) -> &str {
    let (whole, last) = split_extension(name);
    let volume = last.len() == 4 && last[1..].bytes().all(|b| b.is_ascii_digit());
    let (stem, kind) = if volume { split_extension(whole) } else { (whole, last) };
    let kind = kind.strip_prefix('.').unwrap_or("");
    let known = matches!(kind.to_ascii_lowercase().as_str(), "7z" | "3gp" | "3g2")
        || (kind.len() <= 12 && kind.starts_with(|c: char| c.is_ascii_alphabetic()) && kind.bytes().all(|b| b.is_ascii_alphanumeric()));
    if !known {
        return "";
    }
    let (before, tar) = split_extension(stem);
    &name[if tar.eq_ignore_ascii_case(".tar") { before.len() } else { stem.len() }..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_name_keeps_the_extension() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../../test-fixtures/keep-extension.json")).unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let text = |key: &str| case[key].as_str().unwrap();
            assert_eq!(keep_extension(text("name"), text("original")), text("result"), "{case}");
        }
    }

    #[test]
    fn a_script_in_the_url_is_not_the_file() {
        assert_eq!(file_in_url("https://a.example/dir/My%20Movie.mkv?x=1").as_deref(), Some("My Movie.mkv"));
        assert_eq!(file_in_url("https://a.example/get.php?id=1"), None);
        assert_eq!(file_in_url("https://a.example/"), None);
    }
    use std::path::Component;

    fn assert_single_component(name: &str) {
        let comps: Vec<_> = Path::new(name).components().collect();
        assert_eq!(comps.len(), 1, "{name:?} is not a single component");
        assert!(matches!(comps[0], Component::Normal(_)), "{name:?} is not a normal component");
    }

    #[test]
    fn strips_traversal_and_absolute_paths() {
        for raw in [
            r"..\..\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\x.bat",
            "../../etc/passwd",
            r"C:\Windows\System32\evil.dll",
            "/etc/cron.d/job",
            r"\\server\share\file.exe",
            "..",
            ".",
            "",
        ] {
            let name = sanitize(raw);
            assert_single_component(&name);
            assert_ne!(name, "..");
        }
        assert_eq!(sanitize(r"..\..\Startup\x.bat"), "x.bat");
        assert_eq!(sanitize(r"C:\Windows\evil.dll"), "evil.dll");
        assert_eq!(sanitize(".."), "download");
    }

    #[test]
    fn removes_illegal_characters_and_trailing_dots() {
        assert_eq!(sanitize("a<b>c:d\"e|f?g*h.txt"), "abcdefgh.txt");
        assert_eq!(sanitize("file.zip. . "), "file.zip");
        assert_eq!(sanitize("tab\there.bin"), "tabhere.bin");
    }

    #[test]
    fn prefixes_windows_reserved_names() {
        assert_eq!(sanitize("CON"), "_CON");
        assert_eq!(sanitize("nul.txt"), "_nul.txt");
        assert_eq!(sanitize("COM1.log"), "_COM1.log");
        assert_eq!(sanitize("COM0.log"), "COM0.log");
        assert_eq!(sanitize("CONSOLE.txt"), "CONSOLE.txt");
    }

    #[test]
    fn filename_prefers_request_then_decoded_url_path() {
        assert_eq!(filename_for(Some("a.zip"), "https://x.com/b.zip"), "a.zip");
        assert_eq!(filename_for(Some("  "), "https://x.com/dir/b.zip?token=1#f"), "b.zip");
        assert_eq!(filename_for(None, "https://x.com/"), "download");
        assert_eq!(filename_for(None, "https://x.com/%E5%BD%B1%E7%89%87.mp4"), "影片.mp4");
        // Decoding must not reopen traversal: "%2e%2e%5c" is "..\".
        assert_eq!(filename_for(None, "https://x.com/%2e%2e%5cevil.bat"), "evil.bat");
    }

    #[test]
    fn share_and_category_folders() {
        let base = PathBuf::from("dl");
        assert_eq!(place(&base, None, ""), base);
        assert_eq!(place(&base, None, "罚抄存档/校园怪兽"), base.join("罚抄存档").join("校园怪兽"));
        assert_eq!(place(&base, None, "/a//b/"), base.join("a").join("b"));
        // Nothing a site says climbs out or names a drive or a device.
        assert_eq!(place(&base, None, "../../x"), base.join("x"));
        assert_eq!(place(&base, None, "C:/AUX/a<b"), base.join("C").join("_AUX").join("ab"));
        // A category: inside the folder, or a full path of its own; the share's folders follow.
        assert_eq!(place(&base, Some("Videos/Anime"), "s"), base.join("Videos").join("Anime").join("s"));
        assert_eq!(place(&base, Some(" "), ""), base);
        let full = std::env::temp_dir().join("zoo-videos");
        assert_eq!(place(&base, Some(full.to_str().unwrap()), "s"), full.join("s"));
    }

    #[test]
    fn part_path_is_unique_per_task() {
        let dir = Path::new("/d");
        assert_ne!(part_path(dir, "a.zip", "11111111-aaaa"), part_path(dir, "a.zip", "22222222-bbbb"));
        assert_eq!(part_path(dir, "a.zip", "1234abcd-ef"), dir.join("a.zip.1234abcd.part"));
    }

    #[test]
    fn available_path_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(available_path(dir.path(), "a.tar.gz"), dir.path().join("a.tar.gz"));
        std::fs::write(dir.path().join("a.tar.gz"), b"x").unwrap();
        assert_eq!(available_path(dir.path(), "a.tar.gz"), dir.path().join("a.tar (1).gz"));
        std::fs::write(dir.path().join("a.tar (1).gz"), b"x").unwrap();
        assert_eq!(available_path(dir.path(), "a.tar.gz"), dir.path().join("a.tar (2).gz"));
        std::fs::write(dir.path().join(".hidden"), b"x").unwrap();
        assert_eq!(available_path(dir.path(), ".hidden"), dir.path().join(".hidden (1)"));
    }

    #[test]
    fn content_disposition_names() {
        let name = |h: &str| from_content_disposition(h.as_bytes());
        assert_eq!(name(r#"attachment; filename="a b.zip""#).as_deref(), Some("a b.zip"));
        assert_eq!(name("attachment; filename=plain.bin").as_deref(), Some("plain.bin"));
        assert_eq!(name(r#"attachment;filename="semi;colon \"q\".txt""#).as_deref(), Some(r#"semi;colon "q".txt"#));
        // filename* wins, wherever it appears.
        assert_eq!(
            name(r#"attachment; filename*=UTF-8''%E4%B8%AD%E6%96%87.pdf; filename="fallback.pdf""#).as_deref(),
            Some("中文.pdf")
        );
        assert_eq!(name("attachment; FILENAME*=iso-8859-1'en'caf%E9.txt").as_deref(), Some("café.txt"));
        assert_eq!(name("attachment; filename=\"日本.txt\"").as_deref(), Some("日本.txt"));
        // An unknown charset falls back to the plain name.
        assert_eq!(name("attachment; filename*=koi8-r''%E1; filename=x.txt").as_deref(), Some("x.txt"));
        assert_eq!(name("inline"), None);
        assert_eq!(name(r#"attachment; filename="""#), None);
    }

    #[test]
    fn content_disposition_names_are_still_sanitized_by_filename_for() {
        let raw = from_content_disposition(br#"attachment; filename="..\..\evil.bat""#).unwrap();
        assert_eq!(filename_for(Some(&raw), "https://h/x"), "evil.bat");
    }
}
