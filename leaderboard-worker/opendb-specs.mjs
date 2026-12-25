// Writes website/public/hardware-specs-opendb.json: specs from BuildCores OpenDB for the hardware
// on the leaderboard, and for every processor and graphics card, so that new scores show those at once. That data is CC BY-NC-SA 4.0, so it stays in this one file with its credit,
// and the page works without it.
// Usage: git clone --depth 1 https://github.com/buildcores/buildcores-open-db DIR
//        node leaderboard-worker/opendb-specs.mjs DIR [saved /api/benchmarks response]
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { leaderboardParts } from "./leaderboard-parts.mjs";

// Names Windows shortens, with the model number that OpenDB uses.
const ALIASES = { "monitors:philips 276e8v": "276E8VJSB" };
const FOLDERS = { cpu: "CPU", motherboard: "Motherboard", memory: "RAM", disks: "Storage", gpu: "GPU", monitors: "Monitor", mouse: "Mouse", keyboard: "Keyboard" };

const dir = process.argv[2];
const compact = (text) => text.toLowerCase().replace(/[^a-z0-9]/g, "");
const words = (text, drop) => text.toLowerCase().replace(/[™®]/g, "").split(/[^a-z0-9.+]+/).filter((word) => word && !drop.test(word)).sort().join(" ");
const mpns = (part) => (part.identifiers?.identifiers || []).filter((id) => id.type === "mpn").map((id) => compact(id.value));

// Only exact models match: an RTX 5080 Ti is not an RTX 5080.
function isMatch(field, key, part) {
  const title = part.metadata?.name || "", alias = ALIASES[`${field}:${key}`];
  if (alias) return mpns(part).includes(compact(alias));
  switch (field) {
    case "motherboard": {
      const drop = /^(co\.?|ltd\.?|inc\.?|am[45]|lga\d*|\d{4}|ddr[345]|e?atx|matx|micro|mini|itx)$/;
      return words(title, drop) === words(key, drop);
    }
    // A stick reports its own number, the kit has the count behind it: F5-...F48G and F5-...F48GX2-TZ5NR.
    // Crucial adds the chip version after a dot.
    case "memory": {
      const own = compact(key.split(".")[0]);
      return own.length > 7 && mpns(part).some((mpn) => mpn === own || new RegExp(`^${own}x\\d`).test(mpn));
    }
    case "disks": return key.split(/[ _]/).some((word) => compact(word).length > 6 && /\d/.test(word) &&
      mpns(part).some((mpn) => mpn === compact(word) || (word.length > 11 && mpn.startsWith(compact(word)))));
    case "monitors": return key.split(" ").some((word) => compact(word).length > 4 && /\d/.test(word) && mpns(part).includes(compact(word)));
    default: {
      const drop = /^(gaming|mouse|keyboard|wired|wireless|optical|mechanical|usb|rgb)$/;
      const own = words(key, drop);
      return /\d/.test(own) && own === words(title, drop);
    }
  }
}

// The keys that the page makes from the names Windows gives processors and graphics cards.
const MODEL_KEYS = {
  cpu: (part) => (part.metadata?.name || "").toLowerCase().replace(/[™®]/g, "").replace(/ (oem|tray)\b.*| \d+(\.\d+)? ?ghz.*| \d+-core.*| processor$| x$| (lga|am)\d.*/g, "")
    .replace(/\b(i[3579]|e[357]?|w) (?=\d)/, "$1-").trim(),
  gpu: (part) => {
    const key = `${part.chipset_manufacturer} ${part.chipset}`.toLowerCase().replace(/( \d+ gb| lhr)$/, "");
    return key.startsWith("intel arc") ? `${key} graphics` : key;
  },
};

