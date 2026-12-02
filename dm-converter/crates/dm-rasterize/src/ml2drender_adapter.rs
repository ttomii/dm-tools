use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use ml2drender::{Renderer, View};

use crate::core::{MARGIN, RenderTiming, Result, SIZE, Tile};
use crate::filesystem::read_asset;
use crate::pmtiles_archive::Input;
use crate::style_json::TILE_PREFIX;

pub struct Assets {
    root: PathBuf,
    files: RwLock<HashMap<String, Arc<[u8]>>>,
}

impl Assets {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            files: RwLock::default(),
        }
    }

    fn load(&self, url: &str) -> Result<Arc<[u8]>> {
        if let Some(bytes) = self.files.read().unwrap().get(url) {
            return Ok(Arc::clone(bytes));
        }
        let mut files = self.files.write().unwrap();
        if let Some(bytes) = files.get(url) {
            return Ok(Arc::clone(bytes));
        }
        let bytes: Arc<[u8]> = read_asset(&self.root, url)?.into();
        files.insert(url.to_owned(), Arc::clone(&bytes));
        Ok(bytes)
    }
}

fn parse_tile(url: &str) -> Result<Tile> {
    let mut parts = url.split('/');
    let [Some(z), Some(x), Some(y), None] =
        [parts.next(), parts.next(), parts.next(), parts.next()]
    else {
        return Err(format!("invalid tile URL: {url}").into());
    };
    Ok(Tile {
        z: z.parse()?,
        x: x.parse()?,
        y: y.parse()?,
    })
}

fn tile_view(tile: Tile) -> View {
    let mut view = View::tile(tile.z, tile.x, tile.y, SIZE);
    view.margin = MARGIN;
    view
}

pub fn new_renderer(style: &str, tile: Tile) -> Result<Renderer> {
    Ok(Renderer::new(style, tile_view(tile)).map_err(|error| error.to_string())?)
}

pub fn render(
    renderer: &mut Renderer,
    input: &Input,
    assets: &Assets,
    tile: Tile,
) -> Result<(Vec<u8>, RenderTiming)> {
    let started = Instant::now();
    renderer.set_view(tile_view(tile));
    let mut timing = RenderTiming {
        requests: started.elapsed(),
        ..RenderTiming::default()
    };
    loop {
        let started = Instant::now();
        let requests = renderer.needs();
        timing.requests += started.elapsed();
        if requests.is_empty() {
            break;
        }
        for request in requests {
            let started = Instant::now();
            if let Some(url) = request.url.strip_prefix(TILE_PREFIX) {
                let bytes = input
                    .load(parse_tile(url)?)
                    .map_err(|error| format!("cannot read MVT tile {url}: {error}"))?;
                timing.read += started.elapsed();
                let started = Instant::now();
                renderer.provide(&request.url, bytes.as_ref().map(AsRef::as_ref));
                timing.provide += started.elapsed();
            } else {
                let bytes = assets.load(&request.url)?;
                timing.read += started.elapsed();
                let started = Instant::now();
                renderer.provide(&request.url, Some(&bytes));
                timing.provide += started.elapsed();
            }
        }
    }
    let started = Instant::now();
    let rgba = renderer.render().map_err(|error| error.to_string())?;
    timing.draw = started.elapsed();
    Ok((rgba, timing))
}
