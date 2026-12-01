use std::io::Write;
#[derive(Clone, Copy)]
enum Key { Left, Back, Right, Enter, Up, Down }
const O_DIRECTORY: i32 = 0x4000;
const O_NOFOLLOW: i32 = 0x8000;
const O_NONBLOCK: i32 = 0x800;
const O_PATH: i32 = 0x200000;
unsafe extern "C" {
    fn openat(fd: i32, name: *const std::ffi::c_char, flags: i32) -> i32;
    fn geteuid() -> u32;
}
use std::{ffi::{CString, OsStr, OsString}, fs::{self, File, OpenOptions},
          io::{self, Read}, os::{fd::{AsRawFd, FromRawFd}, unix::{ffi::OsStrExt, fs::OpenOptionsExt}},
          path::{Path, PathBuf}};

const LIMIT: usize = 16 * 1024;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Directory, File, Other }

struct Row { name: String, kind: Kind, selected: bool }

enum Body {
    Directory { rows: Vec<Row>, first: usize, count: usize },
    Preview(Vec<String>),
}

struct Entry { name: OsString, kind: Kind, order: String }

fn ascii(value: &str) -> String {
    value.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).collect()
}
fn clip(value: String, width: usize) -> String {
    if value.len() <= width { return value; }
    let tail = (width - 3) / 2;
    format!("{}...{}", &value[..width - 3 - tail], &value[value.len() - tail..])
}

struct Files {
    dir: Option<File>,
    path: PathBuf,
    entries: Vec<Entry>,
    index: usize,
    line: usize,
    preview: Option<(OsString, Vec<String>)>,
    wrapped: Vec<String>,
    width: usize,
    message: &'static str,
    directory_message: &'static str,
}

impl Files {
    fn open() -> Self {
        let path = std::env::var_os("HOME").map(PathBuf::from).filter(|path| path.is_absolute())
            .unwrap_or_else(|| PathBuf::from("/"));
        let mut state = Self { path, dir: None, entries: Vec::new(), index: 0, line: 0,
            preview: None, wrapped: Vec::new(), width: 0, message: "", directory_message: "" };
        match OpenOptions::new().read(true).custom_flags(O_DIRECTORY).open(&state.path) {
            Ok(dir) => state.scan(dir, None),
            Err(_) => state.message = "Cannot read home directory",
        }
        state
    }

    fn scan(&mut self, dir: File, selected: Option<OsString>) {
        let result = (|| -> io::Result<_> {
            let descriptor = fd_path(&dir);
            let path = fs::read_link(&descriptor)?;
            let mut entries = Vec::new();
            let mut message = "";
            for item in fs::read_dir(descriptor)? {
                if entries.len() == 512 {
                    message = "Showing first 512 entries";
                    break;
                }
                let item = item?;
                let kind = match item.file_type() {
                    Ok(t) if t.is_dir() => Kind::Directory,
                    Ok(t) if t.is_file() => Kind::File,
                    _ => Kind::Other,
                };
                let name = item.file_name();
                let order = casefold(&display(&name));
                entries.push(Entry { name, kind, order });
            }
            entries.sort_unstable_by(|a, b| (a.kind != Kind::Directory, &a.order, &a.name)
                                     .cmp(&(b.kind != Kind::Directory, &b.order, &b.name)));
            Ok((path, entries, message))
        })();
        let Ok((path, entries, message)) = result else {
            self.message = "Cannot read directory";
            return;
        };
        self.index = selected.and_then(|name| entries.iter().position(|entry| entry.name == name)).unwrap_or(0);
        self.path = path;
        self.dir = Some(dir);
        self.entries = entries;
        self.message = message;
        self.directory_message = message;
    }

    fn directory(&mut self, name: &OsStr) {
        let Some(dir) = &self.dir else { return; };
        match open_at(dir, name, O_DIRECTORY | O_NOFOLLOW) {
            Ok(fd) => {
                let old = if name == ".." { self.path.file_name().map(OsStr::to_owned) } else { None };
                self.scan(fd, old);
            }
            Err(_) => self.message = "Cannot read directory",
        }
    }

