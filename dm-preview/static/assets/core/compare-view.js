export const initialView = (left, right) => {
  const minZoom = Math.max(left.minZoom, right.minZoom);
  const maxZoom = Math.min(left.maxZoom, right.maxZoom);
  if (minZoom > maxZoom) throw new Error("inputs have no common zoom range");
  const [longitude, latitude, initialZoom] = left.center;
  return {
    center: [longitude, latitude],
    zoom: Math.max(minZoom, Math.min(maxZoom, initialZoom)),
    minZoom, maxZoom,
    maxPitch: 60,
  };
};

export const sameCamera = (first, second) =>
  first.every((value, index) => Math.abs(value - second[index]) < 1e-8);
