# Al-Fatiha and Juz Amma (Alafasy, about 54 MB) so they play without internet.
import json, urllib.request, os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
APP = str(Path(__file__).resolve().parent.parent / 'app')
os.makedirs(APP + '/audio/alafasy', exist_ok=True)
def get(n):
    url = json.loads(open('%s/quran/%d.js' % (APP, n)).read()[13:-2])['audio']['Mishary Alafasy']['file']
    req = urllib.request.Request(url, headers={'User-Agent': 'tv-home-quran/1.0'})
    data = urllib.request.urlopen(req, timeout=120).read()
    open('%s/audio/alafasy/%d.mp3' % (APP, n), 'wb').write(data)
    return len(data)
with ThreadPoolExecutor(3) as p:
    sizes = list(p.map(get, [1] + list(range(78, 115))))
print(len(sizes), 'files', round(sum(sizes) / 1e6), 'MB')
