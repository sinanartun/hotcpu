const MAX_BODY_BYTES = 16_384;

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};

function jsonResponse(payload, status = 200) {
  return new Response(JSON.stringify(payload), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      ...CORS_HEADERS,
    },
  });
}

function sanitizeText(val, maxLen) {
  if (typeof val !== "string") return "";
  return val.replace(/[\u0000-\u001F\u007F]/g, "").trim().slice(0, maxLen);
}

function sanitizeMachineId(val) {
  const clean = sanitizeText(val, 128).toLowerCase();
  if (!/^[a-z0-9_-]{8,128}$/.test(clean)) return "";
  return clean;
}

async function computeRank(db, bestScore) {
  const row = await db
    .prepare("SELECT COUNT(*) AS higher FROM benchmarks WHERE best_score > ?")
    .bind(bestScore)
    .first();
  return Number(row?.higher ?? 0) + 1;
}

async function handleGetMachine(db, rawId) {
  const machineId = sanitizeMachineId(rawId);
  if (!machineId) {
    return jsonResponse({ ok: false, error: "Invalid machineId" }, 400);
  }

  const row = await db
    .prepare(
      `SELECT display_name, score, best_score, cpu_name, run_count, updated_at
       FROM benchmarks WHERE machine_id = ?`
    )
    .bind(machineId)
    .first();

  if (!row) {
    return jsonResponse({ ok: true, registered: false });
  }

  const rank = await computeRank(db, row.best_score);
  return jsonResponse({
    ok: true,
    registered: true,
    displayName: row.display_name,
    lastScore: row.score,
    bestScore: row.best_score,
    cpuName: row.cpu_name,
    runCount: row.run_count,
    rank,
    updatedAt: row.updated_at,
  });
}

async function handleListBenchmarks(db, url) {
  const limitParam = Number(url.searchParams.get("limit") || 100);
  const limit = Number.isFinite(limitParam) ? Math.min(Math.max(Math.trunc(limitParam), 1), 250) : 100;
  const q = sanitizeText(url.searchParams.get("q") || "", 80);

  let rows;
  if (q) {
    const like = `%${q}%`;
    const res = await db
      .prepare(
        `SELECT display_name, score, best_score, score_unit, baseline_device,
                cpu_name, physical_cores, logical_processors, total_memory_mb,
                duration_secs, samples, peak_temp_c, peak_power_w,
                app_version, run_count, updated_at
         FROM benchmarks
         WHERE display_name LIKE ? OR cpu_name LIKE ?
         ORDER BY best_score DESC, updated_at DESC
         LIMIT ?`
      )
      .bind(like, like, limit)
      .all();
    rows = res.results || [];
  } else {
    const res = await db
      .prepare(
        `SELECT display_name, score, best_score, score_unit, baseline_device,
                cpu_name, physical_cores, logical_processors, total_memory_mb,
                duration_secs, samples, peak_temp_c, peak_power_w,
                app_version, run_count, updated_at
         FROM benchmarks
         ORDER BY best_score DESC, updated_at DESC
         LIMIT ?`
      )
      .bind(limit)
      .all();
    rows = res.results || [];
  }

  const statsRow = await db
    .prepare(
      `SELECT COUNT(*) AS total_machines,
              COALESCE(SUM(run_count), 0) AS total_runs,
              COALESCE(MAX(best_score), 0) AS top_score,
              COALESCE(AVG(best_score), 0) AS avg_score
       FROM benchmarks`
    )
    .first();

  const items = rows.map((r, idx) => ({
    rank: idx + 1,
    displayName: r.display_name,
    score: r.score,
    bestScore: r.best_score,
    scoreUnit: r.score_unit,
    baselineDevice: r.baseline_device,
    cpuName: r.cpu_name,
    physicalCores: r.physical_cores,
    logicalProcessors: r.logical_processors,
    totalMemoryMb: r.total_memory_mb,
    durationSecs: r.duration_secs,
    samples: r.samples,
    peakTempC: r.peak_temp_c,
    peakPowerW: r.peak_power_w,
    appVersion: r.app_version,
    runCount: r.run_count,
    updatedAt: r.updated_at,
  }));

  return jsonResponse({
    ok: true,
    stats: {
      totalMachines: Number(statsRow?.total_machines ?? 0),
      totalRuns: Number(statsRow?.total_runs ?? 0),
      topScore: Number(statsRow?.top_score ?? 0),
      avgScore: Number(statsRow?.avg_score ?? 0),
    },
    items,
  });
}

