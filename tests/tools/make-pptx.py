"""Builds foreign PowerPoint files for the Minbar import tests, using python-pptx (a different writer from Minbar's own).
Usage: make-pptx.py <outdir>. Writes plain.pptx (Arabic and English, a table, a picture, notes, a chart) and rtl.pptx."""
import sys, os, struct, zlib
from pptx import Presentation
from pptx.util import Inches, Pt, Emu
from pptx.dml.color import RGBColor
from pptx.enum.text import PP_ALIGN
from pptx.chart.data import CategoryChartData
from pptx.enum.chart import XL_CHART_TYPE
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
print('ok')
