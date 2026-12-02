import {expect, test} from "playwright/test";
import {mkdir, mkdtemp, rm, writeFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import path from "node:path";
import {zxyToTileId} from "pmtiles";
import {startCompare} from "../src/node/compare.js";

const transparentPng = Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNgYAAAAAMAASsJTYQAAAAASUVORK5CYII=", "base64",
);

const varint = (value) => {
  const bytes = [];
  while (value > 127) {
    bytes.push((value % 128) + 128);
    value = Math.floor(value / 128);
  }
  return [...bytes, value];
};

const singleTileArchive = (type = 2, tile = transparentPng, zoom = 2) => {
  const header = Buffer.alloc(127);
  header.write("PMTiles");
  header[7] = 3;
  const middle = 2 ** (zoom - 1);
  const directory = Buffer.from([1, ...varint(zxyToTileId(zoom, middle, middle)), 1, ...varint(tile.length), 1]);
  const metadata = Buffer.from("{}");
  const dataOffset = header.length + directory.length + metadata.length;
  [header.length, directory.length, header.length + directory.length, metadata.length, dataOffset,
    0, dataOffset, tile.length, 1, 1, 1]
    .forEach((value, index) => header.writeBigUInt64LE(BigInt(value), 8 + 8 * index));
  header.set([1, 1, 1, type, zoom - 1, zoom + 1], 96);
  const tileWidth = 360 / (2 * middle);
  const south = Math.atan(Math.sinh(-Math.PI / middle)) * 180 / Math.PI;
  [0, south, tileWidth, 0].forEach((value, index) =>
    header.writeInt32LE(Math.round(value * 1e7), 102 + 4 * index));
  header[118] = zoom;
  header.writeInt32LE(Math.round(tileWidth * 5e6), 119);
  header.writeInt32LE(Math.round(south * 5e6), 123);
  return Buffer.concat([header, directory, metadata, tile]);
};

const trackMaps = (page) => page.route("**/assets/browser/compare-app.js", async (route) => {
  const response = await route.fetch();
  await route.fulfill({response, body: `
    import {Map} from "../../vendor/maplibre-gl.mjs";
    const jumpTo = Map.prototype.jumpTo;
    window.comparisonMaps = {};
    Map.prototype.jumpTo = function(...args) {
      window.comparisonMaps[this.getContainer().id] = this;
      return jumpTo.apply(this, args);
    };
    ${await response.text()}
  `});
});

const vectorTile = () => {
  const field = (tag, bytes) => [tag, ...varint(bytes.length), ...bytes];
  // MVT line from (1024, 2048) to (3072, 2048) with LEVEL=2500.
  const geometry = [9, ...varint(2048), ...varint(4096), 10, ...varint(4096), 0];
  const feature = [0x12, 2, 0, 0, 0x18, 2, ...field(0x22, geometry)];
  const layer = [
    ...field(0x0a, Buffer.from("dm_2101_line")),
    ...field(0x12, feature),
    ...field(0x1a, Buffer.from("LEVEL")),
    ...field(0x22, [0x20, ...varint(2500)]),
    0x28, ...varint(4096), 0x78, 2,
  ];
  return Buffer.from(field(0x1a, layer));
};

