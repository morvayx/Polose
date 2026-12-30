use anyhow::{bail, Context, Result};
use std::path::Path;

#[derive(Default)]
pub struct Settings {
    pub indent: Option<u8>,
    pub line_ending: Option<String>,
    pub color: Option<String>,
    pub exclude: Vec<String>,
}
pub fn load(path: &Path) -> Result<Settings> {
    let text = crate::input::read(path)?;
    let value: serde_json::Value =
        serde_json::from_str(&text).context("invalid JSON configuration")?;
    let object = value
        .as_object()
        .context("configuration must be a JSON object")?;
    for key in object.keys() {
        if !matches!(key.as_str(), "indent" | "line_ending" | "color" | "exclude") {
            bail!("unknown configuration key {key}");
        }
    }
    let mut settings = Settings::default();
    if let Some(value) = object.get("indent") {
        let n = value
            .as_u64()
            .filter(|n| (1..=8).contains(n))
            .context("config indent must be from 1 to 8")?;
        settings.indent = Some(n as u8);
    }
    for (key, dest, options) in [
        (
            "line_ending",
            &mut settings.line_ending,
            ["preserve", "lf", "crlf"],
        ),
        ("color", &mut settings.color, ["auto", "always", "never"]),
    ] {
        if let Some(value) = object.get(key) {
            let text = value
                .as_str()
                .filter(|s| options.contains(s))
                .with_context(|| format!("invalid config {key}"))?;
            *dest = Some(text.into());
        }
    }
    if let Some(value) = object.get("exclude") {
        for item in value
            .as_array()
            .context("config exclude must be an array of names")?
        {
            settings.exclude.push(
                crate::parse_exclusion(item.as_str().context("config exclusions must be strings")?)
                    .map_err(anyhow::Error::msg)?,
            );
        }
    }
    Ok(settings)
}
