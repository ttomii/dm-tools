use std::fs::File;
use std::path::Path;

use tempfile::NamedTempFile;

use crate::core::Result;

pub fn publish(
    input: &Path,
    output: &Path,
    write: impl FnOnce(&mut File) -> Result<()>,
) -> Result<()> {
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if output.exists() && output.canonicalize()? == input.canonicalize()? {
        return Err("input and output must be different files".into());
    }
    let mut temporary = NamedTempFile::new_in(parent)?;
    write(temporary.as_file_mut())?;
    temporary.as_file().sync_all()?;
    temporary.persist(output)?;
    Ok(())
}

pub fn read_asset(root: &Path, url: &str) -> Result<Vec<u8>> {
    if url.contains("://") {
        return Err(format!("style asset must be a local path: {url}").into());
    }
    let path = root.join(url);
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("cannot read style asset {}: {error}", path.display()))?;
    validate_asset(&path, &bytes)
        .map_err(|error| format!("invalid style asset {}: {error}", path.display()))?;
    Ok(bytes)
}

fn validate_asset(path: &Path, bytes: &[u8]) -> Result<()> {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("json") => {
            if !serde_json::from_slice::<serde_json::Value>(bytes)?.is_object() {
                return Err("sprite index must be a JSON object".into());
            }
        }
        Some("png") => {
            let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
            let size = reader
                .output_buffer_size()
                .filter(|size| *size <= 64 * 1024 * 1024)
                .ok_or("sprite image exceeds the 64 MiB decoded size limit")?;
            reader.next_frame(&mut vec![0; size])?;
            reader.finish()?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{self, Seek, SeekFrom, Write};

    use pmtiles::{PmTilesReader, PmTilesWriter, TileCoord, TileType};

    use super::*;

    struct FailWrites<'a> {
        file: &'a mut File,
        failed: &'a Cell<bool>,
    }

    impl Write for FailWrites<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.failed.get() {
                return Err(io::Error::other("injected archive write failure"));
            }
            self.file.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    impl Seek for FailWrites<'_> {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.file.seek(position)
        }
    }

    #[test]
    fn keeps_existing_file_if_archive_finalization_fails_after_writing_a_tile() {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("input.pmtiles");
        let output = root.path().join("output.pmtiles");
        std::fs::write(&input, b"source").unwrap();
        std::fs::write(&output, b"previous archive").unwrap();

        let coord = TileCoord::new(0, 0, 0).unwrap();
        let attempt = |inject| {
            publish(&input, &output, |file| {
                let failed = Cell::new(false);
                let mut writer = PmTilesWriter::new(TileType::Png).create(FailWrites {
                    file,
                    failed: &failed,
                })?;
                writer.add_tile(coord, b"tile bytes")?;
                failed.set(inject);
                writer.finalize()?;
                Ok(())
            })
        };
        let result = attempt(true);
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("injected archive write failure")
        );
        assert_eq!(std::fs::read(&output).unwrap(), b"previous archive");
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 2);

        attempt(false).unwrap();
        let reader = PmTilesReader::new_with_path(output).unwrap();
        assert_eq!(
            &reader.get_tile_decompressed(coord).unwrap().unwrap()[..],
            b"tile bytes"
        );
    }
}