test("serves raster inputs and synchronizes camera changes from either map", async ({page}) => {
  const root = await mkdtemp(path.join(tmpdir(), "dm-compare-"));
  let comparison;
  try {
    const left = path.join(root, "left.pmtiles");
    const right = path.join(root, "right.pmtiles");
    await Promise.all([left, right].map((file) => writeFile(file, singleTileArchive())));
    comparison = await startCompare({left, right});
    await trackMaps(page);
    const archive = page.waitForResponse((response) =>
      response.url().endsWith("/right/tiles.pmtiles") && response.status() === 206);
    await page.goto(comparison.url);
    await archive;
    await expect(page.getByRole("heading", {name: "left.pmtiles"})).toBeVisible();
    await expect(page.getByRole("heading", {name: "right.pmtiles"})).toBeVisible();
    const maps = page.locator(".map");
    const [leftBox, rightBox] = await Promise.all([maps.nth(0).boundingBox(), maps.nth(1).boundingBox()]);
    expect(leftBox.y).toBeLessThan(80);
    expect(leftBox.height).toBe(rightBox.height);
    expect(Math.abs(leftBox.width - rightBox.width)).toBeLessThan(1);
    await expect.poll(() => page.evaluate(() => Object.values(window.comparisonMaps ?? {})
      .filter((map) => map.loaded()).length)).toBe(2);

    for (const [id, center, zoom, bearing, pitch] of [
      ["left-map", [46, -40], 2.5, 10, 12],
      ["right-map", [44, -39], 2.25, -20, 25],
    ]) {
      await page.evaluate(({id, center, zoom, bearing, pitch}) => {
        window.comparisonMaps[id].jumpTo({center, zoom, bearing, pitch});
      }, {id, center, zoom, bearing, pitch});
      await expect.poll(() => page.evaluate(() => Object.values(window.comparisonMaps).map((map) =>
        [...map.getCenter().toArray(), map.getZoom(), map.getBearing(), map.getPitch()]
          .map((value) => Number(value.toFixed(6)))))).toEqual(Array(2).fill([...center, zoom, bearing, pitch]));
    }
    await expect(page.getByRole("alert")).toHaveCount(0);

    await rm(left);
    const missing = page.waitForResponse((response) =>
      response.url().endsWith("/left/tiles.pmtiles") && response.status() === 410);
    await page.reload();
    await missing;
    await expect(page.locator("#left-map + [role=alert]")).toBeVisible();
    const rightRange = await page.request.get(new URL("right/tiles.pmtiles", comparison.url).href, {
      headers: {Range: "bytes=0-126"},
    });
    expect(rightRange.status()).toBe(206);
    await expect(page.locator("#right-map + [role=alert]")).toBeHidden();
  } finally {
    if (comparison) await new Promise((resolve) => comparison.server.close(resolve));
    await rm(root, {force: true, recursive: true});
  }
});

test("opens a vector output with the standard style before the first save", async ({page}) => {
  const root = await mkdtemp(path.join(tmpdir(), "dm-compare-"));
  const left = path.join(root, "vector");
  const right = path.join(root, "raster.pmtiles");
  let comparison;
  try {
    await mkdir(left);
    await Promise.all([
      writeFile(path.join(left, "vector.pmtiles"), singleTileArchive(1, vectorTile(), 16)),
      writeFile(path.join(left, "pmtiles-manifest.json"), JSON.stringify({
        version: 1, layerName: "vector", pmtiles: "vector.pmtiles", levels: [2500],
        sourceLayers: ["dm_2101_line"], bounds: [0, -0.0055, 0.0055, 0], center: [0.00275, -0.00275, 16],
      })),
      writeFile(right, singleTileArchive(2, transparentPng, 16)),
    ]);
    comparison = await startCompare({left, right});
    await trackMaps(page);
    const styleRequest = page.waitForResponse((response) =>
      response.url().endsWith("/left/files/style.json") && response.ok());
    const spriteRequest = page.waitForResponse((response) =>
      response.url().endsWith("/left/files/sprite/sprite.json") && response.ok());
    const rasterRequest = page.waitForResponse((response) =>
      response.url().endsWith("/right/tiles.pmtiles") && response.status() === 206);
    await page.goto(comparison.url);
    const style = await (await styleRequest).json();
    expect(style.layers.some((layer) => layer.source === "dm")).toBe(true);
    await Promise.all([spriteRequest, rasterRequest]);
    await expect(page.getByRole("heading", {name: "vector"})).toBeVisible();
    await expect.poll(() => page.evaluate(() => {
      const map = window.comparisonMaps?.["left-map"];
      return map?.loaded() && map.queryRenderedFeatures().some((feature) =>
        feature.sourceLayer === "dm_2101_line" && feature.properties.LEVEL === 2500);
    })).toBe(true);
    await expect(page.getByRole("alert")).toHaveCount(0);
    await page.route("**/left/files/style.json", (route) => route.fulfill({status: 500}));
    await page.reload();
    await expect(page.locator("#left-map + [role=alert]")).toHaveText("Style HTTP 500");
    await expect(page.locator("#right-map + [role=alert]")).toBeHidden();
  } finally {
    if (comparison) await new Promise((resolve) => comparison.server.close(resolve));
    await rm(root, {force: true, recursive: true});
  }
});
