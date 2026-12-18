use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use subtitler::SubtitleFormat;

use crate::subtitle::model::SubtitleCue;

/// Load and parse a subtitle file using `subtitler` (with built-in format & encoding detection).
pub fn load_subtitle_file(path: &Path) -> Result<Vec<SubtitleCue>> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read subtitle file: {}", path.display()))?;
    let mut file = subtitler::parse_bytes(&bytes)
        .map_err(|e| anyhow::anyhow!("Failed to parse subtitle {}: {e}", path.display()))?;
    file.sort();

    let subs = file.subtitles();
    let mut cues = Vec::with_capacity(subs.len());

    for (idx, sub) in subs.iter().enumerate() {
        let start_ms = sub.start.max(0) as u64;
        let end_ms = sub.end.max(0) as u64;
        let raw_text = sub.plaintext();
        let cleaned = clean_subtitle_text(&raw_text);
        if cleaned.is_empty() {
            continue;
        }
        cues.push(SubtitleCue {
            index: idx,
            start_ms,
            end_ms,
            text: cleaned,
        });
    }

    // Fill missing end_ms (e.g. LRC) with next cue's start_ms or +5s
    for i in 0..cues.len() {
        if cues[i].end_ms <= cues[i].start_ms {
            cues[i].end_ms = if i + 1 < cues.len() {
                cues[i + 1].start_ms
            } else {
                cues[i].start_ms + 5_000
            };
        }
    }

    // Re-index cleanly
    for (i, cue) in cues.iter_mut().enumerate() {
        cue.index = i;
    }

    Ok(cues)
}

/// Strip residual HTML (`<i>`, `<font ...>`) and ASS (`{\an8}`) tags and normalize newlines.
fn clean_subtitle_text(input: &str) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut in_angle = false;
    let mut in_brace = false;

    for ch in normalized.chars() {
        match ch {
            '<' => in_angle = true,
            '>' if in_angle => in_angle = false,
            '{' => in_brace = true,
            '}' if in_brace => in_brace = false,
            _ if !in_angle && !in_brace => out.push(ch),
            _ => {}
        }
    }

    out.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Auto-discover a matching subtitle file alongside an audio file.
/// Checks `<stem>.srt`, `<stem>.zh.srt`, `<stem>.en.srt`, `<stem>.vtt`, `<stem>.lrc`, `<stem>.ass`.
pub fn find_matching_subtitle(audio_path: &Path) -> Option<PathBuf> {
    let parent = audio_path.parent()?;
    let stem = audio_path.file_stem()?.to_string_lossy();

    let candidates = [
        format!("{stem}.srt"),
        format!("{stem}.zh.srt"),
        format!("{stem}.en.srt"),
        format!("{stem}.vtt"),
        format!("{stem}.lrc"),
        format!("{stem}.ass"),
    ];

    for name in candidates {
        let candidate = parent.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}
