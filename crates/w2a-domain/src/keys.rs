//! Phase 4 : touches envoyées à l'appareil pendant `verify --keys`, pour éprouver
//! les programmes interactifs (TUI, invites).
//!
//! Les actions finissent dans `adb shell input …`, c'est-à-dire dans un shell distant :
//! le texte libre est donc limité à une liste blanche de caractères sans
//! signification pour le shell. Tout le reste est refusé, jamais échappé « au mieux ».

use crate::error::{Result, W2aError};
use serde::{Deserialize, Serialize};

pub const MAX_ACTIONS: usize = 100;
pub const MAX_TEXT_LEN: usize = 200;
pub const MAX_WAIT_MS: u32 = 10_000;

/// Une action de saisie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAction {
    /// Code de touche Android (`KeyEvent.KEYCODE_*`).
    Key { name: String, code: u32 },
    /// Texte tapé caractère par caractère (liste blanche, voir `is_safe_text_char`).
    Text(String),
    /// Capture d'écran à cet instant.
    Shot,
    /// Pause, en millisecondes.
    Wait(u32),
}

/// Touches nommées : nom accepté → `KeyEvent.KEYCODE_*`.
const NAMED: &[(&str, u32)] = &[
    ("UP", 19),
    ("DOWN", 20),
    ("LEFT", 21),
    ("RIGHT", 22),
    ("ENTER", 66),
    ("TAB", 61),
    ("SPACE", 62),
    ("BACKSPACE", 67),
    ("DEL", 112),
    ("ESC", 111),
    ("HOME", 122),
    ("END", 123),
    ("PAGEUP", 92),
    ("PAGEDOWN", 93),
];

/// Caractères autorisés dans un texte : aucun n'a de sens pour `sh`.
pub fn is_safe_text_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ',' | ':' | '=' | '/' | '+' | '@')
}

/// Analyse une suite de jetons : `UP`, `ENTER`, `SHOT`, `WAIT:500`, `text:abc`, ou
/// un texte simple (`q`, `hello`). Les noms de touches sont insensibles à la casse ;
/// un texte qui ressemble à un nom de touche s'écrit `text:up`.
pub fn parse_keys(tokens: &[String]) -> Result<Vec<KeyAction>> {
    if tokens.len() > MAX_ACTIONS {
        return Err(invalid(format!(
            "too many key actions ({} > {MAX_ACTIONS})",
            tokens.len()
        )));
    }
    tokens.iter().map(|t| parse_one(t.trim())).collect()
}

fn parse_one(tok: &str) -> Result<KeyAction> {
    if tok.is_empty() {
        return Err(invalid("empty key token".into()));
    }
    let upper = tok.to_ascii_uppercase();
    if upper == "SHOT" {
        return Ok(KeyAction::Shot);
    }
    if let Some(ms) = upper.strip_prefix("WAIT:") {
        let ms: u32 = ms
            .parse()
            .map_err(|_| invalid(format!("invalid wait '{tok}' (WAIT:<ms>)")))?;
        if ms > MAX_WAIT_MS {
            return Err(invalid(format!("wait {ms} ms exceeds {MAX_WAIT_MS} ms")));
        }
        return Ok(KeyAction::Wait(ms));
    }
    if let Some(&(name, code)) = NAMED.iter().find(|(n, _)| *n == upper) {
        return Ok(KeyAction::Key {
            name: name.into(),
            code,
        });
    }
    let text = tok
        .strip_prefix("text:")
        .or_else(|| tok.strip_prefix("TEXT:"))
        .unwrap_or(tok);
    if text.is_empty() || text.chars().count() > MAX_TEXT_LEN {
        return Err(invalid(format!(
            "text must have 1 to {MAX_TEXT_LEN} characters"
        )));
    }
    if let Some(bad) = text.chars().find(|c| !is_safe_text_char(*c)) {
        return Err(invalid(format!(
            "character {bad:?} is not allowed in key text (letters, digits, - _ . , : = / + @); \
      use named keys such as SPACE or ENTER"
        )));
    }
    Ok(KeyAction::Text(text.into()))
}

fn invalid(msg: String) -> W2aError {
    W2aError::InvalidPlan(format!("--keys: {msg}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(t: &[&str]) -> Result<Vec<KeyAction>> {
        parse_keys(&t.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn named_keys_text_shot_wait() {
        let a = p(&["up", "UP", "SHOT", "wait:250", "q", "text:down", "ENTER"]).unwrap();
        assert_eq!(
            a[0],
            KeyAction::Key {
                name: "UP".into(),
                code: 19
            }
        );
        assert_eq!(a[1], a[0]);
        assert_eq!(a[2], KeyAction::Shot);
        assert_eq!(a[3], KeyAction::Wait(250));
        assert_eq!(a[4], KeyAction::Text("q".into()));
        assert_eq!(a[5], KeyAction::Text("down".into()));
        assert!(matches!(a[6], KeyAction::Key { code: 66, .. }));
    }

    #[test]
    fn shell_metacharacters_are_rejected() {
        for bad in [
            "a;reboot", "$(id)", "`id`", "a b", "x|y", "a&b", "'", "\"", "a>b", "é", "\\", "*",
        ] {
            let e = p(&[bad]).unwrap_err();
            assert_eq!(e.code(), "INVALID_PLAN", "{bad}");
        }
    }

    #[test]
    fn limits() {
        assert!(p(&[""]).is_err());
        assert!(p(&["WAIT:abc"]).is_err());
        assert!(p(&["WAIT:10001"]).is_err());
        assert!(p(&["WAIT:10000"]).is_ok());
        let long = "a".repeat(MAX_TEXT_LEN + 1);
        assert!(p(&[long.as_str()]).is_err());
        let many: Vec<String> = (0..=MAX_ACTIONS).map(|_| "q".to_string()).collect();
        assert!(parse_keys(&many).is_err());
    }
}
