import {execFileSync} from "node:child_process";
import {readFileSync, readdirSync, writeFileSync} from "node:fs";
import path from "node:path";
import {fileURLToPath} from "node:url";

const converterRoot = fileURLToPath(new URL("../", import.meta.url));
const licenseName = /^(?:licen[cs]es?|copying|notice|unlicense|copyright)(?:[._-]|$)/i;
const mitAlternatives = new Map([
  ["0BSD OR MIT OR Apache-2.0", /^(?:LICENSE-0BSD|LICENSE-APACHE)(?:\.|$)/i],
  ["MIT OR Apache-2.0", /^LICENSE-APACHE(?:\.|$)/i],
  ["Apache-2.0 OR MIT", /^LICENSE-APACHE(?:\.|$)/i],
  ["MIT/Apache-2.0", /^LICENSE-APACHE(?:\.|$)/i],
  ["Unlicense OR MIT", /^UNLICENSE(?:\.|$)/i],
  ["MIT OR Zlib OR Apache-2.0", /^LICENSE-(?:ZLIB|APACHE)(?:\.|$)/i],
  ["Zlib OR Apache-2.0 OR MIT", /^LICENSE-(?:ZLIB|APACHE)(?:\.|$)/i],
]);

function selectionFor(pkg) {
  if (pkg.license === "MIT OR Apache-2.0 OR Zlib") {
    return {license: "Zlib", omit: /^LICENSE-(?:MIT|APACHE)(?:\.|$)/i};
  }
  const additional = /^\(MIT OR Apache-2\.0\) AND (IJG|Unicode-3\.0)$/.exec(pkg.license ?? "");
  if (additional) {
    return {license: `MIT AND ${additional[1]}`, omit: mitAlternatives.get("MIT OR Apache-2.0")};
  }
  const omit = mitAlternatives.get(pkg.license);
  return {license: omit ? "MIT" : pkg.license ?? path.basename(pkg.license_file), omit};
}

function rasterDependencies(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const packages = new Map(metadata.packages.map((pkg) => [pkg.id, pkg]));
  const root = metadata.workspace_members.find((id) => packages.get(id).name === "dm-rasterize");
  if (!root) throw new Error("dm-rasterize is missing from Cargo metadata");
  const visited = new Set();
  const pending = [root];

  while (pending.length) {
    const id = pending.pop();
    if (visited.has(id)) continue;
    visited.add(id);
    for (const dependency of nodes.get(id).deps) {
      const name = packages.get(dependency.pkg).name;
      // Autocfg runs compiler probes and emits cfg flags during the build.
      if (dependency.dep_kinds.some(({kind}) => kind !== "dev" && !(kind === "build" && name === "autocfg"))) {
        pending.push(dependency.pkg);
      }
    }
  }

  return [...visited].map((id) => packages.get(id)).filter((pkg) => pkg.source)
    .sort((left, right) => left.id.localeCompare(right.id));
}

function packageLicenseFiles(pkg) {
  const crateRoot = path.dirname(pkg.manifest_path);
  const licenseRoot = pkg.name === "ml2drender" && pkg.source.startsWith("git+")
    ? path.resolve(crateRoot, "../..")
    : crateRoot;
  const files = readdirSync(licenseRoot).filter((name) => licenseName.test(name))
    .map((name) => path.join(licenseRoot, name));
  if (pkg.license_file) files.push(path.resolve(crateRoot, pkg.license_file));
  if (files.length) return [...new Set(files)];

  const fallback = path.join(converterRoot, "licenses", "registry-fallbacks", `${pkg.name}-${pkg.version}`);
  try {
    return readdirSync(fallback).filter((name) => licenseName.test(name))
      .map((name) => path.join(fallback, name));
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    throw new Error(`No license files found for ${pkg.name} ${pkg.version}`, {cause: error});
  }
}

function packageLicenses(target, destination) {
  const metadata = JSON.parse(execFileSync("cargo", [
    "metadata", "--locked", "--format-version", "1", "--filter-platform", target,
  ], {cwd: converterRoot, encoding: "utf8", maxBuffer: 16 * 1024 * 1024}));
  const lines = [
    "Third-party licenses for dm-rasterize",
    "",
    "This software is based in part on the work of the Independent JPEG Group.",
    "",
    "Packages and selected licenses",
    "",
  ];
  const notices = new Map();
  for (const pkg of rasterDependencies(metadata)) {
    const name = `${pkg.name}-${pkg.version}`;
    const {license, omit} = selectionFor(pkg);
    lines.push(`${name}: ${license}`);
    for (const file of packageLicenseFiles(pkg).sort()) {
      // Keep upstream notices and non-choice terms, even when the SPDX list omits them.
      if (omit?.test(path.basename(file))) continue;
      const contents = readFileSync(file, "utf8");
      if (!notices.has(contents)) notices.set(contents, []);
      notices.get(contents).push(`${name} (${path.basename(file)})`);
    }
  }
  for (const [contents, packages] of notices) {
    lines.push("", "------------------------------------------------------------", ...packages, "", contents);
  }
  writeFileSync(destination, `${lines.join("\n")}\n`);
}

const [target, destination] = process.argv.slice(2);
if (!target || !destination) throw new Error("Usage: node package-raster-licenses.mjs TARGET DESTINATION");
packageLicenses(target, path.resolve(destination));
