use serde::Deserialize;

use crate::font;

#[derive(Deserialize)]
struct MukkeStatus {
    title: Option<String>,
    artist: Option<String>,
}

pub fn parse(output: &str) -> Option<String> {
    let status: MukkeStatus = serde_json::from_str(output).ok()?;
    let parts: Vec<String> = [status.artist, status.title]
        .into_iter()
        .flatten()
        .map(|part| font::printable(&part))
        .filter(|part| !part.is_empty())
        .collect();
    Some(parts.join(" - "))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn joins_artist_and_title() {
        let output = r#"{"playback":{"playing":true},"title":"Bad Boy","artist":"No Hero, Cascada","album":null}"#;
        assert_eq!(parse(output).as_deref(), Some("No Hero, Cascada - Bad Boy"));
    }

    #[test]
    fn omits_missing_parts() {
        assert_eq!(
            parse(r#"{"title":"Bad Boy","artist":null}"#).as_deref(),
            Some("Bad Boy")
        );
        assert_eq!(
            parse(r#"{"title":null,"artist":null}"#).as_deref(),
            Some("")
        );
    }

    #[test]
    fn stopped_daemon_has_no_song() {
        assert_eq!(parse(""), None);
    }
}