async function handleSubmitBenchmark(request, db) {
  const contentLength = Number(request.headers.get("content-length") || 0);
  if (contentLength > MAX_BODY_BYTES) {
    return jsonResponse({ ok: false, error: "Payload too large" }, 413);
  }

  const rawText = await request.text();
  if (rawText.length > MAX_BODY_BYTES) {
    return jsonResponse({ ok: false, error: "Payload too large" }, 413);
  }

  let body;
  try {
    body = JSON.parse(rawText);
  } catch {
    return jsonResponse({ ok: false, error: "Invalid JSON payload" }, 400);
  }

  const machineId = sanitizeMachineId(body.machineId || body.machineIdHash || "");
  if (!machineId) {
    return jsonResponse({ ok: false, error: "Valid machineId is required" }, 400);
  }

  const score = Number(body.score);
  if (!Number.isFinite(score) || score <= 0 || score > 10_000) {
    return jsonResponse({ ok: false, error: "Invalid benchmark score" }, 400);
  }

  const cpuName = sanitizeText(body.cpuName || "", 120);
  if (!cpuName) {
    return jsonResponse({ ok: false, error: "cpuName is required" }, 400);
  }

  const incomingName = sanitizeText(body.displayName || "", 40);
  const cpuVendor = sanitizeText(body.cpuVendor || "", 40);
  const scoreUnit = "kApollo";
  const baselineDevice = "Apollo Moon Computer";
  const appVersion = sanitizeText(body.appVersion || "", 32);
  const benchmarkKind = sanitizeText(body.benchmarkKind || "cpu-raytrace-mt-v3", 48) || "cpu-raytrace-mt-v3";

  const physicalCores = Math.max(0, Math.min(512, Math.trunc(Number(body.physicalCores) || 0)));
  const logicalProcessors = Math.max(0, Math.min(1024, Math.trunc(Number(body.logicalProcessors) || 0)));
  const totalMemoryMb = Math.max(0, Math.min(16_777_216, Math.trunc(Number(body.totalMemoryMb) || 0)));
  const durationSecs = Number.isFinite(Number(body.durationSecs)) ? Math.max(1, Math.min(120, Number(body.durationSecs))) : 15.0;
  const samples = Math.max(0, Math.trunc(Number(body.samples) || 0));

  const peakTempRaw = body.peakTempC != null ? Number(body.peakTempC) : null;
  const peakTempC = peakTempRaw != null && Number.isFinite(peakTempRaw) && peakTempRaw > 0 && peakTempRaw < 150 ? Math.round(peakTempRaw * 10) / 10 : null;
  const peakPowerRaw = body.peakPowerW != null ? Number(body.peakPowerW) : null;
  const peakPowerW = peakPowerRaw != null && Number.isFinite(peakPowerRaw) && peakPowerRaw > 0 && peakPowerRaw < 2000 ? Math.round(peakPowerRaw * 10) / 10 : null;

  const now = new Date().toISOString();

  const existing = await db
    .prepare("SELECT display_name, best_score, run_count FROM benchmarks WHERE machine_id = ?")
    .bind(machineId)
    .first();

  if (!existing) {
    if (!incomingName) {
      return jsonResponse(
        {
          ok: false,
          needsDisplayName: true,
          error: "Display name is required for first-time submission.",
        },
        428
      );
    }

    await db
      .prepare(
        `INSERT INTO benchmarks (
           machine_id, display_name, score, best_score, score_unit, baseline_device,
           cpu_name, cpu_vendor, physical_cores, logical_processors, total_memory_mb,
           duration_secs, samples, peak_temp_c, peak_power_w, app_version,
           benchmark_kind, run_count, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?)`
      )
      .bind(
        machineId,
        incomingName,
        score,
        score,
        scoreUnit,
        baselineDevice,
        cpuName,
        cpuVendor,
        physicalCores,
        logicalProcessors,
        totalMemoryMb,
        durationSecs,
        samples,
        peakTempC,
        peakPowerW,
        appVersion,
        benchmarkKind,
        now,
        now
      )
      .run();

    const rank = await computeRank(db, score);
    console.log(JSON.stringify({ event: "benchmark_created", cpuName, score, rank }));
    return jsonResponse(
      {
        ok: true,
        updated: false,
        displayName: incomingName,
        score,
        bestScore: score,
        runCount: 1,
        rank,
        leaderboardUrl: "https://hotcpu.github.rocks",
      },
      201
    );
  }

  // Existing machine: keep prior display name if none provided, update score & keep best_score
  const finalName = incomingName || existing.display_name;
  const newBest = Math.max(Number(existing.best_score || 0), score);
  const newRunCount = Number(existing.run_count || 1) + 1;

  await db
    .prepare(
      `UPDATE benchmarks
       SET display_name = ?,
           score = ?,
           best_score = ?,
           score_unit = ?,
           baseline_device = ?,
           cpu_name = ?,
           cpu_vendor = ?,
           physical_cores = ?,
           logical_processors = ?,
           total_memory_mb = ?,
           duration_secs = ?,
           samples = ?,
           peak_temp_c = COALESCE(?, peak_temp_c),
           peak_power_w = COALESCE(?, peak_power_w),
           app_version = ?,
           benchmark_kind = ?,
           run_count = ?,
           updated_at = ?
       WHERE machine_id = ?`
    )
    .bind(
      finalName,
      score,
      newBest,
      scoreUnit,
      baselineDevice,
      cpuName,
      cpuVendor,
      physicalCores,
      logicalProcessors,
      totalMemoryMb,
      durationSecs,
      samples,
      peakTempC,
      peakPowerW,
      appVersion,
      benchmarkKind,
      newRunCount,
      now,
      machineId
    )
    .run();

  const rank = await computeRank(db, newBest);
  console.log(JSON.stringify({ event: "benchmark_updated", cpuName, score, bestScore: newBest, rank }));
  return jsonResponse({
    ok: true,
    updated: true,
    displayName: finalName,
    score,
    bestScore: newBest,
    runCount: newRunCount,
    rank,
    leaderboardUrl: "https://hotcpu.github.rocks",
  });
}

