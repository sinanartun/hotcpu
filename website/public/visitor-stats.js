// Google Analytics for the website and the leaderboard page. Nothing is loaded from Google and no
// cookie is set until the visitor accepts. The leaderboard Worker loads this file from the website.
(() => {
  const MEASUREMENT_ID = '';
  const CHOICE_KEY = 'stats-consent';
  if (!MEASUREMENT_ID) return;

  // Storage can be blocked by the browser; the visitor is then asked again on the next page.
  const readChoice = () => {
    try { return localStorage.getItem(CHOICE_KEY); } catch { return null; }
  };
  const saveChoice = (choice) => {
    try { localStorage.setItem(CHOICE_KEY, choice); } catch { /* not remembered */ }
  };

  let started = false;
  function start() {
    if (started) return;
    started = true;
    window.dataLayer = window.dataLayer || [];
    window.gtag = function gtag() { window.dataLayer.push(arguments); };
    window.gtag('consent', 'default', {
      analytics_storage: 'granted',
      ad_storage: 'denied',
      ad_user_data: 'denied',
      ad_personalization: 'denied',
    });
    window.gtag('js', new Date());
    window.gtag('config', MEASUREMENT_ID, {
      // Keeps the cookies off the other sites under github.rocks.
      cookie_domain: location.hostname,
      cookie_expires: 395 * 24 * 60 * 60,
      allow_google_signals: false,
      allow_ad_personalization_signals: false,
    });
    const script = document.createElement('script');
    script.async = true;
    script.src = `https://www.googletagmanager.com/gtag/js?id=${MEASUREMENT_ID}`;
    document.head.append(script);
  }

  function stop() {
    window[`ga-disable-${MEASUREMENT_ID}`] = true;
    document.cookie.split('; ').map((c) => c.split('=')[0]).filter((n) => /^_ga(_|$)/.test(n)).forEach((name) => {
      document.cookie = `${name}=; path=/; domain=${location.hostname}; max-age=0`;
      document.cookie = `${name}=; path=/; max-age=0`;
    });
    // A page that already runs Analytics is only clean again after a reload.
    if (started) location.reload();
  }

  let banner;
  function ask() {
    if (banner) return;
    const style = document.createElement('style');
    style.textContent = `
      .stats-banner{position:fixed;z-index:1000;left:16px;right:16px;bottom:16px;max-width:560px;margin:0 auto;padding:16px 18px;border-radius:6px;border:1px solid #334155;background:#161b22;color:#e6edf3;font:15px/1.5 'Segoe UI',system-ui,sans-serif;box-shadow:0 8px 30px rgba(0,0,0,.4)}
      .stats-banner p{margin:0 0 12px}
      .stats-banner a{color:#38bdf8;text-decoration:underline}
      .stats-banner div{display:flex;flex-wrap:wrap;gap:10px}
      .stats-banner button{flex:1;min-width:120px;padding:10px 14px;border-radius:4px;border:1px solid #38bdf8;background:transparent;color:#e6edf3;font:inherit;font-weight:600;cursor:pointer}
      .stats-banner button:hover,.stats-banner button:focus-visible{background:#1e3a4c}`;
    document.head.append(style);
    banner = document.createElement('section');
    banner.className = 'stats-banner';
    banner.setAttribute('aria-label', 'Cookie choice');
    banner.innerHTML = `
      <p>May we use Google Analytics cookies to count visits to this website?
        <a href="/privacy.html#website-analytics">Details</a></p>
      <div><button type="button" data-choice="denied">Decline</button><button type="button" data-choice="granted">Accept</button></div>`;
    banner.addEventListener('click', (e) => {
      const choice = e.target.dataset.choice;
      if (!choice) return;
      saveChoice(choice);
      banner.remove();
      banner = undefined;
      if (choice === 'granted') start();
      else stop();
    });
    document.body.append(banner);
  }

  document.querySelectorAll('[data-cookie-settings]').forEach((link) => {
    link.hidden = false;
    link.addEventListener('click', (e) => {
      e.preventDefault();
      ask();
    });
  });

  const choice = readChoice();
  if (choice === 'granted') start();
  else if (choice !== 'denied') ask();
})();
