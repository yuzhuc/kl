use crate::protocol::AttachmentKind;
use base64::Engine;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_TEXT_CHARS: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Image {
        name: String,
        media_type: String,
        bytes: Vec<u8>,
    },
    Text(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GraphicsProtocol {
    Kitty,
    Iterm2,
    Sixel,
    #[default]
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePreview {
    pub protocol: GraphicsProtocol,
    pub columns: u16,
    pub rows: u16,
    pub image_id: u32,
    pub payload: Arc<[u8]>,
}

const MAX_PREVIEW_CACHE_ENTRIES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ImagePreviewCacheKey {
    path: PathBuf,
    len: u64,
    modified_ns: u128,
    image_id: u32,
    protocol: GraphicsProtocol,
    cell_px: Option<(u16, u16)>,
    max_columns: u16,
    max_rows: u16,
}

#[derive(Clone, Debug, Default)]
pub struct ImagePreviewCache {
    entries: HashMap<ImagePreviewCacheKey, ImagePreview>,
}

impl ImagePreviewCache {
    pub fn preview(
        &mut self,
        path: &Path,
        image_id: u32,
        protocol: GraphicsProtocol,
        cell_px: Option<(u16, u16)>,
        max_columns: u16,
        max_rows: u16,
    ) -> Option<ImagePreview> {
        if protocol == GraphicsProtocol::None {
            return None;
        }
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_IMAGE_BYTES as u64 {
            return None;
        }
        let modified_ns = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let key = ImagePreviewCacheKey {
            path: path.to_path_buf(),
            len: metadata.len(),
            modified_ns,
            image_id,
            protocol,
            cell_px,
            max_columns,
            max_rows,
        };
        if let Some(preview) = self.entries.get(&key) {
            return Some(preview.clone());
        }
        let bytes = std::fs::read(path).ok()?;
        let preview =
            build_image_preview_sized(protocol, &bytes, image_id, cell_px, max_columns, max_rows)?;
        if self.entries.len() >= MAX_PREVIEW_CACHE_ENTRIES {
            self.entries.clear();
        }
        self.entries.insert(key, preview.clone());
        Some(preview)
    }
}

pub fn prepare_file(path: &Path) -> Result<(String, String, Vec<u8>), String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| "attachment path has no file name".to_owned())?
        .to_owned();
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let media_type = detect_media_type(path, &bytes)
        .ok_or_else(|| format!("unsupported attachment type: {}", path.display()))?;
    if media_type.starts_with("image/") && bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("image attachment exceeds {MAX_IMAGE_BYTES} bytes"));
    }
    if !media_type.starts_with("image/") {
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| "text attachment must be valid UTF-8".to_owned())?;
        if text.chars().count() > MAX_TEXT_CHARS {
            return Err(format!(
                "text attachment exceeds {MAX_TEXT_CHARS} characters"
            ));
        }
    }
    Ok((name, media_type, bytes))
}

pub fn detect_media_type(path: &Path, bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png".to_owned());
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg".to_owned());
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif".to_owned());
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp".to_owned());
    }
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let media_type = match extension.as_str() {
        "txt" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "rs" => "text/rust",
        "cs" => "text/csharp",
        "py" => "text/x-python",
        "js" | "mjs" | "cjs" => "application/javascript",
        "ts" | "tsx" => "application/typescript",
        "json" => "application/json",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "xml" => "application/xml",
        "sql" => "application/sql",
        "csv" => "application/csv",
        "sh" | "bash" | "zsh" | "ps1" => "application/x-sh",
        "ini" | "cfg" | "conf" => "text/plain",
        _ => return None,
    };
    Some(media_type.to_owned())
}

pub fn kind_for_media(media_type: &str) -> AttachmentKind {
    if media_type.starts_with("image/") {
        AttachmentKind::Image
    } else {
        AttachmentKind::Text
    }
}

pub fn paste_clipboard() -> Result<ClipboardContent, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
    match clipboard.get_image() {
        Ok(image) => {
            let width = image.width as u32;
            let height = image.height as u32;
            let rgba = image::RgbaImage::from_raw(width, height, image.bytes.into_owned())
                .ok_or_else(|| "clipboard image has an invalid pixel buffer".to_owned())?;
            let mut encoded = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(rgba)
                .write_to(&mut encoded, image::ImageFormat::Png)
                .map_err(|error| error.to_string())?;
            return Ok(ClipboardContent::Image {
                name: "clipboard.png".to_owned(),
                media_type: "image/png".to_owned(),
                bytes: encoded.into_inner(),
            });
        }
        Err(arboard::Error::ContentNotAvailable) => {}
        Err(_) => {}
    }
    let text = clipboard.get_text().map_err(|error| error.to_string())?;
    Ok(ClipboardContent::Text(text))
}

