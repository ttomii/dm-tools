mod cli;
mod core;
mod filesystem;
mod ml2drender_adapter;
mod pmtiles_archive;
mod png_encoder;
mod style_json;

use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use dm_progress::{ProgressDisplay, mark_run_start};
use pmtiles::TileId;

use crate::core::Result;

fn run(options: cli::Options) -> Result<()> {
    mark_run_start();
    let started = Instant::now();
    let available = std::thread::available_parallelism()?.get();
    let workers = options
        .workers
        .map_or(available.min(4), |value| value.get());
    if workers > available {
        return Err(format!(
            "requested {workers} workers, but only {available} CPUs are available"
        )
        .into());
    }
    let input = pmtiles_archive::Input::open(&options.input)?;
    let info = input.info();
    let style = style_json::prepare(&fs::read_to_string(&options.style)?, &info)?;
    let assets = ml2drender_adapter::Assets::new(options.style.parent().unwrap_or(Path::new(".")));
    let listing = Instant::now();
    let mut tiles = core::candidates(input.coordinates()?)
        .into_iter()
        .map(|tile| Ok((TileId::from(pmtiles_archive::coordinate(tile)?), tile)))
        .collect::<Result<Vec<_>>>()?;
    tiles.sort_unstable_by_key(|(id, _)| id.value());
    let tiles: Vec<_> = tiles.into_iter().map(|(_, tile)| tile).collect();
    if tiles.is_empty() {
        return Err("input archive contains no tiles".into());
    }
    let styles = style_json::ZoomStyles::new(&style, tiles.iter().map(|tile| tile.z));
    let listing = listing.elapsed();
    eprintln!("candidates={}", tiles.len());
    filesystem::publish(&options.input, &options.output, |file| {
        let mut writer = pmtiles_archive::writer(&info).create(file)?;
        let mut progress = ProgressDisplay::new(options.progress);
        let mut timings = core::generate(
            &tiles,
            workers,
            |tile| ml2drender_adapter::new_renderer(styles.for_zoom(tile.z), tile),
            |renderer, tile| ml2drender_adapter::render(renderer, &input, &assets, tile),
            png_encoder::encode,
            |tile, png| Ok(writer.add_tile(pmtiles_archive::coordinate(tile)?, png)?),
            |done| progress.progress(done, tiles.len(), "rasterize tile"),
        )?;
        progress.progress(0, 1, "finalize archive");
        eprintln!(
            "worker_renderer_setup_sum={:?} worker_requests_sum={:?} worker_provide_sum={:?} worker_draw_sum={:?}",
            timings.renderer_setup,
            timings.render.requests,
            timings.render.provide,
            timings.render.draw,
        );
        let finalize = Instant::now();
        writer.finalize()?;
        timings.write += finalize.elapsed();
        drop(progress);
        eprintln!(
            "workers={} empty={} ({:.1}%) enumerate_wall={listing:?} worker_wall={:?} archive_wall={:?}",
            timings.workers,
            timings.empty,
            100.0 * timings.empty as f64 / tiles.len() as f64,
            timings.worker_wall,
            timings.write,
        );
        eprintln!(
            "worker_read_sum={:?} worker_render_sum={:?} worker_alpha_scan_sum={:?} worker_encode_sum={:?}",
            timings.render.read,
            timings.renderer_setup
                + timings.render.requests
                + timings.render.provide
                + timings.render.draw,
            timings.alpha_scan,
            timings.encode,
        );
        Ok(())
    })?;
    eprintln!(
        "total={:?} bytes={}",
        started.elapsed(),
        fs::metadata(options.output)?.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    match run(cli::Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dm-rasterize: {error}");
            ExitCode::FAILURE
        }
    }
}
