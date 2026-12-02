import {createMap, installProtocol, synchronize} from "../maplibre/compare-map.js";

const report = (element, error) => {
  element.textContent = error.message;
  element.hidden = false;
};

const start = async () => {
  const response = await fetch("./config.json");
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const {datasets, view} = await response.json();
  installProtocol();
  const [left, right] = await Promise.all(datasets.map(async (dataset, index) => {
    const side = index === 0 ? "left" : "right";
    const container = document.getElementById(`${side}-map`);
    const error = container.nextElementSibling;
    document.getElementById(`${side}-name`).textContent = dataset.name;
    try {
      return await createMap(container, dataset, view, (failure) => report(error, failure));
    } catch (failure) {
      report(error, failure);
      return undefined;
    }
  }));
  if (left && right) synchronize(left, right);
};

start().catch((error) => report(document.getElementById("startup-error"), error));
