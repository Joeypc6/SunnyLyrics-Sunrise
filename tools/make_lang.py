"""Write assets/sunnylyrics/lang/en_us.json: every tr("key", "English") in src/, plus settings and key labels.
Run from the mod folder: python tools/make_lang.py"""
import glob
import json
import re

d = {}
for f in glob.glob('src/**/*.rs', recursive=True):
    s = open(f, encoding='utf8').read()
    # tr("key", "English"), say("key", "English") and ("key", "English") pairs.
    for k, v in re.findall(r'"((?:sunnylyrics|key)\.[a-z0-9_.]+)",\s*"([^"]*)"', s):
        if not k.startswith('gui.'):
            d[k] = v
d.update({
    "key.categories.sunnylyrics": "Sunny Lyrics",
    "key.sunnylyrics.toggle": "Show / hide lyrics",
    "key.sunnylyrics.panel": "Lyrics panel",
    "key.sunnylyrics.previous": "Previous track",
    "key.sunnylyrics.play_pause": "Play / pause",
    "key.sunnylyrics.next": "Next track",
})
d = dict(sorted(d.items()))
with open('assets/sunnylyrics/lang/en_us.json', 'w', encoding='utf8') as out:
    json.dump(d, out, ensure_ascii=False, indent=2)
    out.write('\n')
print(len(d), 'keys')
