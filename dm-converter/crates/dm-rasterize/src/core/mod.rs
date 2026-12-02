use std::collections::HashSet;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub const SIZE: u32 = 512;
pub const MARGIN: u32 = 128;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Tile {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

pub struct ArchiveInfo {
    pub min_zoom: u8,
    pub max_zoom: u8,
    pub bounds: [f64; 4],
    pub center: [f64; 2],
    pub center_zoom: u8,
}

pub fn candidates(tiles: impl IntoIterator<Item = Tile>) -> HashSet<Tile> {
    let mut result = HashSet::new();
    for Tile { z, x, y } in tiles {
        let side = 1_i64 << z;
        for dy in -1..=1 {
            let y = i64::from(y) + dy;
            if !(0..side).contains(&y) {
                continue;
            }
            for dx in -1..=1 {
                result.insert(Tile {
                    z,
                    x: (i64::from(x) + dx).rem_euclid(side) as u32,
                    y: y as u32,
                });
            }
        }
    }
    result
}

#[derive(Default)]
pub struct RenderTiming {
    pub read: Duration,
    pub requests: Duration,
    pub provide: Duration,
    pub draw: Duration,
}

#[derive(Default)]
pub struct Timing {
    pub render: RenderTiming,
    pub renderer_setup: Duration,
    pub alpha_scan: Duration,
    pub encode: Duration,
    pub worker_wall: Duration,
    pub write: Duration,
    pub empty: usize,
    pub workers: usize,
}

const TILES_PER_JOB: usize = 4;

struct TileResult {
    tile: Tile,
    png: Option<Vec<u8>>,
    render: RenderTiming,
    alpha_scan: Duration,
    encode: Duration,
}

fn render_group<R>(
    group: &[Tile],
    cached: &mut Option<(u8, R)>,
    new_renderer: &impl Fn(Tile) -> Result<R>,
    render: &impl Fn(&mut R, Tile) -> Result<(Vec<u8>, RenderTiming)>,
    encode: &impl Fn(&[u8]) -> Result<Vec<u8>>,
) -> Result<(Duration, Vec<TileResult>)> {
    let mut setup = Duration::ZERO;
    let mut images = Vec::with_capacity(group.len());
    for &tile in group {
        if cached.as_ref().is_none_or(|(zoom, _)| *zoom != tile.z) {
            *cached = None;
            let started = Instant::now();
            *cached = Some((tile.z, new_renderer(tile)?));
            setup += started.elapsed();
        }
        let (_, renderer) = cached
            .as_mut()
            .expect("renderer initialized for the current zoom");
        let (rgba, render) = render(renderer, tile)?;
        let started = Instant::now();
        let empty = rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0);
        let alpha_scan = started.elapsed();
        let started = Instant::now();
        let png = if empty { None } else { Some(encode(&rgba)?) };
        images.push(TileResult {
            tile,
            png,
            render,
            alpha_scan,
            encode: started.elapsed(),
        });
    }
    Ok((setup, images))
}

fn write_results(
    images: Vec<TileResult>,
    timing: &mut Timing,
    write: &mut impl FnMut(Tile, &[u8]) -> Result<()>,
) -> Result<()> {
    for image in images {
        timing.render.read += image.render.read;
        timing.render.requests += image.render.requests;
        timing.render.provide += image.render.provide;
        timing.render.draw += image.render.draw;
        timing.alpha_scan += image.alpha_scan;
        timing.encode += image.encode;
        let started = Instant::now();
        if let Some(png) = image.png {
            write(image.tile, &png)?;
        } else {
            timing.empty += 1;
        }
        timing.write += started.elapsed();
    }
    Ok(())
}

pub fn generate<R>(
    tiles: &[Tile],
    workers: usize,
    new_renderer: impl Fn(Tile) -> Result<R> + Sync,
    render: impl Fn(&mut R, Tile) -> Result<(Vec<u8>, RenderTiming)> + Sync,
    encode: impl Fn(&[u8]) -> Result<Vec<u8>> + Sync,
    mut write: impl FnMut(Tile, &[u8]) -> Result<()>,
    mut progress: impl FnMut(usize),
) -> Result<Timing> {
    let mut timing = Timing {
        workers,
        ..Timing::default()
    };
    thread::scope(|scope| {
        let mut channels = Vec::with_capacity(workers);
        for _ in 0..workers {
            let (jobs, receive_jobs) = mpsc::sync_channel::<&[Tile]>(1);
            let (results, receive_results) = mpsc::sync_channel(1);
            let (new_renderer, render, encode) = (&new_renderer, &render, &encode);
            thread::Builder::new().spawn_scoped(scope, move || {
                let mut cached = None;
                for group in receive_jobs {
                    let result = render_group(group, &mut cached, new_renderer, render, encode);
                    let failed = result.is_err();
                    if results.send(result).is_err() || failed {
                        break;
                    }
                }
            })?;
            channels.push((jobs, receive_results));
        }

        let groups = tiles.chunks(TILES_PER_JOB);
        let mut pending = groups.clone();
        progress(0);
        let started = Instant::now();
        for ((jobs, _), group) in channels.iter().zip(&mut pending) {
            jobs.send(group)
                .map_err(|_| "raster worker stopped before accepting its job")?;
        }
        timing.worker_wall += started.elapsed();

        let mut done = 0;
        // Each worker keeps one group in flight. Take results in source order
        // and replace each completed group without waiting for the other lanes.
        for (index, group) in groups.enumerate() {
            let (jobs, results) = &channels[index % workers];
            let started = Instant::now();
            let (setup, images) = results.recv()??;
            timing.worker_wall += started.elapsed();
            timing.renderer_setup += setup;
            write_results(images, &mut timing, &mut write)?;
            if let Some(next) = pending.next() {
                jobs.send(next)
                    .map_err(|_| "raster worker stopped before accepting its next job")?;
            }
            done += group.len();
            progress(done);
        }
        Ok(timing)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn reuses_workers_across_jobs_and_writes_in_source_order() {
        let tiles: Vec<_> = (0..37)
            .map(|x| Tile {
                z: if x < 19 { 6 } else { 7 },
                x,
                y: 0,
            })
            .collect();
        let setups = AtomicUsize::new(0);
        let mut written = Vec::new();
        let mut progress = Vec::new();
        let timing = generate(
            &tiles,
            4,
            |tile| {
                setups.fetch_add(1, Ordering::Relaxed);
                Ok(tile.z)
            },
            |zoom, tile| {
                assert_eq!(*zoom, tile.z);
                Ok((vec![0, 0, 0, 255], RenderTiming::default()))
            },
            |rgba| Ok(rgba.to_vec()),
            |tile, _| {
                written.push(tile);
                Ok(())
            },
            |done| progress.push(done),
        )
        .unwrap();

        assert_eq!(written, tiles);
        assert_eq!(progress.first(), Some(&0));
        assert_eq!(progress.last(), Some(&tiles.len()));
        assert!(progress.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(setups.load(Ordering::Relaxed) <= timing.workers * 2);
    }
}
