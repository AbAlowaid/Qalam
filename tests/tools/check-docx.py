"""Independent check of a .docx written by Midad: every part is well-formed XML, the parts the package points at exist, child
elements appear in the order the Word schema requires (Word refuses some files whose order is wrong), and python-docx can open it.
Usage: python3 check-docx.py file.docx   (needs lxml; python-docx is used when installed)"""
import sys, zipfile
from lxml import etree

W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main'
ORDER = {
  'pPr': 'pStyle keepNext keepLines pageBreakBefore framePr widowControl numPr suppressLineNumbers pBdr shd tabs suppressAutoHyphens kinsoku wordWrap overflowPunct topLinePunct autoSpaceDE autoSpaceDN bidi adjustRightInd snapToGrid spacing ind contextualSpacing mirrorIndents suppressOverlap jc textDirection textAlignment textboxTightWrap outlineLvl divId cnfStyle rPr sectPr pPrChange',
  'rPr': 'rStyle rFonts b bCs i iCs caps smallCaps strike dstrike outline shadow emboss imprint noProof snapToGrid vanish webHidden color spacing w kern position sz szCs highlight u effect bdr shd fitText vertAlign rtl cs em lang eastAsianLayout specVanish oMath',
  'tcPr': 'cnfStyle tcW gridSpan hMerge vMerge tcBorders shd noWrap tcMar textDirection tcFitText vAlign hideMark',
  'tblPr': 'tblStyle tblpPr tblOverlap bidiVisual tblStyleRowBandSize tblStyleColBandSize tblW jc tblCellSpacing tblInd tblBorders shd tblLayout tblCellMar tblLook',
  'sectPr': 'headerReference footerReference footnotePr endnotePr type pgSz pgMar paperSrc pgBorders lnNumType pgNumType cols formProt vAlign noEndnote titlePg textDirection bidi rtlGutter docGrid',
  'trPr': 'cnfStyle divId gridBefore gridAfter wBefore wAfter cantSplit trHeight tblHeader tblCellSpacing jc hidden',
  'lvl': 'start numFmt lvlRestart pStyle isLgl suff lvlText lvlPicBulletId legacy lvlJc pPr rPr',
  'style': 'name aliases basedOn next link autoRedefine hidden uiPriority semiHidden unhideWhenUsed qFormat locked personal personalCompose personalReply rsid pPr rPr tblPr trPr tcPr tblStylePr',
  'tbl': 'bookmarkStart tblPr tblGrid tr',
}
bad = []
def local(e): return etree.QName(e).localname if isinstance(e.tag, str) else None
def check_order(part, root):
    for e in root.iter():
        n = local(e)
        if n in ORDER and etree.QName(e).namespace == W:
            seq = ORDER[n].split()
            last = -1
            for c in e:
                cn = local(c)
                if cn is None: continue
                if cn not in seq:
                    bad.append(f'{part}: <{cn}> is not allowed in <{n}>'); continue
                i = seq.index(cn)
                if i < last and not (n in ('sectPr',) and cn in ('headerReference', 'footerReference')):
                    bad.append(f'{part}: <{cn}> is out of order in <{n}>')
                last = max(last, i)
path = sys.argv[1]
z = zipfile.ZipFile(path)
names = set(z.namelist())
for need in ['[Content_Types].xml', '_rels/.rels', 'word/document.xml']:
    if need not in names: bad.append('missing ' + need)
for n in sorted(names):
    if n.endswith('.xml') or n.endswith('.rels'):
        try: root = etree.fromstring(z.read(n))
        except Exception as e: bad.append(f'{n}: not well-formed ({e})'); continue
        if n.startswith('word/') and n.endswith('.xml'): check_order(n, root)
# every relationship target exists
for n in names:
    if n.endswith('.rels'):
        base = n.replace('_rels/', '').rsplit('.rels', 1)[0]
        d = base.rsplit('/', 1)[0] + '/' if '/' in base else ''
        for r in etree.fromstring(z.read(n)):
            if r.get('TargetMode') == 'External': continue
            t = r.get('Target'); t = t[1:] if t.startswith('/') else (d + t)
            parts = []
            for p in t.split('/'):
                if p == '..': parts and parts.pop()
                elif p and p != '.': parts.append(p)
            if '/'.join(parts) not in names: bad.append(f'{n}: target {t} is missing')
# content types cover every part
ct = etree.fromstring(z.read('[Content_Types].xml'))
defaults = {d.get('Extension').lower() for d in ct if local(d) == 'Default'}
overrides = {d.get('PartName') for d in ct if local(d) == 'Override'}
for n in names:
    if n == '[Content_Types].xml' or n.endswith('/'): continue
    if '/' + n not in overrides and n.rsplit('.', 1)[-1].lower() not in defaults: bad.append(f'no content type for {n}')
# ids that must be unique
doc = etree.fromstring(z.read('word/document.xml'))
ns = {'w': W, 'wp': 'http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing'}
ids = [e.get('id') for e in doc.iter('{%s}docPr' % ns['wp'])]
if len(ids) != len(set(ids)): bad.append('duplicate drawing ids')
# a table cell must end with a paragraph
for tc in doc.iter('{%s}tc' % W):
    kids = [local(c) for c in tc if local(c) != 'tcPr']
    if not kids or kids[-1] != 'p': bad.append('a table cell does not end with a paragraph')
body = doc.find('{%s}body' % W)
if local(body[-1]) not in ('sectPr',): bad.append('body does not end with sectPr')
if len(body) > 1 and local(body[-2]) == 'tbl': bad.append('a table is the last block before sectPr (Word needs a paragraph after it)')
try:
    import docx
    d = docx.Document(path)
    print('python-docx opened it:', len(d.paragraphs), 'paragraphs,', len(d.tables), 'tables,', len(d.inline_shapes), 'pictures')
except ImportError:
    print('python-docx not installed; skipped')
if bad:
    print('PROBLEMS'); [print(' -', b) for b in sorted(set(bad))]; sys.exit(1)
print('docx structure ok')