    fn read(&mut self, name: OsString, kind: Kind) {
        self.preview = Some((name.clone(), Vec::new()));
        self.line = 0;
        self.width = 0;
        self.wrapped.clear();
        self.message = "Unsupported file type";
        if kind != Kind::File { return; }
        let result = (|| -> io::Result<Option<Vec<u8>>> {
            let Some(dir) = &self.dir else { return Ok(None); };
            // Pin the inode first. Opening its procfd is permitted only after checking its type.
            let pinned = open_at(dir, &name, O_PATH | O_NOFOLLOW)?;
            if !pinned.metadata()?.is_file() { return Ok(None); }
            let mut bytes = Vec::new();
            OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(fd_path(&pinned))?
                .take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        })();
        let bytes = match result {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return,
            Err(_) => { self.message = "Cannot read file"; return; }
        };
        if bytes.contains(&0) { return; }
        let partial = bytes.len() > LIMIT;
        let bytes = &bytes[..bytes.len().min(LIMIT)];
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) if partial && error.error_len().is_none() => {
                std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap()
            }
            Err(_) => return,
        };
        if text.is_empty() {
            self.message = "Empty file";
            return;
        }
        let lines = text.replace("\r\n", "\n").split('\n').map(|line| {
            let mut result = String::new();
            let mut col = 0;
            for ch in line.chars() {
                if ch == '\t' {
                    let spaces = 4 - col % 4;
                    result.extend(std::iter::repeat_n(' ', spaces));
                    col += spaces;
                } else {
                    result.push(if (' '..='~').contains(&ch) { ch } else { '?' });
                    col = if ch == '\r' { 0 } else { col + 1 };
                }
            }
            result
        }).collect();
        self.preview = Some((name, lines));
        self.message = if partial { "Showing first 16 KiB" } else { "" };
    }

    fn interact(&mut self, action: Key) -> bool {
        if self.preview.is_some() {
            match action {
                Key::Left | Key::Back => {
                    self.preview = None;
                    self.message = self.directory_message;
                }
                Key::Up => self.line = self.line.saturating_sub(1),
                Key::Down if !self.wrapped.is_empty() => self.line = (self.line + 1).min(self.wrapped.len() - 1),
                _ => {}
            }
        } else {
            match action {
                Key::Back => return false,
                Key::Left if self.path != Path::new("/") => self.directory(OsStr::new("..")),
                Key::Up => self.index = self.index.saturating_sub(1),
                Key::Down if !self.entries.is_empty() => self.index = (self.index + 1).min(self.entries.len() - 1),
                Key::Right | Key::Enter => if let Some(entry) = self.entries.get(self.index) {
                    let (name, kind) = (entry.name.clone(), entry.kind);
                    if kind == Kind::Directory { self.directory(&name); } else { self.read(name, kind); }
                },
                _ => {}
            }
        }
        true
    }

    fn body(&mut self, width: usize, height: usize) -> Body {
        if let Some((_, lines)) = &self.preview {
            if self.width != width {
                self.wrapped.clear();
                for line in lines {
                    if line.is_empty() { self.wrapped.push(String::new()); }
                    for part in line.as_bytes().chunks(width) {
                        self.wrapped.push(std::str::from_utf8(part).unwrap().to_owned());
                    }
                }
                self.width = width;
                self.line = self.line.min(self.wrapped.len().saturating_sub(1));
            }
            return Body::Preview(self.wrapped.iter().skip(self.line).take(height).cloned().collect());
        }
        let count = self.entries.len();
        let first = self.index.saturating_sub(height / 2).min(count.saturating_sub(height));
        let rows = self.entries.iter().enumerate().skip(first).take(height).map(|(index, entry)| Row {
            name: clip(ascii(&display(&entry.name)), width), kind: entry.kind, selected: index == self.index,
        }).collect();
        Body::Directory { rows, first, count }
    }

    fn location(&self, width: usize) -> String {
        let name = self.preview.as_ref().map_or(self.path.as_os_str(), |(name, _)| name.as_os_str());
        let label = ascii(&display(name));
        if label.len() <= width { label } else { format!("...{}", &label[label.len() - (width - 3)..]) }
    }
    fn status(&self) -> &'static str {
        if !self.message.is_empty() { self.message }
        else if self.preview.is_none() && self.entries.is_empty() { "Empty directory" }
        else { "" }
    }
}

