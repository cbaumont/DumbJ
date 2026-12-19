//! What reads a language server's output, for the fuzz targets: the framing of its stdout
//! and the positions it sends. Each takes any input and must not panic.

use dumbj_text::Buffer;
use lsp_types::Position;

/// Reads frames until the stream ends or a frame is malformed, returning the bodies.
pub fn read_frames(raw: &[u8]) -> Vec<Vec<u8>> {
    let mut reader = raw;
    let mut bodies = Vec::new();
    while let Ok(Some(body)) = crate::frame::read_frame(&mut reader) {
        bodies.push(body);
    }
    bodies
}

/// Converts positions to offsets in `text` and back, checking the offsets are in bounds
/// and on character boundaries.
pub fn convert_positions(text: &str, positions: &[(u32, u32)]) -> Result<(), String> {
    let buffer = Buffer::new(text);
    for &(line, character) in positions {
        let offset = crate::from_lsp(&buffer, Position::new(line, character));
        if offset > buffer.len() || !text.is_char_boundary(offset.get()) {
            return Err(format!("{line}:{character} gave {offset:?}"));
        }
        let back = crate::to_lsp(&buffer, offset);
        if crate::from_lsp(&buffer, back) != offset {
            return Err(format!("{line}:{character} gave {offset:?} and {back:?}"));
        }
    }
    Ok(())
}