const LEADERBOARD_HTML = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>HotCPU Benchmark Leaderboard</title>
  <style>
    :root {
      --bg: #0c0f16;
      --panel: #131823;
      --card: #182030;
      --border: #273247;
      --text: #f1f5f9;
      --muted: #94a3b8;
      --amber: #ffb84d;
      --ember: #ff6b4a;
      --cyan: #38bdf8;
      --green: #4ade80;
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      font-family: "Segoe UI", system-ui, -apple-system, sans-serif;
      background: radial-gradient(circle at top right, rgba(255,184,77,0.10), transparent 36%),
                  radial-gradient(circle at top left, rgba(56,189,248,0.08), transparent 34%),
                  var(--bg);
      color: var(--text);
      min-height: 100vh;
    }
    .wrap { max-width: 1120px; margin: 0 auto; padding: 32px 20px 64px; }
    header {
      display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
      gap: 16px; margin-bottom: 24px;
    }
    .brand { display: flex; align-items: center; gap: 12px; }
    .logo {
      width: 42px; height: 42px; border-radius: 6px;
      background: linear-gradient(135deg, var(--ember), var(--amber));
      display: grid; place-items: center; font-weight: 800; color: #111; font-size: 20px;
      box-shadow: 0 8px 24px rgba(255,107,74,0.28);
    }
    h1 { margin: 0; font-size: 26px; letter-spacing: -0.02em; }
    .sub { color: var(--muted); font-size: 13.5px; margin-top: 2px; }
    .badge {
      padding: 6px 12px; border-radius: 4px; font-size: 12px; font-weight: 600;
      background: rgba(56,189,248,0.12); color: var(--cyan); border: 1px solid rgba(56,189,248,0.3);
    }
    .stats {
      display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
      gap: 14px; margin-bottom: 22px;
    }
    .stat-card {
      background: var(--card); border: 1px solid var(--border); border-radius: 6px;
      padding: 16px 18px;
    }
    .stat-label { color: var(--muted); font-size: 12px; text-transform: uppercase; letter-spacing: 0.06em; }
    .stat-val { font-size: 28px; font-weight: 800; margin-top: 6px; color: var(--amber); }
    .stat-val.cyan { color: var(--cyan); }
    .stat-val.white { color: var(--text); }
    .toolbar {
      display: flex; flex-wrap: wrap; gap: 12px; align-items: center; justify-content: space-between;
      margin-bottom: 14px;
    }
    input[type="search"] {
      flex: 1; min-width: 240px; max-width: 420px;
      background: var(--panel); color: var(--text); border: 1px solid var(--border);
      border-radius: 5px; padding: 10px 14px; font-size: 14px; outline: none;
    }
    input[type="search"]:focus { border-color: var(--amber); }
    .table-card {
      background: var(--panel); border: 1px solid var(--border); border-radius: 6px;
      overflow-x: auto;
    }
    table { width: 100%; border-collapse: collapse; min-width: 720px; }
    th, td { padding: 14px 16px; text-align: left; border-bottom: 1px solid rgba(39,50,71,0.7); }
    th {
      font-size: 11.5px; text-transform: uppercase; letter-spacing: 0.06em;
      color: var(--muted); background: rgba(24,32,48,0.7);
    }
    tr:last-child td { border-bottom: none; }
    tr:hover td { background: rgba(255,184,77,0.04); }
    .rank { font-weight: 800; width: 64px; }
    .rank-1 { color: #fbbf24; }
    .rank-2 { color: #cbd5e1; }
    .rank-3 { color: #f59e0b; }
    .user { font-weight: 700; color: var(--text); }
    .cpu { color: var(--text); font-size: 13.5px; }
    .meta { color: var(--muted); font-size: 12px; margin-top: 2px; }
    .score-num { font-weight: 800; font-size: 17px; color: var(--amber); }
    .bar-bg { width: 140px; height: 7px; border-radius: 3px; background: #0d121c; margin-top: 5px; overflow: hidden; }
    .bar-fill { height: 100%; border-radius: 3px; background: linear-gradient(90deg, var(--ember), var(--amber)); }
    .pill {
      display: inline-block; padding: 3px 8px; border-radius: 4px; font-size: 11.5px; font-weight: 600;
      background: rgba(255,255,255,0.06); color: var(--muted);
    }
    .empty { padding: 48px 20px; text-align: center; color: var(--muted); }
    footer { text-align: center; color: var(--muted); font-size: 12.5px; margin-top: 28px; }
  </style>
</head>
<body>
  <div class="wrap">
    <header>
      <div class="brand">
        <div class="logo">🔥</div>
        <div>
          <h1>HotCPU Benchmark Leaderboard</h1>
          <div class="sub">15-second multi-threaded CPU ray-trace · 1.0k = 1,000 Apollo Moon Computers (1969 AGC)</div>
        </div>
      </div>
      <div class="badge">hotcpu.github.rocks · Live Rankings</div>
    </header>

    <section class="stats">
      <div class="stat-card">
        <div class="stat-label">Top Apollo Power</div>
        <div class="stat-val" id="statTop">—</div>
      </div>
      <div class="stat-card">
        <div class="stat-label">Ranked Systems</div>
        <div class="stat-val cyan" id="statMachines">—</div>
      </div>
      <div class="stat-card">
        <div class="stat-label">Average Score</div>
        <div class="stat-val white" id="statAvg">—</div>
      </div>
      <div class="stat-card">
        <div class="stat-label">Total Benchmark Runs</div>
        <div class="stat-val white" id="statRuns">—</div>
      </div>
    </section>

    <div class="toolbar">
      <input id="search" type="search" placeholder="Search by username or CPU model (e.g. 9950X3D)..." />
      <div class="sub" id="statusText">Loading leaderboard…</div>
    </div>

    <div class="table-card">
      <table>
        <thead>
          <tr>
            <th>Rank</th>
            <th>User</th>
            <th>Processor</th>
            <th>Best / Last Score</th>
            <th>Thermals / Power</th>
            <th>Updated</th>
          </tr>
        </thead>
        <tbody id="tbody">
          <tr><td colspan="6" class="empty">Loading…</td></tr>
        </tbody>
      </table>
    </div>

    <footer>Powered by HotCPU · Cloudflare Workers &amp; D1</footer>
  </div>

  <script>
    const tbody = document.getElementById("tbody");
    const search = document.getElementById("search");
    const statusText = document.getElementById("statusText");
    let timer;

    function esc(s) {
      return String(s ?? "").replace(/[&<>"']/g, c => ({ "&":"&amp;","<":"&lt;",">":"&gt;","\\"":"&quot;","'":"&#39;" }[c]));
    }
    function fmtScore(n) {
      return Number(n || 0).toFixed(n < 10 ? 2 : 1) + "k";
    }
    function fmtDate(iso) {
      if (!iso) return "";
      const d = new Date(iso);
      return isNaN(d) ? iso : d.toLocaleDateString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
    }

    async function load(query = "") {
      try {
        const url = query ? "/api/benchmarks?q=" + encodeURIComponent(query) : "/api/benchmarks";
        const res = await fetch(url);
        const data = await res.json();
        if (!data.ok) throw new Error(data.error || "Failed");

        document.getElementById("statTop").textContent = data.stats.topScore > 0 ? fmtScore(data.stats.topScore) : "—";
        document.getElementById("statMachines").textContent = data.stats.totalMachines.toLocaleString();
        document.getElementById("statAvg").textContent = data.stats.avgScore > 0 ? fmtScore(data.stats.avgScore) : "—";
        document.getElementById("statRuns").textContent = data.stats.totalRuns.toLocaleString();

        const items = data.items || [];
        statusText.textContent = items.length + " system" + (items.length === 1 ? "" : "s") + " shown";

        if (!items.length) {
          tbody.innerHTML = '<tr><td colspan="6" class="empty">No benchmark results yet. Run HotCPU Benchmark to claim #1!</td></tr>';
          return;
        }

        const maxScore = Math.max(1, items[0].bestScore || 1);
        tbody.innerHTML = items.map(item => {
          const pct = Math.max(4, Math.min(100, (item.bestScore / maxScore) * 100));
          const medal = item.rank === 1 ? "🥇 #1" : item.rank === 2 ? "🥈 #2" : item.rank === 3 ? "🥉 #3" : "#" + item.rank;
          const rankClass = item.rank <= 3 ? "rank rank-" + item.rank : "rank";
          const cores = item.physicalCores ? item.physicalCores + "C / " + item.logicalProcessors + "T" : (item.logicalProcessors ? item.logicalProcessors + "T" : "");
          const thermals = [];
          if (item.peakTempC) thermals.push(item.peakTempC.toFixed(1) + "°C");
          if (item.peakPowerW) thermals.push(item.peakPowerW.toFixed(0) + " W");
          const runsNote = item.runCount > 1 ? " · " + item.runCount + " runs" : "";
          return \`
            <tr>
              <td class="\${rankClass}">\${medal}</td>
              <td>
                <div class="user">\${esc(item.displayName)}</div>
                <div class="meta">v\${esc(item.appVersion || "1.0")}\${runsNote}</div>
              </td>
              <td>
                <div class="cpu">\${esc(item.cpuName)}</div>
                <div class="meta">\${esc(cores)}\${item.samples ? " · " + (item.samples / 1e6).toFixed(1) + "M rays" : ""}</div>
              </td>
              <td>
                <div class="score-num">\${fmtScore(item.bestScore)} <span class="meta">Best · Apollo</span></div>
                <div class="meta">Last: \${fmtScore(item.score)}</div>
                <div class="bar-bg"><div class="bar-fill" style="width:\${pct.toFixed(1)}%"></div></div>
              </td>
              <td>\${thermals.length ? '<span class="pill">' + esc(thermals.join(" · ")) + '</span>' : '<span class="meta">—</span>'}</td>
              <td class="meta">\${esc(fmtDate(item.updatedAt))}</td>
            </tr>\`;
        }).join("");
      } catch (err) {
        statusText.textContent = "Error loading data";
        tbody.innerHTML = '<tr><td colspan="6" class="empty">Failed to load leaderboard.</td></tr>';
      }
    }

    search.addEventListener("input", () => {
      clearTimeout(timer);
      timer = setTimeout(() => load(search.value.trim()), 200);
    });
    load();
  </script>
</body>
</html>`;

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname;

    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }

    try {
      if (path === "/" || path === "/index.html" || path === "/leaderboard" || path === "/leaderboard/") {
        return new Response(LEADERBOARD_HTML, {
          headers: { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "public, max-age=60" },
        });
      }

      if (path === "/api/benchmarks" && request.method === "GET") {
        return await handleListBenchmarks(env.DB, url);
      }

      if (path === "/api/benchmarks" && request.method === "POST") {
        return await handleSubmitBenchmark(request, env.DB);
      }

      if (path.startsWith("/api/machines/") && request.method === "GET") {
        const machineId = decodeURIComponent(path.slice("/api/machines/".length));
        return await handleGetMachine(env.DB, machineId);
      }

      return jsonResponse({ ok: false, error: "Not found" }, 404);
    } catch (err) {
      console.error(JSON.stringify({ event: "worker_error", path, message: String(err?.message || err) }));
      return jsonResponse({ ok: false, error: "Internal server error" }, 500);
    }
  },
};
