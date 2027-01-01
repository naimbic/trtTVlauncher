# TRT Home — rules and numbers, with where they come from

## How this was read
- **`tv` (the control script)** is Python, not machine code: `core_target_open` opens it as text and the
  native tools (`native_functions_list`, `native_strings_find`, `native_function_pseudocode`) refuse it
  ("not native machine code"). Its compiled form, `__pycache__/tvcpython-314.pyc` (Python 3.14), was
  decompiled with `formats_bytecode_show` into 33 code objects (evidence
  `ev_38b3b8de686c3b6312877067b6faf081bf3ac82bf9c7f8ff46412b9aa3d94cea`). Functions are cited as
  `pyc#<code object>@<line>`. That tool lists names and constants but does not decode instructions, so
  formulas were read from the script's source at the same lines. The .pyc is from an older copy of
  the script (19 495 bytes, with the TV address written in). The current script reads the address
  from `~/.config/lgtv-settings.json` instead, and so does this app.
- **The TV page** (`app/index.html`, v1.29.0) is JavaScript: mapped with `js_app_map`
  (evidence `ev_2d3bd5819220c07e11f6c9e46bd1cdb7b24195e671404c614e778211c27b9cda`, 79 functions).
  Functions are cited by their graph id `fn:index.html#inline-3#<name>@<line>`; file line = 371 + line.

Nothing below is estimated unless it says so.

## Prayer times — `fn:…#prayerTimes@14` (file 385), `hours@23`; `pyc#14 prayer_times@202`, `pyc#15 hours@215`
- `d = Date.UTC(y, m, day, 12)/86400000 - 10957.5`
- `g = 357.529 + 0.98560028 d` (deg), `q = 280.459 + 0.98564736 d`
- `L = q + 1.915 sin g + 0.02 sin 2g`, `e = 23.439 - 0.00000036 d`
- `decl = asin(sin e · sin L)`, `ra = atan2(cos e · sin L, cos L)/15`
- `eqt = ((q/15 - ra) % 24 + 36) % 24 - 12`, `noon = 12 - eqt - lng/15` (hours UTC)
- `hours(alt) = acos(clamp((sin alt - sin lat sin decl)/(cos lat cos decl), -1, 1))/15`
- Fajr `noon - hours(-19)`; Dhuhr `noon + 5/60`; Asr `noon + hours(atan(1/(1+tan|lat-decl|)))`;
  Maghrib `noon + hours(-0.833) + 5/60`; Isha `noon + hours(-17)`. The docstring at `pyc#14` says so:
  "Fajr 19, Isha 17, +5 min Dhuhr and Maghrib".
- Minutes: `Math.round(h·60)` (halves up) → `prayer::js_round`.
- Check: for Agadir on 2027-01-01 the original script (`tv times`) and this app both give
  06:05 / 12:47 / 15:30 / 17:53 / 19:09.
- Cities — top-level `CITIES` (file 374): Agadir 30.43/-9.60 (default; also `pyc#0` constants
  "TV_LAT" "30.43", "TV_LNG" "-9.60"), Casablanca 33.57/-7.59, Rabat 34.02/-6.83, Marrakesh 31.63/-7.99,
  Fez 34.03/-5.00, Tangier 35.77/-5.80, Oujda 34.68/-1.91.

## Countdown and cards — `render@93`, `buildCards@35`, `hm@36`
- Next = first prayer later than now; after Isha, tomorrow's Fajr.
- Label `"next in " + floor(s/3600) + "h " + pad(floor(s/60)%60) + "m " + pad(s%60) + "s"`,
  with `s = ceil((target-now)/1000)`.
- Rebuild only when `city:next` changes. The other four start at `(next+k) % 5`, k=1..4, and past ones are dimmed.
- Trigger: `pending` = previous target; when `now >= at` and `now - at < 60000`, celebrate.

## Celebration — `celebrate@66`, `burst@46`
- "It's time!"; class `due` (jump keyframes: 15% scale(1.12,.86), 40% translateY(-4vw) rotate(-9°),
  60% translateY(-3vw) rotate(9°), 80% scale(1.1,.9); 0.9 s ×2); 18 stars.
- 2000 ms: flip out (0.5 s). 2500 ms: cards rebuilt for the next prayer (demo: one further),
  "next up", flip in (1 s), new burst. 4500 ms: `startAdhan`. Demo: `stopAdhan` after 30000 ms.
- Burst: star i at angle i/18·2π, distance stage width × (0.09 + (i%3)·0.035), ★ for odd i, ✦ for even,
  colours #ffe7a3 #9fd8ff #fff #ffb3c7, 1.2 s, removed at 1.4 s.

