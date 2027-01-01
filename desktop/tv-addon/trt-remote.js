/* TRT Home phone remote: lets the TV app take orders from your remote API (relay/server.py).
 * Add to the TV app: copy this file next to index.html, put
 *   <script src="trt-remote.js"></script>
 * just before </body> (after the main script), set the two values below, then package and install
 * as usual. Written for webOS 4's old browser: ES5 only, XHR long polling. */
var TRT_REMOTE = {
  url: 'https://remote.example.com',   // your API's address (the Coolify subdomain)
  token: 'PUT-THE-SAME-KEY-HERE'       // REMOTE_TOKEN set on the server
};

(function () {
  var results = [], busy = false, failures = 0;
  function $(id) { return document.getElementById(id); }
  function two(n) { return (n < 10 ? '0' : '') + n; }

  function state() {
    var s = {};
    try {
      s.city = CITIES[city][0];
      s.quran = {
        open: !!player,
        playing: !!(player && !player.paused),
        surah: surah ? surah.number : null,
        name: surah ? surah.english : '',
        ar: surah ? surah.name : '',
        aya: surah ? aya + 1 : null,
        total: surah ? surah.verses.length : null,
        reciter: RECITERS[reciter].en
      };
      if (pending) s.next = { name: pending.name, time: two(pending.at.getHours()) + ':' + two(pending.at.getMinutes()) };
      s.adhan = !!sound;
      s.intro = !!introTimer;
      s.events = $('events').className.indexOf('open') >= 0;
      s.resting = $('rest').className === 'on';
    } catch (e) {}
    return s;
  }

  function send(method, path, body, done) {
    var x = new XMLHttpRequest();
    x.open(method, TRT_REMOTE.url.replace(/\/$/, '') + path);
    x.setRequestHeader('Authorization', 'Bearer ' + TRT_REMOTE.token);
    if (body) x.setRequestHeader('Content-Type', 'application/json');
    x.timeout = 40000;
    x.onload = function () {
      var data = null;
      try { data = JSON.parse(x.responseText); } catch (e) {}
      done(x.status === 200 ? data : null);
    };
    x.onerror = x.ontimeout = function () { done(null); };
    x.send(body ? JSON.stringify(body) : null);
  }

  // Each order, done with the app's own functions (index.html).
  function run(c) {
    var arg = c.arg || {};
    switch (c.cmd) {
      case 'ping': return 'The TV app is here';
      case 'app.quran.open': if (!player) openQuran(); return 'Quran open';
      case 'app.quran.close': if (player) shutQuran(); return 'Quran closed';
      case 'app.quran.toggle': $('quran').onclick(); return player && !player.paused ? 'Playing' : 'Paused';
      case 'app.quran.next': if (!player) openQuran(); $('qnext').onclick(); return 'Next surah';
      case 'app.quran.prev': if (!player) openQuran(); $('qprev').onclick(); return 'Previous surah';
      case 'app.quran.reciter': if (!player) openQuran(); $('qwho').onclick(); return 'Reciter: ' + RECITERS[reciter].en;
      case 'app.quran.surah':
        var sn = +(arg.n !== undefined ? arg.n : arg), sa = +(arg.aya || 0);
        if (!(sn >= 1 && sn <= 114)) throw new Error('Surah 1 to 114');
        if (!player) openQuran();
        if (typeof hideList === 'function') hideList();
        loadSurah(sn, sa, 1);
        return 'Surah ' + sn + (window.SURAHS ? ' · ' + SURAHS[sn - 1][1] : '');
      case 'app.adhan.preview': celebrate(prayerName(), true); return 'Adhan preview';
      case 'app.adhan.stop': stopAdhan(); return 'Adhan stopped';
      case 'app.intro': showIntro(); return "Today's aya or dua";
      case 'app.events': showEvents($('events').className.indexOf('open') < 0); return 'Events card';
      case 'app.city':
        var n = +(arg.n !== undefined ? arg.n : arg), buttons = $('settings').querySelectorAll('button');
        if (!buttons[n]) throw new Error('No such city');
        buttons[n].onclick();
        return 'City: ' + CITIES[n][0];
      case 'app.toast': toast(String(arg.text || arg).slice(0, 120)); return 'Shown';
    }
    throw new Error('Unknown command');
  }

  function loop() {
    if (busy || !TRT_REMOTE.url || /example\.com/.test(TRT_REMOTE.url)) return;
    busy = true;
    send('POST', '/api/agent/report', { agent: 'tvapp', status: state(), results: results }, function (ok) {
      if (ok) results = [];
      send('GET', '/api/agent/poll?agent=tvapp&wait=25', null, function (data) {
        busy = false;
        if (!data) {                        // offline or wrong key: try again a little later
          failures = Math.min(failures + 1, 6);
          return setTimeout(loop, 5000 * failures);
        }
        failures = 0;
        (data.commands || []).forEach(function (c) {
          var r = { id: c.id, ok: true, message: '' };
          try { r.message = run(c) || 'Done'; } catch (e) { r.ok = false; r.message = String(e.message || e); }
          results.push(r);
        });
        setTimeout(loop, results.length ? 100 : 300);
      });
    });
  }
  setTimeout(loop, 3000);
})();
