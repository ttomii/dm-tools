use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::process::{Command, Output};

use pmtiles::{PmTilesReader, PmTilesWriter, TileCoord, TileType};

// Version 2 MVT with one point at the center of a 4096-unit layer.
const POINT: &[u8] = &[
    0x1a, 24, 0x0a, 6, b'p', b'o', b'i', b'n', b't', b's', 0x12, 9, 0x18, 1, 0x22, 5, 9, 0x80,
    0x20, 0x80, 0x20, 0x28, 0x80, 0x20, 0x78, 2,
];

fn generate(input: &Path, style: &Path, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dm-rasterize"))
        .args([input, style, output])
        .output()
        .unwrap()
}

#[test]
fn renders_transparent_png_and_preserves_existing_output_on_failure() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let input = root.join("input.pmtiles");
    let style = root.join("style.json");
    let output = root.join("output.pmtiles");
    let coord = TileCoord::new(2, 2, 2).unwrap();
    let source = fs::File::create(&input).unwrap();
    let mut writer = PmTilesWriter::new(TileType::Mvt).create(source).unwrap();
    writer.add_tile(coord, POINT).unwrap();
    writer.finalize().unwrap();
    fs::write(&style, include_str!("fixtures/style.json")).unwrap();

    let result = generate(&input, &style, &output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let reader = PmTilesReader::new_with_path(&output).unwrap();
    assert_eq!(reader.get_header().spec_version(), 3);
    assert_eq!(reader.get_header().tile_type, TileType::Png);
    let bytes = reader.get_tile(coord).unwrap().unwrap();
    let mut png = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; png.output_buffer_size().unwrap()];
    let image = png.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (image.width, image.height, image.color_type),
        (512, 512, png::ColorType::Rgba)
    );
    assert_eq!(pixels[3], 0);
    assert_eq!(pixels[(256 * 512 + 256) * 4 + 3], 255);
    drop(reader);

    let original = fs::read(&output).unwrap();
    let broken = include_str!("fixtures/style.json").replace(
        "\"version\": 8,",
        "\"version\": 8, \"sprite\": \"missing\",",
    );
    fs::write(&style, broken).unwrap();
    let result = generate(&input, &style, &output);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("missing.json"));
    assert_eq!(fs::read(&output).unwrap(), original);
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);

    fs::write(root.join("missing.json"), "{}").unwrap();
    fs::write(root.join("missing.png"), b"truncated PNG").unwrap();
    let result = generate(&input, &style, &output);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("invalid style asset"));
    assert_eq!(fs::read(&output).unwrap(), original);
    assert_eq!(fs::read_dir(root).unwrap().count(), 5);

    fs::write(&style, include_str!("fixtures/style.json")).unwrap();
    assert!(!generate(&input, &style, &input).status.success());
    assert!(generate(&input, &style, &output).status.success());
}