## Adhan — `startAdhan@168`, `sound.onended@180`, `sound.onerror@181`, `stopAdhan@186`, `onMap@145`, `updateEarth@149`
- Hides the intro, stops the previous adhan, closes the Quran; title "حان وقت صلاة <AR>" / "Time for <name>".
- Recording ends → screen closes 60000 ms later; load error → toast "Could not load the adhan".
- Map: `r = (90-lat)/180·1000`, `a = (lon+9.6)·π/180`, point `(-r sin a, -r cos a)`;
  `day = floor((now - Jan 0)/864e5)`, `dec = 23.44 sin(2π(284+day)/365)`, |dec| ≥ 0.2;
  `sunLon = -15(UTC h + m/60 - 12)`; night edge `lat = atan(-cos(lon-sunLon)/tan dec)` every 3°;
  dec > 0 adds the outer ring to the night path.

## Background photos — `render@93`, `showMosque@578`, `img.onerror@592`, `frost@124`, `replay@195`
- `slot = floor(ms/600000)` (10 min), photo `slot % MOSQUES.length` over the whole list; up to 3 tries
  on the next ones if a photo fails.
- Frost: card canvas `max(4, w/24) × max(3, h/24)` px of the photo behind it, at 75 % opacity.

## Weather — `weather@613`, `x.onload@615`, `weatherIcon@599`
- Hourly (`floor(ms/3600000)` changes); Open-Meteo `current_weather`; `Math.round(temperature)+"°"`;
  icons: 0/1 sun (day) or moon, 45/48 fog, ≥95 storm, 71-77/85/86 snow, ≥51 rain, else cloud.

## Opening aya / dua — `showIntro@209`, `hideIntro@241`, keydown@250
- Not while the adhan plays. `day = floor((ms - tzOffset·60000)/86400000)`; `day % 2` → dua, else aya;
  item `list[floor(day/2) % len]`; 15000 ms; Back closes it.
- Arabic size n<90 4vw, <180 3.1, <300 2.4, else 1.9; English <160 1.6vw, <320 1.35, else 1.15.

## Rest screen — `readLaunch@258`, `showRest@269`
- Shown while `restUntil > now`; "mm:ss" left. (The TV page gets `restUntil` from the watcher;
  here the TV monitor sets it.)

## Hijri and events — `showHijri@286`, `showEvents@676`, `$(hilal).onclick@681`
- Month index = last table row starting ≤ today; `day = today - start + 1`; line
  `day(ar-EG) + " " + MONTHS[m-1] + " " + year(ar-EG, no grouping) + " هـ"`.
- Events (month, day): 1/1, 1/10, 3/12, 7/27, 9/1 Ramadan, 9/27, 10/1, 12/9, 12/10;
  `left = start + day - 1 - today`, kept when ≥ 0, sorted. Main = Ramadan
  ("day/days to Ramadan", "Ramadan Mubarak" at 0, in Ramadan "Ramadan, day" + day number).
  The card is hidden with no main event; the crescent button always shows. Three next other events,
  "Nd" or "today".

## Quran — `openQuran@342`, `isSaved@361`, `checkNet@362`, `loadSurah@371`, `openSurah@385`, `sourcesFor@410`, `useSource@423`, `nextSource@434`, `watchAudio@445`, `showAya@451`, `wordAt@476`, `glideTo@487`, `follow@495`, `playFrom@511`, `closeQuran@523`, `$(quran).onclick@545`, `$(qprev)@551`, `$(qnext)@552`, `$(qwho)@554`, `idleQuran@718`
- Saved surahs: `n === 1 || n >= 78`. Internet check: GET open-meteo with a 4000 ms timeout.
  Offline and not saved: step -1 or none → 1, else → 78, aya 0, toast.
- Sources: saved (Alafasy, Alafasy times) when offline, or first when reciter is Alafasy; then for
  `[reciter, 0]` (or `[0]`): saved before Alafasy's online files, each reciter's file then backup.
- `nextSource`: next source from the same aya with a toast, else "No internet: the recitation cannot play".
  `watchAudio`: no progress for 12000 ms while playing → next source (here: the download's 12 s
  read timeout, the same limit).
- `follow` every 100 ms: aya = largest i with `times[i].from ≤ t`; `wordAt`: last word with start ≤ t,
  or, without word times, the letter share `(t-from)/(to-from)` of the aya's letters.
- Text size by `words.join(' ').length`: <90 5.4vw, <220 4.3, <500 3.3, else 2.5. Aya mark `﴿n﴾`.
- End of surah → `number % 114 + 1`; previous `(n+112) % 114 + 1`; reciter cycles
  `(r+1) % 5` and reloads the same aya. Idle 15 min (`IDLE_MS`) with no intro, adhan or rest → open.

