//! Reads the palette of a local CSS theme selected by an earlier version.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui_kit::Hsla;

use crate::theme::{best_contrast_ink, rgb_to_hsla};

/// Maximum accepted `.css` theme file size (256 KiB).
const MAX_THEME_BYTES: usize = 256 * 1024;

/// Parsed CSS theme ready to paint onto the live GPUI [`Theme`](gpui_kit::component::Theme).
#[derive(Debug, Clone)]
pub struct CssTheme {
    pub name: String,
    pub is_light: bool,
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub border: Hsla,
    pub muted: Hsla,
    pub muted_fg: Hsla,
    pub fg: Hsla,
    pub accent: Hsla,
    pub accent_fg: Hsla,
    pub danger: Option<Hsla>,
}

/// `<config_dir>/openmouse/themes`.
fn themes_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|c| c.join("openmouse").join("themes"))
}

/// Sanitizes a theme id into a safe lowercase filename stem (`a-z`, `0-9`, `-`, `_`).
fn sanitize_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "custom-theme".to_string()
    } else {
        trimmed
    }
}

/// Parses a CSS custom-property theme file into a [`CssTheme`].
fn parse_css_theme(id: &str, css: &str) -> Result<CssTheme, String> {
    if css.len() > MAX_THEME_BYTES {
        return Err("Theme file is too large (max 256 KB).".to_string());
    }
    let meta = parse_metadata_comments(css);
    let vars = parse_css_variables(css);
    if vars.is_empty() {
        return Err("No CSS custom properties (`--bg`, `--accent`, etc.) found.".to_string());
    }

    let is_light = meta
        .get("mode")
        .map(|m| m.eq_ignore_ascii_case("light"))
        .unwrap_or(false);

    // Base fallback shell (matches Matt dark / Matt light in `theme.rs`).
    let (def_bg, def_sidebar, def_border, def_muted, def_muted_fg, def_fg, def_accent) = if is_light {
        (
            rgb_to_hsla((247, 247, 244)),
            rgb_to_hsla((239, 239, 234)),
            rgb_to_hsla((220, 220, 214)),
            rgb_to_hsla((228, 228, 223)),
            rgb_to_hsla((115, 115, 112)),
            rgb_to_hsla((20, 20, 20)),
            rgb_to_hsla((47, 158, 90)),
        )
    } else {
        (
            rgb_to_hsla((13, 13, 15)),
            rgb_to_hsla((13, 13, 15)),
            rgb_to_hsla((41, 41, 45)),
            rgb_to_hsla((28, 28, 32)),
            rgb_to_hsla((133, 133, 138)),
            rgb_to_hsla((247, 247, 247)),
            rgb_to_hsla((93, 222, 137)),
        )
    };

    let pick = |keys: &[&str]| -> Option<Hsla> {
        for &k in keys {
            if let Some(val) = vars.get(k) {
                if let Some(color) = parse_css_color(val) {
                    return Some(color);
                }
            }
        }
        None
    };

    let bg = pick(&["bg", "background", "ink"]).unwrap_or(def_bg);
    let sidebar = pick(&["sidebar", "titlebar", "title-bar"]).unwrap_or(bg);
    let border = pick(&["border", "line"]).unwrap_or(def_border);
    let muted = pick(&["muted", "surface", "card"]).unwrap_or(def_muted);
    let muted_fg = pick(&["muted-fg", "muted-foreground", "faint", "subtext"]).unwrap_or(def_muted_fg);
    let fg = pick(&["fg", "foreground", "text"]).unwrap_or(def_fg);
    let accent = pick(&["accent", "primary"]).unwrap_or(def_accent);
    let accent_fg = pick(&["accent-fg", "accent-foreground", "primary-fg", "primary-foreground"])
        .unwrap_or_else(|| best_contrast_ink(accent));
    let danger = pick(&["danger", "error", "red"]);

    // If `--sidebar` wasn't explicitly set and `--bg` wasn't either, keep `def_sidebar`.
    let sidebar = if pick(&["sidebar", "titlebar", "title-bar"]).is_none()
        && pick(&["bg", "background", "ink"]).is_none()
    {
        def_sidebar
    } else {
        sidebar
    };

    let id = sanitize_id(id);
    let name = meta.get("name").cloned().unwrap_or_else(|| title_case_id(&id));
    Ok(CssTheme {
        name,
        is_light,
        bg,
        sidebar,
        border,
        muted,
        muted_fg,
        fg,
        accent,
        accent_fg,
        danger,
    })
}

fn title_case_id(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extracts `@key: value` pairs from `/* ... */` block comments.
fn parse_metadata_comments(css: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find("*/") else { break };
        let comment = &rest[..end];
        for line in comment.lines() {
            let trimmed = line.trim().trim_start_matches('*').trim();
            if let Some(after_at) = trimmed.strip_prefix('@') {
                if let Some((k, v)) = after_at.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().to_string();
                    if !key.is_empty() && !val.is_empty() {
                        map.entry(key).or_insert(val);
                    }
                }
            }
        }
        rest = &rest[end + 2..];
    }
    map
}

