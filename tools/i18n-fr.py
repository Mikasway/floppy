# The French dictionary lives in locales/fr.po (msgid = the English the code writes, msgstr =
# the French). This reads it and writes crates/slot-ui/src/i18n_fr.rs. Run: python3 tools/i18n-fr.py
# An English with a `{}`/`{n}` hole in it goes in TEMPLATES, the rest in EXACT; its `#. template`
# line only tells the translator, and the run stops if the two disagree. A `#. wrap` line splits the
# Rust tuple over several lines; any other `#.` comment is the translator's and is ignored. Untranslated and fuzzy entries are skipped, and listed.
# Stdlib only: a minimal .po reader, no gettext tooling needed.
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ESC = {'n': '\n', 't': '\t', '"': '"', '\\': '\\'}


def unquote(s):
    s = s.strip()
    assert s.startswith('"') and s.endswith('"'), s
    out, i, body = [], 0, s[1:-1]
    while i < len(body):
        c = body[i]
        if c == '\\':
            i += 1
            out.append(ESC[body[i]])
        else:
            out.append(c)
        i += 1
    return ''.join(out)


def read_po(path):
    entries, cur, field = [], None, None

    def flush():
        if cur and cur.get('msgid'):
            entries.append(cur)

    for line in path.read_text(encoding='utf-8').split('\n'):
        line = line.rstrip('\r')
        if not line.strip():
            continue
        if cur is None or (line.startswith('#') and field is not None) or (line.startswith('msgid ') and field is not None):
            flush()
            cur, field = {'comments': [], 'flags': []}, None
        if line.startswith('#.'):
            if line[2:].strip() in ('template', 'wrap'):
                cur['comments'].append(line[2:].strip())
        elif line.startswith('#,'):
            cur['flags'] += [f.strip() for f in line[2:].split(',')]
        elif line.startswith('#'):
            pass
        elif line.startswith('msgid '):
            field = 'msgid'
            cur[field] = unquote(line[6:])
        elif line.startswith('msgstr '):
            field = 'msgstr'
            cur[field] = unquote(line[7:])
        elif line.startswith('"'):
            cur[field] += unquote(line)
        else:
            raise SystemExit(f'unreadable .po line: {line!r}')
    flush()
    return entries


ex, te, skipped, wrong = [], [], [], []
for e in read_po(ROOT / 'locales/fr.po'):
    if not e.get('msgstr') or 'fuzzy' in e['flags']:
        skipped.append(e['msgid'])
        continue
    template = re.search(r'\{n?\}', e['msgid']) is not None
    if template != ('template' in e['comments']):
        wrong.append(e['msgid'])
    (te if template else ex).append((e['msgid'], e['msgstr'], 'wrap' in e['comments']))
for k in skipped:
    print('SKIPPED (untranslated or fuzzy):', k)
if wrong:
    raise SystemExit('`#. template` must mark exactly the msgids with a `{}`/`{n}` hole: ' + ', '.join(map(repr, wrong)))

keys = {k for k, _, _ in ex}
assert len(keys) == len(ex), [k for k in keys if [a for a, _, _ in ex].count(k) > 1]
for k, v, _ in ex:
    if v in keys and v != k:
        print('COLLISION', k, '->', v)


def rs(s): return s.replace('\\', '\\\\').replace('"', '\\"')


def tuple_lines(k, v, wrap):
    if wrap:
        return ['    (', f'        "{rs(k)}",', f'        "{rs(v)}",', '    ),']
    return [f'    ("{rs(k)}", "{rs(v)}"),']


out = ['// Generated: the French for every English string slot draws. Keys are the English as the code',
       '// writes it; `{}` in a template stands for a name the code puts in.', '',
       'pub(crate) const EXACT: &[(&str, &str)] = &[']
for e in ex:
    out += tuple_lines(*e)
out += ['];', '', 'pub(crate) const TEMPLATES: &[(&str, &str)] = &[']
for e in te:
    out += tuple_lines(*e)
out += ['];', '']
(ROOT / 'crates/slot-ui/src/i18n_fr.rs').write_text('\n'.join(out), encoding='utf-8', newline='\n')
print(len(ex), len(te))
