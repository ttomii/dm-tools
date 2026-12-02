import * as maplibre from "../../vendor/maplibre-gl.mjs";
import {sameCamera} from "../core/compare-view.js";

const resolveTemplate = (value, base) => new URL(value, base).href
  .replace(/%7B/gi, "{").replace(/%7D/gi, "}");

const displayStyle = async (dataset) => {
  const url = `pmtiles://${new URL(dataset.tiles, location.href)}`;
  if (dataset.kind === "raster") {
    return {
      version: 8,
      sources: {dm: {type: "raster", url, tileSize: 512, bounds: dataset.bounds}},
      layers: [{id: "dm", type: "raster", source: "dm", paint: {"raster-fade-duration": 0}}],
    };
  }
  const styleURL = new URL(dataset.style, location.href);
  const response = await fetch(styleURL);
  if (!response.ok) throw new Error(`Style HTTP ${response.status}`);
  const style = await response.json();
  style.sources.dm.url = url;
  if (style.glyphs) style.glyphs = resolveTemplate(style.glyphs, styleURL);
  if (typeof style.sprite === "string") style.sprite = resolveTemplate(style.sprite, styleURL);
  if (Array.isArray(style.sprite)) {
    style.sprite = style.sprite.map((sprite) => ({...sprite, url: resolveTemplate(sprite.url, styleURL)}));
  }
  return style;
};

export const installProtocol = () => {
  maplibre.addProtocol("pmtiles", new window.pmtiles.Protocol().tile);
};

export const createMap = async (container, dataset, view, report) => {
  const map = new maplibre.Map({container, style: await displayStyle(dataset), ...view});
  map.on("error", ({error}) => report(error));
  return map;
};

const camera = (map) => [...map.getCenter().toArray(), map.getZoom(), map.getBearing(), map.getPitch()];

export const synchronize = (first, second) => {
  const sync = (source, target) => (event) => {
    if (event.comparisonSync) return;
    const state = camera(source);
    if (sameCamera(state, camera(target))) return;
    const [longitude, latitude, zoom, bearing, pitch] = state;
    target.jumpTo({center: [longitude, latitude], zoom, bearing, pitch}, {comparisonSync: true});
  };
  first.on("move", sync(first, second));
  second.on("move", sync(second, first));
};
