#!/usr/bin/env node
// Updates the static fallback values in docs/index.html after a release:
// version, Danish release date, download links and file sizes. The page's
// JavaScript still reads the latest release live from GitHub; these values
// keep the page correct without JavaScript (and before the API answers).
//
// Usage:
//   node .github/scripts/update-site-release.mjs \
//     --file docs/index.html --version 2027.1.1 \
//     --setup-file dist/Nuvio-rust-2027.1.1-windows-x64-setup.exe \
//     --exe-file dist/Nuvio-rust-2027.1.1-windows-x64.exe \
//     --zip-file dist/Nuvio-rust-2027.1.1-windows-x64.zip \
//     --apk-file dist/Nuvio-TV-2027.1.1-android-tv-universal.apk
//
// --date "2. januar 2027", --iso-date 2027-01-02 and the explicit size options
// (--setup-size etc.) can be given instead of files or today's date. Line
// endings (CRLF) and a UTF-8 BOM are kept.

import { readFileSync, writeFileSync, statSync } from "node:fs";

const args = {};
for (let i = 2; i < process.argv.length; i += 2) {
  const key = process.argv[i];
  const value = process.argv[i + 1];
  if (!key || !key.startsWith("--") || value === undefined) {
    console.error(`Ugyldigt argument: ${key ?? "(tomt)"}`);
    process.exit(2);
  }
  args[key.slice(2)] = value;
}

const file = args.file || "docs/index.html";
const version = String(args.version || "").trim().replace(/^v/i, "");
if (!/^\d{4}\.\d{1,2}\.\d+$/.test(version)) {
  console.error(`Ugyldig version: ${args.version ?? "(tom)"}`);
  process.exit(2);
}

const MONTHS = [
  "januar",
  "februar",
  "marts",
  "april",
  "maj",
  "juni",
  "juli",
  "august",
  "september",
  "oktober",
  "november",
  "december",
];

function danishDate(now) {
  return `${now.getUTCDate()}. ${MONTHS[now.getUTCMonth()]} ${now.getUTCFullYear()}`;
}

function danishFromIso(iso) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(iso || "").trim());
  if (!match) return "";
  const month = Number(match[2]);
  if (month < 1 || month > 12) return "";
  return `${Number(match[3])}. ${MONTHS[month - 1]} ${match[1]}`;
}

function sizeFromFile(path) {
  if (!path) return "";
  const bytes = statSync(path).size;
  if (bytes <= 0) throw new Error(`Tom fil: ${path}`);
  return `${(bytes / 1e6).toFixed(1).replace(".", ",")} MB`;
}

function sizeLabel(kind) {
  const explicit = args[`${kind}-size`];
  if (explicit !== undefined) return String(explicit).trim();
  const path = args[`${kind}-file`];
  if (!path) {
    throw new Error(`Mangler --${kind}-file eller --${kind}-size`);
  }
  return sizeFromFile(path);
}

const date = args.date
  ? String(args.date).trim()
  : args["iso-date"]
    ? danishFromIso(args["iso-date"])
    : danishDate(new Date());
if (!date) {
  console.error("Datoen er tom.");
  process.exit(2);
}

const sizes = {
  setup: sizeLabel("setup"),
  exe: sizeLabel("exe"),
  zip: sizeLabel("zip"),
  apk: sizeLabel("apk"),
};
for (const [kind, value] of Object.entries(sizes)) {
  if (!/^\d+,\d MB$/.test(value)) {
    console.error(`Ugyldig størrelse for ${kind}: ${value}`);
    process.exit(2);
  }
}

const base = "https://github.com/cronner/nuvio-rust/releases/download";
const urls = {
  setup: `${base}/v${version}/Nuvio-rust-${version}-windows-x64-setup.exe`,
  exe: `${base}/v${version}/Nuvio-rust-${version}-windows-x64.exe`,
  zip: `${base}/v${version}/Nuvio-rust-${version}-windows-x64.zip`,
  apk: `${base}/v${version}/Nuvio-TV-${version}-android-tv-universal.apk`,
};

let raw = readFileSync(file, "utf8");
const bom = raw.startsWith("\uFEFF") ? "\uFEFF" : "";
let html = bom ? raw.slice(1) : raw;
const eol = html.includes("\r\n") ? "\r\n" : "\n";

function replaceText(attr, value, label) {
  let count = 0;
  const re = new RegExp(`(${attr}[^>]*>)([^<]*)(<)`, "g");
  html = html.replace(re, (_m, open, _old, close) => {
    count += 1;
    return `${open}${value}${close}`;
  });
  if (count === 0) throw new Error(`Fandt ingen ${label} i ${file}`);
  return count;
}

function replaceAssetHref(kind) {
  let count = 0;
  const tagRe = new RegExp(`<a\\b[^>]*\\bdata-asset="${kind}"[^>]*>`, "g");
  html = html.replace(tagRe, (tag) => {
    if (!/\bhref="[^"]*"/.test(tag)) return tag;
    count += 1;
    return tag.replace(/\bhref="[^"]*"/, `href="${urls[kind]}"`);
  });
  if (count === 0) throw new Error(`Fandt ingen download-link for ${kind} i ${file}`);
  return count;
}

function replaceAssetSize(kind) {
  let count = 0;
  const re = new RegExp(`(data-asset-size="${kind}"[^>]*>)([^<]*)(<)`, "g");
  html = html.replace(re, (_m, open, _old, close) => {
    count += 1;
    return `${open}${sizes[kind]}${close}`;
  });
  if (count === 0) throw new Error(`Fandt ingen størrelse for ${kind} i ${file}`);
  return count;
}

const counts = {
  version: replaceText("data-release-version", version, "data-release-version"),
  date: replaceText("data-release-date", date, "data-release-date"),
};
for (const kind of ["setup", "exe", "zip", "apk"]) {
  counts[`${kind}-href`] = replaceAssetHref(kind);
  counts[`${kind}-size`] = replaceAssetSize(kind);
}

// Keep the exact line endings of the source file.
html = html.replace(/\r\n/g, "\n");
if (eol === "\r\n") html = html.replace(/\n/g, "\r\n");

writeFileSync(file, bom + html, "utf8");
console.log(
  `Opdaterede ${file}: version ${version}, ${date}, ` +
    `størrelser ${sizes.setup} / ${sizes.exe} / ${sizes.zip} / ${sizes.apk} ` +
    `(${Object.entries(counts)
      .map(([k, n]) => `${k}=${n}`)
      .join(", ")})`,
);
