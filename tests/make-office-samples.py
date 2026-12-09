from docx import Document
from docx.shared import Pt, Inches, RGBColor
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml.ns import qn
from docx.oxml import OxmlElement
from pptx import Presentation
from pptx.util import Inches as PI, Pt as PP
from pptx.dml.color import RGBColor as PC
import openpyxl
from openpyxl.styles import Font, PatternFill, Alignment, Border, Side

out='conv/'
# --- English docx
d=Document()
d.add_heading('Quarterly Report',0)
d.add_paragraph('This is a normal paragraph with some words that should wrap across the page width so we can check line breaking and spacing between lines in the converted result.')
d.add_heading('Highlights',1)
for t in ['First point about revenue','Second point about costs','Third point about people']:
    d.add_paragraph(t,style='List Bullet')
for t in ['Step one','Step two','Step three']:
    d.add_paragraph(t,style='List Number')
tb=d.add_table(rows=3,cols=3); tb.style='Table Grid'
for i in range(3):
    for j in range(3): tb.cell(i,j).text=f'Cell {i+1}-{j+1}'
p=d.add_paragraph(); r=p.add_run('Bold red centered'); r.bold=True; r.font.color.rgb=RGBColor(200,0,0); p.alignment=WD_ALIGN_PARAGRAPH.CENTER
for i in range(40): d.add_paragraph(f'Filler paragraph number {i+1} to force the document across several pages so that pagination can be verified.')
d.save(out+'en.docx')
# --- Arabic docx (RTL)
d=Document()
def rtl(p):
    pPr=p._p.get_or_add_pPr(); b=OxmlElement('w:bidi'); pPr.append(b)
    for r in p.runs:
        rPr=r._r.get_or_add_rPr(); e=OxmlElement('w:rtl'); rPr.append(e)
        f=OxmlElement('w:rFonts'); f.set(qn('w:cs'),'Arial'); rPr.append(f)
        sz=OxmlElement('w:szCs'); sz.set(qn('w:val'),'28'); rPr.append(sz)
h=d.add_paragraph('تقرير الربع الأول'); h.runs[0].bold=True; rtl(h); h.alignment=WD_ALIGN_PARAGRAPH.CENTER
for t in ['هذه فقرة عربية طويلة نسبياً لاختبار التفاف الأسطر والمحاذاة إلى اليمين وتشكيل الحروف المتصلة بشكل صحيح في الملف المحوّل.','نقطة ثانية تحتوي على أرقام ١٢٣ وكلمات إنجليزية مثل Qalam داخل النص العربي.']:
    p=d.add_paragraph(t); rtl(p)
for t in ['الأول','الثاني','الثالث']:
    p=d.add_paragraph(t,style='List Bullet'); rtl(p)
d.save(out+'ar.docx')
# --- pptx
pr=Presentation(); pr.slide_width=PI(13.333); pr.slide_height=PI(7.5)
s=pr.slides.add_slide(pr.slide_layouts[0]); s.shapes.title.text='Launch Plan'; s.placeholders[1].text='Q3 roadmap'
s=pr.slides.add_slide(pr.slide_layouts[1]); s.shapes.title.text='Goals'
tf=s.placeholders[1].text_frame; tf.text='Grow users'
for t in ['Improve retention','Ship mobile app']:
    tf.add_paragraph().text=t
s=pr.slides.add_slide(pr.slide_layouts[5]); s.shapes.title.text='خطة الإطلاق'
tb=s.shapes.add_textbox(PI(1),PI(2),PI(8),PI(2)); tf=tb.text_frame; tf.word_wrap=True
tf.text='هذا نص عربي داخل مربع نص في شريحة'
pp=tf.paragraphs[0]; pp.alignment=3; pp._p.get_or_add_pPr().set('rtl','1')
pp.runs[0].font.size=PP(28)
sh=s.shapes.add_shape(1,PI(1),PI(5),PI(4),PI(1)); sh.fill.solid(); sh.fill.fore_color.rgb=PC(0x2A,0x6F,0xDB); sh.text_frame.text='Box'
pr.save(out+'deck.pptx')
# --- xlsx
wb=openpyxl.Workbook(); ws=wb.active; ws.title='Sales'
ws.append(['Item','Qty','Price','Total'])
for i in range(1,15): ws.append([f'Product {i}',i*3,round(i*2.5,2),f'=B{i+1}*C{i+1}'])
for c in ws[1]: c.font=Font(bold=True,color='FFFFFF'); c.fill=PatternFill('solid',fgColor='2A6FDB')
ws['C2'].number_format='#,##0.00'
ws2=wb.create_sheet('عربي'); ws2.sheet_view.rightToLeft=True
ws2.append(['المنتج','الكمية','السعر'])
for i,n in enumerate(['تفاح','برتقال','موز']): ws2.append([n,i+2,(i+1)*1.5])
wb.save(out+'book.xlsx')
open(out+'t.md','w').write('# عنوان\n\nفقرة عربية بسيطة هنا.\n\n# Title\n\n- one\n- two\n\nPlain English paragraph.\n')
open(out+'t.csv','w').write('name,qty\nشاي,3\nCoffee,5\n')
