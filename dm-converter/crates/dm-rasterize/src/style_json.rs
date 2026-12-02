use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

use crate::core::{ArchiveInfo, Result};

pub const TILE_PREFIX: &str = "dm-input:///";

pub fn prepare(style: &str, info: &ArchiveInfo) -> Result<Value> {
    let mut style: Value = serde_json::from_str(style)?;
    let sources = style
        .get_mut("sources")
        .and_then(Value::as_object_mut)
        .ok_or("style requires sources")?;
    if sources.len() != 1 {
        return Err("style must contain one DM vector source".into());
    }
    let source = sources.values_mut().next().ok_or("missing DM source")?;
    if source["type"] != "vector" {
        return Err("DM source must be a vector source".into());
    }
    source
        .as_object_mut()
        .ok_or("invalid DM source")?
        .remove("url");
    source["tiles"] = json!([format!("{TILE_PREFIX}{{z}}/{{x}}/{{y}}")]);
    source["scheme"] = json!("xyz");
    source["minzoom"] = json!(info.min_zoom);
    source["maxzoom"] = json!(info.max_zoom);
    let layers = style
        .get_mut("layers")
        .and_then(Value::as_array_mut)
        .ok_or("style requires layers")?;
    layers.retain(|layer| layer["type"] != "background");
    Ok(style)
}

pub struct ZoomStyles {
    all: String,
    by_zoom: BTreeMap<u8, String>,
}

impl ZoomStyles {
    pub fn new(style: &Value, zooms: impl IntoIterator<Item = u8>) -> Self {
        let layers = style["layers"]
            .as_array()
            .expect("prepared style has layers");
        let all = style.to_string();
        let mut ids = HashSet::new();
        // References and duplicate layer IDs can make a hidden layer relevant
        // to another layer. Keep those styles intact.
        let can_filter = layers.len() < usize::from(u16::MAX)
            && layers.iter().all(|layer| {
                layer.get("ref").is_none() && layer["id"].as_str().is_some_and(|id| ids.insert(id))
            });
        let mut by_zoom = BTreeMap::new();
        if can_filter {
            for zoom in zooms {
                by_zoom.entry(zoom).or_insert_with(|| {
                    // With 512px tiles, the pinned renderer evaluates the XYZ
                    // zoom directly, clamped to its default maximum of 22.
                    let zoom = f64::from(zoom.min(22));
                    let mut filtered = style.clone();
                    filtered["layers"] = Value::Array(
                        layers
                            .iter()
                            .filter(|layer| {
                                zoom >= layer["minzoom"].as_f64().unwrap_or(f64::NEG_INFINITY)
                                    && zoom < layer["maxzoom"].as_f64().unwrap_or(f64::INFINITY)
                            })
                            .cloned()
                            .collect(),
                    );
                    filtered.to_string()
                });
            }
        }
        Self { all, by_zoom }
    }

    pub fn for_zoom(&self, zoom: u8) -> &str {
        self.by_zoom.get(&zoom).unwrap_or(&self.all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_styles_preserve_order_and_use_exclusive_maxzoom() {
        let style = json!({
            "layers": [
                {"id": "first"},
                {"id": "low", "maxzoom": 17},
                {"id": "high", "minzoom": 17},
                {"id": "last"}
            ]
        });
        let styles = ZoomStyles::new(&style, [16, 17, 17]);
        let ids = |zoom| {
            serde_json::from_str::<Value>(styles.for_zoom(zoom)).unwrap()["layers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|layer| layer["id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(16), ["first", "low", "last"]);
        assert_eq!(ids(17), ["first", "high", "last"]);
    }

    #[test]
    fn zoom_styles_keep_unfiltered_layers_when_ids_may_be_referenced() {
        for style in [
            json!({"layers": [{"id": "low", "maxzoom": 17}, {"id": "ref", "ref": "low"}]}),
            json!({"layers": [{"id": "duplicate", "maxzoom": 17}, {"id": "duplicate"}]}),
        ] {
            let styles = ZoomStyles::new(&style, [17]);
            assert_eq!(styles.for_zoom(17), style.to_string());
        }
    }
}
