import {spawnSync} from "node:child_process";
import {createHash} from "node:crypto";
import {mkdtemp, open, readFile, rm, writeFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import path from "node:path";
import {PMTiles, TileType, zxyToTileId} from "pmtiles";

function varint(number) {
  const bytes = [];
  while (number >= 128) {
    bytes.push((number % 128) + 128);
    number = Math.floor(number / 128);
  }
  return [...bytes, number];
}

async function nearbyTiles(archive, z, centerX, centerY, radius) {
  const tiles = [];
  const max = 2 ** z - 1;
  for (let x = Math.max(0, centerX - radius); x <= Math.min(max, centerX + radius); x++) {
    for (let y = Math.max(0, centerY - radius); y <= Math.min(max, centerY + radius); y++) {
      const tile = await archive.getZxy(z, x, y);
      if (tile?.data.byteLength) tiles.push({id: zxyToTileId(z, x, y), data: Buffer.from(tile.data)});
    }
  }
  if (tiles.length === 0) throw new Error("No vector tiles found in the sample");
  return tiles.sort((a, b) => a.id - b.id);
}

function sampleArchive(header, tiles, z) {
  let previousId = 0;
  const directory = Buffer.from([
    ...varint(tiles.length),
    ...tiles.flatMap(({id}) => {
      const delta = id - previousId;
      previousId = id;
      return varint(delta);
    }),
    ...tiles.map(() => 1),
    ...tiles.flatMap(({data}) => varint(data.length)),
    1, ...tiles.slice(1).map(() => 0),
  ]);
  const metadata = Buffer.from("{}");
  const dataOffset = header.length + directory.length + metadata.length;
  const dataLength = tiles.reduce((size, {data}) => size + data.length, 0);
  [
    header.length, directory.length, header.length + directory.length, metadata.length,
    dataOffset, 0, dataOffset, dataLength, tiles.length, tiles.length, tiles.length,
  ].forEach((value, index) => header.writeBigUInt64LE(BigInt(value), 8 + 8 * index));
  header.set([1, 1, 1, TileType.Mvt, z, z], 96);
  header[118] = z;
  return Buffer.concat([header, directory, metadata, ...tiles.map(({data}) => data)]);
}

async function extractSample(input, output, coordinates, radius) {
  const handle = await open(input);
  try {
    const archive = new PMTiles({
      getKey: () => input,
      getBytes: async (offset, length) => {
        const bytes = new Uint8Array(length);
        const {bytesRead} = await handle.read(bytes, 0, length, offset);
        return {data: bytes.buffer.slice(0, bytesRead)};
      },
    });
    const header = Buffer.alloc(127);
    const {bytesRead} = await handle.read(header);
    const source = await archive.getHeader();
    if (bytesRead !== header.length || source.specVersion !== 3 || source.tileType !== TileType.Mvt) {
      throw new Error("Benchmark input must be a PMTiles v3 MVT archive");
    }
    const tiles = await nearbyTiles(archive, ...coordinates, radius);
    await writeFile(output, sampleArchive(header, tiles, coordinates[0]));
    console.log(`Sample ${coordinates.join("/")} contains ${tiles.length} vector tiles`);
  } finally {
    await handle.close();
  }
}

function profile(executable, sample, style, output, {mode, file}) {
  const destination = path.resolve(file);
  const callgrind = mode === "--callgrind";
  const tool = callgrind ? process.env.VALGRIND || "valgrind" : process.env.PERF || "perf";
  const args = callgrind
    ? ["--tool=callgrind", `--callgrind-out-file=${destination}`]
    : ["record", "-e", "cpu-clock:u", "-F", "199", "--call-graph", "dwarf", "-o", destination, "--"];
  const result = spawnSync(tool, [...args, path.resolve(executable), sample, style, output], {
    stdio: "inherit",
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`Profiler exited with ${result.status ?? result.signal}`);
}

async function benchmark(input, style, coordinates, radius, executables, profilePath) {
  const root = await mkdtemp(path.join(tmpdir(), "dm-rasterize-bench-"));
  let expected;
  try {
    const sample = path.join(root, "sample.pmtiles");
    await extractSample(input, sample, coordinates, radius);
    if (profilePath) {
      profile(executables[0], sample, style, path.join(root, "result.pmtiles"), profilePath);
      return;
    }
    for (let run = 1; run <= 3; run++) {
      for (let offset = 0; offset < executables.length; offset++) {
        const executable = executables[(run - 1 + offset) % executables.length];
        const output = path.join(root, "result.pmtiles");
        const result = spawnSync("/usr/bin/time", [
          "-f", "wall_seconds=%e peak_rss_kib=%M", path.resolve(executable), sample, style, output,
        ], {encoding: "utf8"});
        if (result.error) throw result.error;
        console.log(`Run ${run} ${executable}\n${result.stderr.trim()}`);
        if (result.status !== 0) throw new Error(`Rasterizer exited with ${result.status ?? result.signal}`);
        const digest = createHash("sha256").update(await readFile(output)).digest("hex");
        expected ??= digest;
        console.log(`sha256=${digest} ${digest === expected ? "matches baseline" : "differs from baseline"}`);
        if (digest !== expected) process.exitCode = 1;
      }
    }
  } finally {
    await rm(root, {recursive: true, force: true});
  }
}

const [input, style, zoom, tileX, tileY, ...executables] = process.argv.slice(2);
const [z, x, y] = [zoom, tileX, tileY].map(Number);
const radius = executables[0] === "--radius" ? Number(executables.splice(0, 2)[1]) : 1;
const profiling = ["--profile", "--callgrind"].includes(executables[0]);
const [mode, file] = profiling ? executables.splice(0, 2) : [];
if (!input || !style || !executables.length || ![z, x, y].every(Number.isInteger)
    || (profiling && (!file || executables.length !== 1))
    || !Number.isInteger(radius) || radius < 0 || radius > 3
    || z < 0 || z > 26 || x < 0 || y < 0 || Math.max(x, y) >= 2 ** z) {
  console.error("Usage: node scripts/benchmark-rasterize.mjs INPUT STYLE Z X Y [--radius 0..3] [--profile FILE | --callgrind FILE] EXECUTABLE [EXECUTABLE...]");
  process.exitCode = 2;
} else {
  await benchmark(input, style, [z, x, y], radius, executables, profiling ? {mode, file} : undefined);
}