pub fn copy_text(text: &str) -> Result<(), String> {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        if clipboard.set_text(text.to_owned()).is_ok() {
            return Ok(());
        }
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    print!("\x1b]52;c;{encoded}\x07");
    use std::io::Write;
    std::io::stdout().flush().map_err(|error| error.to_string())
}

pub fn detect_graphics() -> GraphicsProtocol {
    detect_graphics_from_env(|name| std::env::var(name).ok())
}

pub fn detect_graphics_from_env(get: impl Fn(&str) -> Option<String>) -> GraphicsProtocol {
    let term = get("TERM").unwrap_or_default().to_ascii_lowercase();
    let program = get("TERM_PROGRAM").unwrap_or_default().to_ascii_lowercase();
    let lc_terminal = get("LC_TERMINAL").unwrap_or_default().to_ascii_lowercase();
    if get("KITTY_WINDOW_ID").is_some()
        || term.contains("kitty")
        || matches!(program.as_str(), "ghostty" | "wezterm")
    {
        return GraphicsProtocol::Kitty;
    }
    if program.contains("iterm") || lc_terminal.contains("iterm") {
        return GraphicsProtocol::Iterm2;
    }
    if term.contains("sixel")
        || term.contains("mlterm")
        || term.contains("foot")
        || program == "contour"
    {
        return GraphicsProtocol::Sixel;
    }
    GraphicsProtocol::None
}

const KITTY_CHUNK_BYTES: usize = 4096;

pub fn build_image_preview(
    protocol: GraphicsProtocol,
    bytes: &[u8],
    image_id: u32,
    cell_px: Option<(u16, u16)>,
) -> Option<ImagePreview> {
    build_image_preview_sized(protocol, bytes, image_id, cell_px, 6, 3)
}

pub fn build_image_preview_sized(
    protocol: GraphicsProtocol,
    bytes: &[u8],
    image_id: u32,
    cell_px: Option<(u16, u16)>,
    max_columns: u16,
    max_rows: u16,
) -> Option<ImagePreview> {
    let tmux = std::env::var_os("TMUX").is_some();
    build_image_preview_with_size(
        protocol,
        bytes,
        image_id,
        cell_px,
        max_columns.clamp(1, 64),
        max_rows.clamp(1, 16),
        tmux,
    )
}

#[cfg(test)]
fn build_image_preview_with(
    protocol: GraphicsProtocol,
    bytes: &[u8],
    image_id: u32,
    cell_px: Option<(u16, u16)>,
    tmux: bool,
) -> Option<ImagePreview> {
    build_image_preview_with_size(protocol, bytes, image_id, cell_px, 6, 3, tmux)
}

fn build_image_preview_with_size(
    protocol: GraphicsProtocol,
    bytes: &[u8],
    image_id: u32,
    cell_px: Option<(u16, u16)>,
    max_columns: u16,
    max_rows: u16,
    tmux: bool,
) -> Option<ImagePreview> {
    if protocol == GraphicsProtocol::None
        || (protocol == GraphicsProtocol::Sixel && cell_px.is_none())
    {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(image_decode_limits());
    let decoded = reader.decode().ok()?;
    let (width, height) = (decoded.width(), decoded.height());
    if width == 0 || height == 0 {
        return None;
    }
    let (cell_width, cell_height) = cell_px
        .map(|(width, height)| (u32::from(width).max(1), u32::from(height).max(1)))
        .unwrap_or((8, 16));
    let max_width = u32::from(max_columns) * cell_width;
    let max_height = u32::from(max_rows) * cell_height;
    let scale =
        (f64::from(max_width) / f64::from(width)).min(f64::from(max_height) / f64::from(height));
    let target_width = ((f64::from(width) * scale).round() as u32).clamp(1, max_width);
    let target_height = ((f64::from(height) * scale).round() as u32).clamp(1, max_height);
    let columns = target_width
        .div_ceil(cell_width)
        .clamp(1, u32::from(max_columns)) as u16;
    let rows = target_height
        .div_ceil(cell_height)
        .clamp(1, u32::from(max_rows)) as u16;
    let resized = decoded.resize_exact(
        target_width,
        target_height,
        image::imageops::FilterType::Triangle,
    );
    let payload = match protocol {
        GraphicsProtocol::Kitty => {
            let mut png = Cursor::new(Vec::new());
            resized.write_to(&mut png, image::ImageFormat::Png).ok()?;
            kitty_image_payload(png.get_ref(), columns, rows, image_id, tmux)
        }
        GraphicsProtocol::Iterm2 => {
            let mut png = Cursor::new(Vec::new());
            resized.write_to(&mut png, image::ImageFormat::Png).ok()?;
            iterm2_image_payload(png.get_ref(), columns, rows, tmux)
        }
        GraphicsProtocol::Sixel => sixel_image_payload(&resized.to_rgba8(), tmux),
        GraphicsProtocol::None => return None,
    };
    Some(ImagePreview {
        protocol,
        columns,
        rows,
        image_id,
        payload: Arc::from(payload.into_boxed_slice()),
    })
}

fn image_decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_IMAGE_BYTES as u64);
    limits
}

