use std::num::NonZeroUsize;
use std::path::PathBuf;

use clap::Parser;

const DETAILS: &str = "\
Convert DM vector tiles to a raster PMTiles archive on the CPU.

The input must be a local PMTiles v3 archive containing Mapbox Vector Tiles (MVT).
The style must be a local MapLibre Style JSON file with exactly one vector source.
The input archive supplies that source's tiles. Sprite and glyph files must be
local. Relative asset paths are resolved from the directory containing the style.

The output is one PMTiles v3 file containing 512 × 512 pixel RGBA PNG tiles.
The input archive supplies the zoom range. Background layers are omitted so the
raster can be overlaid on another map, and fully transparent tiles are skipped.

The output directory must already exist. Use a different path from the input.
An existing output is replaced only after the new archive has been written and
finalized. Progress, timing, and errors are written to standard error.";

const USAGE_NOTES: &str = "\
Exit codes:
  0  Success (also used for --help and --version)
  1  Input, rendering, or output error after argument parsing
  2  Invalid command-line arguments

Examples:
  dm-rasterize public/dm.pmtiles public/style.json dm-raster.pmtiles
  dm-preview compare public dm-raster.pmtiles";

#[derive(Parser)]
#[command(
    about = "Convert DM vector PMTiles to transparent PNG tiles",
    version,
    long_about = DETAILS,
    after_long_help = USAGE_NOTES
)]
pub struct Options {
    /// Input PMTiles v3 file containing vector tiles (MVT)
    pub input: PathBuf,
    /// MapLibre Style JSON file with one vector source
    pub style: PathBuf,
    /// Output PMTiles v3 file containing transparent PNG tiles
    pub output: PathBuf,
    /// Show tile counts, elapsed time, and ETA on terminal stderr
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    pub progress: bool,
    /// Renderer workers (default: up to 4, limited by available CPUs)
    #[arg(long)]
    pub workers: Option<NonZeroUsize>,
}
