"""Builds foreign PowerPoint files for the Minbar import tests, using python-pptx (a different writer from Minbar's own).
Usage: make-pptx.py <outdir>. Writes plain.pptx (Arabic and English, a table, a picture, notes, a chart) and rtl.pptx."""
import sys, os, struct, zlib, posixpath
from zipfile import ZipFile, ZIP_DEFLATED
from lxml import etree
from pptx import Presentation
from pptx.util import Inches, Pt, Emu
from pptx.dml.color import RGBColor
from pptx.enum.text import PP_ALIGN, MSO_ANCHOR
from pptx.chart.data import CategoryChartData
from pptx.enum.chart import XL_CHART_TYPE
from pptx.enum.shapes import MSO_CONNECTOR, MSO_SHAPE
from pptx.enum.dml import MSO_THEME_COLOR
from pptx.oxml.xmlchemy import OxmlElement
from pptx.oxml.ns import qn

def png(path, w=40, h=30, rgb=(200, 80, 40)):
    raw = b''.join(b'\x00' + bytes(rgb) * w for _ in range(h))
    def chunk(t, d): return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    open(path, 'wb').write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))

out = sys.argv[1]; os.makedirs(out, exist_ok=True)
png(out + '/pic.png')
p = Presentation()
p.slide_width, p.slide_height = Inches(13.333), Inches(7.5)
s = p.slides.add_slide(p.slide_layouts[0])
s.shapes.title.text = 'Annual review'
s.placeholders[1].text = 'مراجعة سنوية'
s.notes_slide.notes_text_frame.text = 'Say hello. ثم رحب بالحضور.'
s = p.slides.add_slide(p.slide_layouts[5])
s.shapes.title.text = 'Numbers'
rows, cols = 3, 3
t = s.shapes.add_table(rows, cols, Inches(1), Inches(2), Inches(8), Inches(2)).table
for r in range(rows):
    for c in range(cols): t.cell(r, c).text = f'R{r}C{c}' if r else ['Item', 'الكمية', 'Price'][c]
t.cell(1, 0).merge(t.cell(1, 1))
s.shapes.add_picture(out + '/pic.png', Inches(9.5), Inches(2), Inches(2), Inches(1.5))
box = s.shapes.add_shape(1, Inches(1), Inches(5), Inches(3), Inches(1))
box.fill.solid(); box.fill.fore_color.rgb = RGBColor(0x1B, 0x7A, 0x53)
box.text_frame.text = 'Rounded'; box.rotation = 10
s = p.slides.add_slide(p.slide_layouts[6])
cd = CategoryChartData(); cd.categories = ['A', 'B']; cd.add_series('S', (1, 2))
s.shapes.add_chart(XL_CHART_TYPE.COLUMN_CLUSTERED, Inches(1), Inches(1), Inches(6), Inches(4), cd)
tb = s.shapes.add_textbox(Inches(1), Inches(5.5), Inches(8), Inches(1))
tb.text_frame.text = 'Bullet one'
tb.text_frame.add_paragraph().text = 'Bullet two'
p.save(out + '/plain.pptx')

q = Presentation()
q.slide_width, q.slide_height = Inches(10), Inches(5.625)
s = q.slides.add_slide(q.slide_layouts[5])
s.shapes.title.text = 'العنوان الرئيسي'
tb = s.shapes.add_textbox(Inches(5), Inches(2), Inches(4), Inches(1))
para = tb.text_frame.paragraphs[0]; para.text = 'نص من اليمين إلى اليسار'; para.alignment = PP_ALIGN.RIGHT
para._p.get_or_add_pPr().set('rtl', '1')
for r in para.runs: r.font.size = Pt(28)
q.save(out + '/rtl.pptx')

