import {readFile, realpath, stat} from "node:fs/promises";
import path from "node:path";
import {initialView} from "../core/compare-view.js";
import {createBundledStyle} from "../core/style-transform.js";
import {readCompareMetadata} from "../pmtiles/compare-metadata.js";
import {createDefaultAssetRoots, PACKAGE_ROOT} from "./asset-roots.js";
import {loadDefaultStyle} from "./bundle.js";
import {requestPath, sendJson} from "./http-response.js";
import {InputError, readManifest, resolveOutputPath} from "./manifest.js";
import {startServer} from "./server.js";
import {resolveFile, secureFile, sendFile} from "./static-files.js";

const vectorInput = async (root) => {
  const preview = await readManifest(root);
  const publicStyle = await secureFile(root, "/public/style.json");
  const distribution = publicStyle ? await readManifest(path.dirname(publicStyle)) : preview;
  const {manifest} = distribution;
  const stylePath = manifest.styles?.[0];
  const style = stylePath
    ? JSON.parse(await readFile(resolveOutputPath(distribution.root, stylePath), "utf8"))
    : createBundledStyle(await loadDefaultStyle(manifest), manifest);
  if (style.version !== 8 || style.sources?.dm?.type !== "vector" || !Array.isArray(style.layers)) {
    throw new Error("invalid MapLibre DM style");
  }
  return {
    kind: "vector", root: distribution.root, style,
    center: manifest.center,
    stylePath: stylePath ?? "style.json",
    file: resolveOutputPath(distribution.root, manifest.pmtiles),
  };
};

const readInput = async (side, input) => {
  try {
    const absolute = await realpath(input);
    const metadata = await stat(absolute);
    if (!metadata.isDirectory() && !metadata.isFile()) throw new Error("expected a directory or file");
    const dataset = metadata.isDirectory() ? await vectorInput(absolute) : {kind: "raster", file: absolute};
    return {
      ...await readCompareMetadata(dataset.file, dataset.kind),
      ...dataset,
      name: path.basename(path.resolve(input)),
      prefix: `/compare/${side}/`,
    };
  } catch (error) {
    throw new InputError(`${side}: ${error.message}`);
  }
};

const publicInput = ({name, kind, prefix, stylePath, minZoom, maxZoom, center, bounds}) => ({
  name, kind, minZoom, maxZoom, center, bounds,
  tiles: `${prefix}tiles.pmtiles`,
  style: stylePath && `${prefix}files/${stylePath.split("/").map(encodeURIComponent).join("/")}`,
});

const datasetFile = async (dataset, pathname, maplibreAssets) => {
  const relative = pathname.slice(dataset.prefix.length);
  if (relative === "tiles.pmtiles") return dataset.file;
  if (dataset.kind !== "vector" || !relative.startsWith("files/")) return undefined;
  const asset = relative.slice("files/".length);
  if (!/\.(pbf|png|json)$/.test(asset)) return undefined;
  const file = await secureFile(dataset.root, `/${asset}`);
  return file ?? (/^(sprite|glyphs)\//.test(asset) ? secureFile(maplibreAssets, `/${asset}`) : undefined);
};

const sendCompareFile = async (request, response, file) => {
  try {
    await sendFile(request, response, file);
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    if (!response.headersSent) response.writeHead(410).end();
  }
};

const compareHandler = (datasets, view, roots) => async (request, response) => {
  const pathname = requestPath(request.url);
  if (!["GET", "HEAD"].includes(request.method)) {
    response.writeHead(405, {Allow: "GET, HEAD"}).end();
    return true;
  }
  if (pathname === "/compare/config.json") {
    sendJson(request, response, 200, {datasets: datasets.map(publicInput), view});
    return true;
  }
  const dataset = datasets.find(({prefix}) => pathname.startsWith(prefix));
  let file;
  if (dataset) {
    if (dataset.kind === "vector" && pathname === `${dataset.prefix}files/${dataset.stylePath}`) {
      sendJson(request, response, 200, dataset.style);
      return true;
    }
    file = await datasetFile(dataset, pathname, roots.maplibreAssets);
  } else if (pathname === "/compare/") {
    file = roots.indexHtml;
  } else if (pathname.startsWith("/compare/assets/") || pathname.startsWith("/compare/vendor/")) {
    file = await resolveFile(pathname.slice("/compare".length), roots.appAssets, roots);
  }
  if (file) {
    await sendCompareFile(request, response, file);
  } else {
    response.writeHead(404).end();
  }
  return true;
};

export const startCompare = async ({left, right, port}) => {
  const datasets = await Promise.all([readInput("left", left), readInput("right", right)]);
  let view;
  try {
    view = initialView(...datasets);
  } catch (error) {
    throw new InputError(error.message);
  }
  const defaults = createDefaultAssetRoots();
  const roots = {...defaults, indexHtml: path.join(defaults.appAssets, "compare.html")};
  const {server, url} = await startServer(PACKAGE_ROOT, {
    assetRoots: roots, port, handleRequest: compareHandler(datasets, view, roots),
  });
  return {server, url: new URL("/compare/", url).href};
};
