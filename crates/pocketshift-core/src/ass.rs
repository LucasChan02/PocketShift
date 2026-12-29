//! Adjusting ASS and SSA scripts for a small screen.
//!
//! Dialogue styles are resized so that the main one matches the chosen size.
//! Positioned text (signs) keeps the size its author gave it. A font that is
//! missing, or lacks the characters it must draw, is replaced.

use std::collections::{HashMap, HashSet};

/// The script height the size setting is expressed in, as FFmpeg uses for
/// plain-text subtitles.
const UNITS: f64 = 288.0;

struct Style {
    line: usize,
    fields: Vec<String>,
}

struct Event {
    line: usize,
    /// Fields before the text, then the text.
    fields: Vec<String>,
    style: String,
    positioned: bool,
    visible: String,
}

/// Column names of a `Format:` line, lower case.
fn format(line: &str) -> Vec<String> {
    line.split(',')
        .map(|field| field.trim().to_lowercase())
        .collect()
}

fn column(names: &[String], name: &str) -> Option<usize> {
    names.iter().position(|n| n == name)
}

/// The override blocks `{…}` of an event, and the text that is shown.
fn split_text(text: &str) -> (bool, String) {
    let mut positioned = false;
    let mut visible = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        visible.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            rest = &rest[open..];
            break;
        };
        let block = &rest[open + 1..open + close];
        positioned |= block.split('\\').skip(1).any(|tag| {
            tag.starts_with("pos(")
                || tag.starts_with("move(")
                || tag.starts_with("org(")
                // Vector drawing: \p1 and up.
                || tag
                    .strip_prefix('p')
                    .is_some_and(|n| n.starts_with(|c: char| ('1'..='9').contains(&c)))
        });
        rest = &rest[open + close + 1..];
    }
    visible.push_str(rest);
    let visible = visible
        .replace("\\N", " ")
        .replace("\\n", " ")
        .replace("\\h", " ");
    (positioned, visible)
}

fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Characters that need a font with Chinese, Japanese or Korean glyphs.
fn cjk(text: &str) -> String {
    let mut seen = HashSet::new();
    text.chars()
        .filter(|&c| c >= '\u{2E80}' && seen.insert(c))
        .collect()
}

/// Scales `\fs` sizes and replaces unusable `\fn` fonts inside override blocks.
fn rewrite_tags(
    text: &str,
    factor: Option<f64>,
    chars: &str,
    fallback: Option<&str>,
    usable: &mut dyn FnMut(&str, &str) -> bool,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for piece in text.split_inclusive(['{', '}', '\\']) {
        let (body, mark) = match piece.chars().last() {
            Some(c @ ('{' | '}' | '\\')) => (&piece[..piece.len() - 1], Some(c)),
            _ => (piece, None),
        };
        let after_backslash = inside && out.ends_with('\\');
        let mut body = body.to_owned();
        if after_backslash {
            if let (Some(rest), Some(factor)) = (body.strip_prefix("fs"), factor) {
                let digits = rest
                    .find(|c: char| !c.is_ascii_digit() && c != '.')
                    .unwrap_or(rest.len());
                if let Ok(size) = rest[..digits].parse::<f64>() {
                    body = format!("fs{}{}", number(size * factor), &rest[digits..]);
                }
            } else if let (Some(name), Some(fallback)) = (body.strip_prefix("fn"), fallback)
                && !name.trim().is_empty()
                && !usable(name.trim(), chars)
            {
                body = format!("fn{fallback}");
            }
        }
        out.push_str(&body);
        if let Some(mark) = mark {
            out.push(mark);
            match mark {
                '{' => inside = true,
                '}' => inside = false,
                _ => {}
            }
        }
    }
    out
}

