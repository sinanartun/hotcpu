// Writes website/public/hardware-specs-opendb.json: specs from BuildCores OpenDB for the hardware
// on the leaderboard. That data is CC BY-NC-SA 4.0, so it stays in this one file with its credit,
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
    case "cpu": return words(title, /^(oem|tray|processor)$/) === words(key, /^$/);
    case "gpu": return compact(part.chipset || "") === compact(key.replace(/^(nvidia|amd|intel)( corporation)? /, ""));
    case "motherboard": {
      const drop = /^(co\.?|ltd\.?|inc\.?|am[45]|lga\d*|\d{4}|ddr[345]|e?atx|matx|micro|mini|itx)$/;
      return words(title, drop) === words(key, drop);
    }
    // A stick reports its own number, the kit has the count behind it: F5-...F48G and F5-...F48GX2-TZ5NR.
    case "memory": return key.length > 7 && mpns(part).some((mpn) => mpn === compact(key) || new RegExp(`^${compact(key)}x\\d`).test(mpn));
    case "disks": return key.split(" ").some((word) => compact(word).length > 6 && /\d/.test(word) && mpns(part).includes(compact(word)));
    case "monitors": return key.split(" ").some((word) => compact(word).length > 4 && /\d/.test(word) && mpns(part).includes(compact(word)));
    default: {
      const drop = /^(gaming|mouse|keyboard|wired|wireless|optical|mechanical|usb|rgb)$/;
      const own = words(key, drop);
      return /\d/.test(own) && own === words(title, drop);
    }
  }
}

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
      Graphics: graphics === "None" ? "" : graphics,
    };
  },
  motherboard: (p) => ({
    Socket: list(p.socket, unit(p.chipset?.replace(/^(AMD|Intel) /, ""), " chipset")),
    Memory: p.memory?.slots && p.memory?.max ? `${p.memory.slots} × ${p.memory.ram_type}, up to ${p.memory.max} GB` : "",
    Network: list(p.onboard_ethernet?.[0]?.speed && `${p.onboard_ethernet[0].speed} LAN`, p.wireless_networking?.replace(/^Wifi/i, "Wi-Fi")),
    Audio: p.audio?.chipset?.replace(/ Audio Codec$/, ""),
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
    Memory: p.memory && p.memory_type ? list(`${p.memory} GB ${p.memory_type}`, unit(p.memory_bus, "-bit")) : "",
    [/nvidia/i.test(p.chipset_manufacturer) ? "CUDA cores" : "Shaders"]: p.core_count ? p.core_count.toLocaleString("en-US") : "",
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

const folders = {}, parts = {};
for (const { field, key, name } of await leaderboardParts(process.argv[3])) {
  folders[field] ??= readdirSync(join(dir, "open-db", FOLDERS[field])).map((file) => JSON.parse(readFileSync(join(dir, "open-db", FOLDERS[field], file), "utf8")));
  const found = folders[field].filter((part) => isMatch(field, key, part)).map(ROWS[field]);
  // One model has several entries, such as colours. Only what they agree on is about the model.
  const specs = [...new Set(found.flatMap(Object.keys))].map((label) => [label, [...new Set(found.map((rows) => rows[label]).filter((value) => value && typeof value === "string"))]])
    .filter(([, values]) => values.length === 1).map(([label, values]) => [label, values[0]]);
  if (specs.length < 2) continue;
  (parts[field] ??= {})[key] = { title: name.replace(/\((R|TM)\)/g, "").replace(/\s+/g, " ").trim(), specs };
}
const result = {
  source: "https://github.com/buildcores/buildcores-open-db",
  credit: "Data from BuildCores OpenDB, licensed under CC BY-NC-SA 4.0. This file is shared under the same license.",
  license: "https://creativecommons.org/licenses/by-nc-sa/4.0/",
  release: execFileSync("git", ["-C", dir, "rev-parse", "HEAD"], { encoding: "utf8" }).trim(),
  changes: "Only parts on the HotCPU leaderboard and some of their fields, with fields renamed, joined and reformatted.",
  parts,
};
const json = JSON.stringify(result, null, 2).replace(/\[\s+("(?:[^"\\]|\\.)*"),\s+("(?:[^"\\]|\\.)*")\s+\]/g, "[$1, $2]");
writeFileSync(new URL("../website/public/hardware-specs-opendb.json", import.meta.url), json + "\n");
console.log(Object.entries(parts).flatMap(([field, entries]) => Object.keys(entries).map((key) => `${field}:${key}`)).join("\n"));
