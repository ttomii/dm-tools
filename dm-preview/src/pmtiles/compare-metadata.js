import {open} from "node:fs/promises";
import {bytesToHeader, TileType} from "pmtiles";

export const readCompareMetadata = async (file, kind) => {
  const handle = await open(file);
  try {
    const bytes = new Uint8Array(127);
    const {bytesRead} = await handle.read(bytes, 0, bytes.length, 0);
    if (bytesRead !== bytes.length || Buffer.from(bytes.subarray(0, 7)).toString() !== "PMTiles" || bytes[7] !== 3) {
      throw new Error("PMTiles v3 header is missing");
    }
    const header = bytesToHeader(bytes.buffer);
    const expected = kind === "vector" ? TileType.Mvt : TileType.Png;
    if (header.tileType !== expected) throw new Error(`expected ${TileType[expected]} tiles`);
    if (header.minZoom > header.maxZoom || header.maxZoom > 24) throw new Error("invalid zoom range");
    return {
      minZoom: header.minZoom,
      maxZoom: header.maxZoom,
      center: [header.centerLon, header.centerLat, header.centerZoom],
      bounds: [header.minLon, header.minLat, header.maxLon, header.maxLat],
    };
  } finally {
    await handle.close();
  }
};