pub fn positioned_image_bytes(column: u16, row: u16, payload: &[u8]) -> Vec<u8> {
    let prefix = format!(
        "\x1b7\x1b[{};{}H",
        row.saturating_add(1),
        column.saturating_add(1)
    );
    let mut bytes = Vec::with_capacity(prefix.len() + payload.len() + 2);
    bytes.extend_from_slice(prefix.as_bytes());
    bytes.extend_from_slice(payload);
    bytes.extend_from_slice(b"\x1b8");
    bytes
}

pub fn kitty_delete_sequence(image_id: u32) -> Vec<u8> {
    let tmux = std::env::var_os("TMUX").is_some();
    kitty_delete_payload(image_id, tmux)
}

fn kitty_delete_payload(image_id: u32, tmux: bool) -> Vec<u8> {
    let command = format!("\x1b_Ga=d,d=I,i={image_id},q=2\x1b\\").into_bytes();
    wrap_graphics_passthrough(command, tmux)
}

fn kitty_image_payload(png: &[u8], columns: u16, rows: u16, image_id: u32, tmux: bool) -> Vec<u8> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    let chunks = encoded.as_bytes().chunks(KITTY_CHUNK_BYTES);
    let count = chunks.len();
    let mut command = String::new();
    for (index, chunk) in chunks.enumerate() {
        let more = usize::from(index + 1 < count);
        if index == 0 {
            command.push_str(&format!(
                "\x1b_Ga=T,t=d,f=100,c={columns},r={rows},q=2,i={image_id},m={more},C=1;"
            ));
        } else {
            command.push_str(&format!("\x1b_Gm={more},q=2;"));
        }
        command.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        command.push_str("\x1b\\");
    }
    wrap_graphics_passthrough(command.into_bytes(), tmux)
}

fn iterm2_image_payload(png: &[u8], columns: u16, rows: u16, tmux: bool) -> Vec<u8> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    let command = format!(
        "\x1b]1337;File=inline=1;width={columns};height={rows};preserveAspectRatio=1:{encoded}\x07"
    )
    .into_bytes();
    wrap_graphics_passthrough(command, tmux)
}

fn sixel_image_payload(image: &image::RgbaImage, tmux: bool) -> Vec<u8> {
    let width = image.width();
    let height = image.height();
    let mut output = format!("\x1bP9;1;0q\"1;1;{width};{height}");
    for index in 0..64u8 {
        let red = (index >> 4) * 85;
        let green = ((index >> 2) & 3) * 85;
        let blue = (index & 3) * 85;
        output.push_str(&format!("#{index};2;{red};{green};{blue}"));
    }
    let mut band_start = 0;
    while band_start < height {
        let band_end = (band_start + 6).min(height);
        let mut present = [false; 64];
        for y in band_start..band_end {
            for x in 0..width {
                if let Some(color) = sixel_palette_index(image.get_pixel(x, y).0) {
                    present[color] = true;
                }
            }
        }
        let colors = present
            .iter()
            .enumerate()
            .filter_map(|(index, present)| present.then_some(index))
            .collect::<Vec<_>>();
        for (color_index, color) in colors.iter().enumerate() {
            output.push('#');
            output.push_str(&color.to_string());
            let mut run_char = None;
            let mut run = 0usize;
            for x in 0..width {
                let mut mask = 0u8;
                for bit in 0..6u8 {
                    let y = band_start + u32::from(bit);
                    if y < band_end && sixel_palette_index(image.get_pixel(x, y).0) == Some(*color)
                    {
                        mask |= 1 << bit;
                    }
                }
                let ch = char::from(0x3f + mask);
                if run_char == Some(ch) {
                    run += 1;
                } else {
                    if let Some(previous) = run_char {
                        push_sixel_run(&mut output, previous, run);
                    }
                    run_char = Some(ch);
                    run = 1;
                }
            }
            if let Some(previous) = run_char {
                push_sixel_run(&mut output, previous, run);
            }
            if color_index + 1 < colors.len() {
                output.push('$');
            }
        }
        band_start = band_end;
        if band_start < height {
            output.push('-');
        }
    }
    output.push_str("\x1b\\");
    wrap_graphics_passthrough(output.into_bytes(), tmux)
}

