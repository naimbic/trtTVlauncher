# Save the official prayer times published by Morocco's Ministry of Habous (habous.gov.ma) for the app's cities.
# The site publishes a few months at a time: run this again when new days appear.
import json, re, urllib.request
from datetime import date
from pathlib import Path
OUT = Path(__file__).resolve().parent.parent / 'app' / 'habous.js'
CITIES = (117, 58, 1, 104, 81, 14, 31)          # Agadir, Casablanca, Rabat, Marrakesh, Fez, Tangier, Oujda


def month(year, number):
    url = 'https://www.habous.gov.ma/data/horaires-%d-%02d.js' % (year, number)
    text = urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent': 'tv-home-prayer-times/1.0'}),
                                  timeout=30).read().decode()
    data = json.loads(text[text.index('push(') + 5:text.rindex(')')])      # read as data, never run
    assert data['annee'] == year and data['mois'] == number
    rows = {str(v['c']): v['h'] for v in data['villes'] if v['c'] in CITIES}
    assert all(len(row) == 6 and all(re.fullmatch(r'\d\d:\d\d', t) for t in row) for h in rows.values() for row in h)
    return rows


def update():
    try:
        saved = json.loads(OUT.read_text()[len('window.HABOUS='):-2])
    except (OSError, ValueError):
        saved = {}
    today = date.today()
    for step in (0, 1):
        year, number = today.year + (today.month + step - 1) // 12, (today.month + step - 1) % 12 + 1
        try:
            saved['%d-%02d' % (year, number)] = month(year, number)
        except Exception as error:               # not published yet, or no internet: keep what we have
            print('%d-%02d: %s' % (year, number, error))
    OUT.write_text('window.HABOUS=%s;\n' % json.dumps(saved, separators=(',', ':')))
    return saved


if __name__ == '__main__':
    for key, cities in sorted(update().items()):
        print(key, len(cities.get('117', [])), 'days')
