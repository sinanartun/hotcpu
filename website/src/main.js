import './style.css';
import { amazonProductUrl } from './amazon.js';

// OneLink handles marketplace matching after the visitor clicks a US link.
const products = {
  cooler: ['CPU cooler', import.meta.env.VITE_AMAZON_COOLER_ASIN],
  fan: ['Case fan', import.meta.env.VITE_AMAZON_FAN_ASIN],
  meter: ['Energy meter', import.meta.env.VITE_AMAZON_METER_ASIN],
};
for (const card of document.querySelectorAll('[data-gear]')) {
  const [label, asin] = products[card.dataset.gear];
  const url = amazonProductUrl(import.meta.env.VITE_AMAZON_US_TAG, asin);
  if (!url) continue;
  const link = document.createElement('a');
  link.href = url;
  link.rel = 'sponsored nofollow';
  link.textContent = `${label} on Amazon (paid link)`;
  document.getElementById('affiliate-disclosure').hidden = false;
  card.append(link);
}

// ── Theme Toggle (Dark / Light) ──────────────────────────────────────────────
const themeBtn = document.getElementById('theme-toggle');
const logoImg = document.getElementById('app-logo');
const html = document.documentElement;

const setTheme = (theme) => {
  html.setAttribute('data-theme', theme);
  localStorage.setItem('theme', theme);
  if (logoImg) {
    logoImg.src = theme === 'light' ? '/LogoLight256.png' : '/LogoDark256.png';
  }
};

const savedTheme = localStorage.getItem('theme');
const systemPrefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
setTheme(savedTheme || (systemPrefersDark ? 'dark' : 'light'));

window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => {
  if (!localStorage.getItem('theme')) {
    setTheme(e.matches ? 'dark' : 'light');
  }
});

if (themeBtn) {
  themeBtn.addEventListener('click', () => {
    const next = html.getAttribute('data-theme') === 'light' ? 'dark' : 'light';
    setTheme(next);
  });
}

// ── Interactive Hero Widget Showcase ─────────────────────────────────────────
const stage = document.getElementById('widget-stage');

document.querySelectorAll('.chip[data-style]').forEach((btn) => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('.chip[data-style]').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    if (stage) stage.setAttribute('data-style', btn.dataset.style);
  });
});

document.querySelectorAll('.swatch[data-wtheme]').forEach((btn) => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('.swatch[data-wtheme]').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    if (stage) stage.setAttribute('data-wtheme', btn.dataset.wtheme);
  });
});

// Subtle live simulated telemetry ticks for the hero widget mockup
const simCpuTemp = document.getElementById('sim-cpu-temp');
const simCpuLoad = document.getElementById('sim-cpu-load');
const simCpuBar = document.getElementById('sim-cpu-bar');
const simGpuTemp = document.getElementById('sim-gpu-temp');
const simGpuLoad = document.getElementById('sim-gpu-load');
const simGpuBar = document.getElementById('sim-gpu-bar');
const simNetDown = document.getElementById('sim-net-down');
const simNetUp = document.getElementById('sim-net-up');
const simNetBar = document.getElementById('sim-net-bar');
const simCostWall = document.getElementById('sim-cost-wall');

let tick = 0;
setInterval(() => {
  tick++;
  const cpuLoad = 20 + Math.round(Math.sin(tick * 0.7) * 9 + 9);
  const cpuTemp = 60 + Math.round(cpuLoad * 0.18);
  const gpuLoad = 24 + Math.round(Math.cos(tick * 0.5) * 10 + 10);
  const gpuTemp = 50 + Math.round(gpuLoad * 0.14);
  const down = (9.4 + Math.abs(Math.sin(tick * 0.6)) * 11.2).toFixed(1);
  const up = (1.1 + Math.abs(Math.cos(tick * 0.8)) * 2.1).toFixed(2);
  const wall = 215 + Math.round((cpuLoad + gpuLoad) * 0.75);

  if (simCpuTemp) simCpuTemp.textContent = String(cpuTemp);
  if (simCpuLoad) simCpuLoad.textContent = `${cpuLoad}%`;
  if (simCpuBar) simCpuBar.style.width = `${cpuLoad}%`;

  if (simGpuTemp) simGpuTemp.textContent = String(gpuTemp);
  if (simGpuLoad) simGpuLoad.textContent = `${gpuLoad}%`;
  if (simGpuBar) simGpuBar.style.width = `${gpuLoad}%`;

  if (simNetDown) simNetDown.textContent = `↓ ${down} MB/s`;
  if (simNetUp) simNetUp.textContent = `↑ ${up} MB/s`;
  if (simNetBar) simNetBar.style.width = `${Math.min(95, Math.round(parseFloat(down) * 4))}%`;

  if (simCostWall) simCostWall.textContent = `${wall} W`;
}, 1800);

// ── Live Leaderboard Preview (/api/benchmarks?limit=5) ───────────────────────
const lbBody = document.getElementById('lb-preview-body');

const escapeHtml = (str) =>
  String(str ?? '').replace(/[&<>"']/g, (c) => ({
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;',
  }[c]));

async function loadLeaderboardPreview() {
  if (!lbBody) return;
  try {
    const res = await fetch('https://hotcpu.github.rocks/api/benchmarks?limit=5');
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = await res.json();
    const rows = Array.isArray(data) ? data : (data.entries || data.results || []);
    if (!rows.length) {
      lbBody.innerHTML = '<div class="lb-loading">No benchmark scores uploaded yet. Be the first!</div>';
      return;
    }

    lbBody.innerHTML = rows.slice(0, 5).map((entry, idx) => {
      const rank = idx + 1;
      const name = escapeHtml(entry.display_name || entry.name || 'Anonymous');
      const cpu = escapeHtml(entry.cpu_name || entry.cpu || 'Unknown CPU');
      const scoreNum = Number(entry.best_score ?? entry.score ?? 0);
      const scoreText = `${scoreNum.toFixed(1)}k Apollo`;
      return `
        <div class="lb-row">
          <div class="lb-rank">#${rank}</div>
          <div>
            <div class="lb-name">${name}</div>
            <div class="lb-cpu">${cpu}</div>
          </div>
          <div class="lb-score">${scoreText}</div>
        </div>
      `;
    }).join('');
  } catch {
    lbBody.innerHTML = `
      <div class="lb-loading">
        Live scores are published at <a href="https://hotcpu.github.rocks/leaderboard" style="color:var(--primary-color);text-decoration:underline;">hotcpu.github.rocks/leaderboard</a>
      </div>
    `;
  }
}

loadLeaderboardPreview();

// ── Latest GitHub Release Tag ────────────────────────────────────────────────
const releaseEl = document.getElementById('release-version');
if (releaseEl) {
  fetch('https://api.github.com/repos/sinanartun/hotcpu/releases/latest')
    .then((r) => (r.ok ? r.json() : null))
    .then((rel) => {
      if (rel && rel.tag_name) {
        releaseEl.textContent = `Latest Version: ${rel.tag_name}`;
      }
    })
    .catch(() => {});
}

// ── Smooth Anchor Scroll ─────────────────────────────────────────────────────
document.querySelectorAll('a[href^="#"]').forEach((anchor) => {
  anchor.addEventListener('click', (e) => {
    const targetId = anchor.getAttribute('href');
    if (!targetId || targetId === '#') return;
    const target = document.querySelector(targetId);
    if (target) {
      e.preventDefault();
      target.scrollIntoView({ behavior: 'smooth' });
    }
  });
});
