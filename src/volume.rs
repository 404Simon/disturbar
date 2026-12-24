use crate::font;

const SINK_LABEL_CHARS: usize = 8;
const SPEAKER_MARKERS: [&str; 4] = ["speaker", "built-in", "built in", "analog stereo"];

#[derive(Debug, PartialEq)]
pub struct Volume {
    percent: u32,
    muted: bool,
}

impl Volume {
    pub fn parse(output: &str) -> Option<Self> {
        let mut words = output.strip_prefix("Volume:")?.split_whitespace();
        let level: f64 = words.next()?.parse().ok()?;
        Some(Self {
            percent: (level * 100.0).round() as u32,
            muted: words.next() == Some("[MUTED]"),
        })
    }
}

pub fn parse_sink(output: &str) -> Option<String> {
    let description = output
        .lines()
        .find_map(|line| line.split_once("node.description = \""))?
        .1
        .trim_end_matches('"');
    let lowercase = description.to_lowercase();
    if lowercase.contains("airpods") {
        return Some("Pods".to_owned());
    }
    if SPEAKER_MARKERS
        .iter()
        .any(|marker| lowercase.contains(marker))
    {
        return Some("SPEAKER".to_owned());
    }
    Some(
        font::printable(description)
            .chars()
            .take(SINK_LABEL_CHARS)
            .collect(),
    )
}

pub fn label(volume: Option<&Volume>, sink: Option<&str>, detail: bool) -> String {
    let prefix = if volume.is_some_and(|volume| volume.muted) {
        "VOL MUT"
    } else {
        "VOL"
    };
    if detail {
        format!("{prefix} {}", sink.unwrap_or("--"))
    } else {
        match volume {
            Some(volume) => format!("{prefix} {}%", volume.percent),
            None => format!("{prefix} --%"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Volume, label, parse_sink};

    #[test]
    fn labels_volume_and_mute_state() {
        let label = |output| label(Volume::parse(output).as_ref(), None, false);
        assert_eq!(label("Volume: 0.37\n"), "VOL 37%");
        assert_eq!(label("Volume: 0.37 [MUTED]\n"), "VOL MUT 37%");
        assert_eq!(label(""), "VOL --%");
    }

    #[test]
    fn detail_shows_sink_and_mute_state() {
        let muted = Volume::parse("Volume: 0.37 [MUTED]");
        assert_eq!(label(muted.as_ref(), Some("Pods"), true), "VOL MUT Pods");
        assert_eq!(label(None, None, true), "VOL --");
    }

    #[test]
    fn shortens_sink_descriptions() {
        let sink = |name| {
            parse_sink(&format!(
                "id 48, type PipeWire:Interface:Node\n  \
                 device.profile.description = \"Analog Stereo\"\n  \
                 * node.description = \"{name}\"\n"
            ))
        };
        assert_eq!(sink("AirPods Pro").as_deref(), Some("Pods"));
        assert_eq!(
            sink("Built-in Audio Analog Stereo").as_deref(),
            Some("SPEAKER")
        );
        assert_eq!(sink("USB Headset").as_deref(), Some("USB Head"));
        assert_eq!(parse_sink(""), None);
    }
}
