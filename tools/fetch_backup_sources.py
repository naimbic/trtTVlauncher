# Add a second audio source (mp3quran.net) to each saved surah, for the reciters that have one.
import json, sys, time, urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
OUT = str(Path(__file__).resolve().parent.parent / 'app' / 'quran')
ALT = {'Mishary Alafasy': (123, 'mishary-alafasy'), 'Al-Sudais': (54, 'abdulrahman-sudais'), 'Al-Husary': (118, 'mahmoud-husary')}
def get(url):
    for attempt in range(4):
        try:
            return json.load(urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'tv-home-quran/1.0'}), timeout=60))
        except Exception as e:
            err = e
            time.sleep(3 * (attempt + 1))
    raise RuntimeError('%s: %s' % (url, err))
def surah(n):
    path = '%s/%d.js' % (OUT, n)
    data = json.loads(open(path).read()[len('window.SURAH='):-2])
    missing = []
    for who, (read, folder) in ALT.items():
        t = get('https://www.mp3quran.net/api/v3/ayat_timing?surah=%d&read=%d' % (n, read))
        times = [{'from': x['start_time'], 'to': x['end_time']} for x in t if x['ayah'] > 0]
        if len(times) < len(data['verses']):
            missing.append(who)
            continue
        data['audio'][who]['backup'] = {'file': 'https://cdn.mp3quran.net/audio/%s/r1/%03d.mp3' % (folder, n), 'times': times}
    open(path, 'w').write('window.SURAH=%s;\n' % json.dumps(data, separators=(',', ':')))
    return (n, missing)
with ThreadPoolExecutor(3) as pool:
    res = list(pool.map(surah, range(1, 115)))
print('surahs', len(res), 'without backup timings', [r for r in res if r[1]][:10], sum(bool(r[1]) for r in res))
