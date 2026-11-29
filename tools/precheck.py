"""Pre-check before a .smod goes into shared-test-mods (session-rules.md): manifest, lang, guide and code references.
Sunny Lyrics registers no blocks, items or data, so the checks are: every translation key the code uses exists, every
setting and key label is translated, the guide files parse and point at real pages, no data/ folder sneaks in.
Run from the mod folder: python tools/precheck.py"""
import glob
import json
import os
import re
import sys

errors = []
lang = json.load(open('assets/sunnylyrics/lang/en_us.json', encoding='utf8'))
src = {f: open(f, encoding='utf8').read() for f in glob.glob('src/**/*.rs', recursive=True)}
code = '\n'.join(src.values())

for k in re.findall(r'tr\("([a-z0-9_.]+)"', code):
    if not k.startswith('gui.') and k not in lang:
        errors.append(f'missing translation: {k}')
for k in re.findall(r'"(sunnylyrics\.(?:setting|option)\.[a-z0-9_.]+)"', code):
    if k not in lang:
        errors.append(f'missing translation: {k}')
settings_rs = src.get(os.path.join('src', 'game', 'settings.rs'), '')
for k in re.findall(r's\("([a-z0-9_.]+)"\)', settings_rs):
    for key in (f'sunnylyrics.setting.{k}',):
        if key not in lang:
            errors.append(f'missing setting label: {key}')
for k in re.findall(r'o\("([a-z0-9_]+)"\)', settings_rs):
    if f'sunnylyrics.option.{k}' not in lang:
        errors.append(f'missing option label: sunnylyrics.option.{k}')
for k in re.findall(r'\.label\("([a-z0-9_.]+)"\)|\.category\("([a-z0-9_.]+)"\)', code):
    for key in k:
        if key and key not in lang:
            errors.append(f'missing key label: {key}')
for k, v in lang.items():
    if not isinstance(v, str) or not v.strip():
        errors.append(f'empty translation: {k}')

g = 'assets/sunnylyrics/ae2guide'
guide = json.load(open(f'{g}/guide.json', encoding='utf8'))
index = json.load(open(f'{g}/index.json', encoding='utf8'))
if not os.path.exists(f"{g}/{guide['start']}"):
    errors.append(f"guide start page missing: {guide['start']}")
for section in ('titles', 'positions', 'icons', 'parents'):
    for page in index.get(section, {}):
        if not os.path.exists(f'{g}/{page}'):
            errors.append(f'guide index names a missing page: {page}')
for page in glob.glob(f'{g}/*.md'):
    for link in re.findall(r'\]\(([^)]+\.md)\)', open(page, encoding='utf8').read()):
        if not os.path.exists(f'{g}/{link}'):
            errors.append(f'{page}: broken link {link}')

if os.path.exists('data'):
    errors.append('data/ exists: this mod registers no data; validate it with validate_data.py first')
manifest = open('sunrise-mod.toml', encoding='utf8').read()
if 'authors = ["Joeypc6"' not in manifest:
    errors.append('Joeypc6 must be first in authors')
if 'side = "both"' not in manifest:
    errors.append('expected side both (the party has a server part)')

for e in errors:
    print('ERROR', e)
print(f'precheck: {len(errors)} errors, {len(lang)} translations, {len(src)} source files')
sys.exit(1 if errors else 0)