fn fd_path(file: &File) -> PathBuf { PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd())) }
fn open_at(dir: &File, name: &OsStr, flags: i32) -> io::Result<File> {
    let name = CString::new(name.as_bytes()).map_err(io::Error::other)?;
    let fd = unsafe { openat(dir.as_raw_fd(), name.as_ptr(), flags | 0x80000) };
    if fd < 0 { return Err(io::Error::last_os_error()); }
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn display(name: &OsStr) -> String {
    // Match surrogateescape visibility: each undecodable byte occupies its own cell.
    let mut rest = name.as_bytes();
    let mut result = String::new();
    loop {
        match std::str::from_utf8(rest) {
            Ok(text) => { result.push_str(text); return result; }
            Err(error) => {
                let valid = error.valid_up_to();
                result.push_str(std::str::from_utf8(&rest[..valid]).unwrap());
                let invalid = error.error_len().unwrap_or(rest.len() - valid);
                result.extend(std::iter::repeat_n('\u{fffd}', invalid));
                rest = &rest[valid + invalid..];
            }
        }
    }
}

include!(env!("CZ_CASEFOLD"));
fn casefold(name: &str) -> String {
    let mut result = String::new();
    for ch in name.chars() {
        match FOLD.binary_search_by_key(&ch, |&(key, _)| key) {
            Ok(index) => result.push_str(FOLD[index].1),
            Err(_) => result.push(ch),
        }
    }
    result
}

const VERSION: &str = include_str!("VERSION");

fn serve() -> io::Result<()> {
    if unsafe { geteuid() } == 0 { return Err(io::Error::other("Files requires a non-root session")); }
    // Packet writes must bypass Rust's line-buffered stdout.
    let mut output = unsafe { File::from_raw_fd(1) };
    output.write_all(format!("CZAPP 1 files {}", VERSION.trim()).as_bytes())?;
    let mut files = Files::open();
    let mut geometry = None;
    let mut buffer = [0_u8; 257];
    let mut input = unsafe { File::from_raw_fd(0) };
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 { return Ok(()); }
        if n > 256 { return Err(io::Error::other("Oversized message")); }
        let request = std::str::from_utf8(&buffer[..n]).map_err(io::Error::other)?;
        if let Some(value) = request.strip_prefix("V ") {
            let dims: Vec<_> = value.split(' ').map(str::parse::<usize>).collect::<Result<_,_>>()
                .map_err(io::Error::other)?;
            let [width, height, path, read_width, read_height] = dims.as_slice() else { return Err(io::Error::other("Invalid viewport")); };
            if !(34..=64).contains(width) || !(4..=14).contains(height) || !(34..=64).contains(path)
                || !(40..=64).contains(read_width) || !(7..=14).contains(read_height) {
                return Err(io::Error::other("Viewport out of range"));
            }
            geometry = Some((*width, *height, *path, *read_width, *read_height));
        } else {
            let key = match request {
                "K u" => Key::Up, "K d" => Key::Down, "K l" => Key::Left, "K r" => Key::Right,
                "K e" => Key::Enter, "K b" => Key::Back,
                _ => return Err(io::Error::other("Invalid request")),
            };
            if !files.interact(key) { output.write_all(b"X")?; return Ok(()); }
        }
        let Some((width, height, path, read_width, read_height)) = geometry else { return Err(io::Error::other("Viewport required")); };
        let location = files.location(path);
        let body = if files.preview.is_some() { files.body(read_width, read_height) } else { files.body(width, height) };
        let status = files.status();
        let mut frame = match body {
            Body::Directory { rows, first, count } => {
                let lines = rows.into_iter().map(|row| format!("{}{}{}",
                    if row.selected { "1" } else { "0" },
                    match row.kind { Kind::Directory => '+', Kind::File => 'f', Kind::Other => '!' }, row.name))
                    .collect::<Vec<_>>().join("\n");
                format!("D {first} {count}\n{location}\n{status}\n{lines}")
            }
            Body::Preview(lines) => format!("P\n{location}\n{status}\n{}", lines.join("\n")),
        };
        frame.push('\n');
        output.write_all(frame.as_bytes())?;
    }
}

fn main() -> io::Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("cardputer-zero-files {}", VERSION.trim());
        return Ok(());
    }
    serve()
}
