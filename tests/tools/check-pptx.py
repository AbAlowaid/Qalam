"""Independent checks of a .pptx written by Minbar: package structure with lxml, then python-pptx as a second reader.
Usage: check-pptx.py <file.pptx> <expected.json>. Prints OK or the problems and exits 1 if there are any."""
import sys, json, zipfile, re
from lxml import etree

path, expect = sys.argv[1], json.load(open(sys.argv[2], encoding='utf-8'))
problems = []
def bad(msg): problems.append(msg)

z = zipfile.ZipFile(path)
names = set(z.namelist())
if z.testzip(): bad('zip has a damaged member')
ct = etree.fromstring(z.read('[Content_Types].xml'))
defaults = {e.get('Extension').lower() for e in ct if e.tag.endswith('Default')}
overrides = {e.get('PartName') for e in ct if e.tag.endswith('Override')}
for n in names:
    if n == '[Content_Types].xml' or n.endswith('/'): continue
    if '/' + n not in overrides and n.rsplit('.', 1)[-1].lower() not in defaults: bad('no content type for ' + n)
for o in overrides:
    if o.lstrip('/') not in names: bad('content type override for a missing part ' + o)
for n in names:
    if n.endswith('.xml') or n.endswith('.rels'):
        try: etree.fromstring(z.read(n))
        except Exception as e: bad(f'{n} is not well-formed: {e}')
# every relationship target exists
for n in names:
    if not n.endswith('.rels'): continue
    base = n.replace('_rels/', '').rsplit('.rels', 1)[0]
    folder = base.rsplit('/', 1)[0] if '/' in base else ''
    for r in etree.fromstring(z.read(n)):
        if r.get('TargetMode') == 'External': continue
        t = r.get('Target')
        parts = (t.lstrip('/') if t.startswith('/') else (folder + '/' + t if folder else t)).split('/')
        out = []
        for p in parts:
            if p == '..': out.pop()
            elif p != '.': out.append(p)
        if '/'.join(out) not in names: bad(f'{n}: relationship to a missing part {t}')
# shape ids are unique per slide
for n in sorted(names):
    if re.match(r'ppt/slides/slide\d+\.xml$', n):
        ids = re.findall(r'<p:cNvPr id="(\d+)"', z.read(n).decode('utf8'))
        if len(ids) != len(set(ids)): bad(f'{n} repeats a shape id')

from pptx import Presentation
from pptx.util import Emu
p = Presentation(path)
if len(p.slides) != expect['slides']: bad(f"slides: {len(p.slides)} != {expect['slides']}")
if [p.slide_width, p.slide_height] != expect['size']: bad(f'size {p.slide_width}x{p.slide_height}')
alltext = []
for i, s in enumerate(p.slides):
    texts = []
    for sh in s.shapes:
        if sh.has_text_frame: texts.append(sh.text_frame.text)
        if getattr(sh, 'has_table', False) and sh.has_table:
            for r in sh.table.rows:
                for c in r.cells: texts.append(c.text)
    alltext.append('\n'.join(texts))
for needle in expect['text']:
    if not any(needle in t for t in alltext): bad('text missing: ' + needle)
xml0 = z.read('ppt/presentation.xml').decode('utf8')
if expect['rtl'] and 'rtl="1"' not in xml0: bad('presentation is not marked right to left')
slides_xml = ''.join(z.read(n).decode('utf8') for n in names if re.match(r'ppt/slides/slide\d+\.xml$', n))
if expect['rtl'] and 'rtl="1"' not in slides_xml: bad('no right-to-left paragraph in the slides')
if expect.get('table') and 'gridSpan="2"' not in slides_xml: bad('merged table cell is missing')
if expect.get('picture') and not [n for n in names if n.startswith('ppt/media/')]: bad('picture was not written')
if expect.get('hidden') and 'show="0"' not in slides_xml: bad('hidden slide is not marked')
if expect.get('notes'):
    notes = [s.notes_slide.notes_text_frame.text for s in p.slides if s.has_notes_slide]
    if not any(expect['notes'] in n for n in notes): bad('notes missing')
if expect.get('trans') and '<p:transition' not in slides_xml: bad('transition missing')
print('OK' if not problems else 'PROBLEMS:\n' + '\n'.join(problems))
sys.exit(1 if problems else 0)
