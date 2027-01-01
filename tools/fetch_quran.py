# Save every surah's words and reciter timings as small script files the TV app can load from its own storage.
import json, sys, time, urllib.request, os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
OUT = str(Path(__file__).resolve().parent.parent / 'app' / 'quran')
os.makedirs(OUT, exist_ok=True)
API = 'https://api.qurancdn.com/api/qdc/'
def get(url):
    for attempt in range(4):
        try:
            req = urllib.request.Request(url, headers={'User-Agent': 'tv-home-quran/1.0'})
            return json.load(urllib.request.urlopen(req, timeout=60))
        except Exception as e:
            err = e
            time.sleep(3 * (attempt + 1))
    raise RuntimeError('%s: %s' % (url, err))
chapters = {c['id']: c for c in get(API + 'chapters?language=en')['chapters']}
def surah(n):
    verses = get(API + 'verses/by_chapter/%d?words=true&word_fields=text_imlaei&per_page=300' % n)['verses']
    out = {'name': chapters[n]['name_arabic'], 'english': chapters[n]['name_simple'],
           'verses': [[w['text_imlaei'] for w in v['words'] if w['char_type_name'] == 'word'] for v in verses], 'audio': {}}
    for who, qdc in (('Mishary Alafasy', 7), ('Al-Sudais', 3), ('Al-Husary', 6)):
        f = get(API + 'audio/reciters/%d/audio_files?chapter=%d&segments=true' % (qdc, n))['audio_files'][0]
        out['audio'][who] = {'file': f['audio_url'], 'times': [
            {'from': int(t['timestamp_from']), 'to': int(t['timestamp_to']),
             'words': [[int(x) for x in g] for g in t['segments'] if len(g) > 2]} for t in f['verse_timings']]}
    for who, read, folder in (('Hassan Saleh', 299, 'hassan-saleh'), ('Ali Jaber', 76, 'ali-jaber')):
        t = get('https://www.mp3quran.net/api/v3/ayat_timing?surah=%d&read=%d' % (n, read))
        out['audio'][who] = {'file': 'https://cdn.mp3quran.net/audio/%s/r1/%03d.mp3' % (folder, n),
                             'times': [{'from': x['start_time'], 'to': x['end_time']} for x in t if x['ayah'] > 0]}
    short = [w for w, a in out['audio'].items() if len(a['times']) < len(out['verses'])]
    with open('%s/%d.js' % (OUT, n), 'w') as fh:
        fh.write('window.SURAH=%s;\n' % json.dumps(out, separators=(',', ':')))
    return (n, len(out['verses']), short)
with ThreadPoolExecutor(3) as pool:
    results = list(pool.map(surah, range(1, 115)))
names = []
for n in range(1, 115):
    d = json.loads(open('%s/%d.js' % (OUT, n)).read()[len('window.SURAH='):-2])
    names.append([d['name'], d['english'], len(d['verses'])])
with open(str(Path(OUT).parent / 'surahs.js'), 'w', encoding='utf-8') as fh:     # the list shown in the app
    fh.write('window.SURAHS=%s;\n' % json.dumps(names, ensure_ascii=False, separators=(',', ':')))
print('surahs', len(results), 'ayat', sum(r[1] for r in results))
print('incomplete timings', [(r[0], r[2]) for r in results if r[2]])