const unit = (value, suffix) => (value ? `${value}${suffix}` : "");
const list = (...values) => values.filter(Boolean).join(", ");
const ROWS = {
  cpu: (p) => {
    const { base, boost } = p.clocks?.performance || {}, graphics = p.specifications?.integratedGraphics?.model;
    return {
      Architecture: p.microarchitecture,
      Clock: base && boost ? `${base.toFixed(1)} GHz, up to ${boost.toFixed(1)} GHz` : "",
      Cache: p.cache?.l2 && p.cache?.l3 ? `${p.cache.l2} MB L2 + ${p.cache.l3} MB L3` : "",
      Power: unit(p.specifications?.tdp, " W TDP"),
      Socket: p.socket,
      Process: p.specifications?.lithography?.split(",")[0],
      Memory: list(p.specifications?.memory?.types?.join(" / "), unit(p.specifications?.memory?.channels, " channels")),
      Graphics: /[a-z]{5}/i.test(graphics || "") ? graphics : "",
    };
  },
  motherboard: (p) => ({
    Socket: list(p.socket, unit(p.chipset?.replace(/^(AMD|Intel) /, ""), " chipset")),
    Memory: p.memory?.slots && p.memory?.max ? `${p.memory.slots} × ${p.memory.ram_type}, up to ${p.memory.max} GB` : "",
    Network: list(p.onboard_ethernet?.[0]?.speed && `${p.onboard_ethernet[0].speed} LAN`, !/^none$/i.test(p.wireless_networking || "") && p.wireless_networking?.replace(/^Wifi/i, "Wi-Fi")),
    Audio: /\d/.test(p.audio?.chipset || "") ? p.audio.chipset.replace(/ Audio Codec$/, "") : "",
    Size: p.form_factor === "EATX" ? "E-ATX" : p.form_factor,
  }),
  memory: (p) => ({
    "Rated speed": p.ram_type && p.speed ? `${p.ram_type}-${p.speed}` : "",
    [p.timings ? "Timings" : "Latency"]: unit(p.timings || p.cas_latency, "").replace(/^(?=\d)/, "CL"),
    Voltage: unit(p.voltage, " V"),
    Profile: p.profile_support?.join(", "),
    Type: p.form_factor?.replace(/^(\d+-pin) (.*)$/, "$2, $1"),
  }),
  disks: (p) => ({
    Interface: list(p.interface?.replace(/^M\.2 /, ""), p.nvme && "NVMe"),
    "DRAM cache": unit(p.cache, " MB"),
    Size: p.form_factor?.replace(/^M\.2-/, "M.2 "),
  }),
  gpu: (p) => ({
    Memory: p.memory && p.memory_type ? `${p.memory} GB ${p.memory_type}` : "",
    Bus: unit(p.memory_bus, "-bit"),
    [/nvidia/i.test(p.chipset_manufacturer) ? "CUDA cores" : "Shaders"]: p.core_count ? p.core_count.toLocaleString("en-US") : "",
    Power: unit(p.tdp, " W"),
  }),
  monitors: (p) => ({
    Size: list(unit(p.screen_size, "″"), p.aspect_ratio),
    Panel: p.panel_type,
    Resolution: p.resolution?.horizontalRes ? `${p.resolution.horizontalRes} × ${p.resolution.verticalRes}` : "",
    "Refresh rate": unit(p.refresh_rate, " Hz"),
    Response: unit(p.response_time, " ms"),
    Brightness: unit(p.max_brightness, " cd/m²"),
    "Adaptive sync": p.adaptive_sync === "None" ? "" : p.adaptive_sync,
    Ports: p.connectors?.split(/\s{2,}/).join(", ").replace(/(\d) x /g, "$1 × "),
  }),
  mouse: (p) => ({
    Sensor: unit(p.max_dpi?.toLocaleString("en-US"), " DPI"),
    Buttons: unit(p.buttons, ""),
    Connection: p.connectivity?.join(", "),
    "Polling rate": unit(p.polling_rate, " Hz"),
    Weight: unit(p.weight, " g"),
  }),
  keyboard: (p) => ({
    Layout: p.layout,
    Switches: p.switches,
    Connection: p.connectivity?.join(", "),
  }),
};

const load = (field) => readdirSync(join(dir, "open-db", FOLDERS[field])).map((file) => JSON.parse(readFileSync(join(dir, "open-db", FOLDERS[field], file), "utf8")));
const folders = {}, parts = {};
function add(field, key, title, found) {
  const rows = found.map(ROWS[field]);
  // One model has several entries, such as colours or card makers. Only what nearly all of them
  // agree on is about the model; a few entries have mistakes.
  const specs = [...new Set(rows.flatMap(Object.keys))].map((label) => {
    const values = rows.map((row) => row[label]).filter((value) => value && typeof value === "string");
    const [value, same] = [...Map.groupBy(values, (text) => text)].map(([text, list]) => [text, list.length]).sort((a, b) => b[1] - a[1])[0] || [];
    return [label, same >= values.length * 0.8 ? value : ""];
  }).filter(([, value]) => value);
  // Part of the memory row, but often missing in OpenDB, so it is compared by itself.
  const bus = specs.findIndex(([label]) => label === "Bus"), memory = specs.find(([label]) => label === "Memory");
  if (bus >= 0) {
    const [[, value]] = specs.splice(bus, 1);
    if (memory) memory[1] += `, ${value}`;
  }
  if (specs.length > 1) (parts[field] ??= {})[key] = { title, specs };
}
for (const [field, keyOf] of Object.entries(MODEL_KEYS)) {
  const models = Map.groupBy(load(field), keyOf);
  for (const key of [...models.keys()].sort()) {
    const { chipset_manufacturer: maker, chipset, metadata } = models.get(key)[0];
    const title = field === "gpu" ? `${maker} ${chipset}`.replace(/( \d+ GB| LHR)$/, "") : metadata.name.slice(0, key.length);
    add(field, key, title, models.get(key));
  }
}
for (const { field, key, name } of await leaderboardParts(process.argv[3])) {
  if (field in MODEL_KEYS) continue;
  folders[field] ??= load(field);
  add(field, key, name.replace(/\((R|TM)\)/g, "").replace(/\s+/g, " ").trim(), folders[field].filter((part) => isMatch(field, key, part)));
}
const result = {
  source: "https://github.com/buildcores/buildcores-open-db",
  credit: "Data from BuildCores OpenDB, licensed under CC BY-NC-SA 4.0. This file is shared under the same license.",
  license: "https://creativecommons.org/licenses/by-nc-sa/4.0/",
  release: execFileSync("git", ["-C", dir, "rev-parse", "HEAD"], { encoding: "utf8" }).trim(),
  changes: "Only processors, graphics cards and parts on the HotCPU leaderboard, and some of their fields, with fields renamed, joined and reformatted.",
  parts,
};
const json = JSON.stringify(result, null, 2).replace(/\[\s+("(?:[^"\\]|\\.)*"),\s+("(?:[^"\\]|\\.)*")\s+\]/g, "[$1, $2]");
writeFileSync(new URL("../website/public/hardware-specs-opendb.json", import.meta.url), json + "\n");
console.log(Object.entries(parts).map(([field, entries]) => `${field}: ${Object.keys(entries).length}`).join(", "));