/// Rewrites `script`. `size` is the dialogue size on a 288-line script.
/// `usable(font, characters)` says whether a font exists and has them all.
pub fn restyle(
    script: &str,
    size: u32,
    fallback: Option<&str>,
    usable: &mut dyn FnMut(&str, &str) -> bool,
) -> String {
    let script = script.strip_prefix('\u{feff}').unwrap_or(script);
    let mut lines: Vec<String> = script.lines().map(str::to_owned).collect();
    let (mut width, mut height, mut scaled_border) = (None, None, false);
    let mut section = String::new();
    let (mut style_format, mut event_format) = (Vec::new(), Vec::new());
    let mut styles: Vec<Style> = Vec::new();
    let mut events: Vec<Event> = Vec::new();

    for (line, text) in lines.iter().enumerate() {
        let text = text.trim_start();
        if text.starts_with('[') {
            section = text.trim_end().to_lowercase();
            continue;
        }
        let Some((key, value)) = text.split_once(':') else {
            continue;
        };
        let value = value.trim_start();
        match (section.as_str(), key.trim().to_lowercase().as_str()) {
            ("[script info]", "playresx") => width = value.trim().parse::<f64>().ok(),
            ("[script info]", "playresy") => height = value.trim().parse::<f64>().ok(),
            ("[script info]", "scaledborderandshadow") => {
                scaled_border = value.trim().eq_ignore_ascii_case("yes");
            }
            ("[v4+ styles]" | "[v4 styles]", "format") => style_format = format(value),
            ("[v4+ styles]" | "[v4 styles]", "style") if !style_format.is_empty() => {
                let fields: Vec<String> = value.split(',').map(str::to_owned).collect();
                if fields.len() == style_format.len() {
                    styles.push(Style { line, fields });
                }
            }
            ("[events]", "format") => event_format = format(value),
            ("[events]", "dialogue") if !event_format.is_empty() => {
                let fields: Vec<String> = value
                    .splitn(event_format.len(), ',')
                    .map(str::to_owned)
                    .collect();
                if fields.len() != event_format.len() {
                    continue;
                }
                let style = column(&event_format, "style")
                    .map(|i| fields[i].trim().trim_start_matches('*').to_owned())
                    .unwrap_or_default();
                let (positioned, visible) = split_text(fields.last().map_or("", String::as_str));
                events.push(Event {
                    line,
                    fields,
                    style,
                    positioned,
                    visible,
                });
            }
            _ => {}
        }
    }

    let (Some(name_at), Some(font_at), Some(size_at)) = (
        column(&style_format, "name"),
        column(&style_format, "fontname"),
        column(&style_format, "fontsize"),
    ) else {
        return script.to_owned();
    };
    let height = height.unwrap_or_else(|| match width {
        Some(1280.0) => 1024.0,
        Some(width) => width * 3.0 / 4.0,
        None => UNITS,
    });
    let known: HashSet<String> = styles
        .iter()
        .map(|s| s.fields[name_at].trim().to_owned())
        .collect();
    // libass draws an unknown style name with the Default style.
    let style_of = |event: &Event| {
        if known.contains(&event.style) {
            event.style.clone()
        } else {
            "Default".to_owned()
        }
    };

    let mut spoken: HashMap<String, usize> = HashMap::new();
    let mut characters: HashMap<String, String> = HashMap::new();
    for event in &events {
        let style = style_of(event);
        characters
            .entry(style.clone())
            .or_default()
            .push_str(&event.visible);
        if !event.positioned && !event.visible.trim().is_empty() {
            *spoken.entry(style).or_default() += event.visible.chars().count();
        }
    }

    // The style with most dialogue text sets the scale for all of them.
    let factor = styles
        .iter()
        .filter_map(|style| {
            let count = *spoken.get(style.fields[name_at].trim())?;
            let size: f64 = style.fields[size_at].trim().parse().ok()?;
            (size > 0.0).then_some((count, size))
        })
        .max_by_key(|(count, _)| *count)
        .map(|(_, main)| (f64::from(size) * height / UNITS / main).clamp(0.25, 6.0));

    for style in &mut styles {
        let name = style.fields[name_at].trim().to_owned();
        if let (Some(factor), true) = (factor, spoken.contains_key(&name)) {
            let mut scale = |at: Option<usize>| {
                if let Some(at) = at
                    && let Ok(value) = style.fields[at].trim().parse::<f64>()
                {
                    style.fields[at] = number(value * factor);
                }
            };
            scale(Some(size_at));
            // Unscaled borders are in screen pixels and already right.
            if scaled_border {
                scale(column(&style_format, "outline"));
                scale(column(&style_format, "shadow"));
            }
        }
        let font = style.fields[font_at].trim().to_owned();
        let chars = cjk(characters.get(&name).map_or("", String::as_str));
        if let Some(fallback) = fallback
            && characters.contains_key(&name)
            && !usable(&font, &chars)
        {
            style.fields[font_at] = fallback.to_owned();
        }
        lines[style.line] = format!("Style: {}", style.fields.join(","));
    }

    for event in &mut events {
        let dialogue = !event.positioned && spoken.contains_key(&style_of(event));
        let chars = cjk(&event.visible);
        let Some(text) = event.fields.last_mut() else {
            continue;
        };
        let rewritten = rewrite_tags(text, factor.filter(|_| dialogue), &chars, fallback, usable);
        if rewritten != *text {
            *text = rewritten;
            lines[event.line] = format!("Dialogue: {}", event.fields.join(","));
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "\u{feff}[Script Info]
PlayResX: 1920
PlayResY: 1080
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, Outline, Shadow
Style: Default,Missing Font,60,3,0
Style: Top,Arial,48,3,0
Style: Sign,Arial,40,2,0

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:02.00,Default,,0,0,0,,這是一句很長的台詞, with a comma
Dialogue: 0,0:00:00.00,0:00:02.00,Top,,0,0,0,,{\\fs72\\fscx110}Note{\\fnAlso Missing}字
Dialogue: 0,0:00:00.00,0:00:02.00,Sign,,0,0,0,,{\\pos(10,20)\\fs30}招牌
";

    fn run(size: u32) -> String {
        // Arial exists but has no Chinese; the other names don't exist.
        restyle(SCRIPT, size, Some("Noto TC"), &mut |font, chars| {
            font == "Arial" && chars.is_empty()
        })
    }

    #[test]
    fn resizes_dialogue_but_not_signs() {
        // 26 on a 288-line script is 97.5 on a 1080-line one.
        let out = run(26);
        assert!(
            out.contains("Style: Default,Noto TC,97.5,4.88,0\n"),
            "{out}"
        );
        assert!(out.contains("Style: Top,Noto TC,78,4.88,0\n"), "{out}");
        assert!(out.contains("Style: Sign,Noto TC,40,2,0\n"), "{out}");
        assert!(
            out.contains("{\\fs117\\fscx110}Note{\\fnNoto TC}字"),
            "{out}"
        );
        assert!(out.contains("{\\pos(10,20)\\fs30}招牌"), "{out}");
        assert!(out.contains("這是一句很長的台詞, with a comma"), "{out}");
    }

    #[test]
    fn keeps_a_font_that_has_the_characters() {
        let out = restyle(SCRIPT, 22, Some("Noto TC"), &mut |_, _| true);
        assert!(out.contains("Style: Default,Missing Font,82.5,"), "{out}");
        assert!(out.contains("{\\fnAlso Missing}"), "{out}");
    }

    #[test]
    fn leaves_text_that_is_not_a_script_alone() {
        assert_eq!(restyle("hello\n", 26, None, &mut |_, _| false), "hello\n");
    }
}