# A presentation with formatting that must survive even when the defaults on
# adjacent cells, and the formatting on paragraph terminators, are different.
f = Presentation()
f.slide_width, f.slide_height = Inches(13.333), Inches(7.5)
s = f.slides.add_slide(f.slide_layouts[6])
table = s.shapes.add_table(2, 2, Inches(.5), Inches(.5), Inches(6), Inches(2)).table
for row, col, size, color, bold, italic in [
    (0, 0, 13, (0x11, 0x22, 0x33), False, True),
    (0, 1, 28, (0xAA, 0x22, 0x33), True, False),
    (1, 0, 21, (0x22, 0x77, 0x44), False, False),
    (1, 1, 18, (0x33, 0x44, 0xAA), True, True),
]:
    cell = table.cell(row, col)
    cell.text = f'Cell {row},{col}'
    cell.fill.background()
    p = cell.text_frame.paragraphs[0]
    # Paragraph defaults apply to every run without explicit formatting.
    default = p._p.get_or_add_pPr().get_or_add_defRPr()
    default.set('sz', str(size * 100))
    default.set('b', '1' if bold else '0')
    default.set('i', '1' if italic else '0')
    fill = OxmlElement('a:solidFill')
    rgb = OxmlElement('a:srgbClr')
    rgb.set('val', '%02X%02X%02X' % color)
    fill.append(rgb)
    default.append(fill)
    latin = OxmlElement('a:latin')
    latin.set('typeface', 'Georgia' if row else 'Arial')
    default.append(latin)
    cell.margin_left = Pt(22 if col else 3)
    cell.margin_top = Pt(9)

box = s.shapes.add_textbox(Inches(.5), Inches(3), Inches(4), Inches(1))
box.text_frame.text = 'Filled text box'
box.fill.solid()
box.fill.fore_color.rgb = RGBColor(0xF1, 0xF2, 0xF3)
box.text_frame.paragraphs[0].runs[0].font.color.rgb = RGBColor(0x11, 0x11, 0x11)

shape = s.shapes.add_shape(MSO_SHAPE.RIGHT_ARROW, Inches(5), Inches(3), Inches(3), Inches(1))
shape.name = 'Gradient arrow'
shape.fill.gradient()
shape.fill.gradient_angle = 0
shape.fill.gradient_stops[0].color.rgb = RGBColor(0x11, 0x22, 0x33)
shape.fill.gradient_stops[1].color.rgb = RGBColor(0xEE, 0xFF, 0xAA)
shape._element.spPr.xfrm.set('flipH', '1')

line = s.shapes.add_connector(MSO_CONNECTOR.STRAIGHT, Inches(1), Inches(5), Inches(4), Inches(5))
line.name = 'Rotated connector'
line.rotation = 45
line.line.color.rgb = RGBColor(0x33, 0x44, 0x55)

group = s.shapes.add_group_shape()
child = group.shapes.add_shape(MSO_SHAPE.RECTANGLE, Inches(7), Inches(1), Inches(2), Inches(1))
child.name = 'Grouped rectangle'
group.shapes.add_shape(MSO_SHAPE.RECTANGLE, Inches(9), Inches(1), Inches(1), Inches(1))
group.rotation = 90

# A slide with a different master, theme, and background. Many business decks
# use several masters (for example after copying slides from another deck).
other = f.slides.add_slide(f.slide_layouts[6])
accent = other.shapes.add_shape(MSO_SHAPE.RECTANGLE, Inches(1), Inches(1), Inches(4), Inches(2))
accent.name = 'Second master accent'
accent.fill.solid()
scheme = accent.fill.fore_color
scheme.theme_color = MSO_THEME_COLOR.ACCENT_1
accent.text_frame.text = 'Second master'
layout = f.slide_layouts[5]
layout_title = next(x for x in layout.placeholders if x.placeholder_format.idx == 0)
layout_title.text_frame.margin_left = Pt(25)
layout_title.text_frame.vertical_anchor = MSO_ANCHOR.BOTTOM
layout_title.text_frame.paragraphs[0].font.size = Pt(35)
layout_title.text_frame.paragraphs[0].font.bold = True
third = f.slides.add_slide(layout)
third.shapes.title.text = 'Inherited title'
f.save(out + '/fidelity.pptx')

with ZipFile(out + '/fidelity.pptx') as src:
    parts = {name: src.read(name) for name in src.namelist()}