## Shortcuts and toasts — `openWithWave@642`, `launch@634`, `toast@627`, `$(ps5)@656`, `$(live)@657`, `$(logo)@658`, `b.onclick@665`
- Wave 0.65 s, launch at 600 ms, fade at 1800 ms, removed at 2300 ms. PS5 = `com.webos.app.hdmi1`,
  Live TV = `com.webos.app.livetv`. Toast 2500 ms. City choice resets weather and the cards.

## TV remote — `tv` script bytecode
- `pyc#8 TV.__init__@130`: "wss://", ":3001/", then "ws://", ":3000/".
- `pyc#9 TV._register@138`: PROMPT pairing, manifestVersion 1, the 17 permissions of `pyc#0`,
  "client-key"; prompt message "Accept the connection request on the TV with your remote..."; 90 s wait.
- `pyc#10 TV._save@161`: key per TV address in `lgtv.json`, mode 600.
- `pyc#11 TV.call@169`: "ssap://" + uri, error on type "error" or returnValue false.
- `pyc#12 TV.keys@184`: pointer socket, "type:button\nname:<KEY>\n\n", 0.3 s apart.
- `pyc#13 wake@192`: MAC bytes ×16 after 6×FF, to `<net>.255`, port 9, 3 times, "Wake signal sent.".
- `pyc#16 serve_adhan@226`, `pyc#20 reply@241`: only "/adhan.mp3", only to the TV's address,
  ranges `bytes=(\d+)-(\d*)`, 206 with Content-Range.
- `pyc#22 connect@270`: 4 tries, 5 s apart.
- `pyc#23 play_adhan@280`: skip if TRT Home (`ma.trtdigital.tvhome`) is on screen; pause; toast
  "Time for <name>"; `system.launcher/open` the adhan address; wait `TV_ADHAN_SECONDS` = 210;
  go back to the previous app if a "browser" app is still showing.
- `pyc#28 PlayGuard.tick@336`: step = clamp(now-last, 0, 30); resting and PS5 on screen → "rest";
  PS5 after ≥ REST minutes away → count reset; played ≥ PLAY·60 → rest until now + REST·60;
  played ≥ (PLAY-5)·60 → "warn" once. PLAY = 60, REST = 10 (`pyc#0`: "TV_PLAY_MINUTES" "60",
  "TV_REST_MINUTES" "10"); file `lgtv-playtime.json`.
- `pyc#29 guard_play@362`: "5 minutes left, then <REST> minutes rest"; rest → launch TRT Home with
  `restUntil` in ms.
- `pyc#30 watch_adhan@379`: checks ≤ 5 s apart; TV turns on → wait 8 s → launch TRT Home with
  `intro: true` ("TV switched on: opened TRT Home").
- `pyc#31 main@409`: volume only 0-100; YouTube via `youtube.leanback.v4` with `contentTarget`.

## Where this desktop version differs
- Background videos (`showVideo@564`) show their still photo; no video decoder. (estimated choice)
- PS5 / Live TV / logo / gear: a computer can't launch webOS apps, so PS5 and Live TV switch the paired
  TV, the logo opens the website in the browser, the gear opens these settings, and a TV button opens
  the remote.
- Online recitations download once, then play from the cache (the TV streams them).

## The little friend (new, asked for by the person; not in the TV app)
- A round fellow with curly hair and a beard, no eyes or mouth, white robe. Shows only while the Quran
  is off and no intro, adhan, rest screen or prayer celebration covers the home screen; turn him off in Settings.
- First visit 6 s after the app opens, then every 35-90 s (chosen at random). He peeks in from the left,
  right or top edge, runs (16 vw/s) toward the Quran button, has one mishap on the way (slips and
  lies on his back, tumbles, or bonks onto the prayer panel), then bumps into the PS5 button,
  the Live TV button or the next-prayer card instead (it shakes), gets dizzy and wanders off.
- Clicked, he hears you (sound waves), runs under the Quran button, jumps, presses play (the Quran
  opens), cheers and leaves. "Call the little friend" in Settings brings him out at once.
- These timings are my own choices (estimated), not values from the original.

## Drawing rate (desktop only, to keep the computer cool)
- The TV page redraws at the browser's pace; here the window redraws only as often as needed:
  ~40 frames/s during quick movements (celebration, stars, wave, little friend, intro rising, adhan
  arriving, photo fading, a card opening), ~30 while the Quran plays, ~25 otherwise, ~20 when the
  window isn't focused, 1 when minimised. egui shortens each requested delay by one predicted frame,
  so that frame is added back. After a photo has faded in, the old one isn't drawn any more.