fn sixel_palette_index(pixel: [u8; 4]) -> Option<usize> {
    if pixel[3] < 128 {
        return None;
    }
    Some(
        (usize::from(pixel[0] >> 6) << 4)
            | (usize::from(pixel[1] >> 6) << 2)
            | usize::from(pixel[2] >> 6),
    )
}

fn push_sixel_run(output: &mut String, glyph: char, count: usize) {
    if count >= 4 {
        output.push('!');
        output.push_str(&count.to_string());
        output.push(glyph);
    } else {
        output.extend(std::iter::repeat_n(glyph, count));
    }
}

fn wrap_graphics_passthrough(command: Vec<u8>, tmux: bool) -> Vec<u8> {
    if !tmux {
        return command;
    }
    let mut wrapped = Vec::with_capacity(command.len() + 16);
    wrapped.extend_from_slice(b"\x1bPtmux;");
    for byte in command {
        if byte == 0x1b {
            wrapped.push(0x1b);
        }
        wrapped.push(byte);
    }
    wrapped.extend_from_slice(b"\x1b\\");
    wrapped
}

pub fn extract_path_from_paste(text: &str) -> Option<std::path::PathBuf> {
    let trimmed = text.trim().trim_matches(['"', '\'']);
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return None;
    }
    let path = std::path::PathBuf::from(trimmed);
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_image_signatures_and_text_extensions() {
        assert_eq!(
            detect_media_type(Path::new("x.bin"), b"\x89PNG\r\n\x1a\nrest").as_deref(),
            Some("image/png")
        );
        assert_eq!(
            detect_media_type(Path::new("notes.md"), b"# hi").as_deref(),
            Some("text/markdown")
        );
        assert_eq!(detect_media_type(Path::new("x.bin"), b"data"), None);
        assert_eq!(kind_for_media("image/webp"), AttachmentKind::Image);
    }

    fn png_fixture(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([36, 90, 180, 255]));
        let mut encoded = Cursor::new(Vec::new());
        image
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        encoded.into_inner()
    }

    #[test]
    fn preview_cache_reuses_payload_and_invalidates_when_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("diagram.png");
        std::fs::write(&path, png_fixture(64, 64)).unwrap();
        let mut cache = ImagePreviewCache::default();
        let first = cache
            .preview(&path, 81, GraphicsProtocol::Kitty, Some((8, 16)), 12, 6)
            .unwrap();
        let second = cache
            .preview(&path, 81, GraphicsProtocol::Kitty, Some((8, 16)), 12, 6)
            .unwrap();
        assert!(Arc::ptr_eq(&first.payload, &second.payload));
        assert_eq!((first.columns, first.rows), (12, 6));

        std::fs::write(&path, png_fixture(64, 32)).unwrap();
        let changed = cache
            .preview(&path, 81, GraphicsProtocol::Kitty, Some((8, 16)), 12, 6)
            .unwrap();
        assert_eq!((changed.columns, changed.rows), (12, 3));
        assert!(!Arc::ptr_eq(&first.payload, &changed.payload));
    }

    #[test]
    fn preview_decode_bounds_pixel_allocation() {
        assert_eq!(
            image_decode_limits().max_alloc,
            Some(MAX_IMAGE_BYTES as u64)
        );
    }

    #[test]
    fn detects_kitty_iterm2_and_sixel_graphics_protocols() {
        let kitty = detect_graphics_from_env(|name| match name {
            "TERM" => Some("xterm-kitty".to_owned()),
            _ => None,
        });
        assert_eq!(kitty, GraphicsProtocol::Kitty);

        let iterm = detect_graphics_from_env(|name| match name {
            "TERM_PROGRAM" => Some("iTerm.app".to_owned()),
            _ => None,
        });
        assert_eq!(iterm, GraphicsProtocol::Iterm2);

        let sixel = detect_graphics_from_env(|name| match name {
            "TERM" => Some("foot".to_owned()),
            _ => None,
        });
        assert_eq!(sixel, GraphicsProtocol::Sixel);

        assert_eq!(detect_graphics_from_env(|_| None), GraphicsProtocol::None);
    }

    #[test]
    fn kitty_preview_scales_encodes_chunks_and_positions_at_cells() {
        let png = png_fixture(64, 32);
        let preview =
            build_image_preview_with(GraphicsProtocol::Kitty, &png, 42, Some((8, 16)), false)
                .unwrap();
        assert_eq!(preview.columns, 6);
        assert_eq!(preview.rows, 2);
        let payload = std::str::from_utf8(&preview.payload).unwrap();
        assert!(payload.starts_with("\x1b_Ga=T,t=d,f=100,c=6,r=2,q=2,i=42,m=0,C=1;"));
        assert!(payload.ends_with("\x1b\\"));

        let positioned = positioned_image_bytes(3, 5, &preview.payload);
        assert!(positioned.starts_with(b"\x1b7\x1b[6;4H"));
        assert!(positioned.ends_with(b"\x1b8"));

        let large = kitty_image_payload(&vec![1u8; 6000], 4, 3, 7, false);
        let large = std::str::from_utf8(&large).unwrap();
        assert!(large.contains("i=7,m=1,C=1;"));
        assert!(large.contains("\x1b_Gm=0,q=2;"));
    }

    #[test]
    fn iterm2_preview_uses_osc_1337_cell_dimensions() {
        let png = png_fixture(64, 32);
        let preview =
            build_image_preview_with(GraphicsProtocol::Iterm2, &png, 9, Some((8, 16)), false)
                .unwrap();
        let payload = std::str::from_utf8(&preview.payload).unwrap();
        assert!(
            payload.starts_with("\x1b]1337;File=inline=1;width=6;height=2;preserveAspectRatio=1:")
        );
        assert!(payload.ends_with('\u{7}'));
    }

    #[test]
    fn sixel_preview_encodes_palette_bands_and_requires_cell_metrics() {
        let png = png_fixture(2, 1);
        assert!(build_image_preview_with(GraphicsProtocol::Sixel, &png, 1, None, false).is_none());
        let preview =
            build_image_preview_with(GraphicsProtocol::Sixel, &png, 1, Some((8, 16)), false)
                .unwrap();
        assert!(preview.columns > 0 && preview.rows > 0);

        let pixels = image::RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let payload = sixel_image_payload(&pixels, false);
        let payload = std::str::from_utf8(&payload).unwrap();
        assert!(payload.starts_with("\x1bP9;1;0q\"1;1;2;1"));
        assert!(payload.contains("#0;2;0;0;0"));
        assert!(payload.contains("#63;2;255;255;255"));
        assert!(payload.ends_with("\x1b\\"));
    }

    #[test]
    fn tmux_passthrough_doubles_escapes_and_kitty_delete_targets_one_image() {
        let png = png_fixture(2, 2);
        let preview =
            build_image_preview_with(GraphicsProtocol::Kitty, &png, 17, Some((8, 16)), true)
                .unwrap();
        let payload = std::str::from_utf8(&preview.payload).unwrap();
        assert!(payload.starts_with("\x1bPtmux;\x1b\x1b_G"));
        assert!(payload.ends_with("\x1b\\"));

        let delete = kitty_delete_payload(17, false);
        assert_eq!(delete, b"\x1b_Ga=d,d=I,i=17,q=2\x1b\\");
    }

    #[test]
    fn prepares_files_and_rejects_unknown_types() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        std::fs::write(&path, "hello").unwrap();
        let (name, media, bytes) = prepare_file(&path).unwrap();
        assert_eq!(name, "notes.txt");
        assert_eq!(media, "text/plain");
        assert_eq!(bytes, b"hello");

        let binary = dir.path().join("blob.bin");
        std::fs::write(&binary, [1u8, 2, 3]).unwrap();
        assert!(prepare_file(&binary).is_err());
    }
}