/// Strips `/* ... */` comments and extracts `--name: value;` declarations.
fn parse_css_variables(css: &str) -> HashMap<String, String> {
    let mut stripped = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        stripped.push_str(&rest[..start]);
        rest = &rest[start + 2..];
        match rest.find("*/") {
            Some(end) => rest = &rest[end + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    stripped.push_str(rest);

    let mut vars = HashMap::new();
    for segment in stripped.split([';', '{', '}']) {
        let trimmed = segment.trim();
        let Some(after_dashes) = trimmed.strip_prefix("--") else {
            continue;
        };
        let Some((name, val)) = after_dashes.split_once(':') else {
            continue;
        };
        let key = name.trim().to_ascii_lowercase();
        let key = key.strip_prefix("om-").unwrap_or(&key).to_string();
        let value = val.trim().trim_end_matches("!important").trim().to_string();
        if !key.is_empty() && !value.is_empty() {
            vars.insert(key, value);
        }
    }
    vars
}

/// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, `rgba(...)`, `hsl(...)`, `hsla(...)`.
fn parse_css_color(raw: &str) -> Option<Hsla> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.is_ascii() {
            return None;
        }
        let (r, g, b, a) = match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                (r, g, b, 1.0_f32)
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                (r, g, b, 1.0_f32)
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()? as f32 / 255.0;
                (r, g, b, a)
            }
            _ => return None,
        };
        let mut color = rgb_to_hsla((r, g, b));
        color.a = a.clamp(0.0, 1.0);
        return Some(color);
    }

    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split([',', '/']).flat_map(|p| p.split_whitespace()).filter(|p| !p.is_empty()).collect();
        if parts.len() < 3 {
            return None;
        }
        let r = parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8;
        let g = parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8;
        let b = parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0).round() as u8;
        let a = parts
            .get(3)
            .and_then(|v| parse_alpha(v))
            .unwrap_or(1.0);
        let mut color = rgb_to_hsla((r, g, b));
        color.a = a;
        return Some(color);
    }

    if let Some(inner) = lower
        .strip_prefix("hsla(")
        .or_else(|| lower.strip_prefix("hsl("))
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split([',', '/']).flat_map(|p| p.split_whitespace()).filter(|p| !p.is_empty()).collect();
        if parts.len() < 3 {
            return None;
        }
        let h = parts[0].trim_end_matches("deg").parse::<f32>().ok()?.rem_euclid(360.0) / 360.0;
        let s = parts[1].trim_end_matches('%').parse::<f32>().ok()?.clamp(0.0, 100.0) / 100.0;
        let l = parts[2].trim_end_matches('%').parse::<f32>().ok()?.clamp(0.0, 100.0) / 100.0;
        let a = parts
            .get(3)
            .and_then(|v| parse_alpha(v))
            .unwrap_or(1.0);
        return Some(Hsla { h, s, l, a });
    }

    None
}

fn parse_alpha(raw: &str) -> Option<f32> {
    if let Some(pct) = raw.strip_suffix('%') {
        Some((pct.parse::<f32>().ok()? / 100.0).clamp(0.0, 1.0))
    } else {
        Some(raw.parse::<f32>().ok()?.clamp(0.0, 1.0))
    }
}

/// Loads one installed theme by its sanitized id.
pub fn load_installed_theme(id: &str) -> Option<CssTheme> {
    let dir = themes_dir()?;
    let path = dir.join(format!("{}.css", sanitize_id(id)));
    let css = std::fs::read_to_string(&path).ok()?;
    parse_css_theme(id, &css).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_metadata_and_css_colors() {
        let css = "/* @name: Local Palette\n * @mode: light\n */ :root { --bg: #fff; --danger: #f00; }";
        let theme = parse_css_theme("local-palette", css).unwrap();
        assert_eq!(theme.name, "Local Palette");
        assert!(theme.is_light);
        assert_eq!(theme.bg, rgb_to_hsla((255, 255, 255)));
        assert!(theme.danger.is_some());
    }

    #[test]
    fn parses_hex_rgb_and_hsl_formats() {
        assert!(parse_css_color("#fff").is_some());
        assert!(parse_css_color("#5dde89").is_some());
        assert!(parse_css_color("#5dde8980").is_some_and(|c| (c.a - 0.5).abs() < 0.02));
        assert!(parse_css_color("rgb(93, 222, 137)").is_some());
        assert!(parse_css_color("rgba(93, 222, 137, 0.5)").is_some_and(|c| (c.a - 0.5).abs() < 0.01));
        assert!(parse_css_color("hsl(140, 66%, 62%)").is_some());
        assert!(parse_css_color("not-a-color").is_none());
    }
}