- Measured on this Mac over 20-25 s: before, 107 frames/s (the display's full rate); after,
  ~22 frames/s on average including the opening animations and a visit from the little friend.

## From commit aa4f3a4 "Official Habous prayer times, Jumu'ah, and exact mid-surah playback"
Read with `git show origin/main` in the person's repository (their folder wasn't changed; it has
unsaved local edits, so nothing was merged into it).
- `refreshHabous` / `prayerTimes` (index.html), `official_times` / `prayer_times` (tv): the official
  table from `https://www.habous.gov.ma/data/horaires-YYYY-MM.js`, read as data between `push(` and the
  last `)`, checked (`annee`, `mois`, 6 `HH:MM` per day, all 7 cities). Columns Fajr, Chorouq, Dhuhr,
  Asr, Maghrib, Isha; city codes Agadir 117, Casablanca 58, Rabat 1, Marrakesh 104, Fez 81,
  Tangier 14, Oujda 31. This month and next, at start and every 6 h; the last 3 months kept.
  Days not published are calculated as before. Here: `prayer::refresh_official`, cached in
  `habous.json`. Check: Agadir 2027-01-01 official 06:04 / 12:47 / 15:30 / 17:54 / 19:09 is what the
  app shows (calculated Fajr would be 06:05).
- Friday: the noon prayer is "Jumu’ah" / "الجمعة"; `JUMUAH_TIME` (your mosque's time, empty = Dhuhr
  time) here in Settings. The Hijri line adds `  ·  الجمعة HH:MM` for this Friday or, once it has
  passed, next Friday (`showHijri`).
- `wordAt`: without word timings it returns -1 ("do not guess") and the whole aya shows in #ffd86b.
- `LEAD` = 80 ms: the highlight follows `position + 80`. Glide and word colour transitions 0.12 s.
- Exact mid-surah playback (`ExactAudio`): the TV fetches from the exact byte because its player
  jumps seconds off. The desktop already downloads the file and seeks exactly (symphonia,
  accurate seek), so nothing changed here.

## Phone remote (new, asked for by the person)
- API (`relay/server.py`): `POST /api/command {cmd, arg}` → app commands (`app.*`) go to the TV app
  when it's connected (seen in the last 45 s), everything else to the Mac; waits up to 6 s for "done".
  Agents long-poll `GET /api/agent/poll?agent=tvapp|mac&wait=25` and `POST /api/agent/report`.
  Bearer key `REMOTE_TOKEN` (≥ 16 characters), compared in constant time.
- Mac stand-ins when the TV app isn't connected: open TRT Home with `{quran: true}`, `{quran: false}`,
  `{demo: true}`, `{intro: true}`: the launch parameters `readLaunch` already understands.

## From commit 3a6dc84 "Surah list and remembered places" (pulled into the person's folder)
- `showList` / `#surahs`: the surah name in the Quran card is a button; it opens a full-screen list
  (rgba(5,10,28,.96)): "Surahs · السور", a close button, the last places ("▶ <surah> · aya N", gold
  border), then all 114 surahs six to a row (14.4×6.4 vw, Arabic 1.9 vw right, "n · English" 1.05 vw),
  the current one outlined in gold, scrolled so it sits a third of the way down. Back/Esc closes it
  first (unless the adhan is on); closing the Quran closes it.
- `marks` / `setMark`: up to 5 places, newest first, one per surah; an aya > 0 is remembered as it
  shows; finishing a surah removes it; with none saved, the saved position counts if its aya > 0.
- `choose`: plays the picked surah from the picked aya (`loadSurah(n, i, 1)`).
- Names from `surahs.js` (`tools/fetch_quran.py`): [Arabic, English, number of ayat].
- Phone remote: `app.quran.surah {n}` plays a surah through the TV app.

## Android: direct TV control (no server needed at home)
- `LgTv.java` follows the `tv` script on the phone: wss :3001 (self-signed certificate accepted, as
  the script does) then ws :3000; PROMPT pairing with the 17 permissions; client key saved per TV
  address; `ssap://` calls; the pointer socket for keys; Wake-on-LAN (6×FF + MAC×16 to x.x.x.255 and
  255.255.255.255, port 9, 3 times); SSDP search for `urn:lge-com:service:webos-second-screen:1`
  (~3 s) for "Find my TV". After pairing the MAC is read from `connectionmanager/getinfo` when allowed.
- The connection is reused for 60 s (quick key presses) and retried once if it went stale.
- Remote routing: straight to the TV when paired; on failure (away from home) or for buttons only the
  TV app can do (next/previous surah, reciter, city, events), through the API if one is set.
- Tested against a stand-in TV speaking the same protocol: prompt, key saved, getVolume,
  listLaunchPoints, launch TRT Home with `{quran: true}`, keys UP/ENTER, reconnect with the key, turnOff.