ns = {
    'p': 'http://schemas.openxmlformats.org/presentationml/2006/main',
    'a': 'http://schemas.openxmlformats.org/drawingml/2006/main',
    'r': 'http://schemas.openxmlformats.org/officeDocument/2006/relationships',
    'rel': 'http://schemas.openxmlformats.org/package/2006/relationships',
    'ct': 'http://schemas.openxmlformats.org/package/2006/content-types',
}
def get(part): return etree.fromstring(parts[part])
def put(part, node): parts[part] = etree.tostring(node, encoding='UTF-8', xml_declaration=True, standalone=True)
def rel(part, suffix):
    return next(x for x in get(part) if x.get('Type').endswith('/' + suffix))
def element(prefix, tag, **attrs):
    return etree.Element('{' + ns[prefix] + '}' + tag, **attrs)

slide_rels = 'ppt/slides/_rels/slide2.xml.rels'
layout_name = posixpath.basename(rel(slide_rels, 'slideLayout').get('Target'))
layout_rels = 'ppt/slideLayouts/_rels/' + layout_name + '.rels'
master_name = posixpath.basename(rel(layout_rels, 'slideMaster').get('Target'))
master_rels = 'ppt/slideMasters/_rels/' + master_name + '.rels'
theme_name = posixpath.basename(rel(master_rels, 'theme').get('Target'))

theme = get('ppt/theme/' + theme_name)
theme.find('.//a:clrScheme/a:accent1/a:srgbClr', ns).set('val', '9C2466')
theme.find('.//a:clrScheme/a:lt1/a:sysClr', ns).set('lastClr', '6C7E90')
put('ppt/theme/theme99.xml', theme)
master = get('ppt/slideMasters/' + master_name)
# Keep a single layout on this master.
layout_ids = master.find('p:sldLayoutIdLst', ns)
for old in list(layout_ids): layout_ids.remove(old)
layout_id = element('p', 'sldLayoutId', id='2147483700')
layout_id.set(qn('r:id'), 'rId1')
layout_ids.append(layout_id)
put('ppt/slideMasters/slideMaster99.xml', master)
rels = element('rel', 'Relationships')
for rid, kind, target in [('rId1', 'slideLayout', '../slideLayouts/slideLayout99.xml'), ('rId2', 'theme', '../theme/theme99.xml')]:
    rels.append(element('rel', 'Relationship', Id=rid, Type=ns['r'] + '/' + kind, Target=target))
put('ppt/slideMasters/_rels/slideMaster99.xml.rels', rels)
parts['ppt/slideLayouts/slideLayout99.xml'] = parts['ppt/slideLayouts/' + layout_name]
rels = get(layout_rels)
for x in rels:
    if x.get('Type').endswith('/slideMaster'): x.set('Target', '../slideMasters/slideMaster99.xml')
put('ppt/slideLayouts/_rels/slideLayout99.xml.rels', rels)
rels = get(slide_rels)
for x in rels:
    if x.get('Type').endswith('/slideLayout'): x.set('Target', '../slideLayouts/slideLayout99.xml')
put(slide_rels, rels)
pres = get('ppt/presentation.xml')
master_id = element('p', 'sldMasterId', id='2147483701')
master_id.set(qn('r:id'), 'rId99')
pres.find('p:sldMasterIdLst', ns).append(master_id)
put('ppt/presentation.xml', pres)
rels = get('ppt/_rels/presentation.xml.rels')
rels.append(element('rel', 'Relationship', Id='rId99', Type=ns['r'] + '/slideMaster', Target='slideMasters/slideMaster99.xml'))
put('ppt/_rels/presentation.xml.rels', rels)
ct = get('[Content_Types].xml')
for part, kind in [('theme/theme99.xml', 'theme'), ('slideMasters/slideMaster99.xml', 'presentationml.slideMaster'), ('slideLayouts/slideLayout99.xml', 'presentationml.slideLayout')]:
    ct.append(element('ct', 'Override', PartName='/ppt/' + part, ContentType='application/vnd.openxmlformats-officedocument.' + kind + '+xml'))
put('[Content_Types].xml', ct)
with ZipFile(out + '/fidelity.pptx', 'w', ZIP_DEFLATED) as dst:
    for name, content in parts.items(): dst.writestr(name, content)
print('ok')
