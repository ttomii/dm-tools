use std::fs::File;
use std::path::Path;

use pmtiles::{Compression, HashMapCache, PmTilesReader, PmTilesWriter, TileCoord, TileType};

use crate::core::{ArchiveInfo, Result, Tile};

pub struct Input(PmTilesReader<File, HashMapCache>);

impl Input {
    pub fn open(path: &Path) -> Result<Self> {
        let reader =
            PmTilesReader::try_from_source_and_cache(File::open(path)?, HashMapCache::default())?;
        if reader.get_header().tile_type != TileType::Mvt {
            return Err("input must contain MVT tiles".into());
        }
        Ok(Self(reader))
    }

    pub fn info(&self) -> ArchiveInfo {
        let h = self.0.get_header();
        ArchiveInfo {
            min_zoom: h.min_zoom,
            max_zoom: h.max_zoom,
            bounds: [
                h.min_longitude,
                h.min_latitude,
                h.max_longitude,
                h.max_latitude,
            ],
            center: [h.center_longitude, h.center_latitude],
            center_zoom: h.center_zoom,
        }
    }

    pub fn coordinates(&self) -> Result<Vec<Tile>> {
        let mut tiles = Vec::new();
        for entry in self.0.entries() {
            for id in entry?.iter_coords() {
                let coord = TileCoord::from(id);
                tiles.push(Tile {
                    z: coord.z(),
                    x: coord.x(),
                    y: coord.y(),
                });
            }
        }
        Ok(tiles)
    }

    pub fn load(&self, tile: Tile) -> Result<Option<impl AsRef<[u8]>>> {
        Ok(self.0.get_tile_decompressed(coordinate(tile)?)?)
    }
}

pub fn coordinate(tile: Tile) -> Result<TileCoord> {
    Ok(TileCoord::new(tile.z, tile.x, tile.y)?)
}

pub fn writer(info: &ArchiveInfo) -> PmTilesWriter {
    let [west, south, east, north] = info.bounds;
    PmTilesWriter::new(TileType::Png)
        .precompressed(Compression::None)
        .min_zoom(info.min_zoom)
        .max_zoom(info.max_zoom)
        .bounds(west, south, east, north)
        .center(info.center[0], info.center[1])
        .center_zoom(info.center_zoom)
}
