# trtTVlauncher

A home screen for LG webOS TVs, made by [trtdigital.ma](https://www.trtdigital.ma).

- Clock, weather, Hijri date and countdowns to Ramadan and other Islamic events
- Prayer times from Morocco's Ministry of Habous (calculated for unpublished days), Jumu'ah, a countdown and an adhan screen
- Quran read-along with word highlighting, several reciters and backup audio sources
- Surah list (click the surah name), and your last places are remembered
- Rotating mosque backgrounds, PS5 and Live TV shortcuts
- `tv`: a Python script (standard library only) to control the TV from a computer

Tested on an LG 55UM7660PVA (webOS 4).

## Set up

1. Turn on Developer Mode on the TV and register it with the webOS CLI (`ares-setup-device`).
2. Add the files that are not in this repository:
   - `python3 tools/fetch_quran.py`, then `python3 tools/fetch_backup_sources.py`
   - optional, for offline recitation: `python3 tools/fetch_offline_audio.py`
   - mosque photos in `app/photos/`, matching the names in `app/mosques.js`
   - `python3 tools/fetch_prayer_times.py` for the official prayer times
   - reciter photos, optional, in `app/faces/` (see `RECITERS` in `app/index.html`)
   - your own adhan recording at `app/adhan.mp3` and `adhan/adhan.mp3`
3. Build and install:

```bash
ares-package --no-minify app -o dist
ares-install --device <name> dist/*.ipk
```

## The `tv` script

Set the TV's address with `TV_IP` and `TV_MAC`, or in `~/.config/lgtv-settings.json`:

```json
{ "ip": "192.168.1.50", "mac": "aa:bb:cc:dd:ee:ff" }
```

Run `./tv pair` once and accept the prompt on the TV. `./tv adhan` watches for prayer times, opens the home screen when the TV turns on and applies the PS5 play limit; the computer must stay awake.

## Credits

Quran text and word timings: [Quran.com](https://quran.com). Audio: Quran.com and [mp3quran.net](https://mp3quran.net). Weather: [Open-Meteo](https://open-meteo.com). Fonts: Inter and Cairo (SIL Open Font License). Official prayer times: [habous.gov.ma](https://www.habous.gov.ma). Calculated times and Hijri dates are estimates. The trtDigital logo belongs to trtDigital.
