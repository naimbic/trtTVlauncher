# Phone remote and TRT Home for Android

Four parts work together:

| Part | Where | What it does |
|---|---|---|
| **Remote API** (`relay/`) | your Coolify server, on a subdomain with HTTPS | passes the phone's commands home and the status back; keeps nothing on disk |
| **TV add-on** (`tv-addon/trt-remote.js`) | inside the TRT Home app on the LG TV | carries out app commands: Quran, adhan, today's aya, events, city |
| **TRT Home for Mac / Windows** | at home, same network as the TV | carries out TV commands: power on/off, volume, mute, inputs, PS5, Live TV, arrows, messages, links; also opens the TV app with the right mode when the add-on isn't connected |
| **Android app** (`android/dist/TRT-Home.apk`) | your phone, or an Android TV box | two icons: **TRT Remote** (the remote, works from any network) and **TRT Home** (the full home screen on the device itself) |

## 1. Put the API on Coolify
1. In Coolify: *New resource → Dockerfile* (or connect a git repository holding the `relay/` folder), with
   the build context set to the `relay` folder; it has its own `Dockerfile`.
2. Environment variable: `REMOTE_TOKEN` = a long random secret (for example 32 letters and digits).
   Keep it private: it's the key to your TV.
3. Port **8080**. Domain: your subdomain, for example `https://remote.yourdomain.com` (Coolify adds HTTPS).
4. Deploy, then open `https://remote.yourdomain.com/health`: it answers `{"ok": true}`.

## 2. Connect home
- **TV app**: copy `tv-addon/trt-remote.js` next to the TV app's `index.html`, add
  `<script src="trt-remote.js"></script>` just before `</body>`, set `url` and `token` at the top of
  the file, then package and install as usual (`ares-package`, `ares-install`).
- **Mac**: in TRT Home, TV button → *Phone remote*: paste the address and key, tick *Let the phone app
  reach the TV through this Mac*. The TV address must be set and paired (same panel).

## 3. The phone
**At home, no server needed:** open **TRT Remote** → ⚙ → *Find my TV* (or type its address) → *Pair with
the TV*, and accept the request on the TV. The phone then controls the TV directly on your Wi-Fi: on/off
(turn on "Mobile TV On" / Wake on LAN in the TV's settings), volume, arrows, all the TV's apps and inputs,
PS5, Live TV, TRT Home, messages, links, and opening the Quran, the adhan preview or today's aya in TRT Home.
The **TRT Home** icon's PS5 / Live TV buttons switch the paired TV too.

**From anywhere (optional):** the API below. When the TV can't be reached directly (you're out, or the
button needs the TV app's add-on, like next surah or city), the phone uses the API instead.

Install `android/dist/TRT-Home.apk` (allow installing from this source when asked). Open **TRT Remote**,
enter the same address and key. The two dots at the top show what is connected at home: *TV app* and *Mac*.
Power, volume and the arrows need the Mac; the Quran, adhan and city buttons work with either.

**TRT Home** (the second icon) is the whole home screen (the TV app from the latest commit, with its
photos, official Habous prayer times, Jumu'ah, adhan, Quran read-along and offline surahs), in landscape
and full screen. On an Android TV box it shows in the TV launcher.

## Rebuilding
- Android: `sh android/build.sh` (needs the Android SDK platform 35, build-tools 35.0.0 and JDK 17).
  The signing key is kept in `android/keystore/`: keep it, updates must be signed with the same key.
- API test on this computer: `REMOTE_TOKEN=some-long-secret PORT=8080 python3 relay/server.py`.
