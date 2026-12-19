// Function reference: category, signature and a one-line description in English and Arabic.
// Format: NAME|category|signature|English|العربية
const RAW = `
SUM|Math|SUM(number1, [number2], …)|Adds numbers and ranges.|يجمع الأعداد والنطاقات.
AVERAGE|Statistical|AVERAGE(number1, [number2], …)|Average of the numbers.|متوسط الأعداد.
COUNT|Statistical|COUNT(value1, [value2], …)|Counts cells that contain numbers.|يعدّ الخلايا التي تحتوي أرقاماً.
COUNTA|Statistical|COUNTA(value1, [value2], …)|Counts cells that are not empty.|يعدّ الخلايا غير الفارغة.
COUNTBLANK|Statistical|COUNTBLANK(range)|Counts empty cells.|يعدّ الخلايا الفارغة.
MAX|Statistical|MAX(number1, [number2], …)|Largest number.|أكبر قيمة.
MIN|Statistical|MIN(number1, [number2], …)|Smallest number.|أصغر قيمة.
MEDIAN|Statistical|MEDIAN(number1, [number2], …)|Middle value.|القيمة الوسطى.
MODE|Statistical|MODE(number1, [number2], …)|Most frequent value.|القيمة الأكثر تكراراً.
STDEV|Statistical|STDEV(number1, [number2], …)|Standard deviation of a sample.|الانحراف المعياري لعيّنة.
STDEV.P|Statistical|STDEV.P(number1, [number2], …)|Standard deviation of a population.|الانحراف المعياري لمجتمع.
VAR|Statistical|VAR(number1, [number2], …)|Variance of a sample.|تباين عيّنة.
LARGE|Statistical|LARGE(array, k)|The k-th largest value.|القيمة ذات الترتيب k من الأكبر.
SMALL|Statistical|SMALL(array, k)|The k-th smallest value.|القيمة ذات الترتيب k من الأصغر.
RANK|Statistical|RANK(number, ref, [order])|Rank of a number in a list.|ترتيب عدد ضمن قائمة.
PERCENTILE|Statistical|PERCENTILE(array, k)|The k-th percentile.|المئين k.
QUARTILE|Statistical|QUARTILE(array, quart)|Quartile of a data set.|الربيع لمجموعة بيانات.
CORREL|Statistical|CORREL(array1, array2)|Correlation coefficient.|معامل الارتباط.
SLOPE|Statistical|SLOPE(known_ys, known_xs)|Slope of the regression line.|ميل خط الانحدار.
INTERCEPT|Statistical|INTERCEPT(known_ys, known_xs)|Intercept of the regression line.|نقطة تقاطع خط الانحدار.
FORECAST|Statistical|FORECAST(x, known_ys, known_xs)|Predicts a value along a linear trend.|يتنبأ بقيمة على اتجاه خطي.
COUNTIF|Statistical|COUNTIF(range, criteria)|Counts cells that meet a condition.|يعدّ الخلايا التي تحقق شرطاً.
COUNTIFS|Statistical|COUNTIFS(range1, criteria1, …)|Counts cells that meet several conditions.|يعدّ الخلايا التي تحقق عدة شروط.
SUMIF|Math|SUMIF(range, criteria, [sum_range])|Adds cells that meet a condition.|يجمع الخلايا التي تحقق شرطاً.
SUMIFS|Math|SUMIFS(sum_range, range1, criteria1, …)|Adds cells that meet several conditions.|يجمع الخلايا التي تحقق عدة شروط.
AVERAGEIF|Statistical|AVERAGEIF(range, criteria, [average_range])|Average of cells that meet a condition.|متوسط الخلايا التي تحقق شرطاً.
AVERAGEIFS|Statistical|AVERAGEIFS(average_range, range1, criteria1, …)|Average with several conditions.|متوسط بعدة شروط.
MAXIFS|Statistical|MAXIFS(max_range, range1, criteria1, …)|Largest value that meets conditions.|أكبر قيمة تحقق الشروط.
MINIFS|Statistical|MINIFS(min_range, range1, criteria1, …)|Smallest value that meets conditions.|أصغر قيمة تحقق الشروط.
SUMPRODUCT|Math|SUMPRODUCT(array1, [array2], …)|Multiplies arrays and adds the products.|يضرب المصفوفات ويجمع النواتج.
SUBTOTAL|Math|SUBTOTAL(function_num, ref1, …)|Total that ignores hidden or filtered rows.|مجموع يتجاهل الصفوف المخفية أو المصفّاة.
ROUND|Math|ROUND(number, digits)|Rounds to a number of digits.|يقرّب إلى عدد من الخانات.
ROUNDUP|Math|ROUNDUP(number, digits)|Rounds away from zero.|يقرّب لأعلى.
ROUNDDOWN|Math|ROUNDDOWN(number, digits)|Rounds toward zero.|يقرّب لأسفل.
CEILING|Math|CEILING(number, significance)|Rounds up to a multiple.|يقرّب لأعلى لأقرب مضاعف.
FLOOR|Math|FLOOR(number, significance)|Rounds down to a multiple.|يقرّب لأسفل لأقرب مضاعف.
INT|Math|INT(number)|Rounds down to a whole number.|الجزء الصحيح.
MOD|Math|MOD(number, divisor)|Remainder after division.|باقي القسمة.
ABS|Math|ABS(number)|Absolute value.|القيمة المطلقة.
SQRT|Math|SQRT(number)|Square root.|الجذر التربيعي.
POWER|Math|POWER(number, power)|Number raised to a power.|رفع عدد إلى أُس.
EXP|Math|EXP(number)|e raised to a power.|الدالة الأسية.
LN|Math|LN(number)|Natural logarithm.|اللوغاريتم الطبيعي.
LOG|Math|LOG(number, [base])|Logarithm to a base.|اللوغاريتم لأساس.
LOG10|Math|LOG10(number)|Base-10 logarithm.|اللوغاريتم العشري.
PI|Math|PI()|The number π.|العدد π.
RAND|Math|RAND()|Random number between 0 and 1.|عدد عشوائي بين 0 و1.
RANDBETWEEN|Math|RANDBETWEEN(bottom, top)|Random whole number in a range.|عدد صحيح عشوائي ضمن نطاق.
SEQUENCE|Math|SEQUENCE(rows, [columns], [start], [step])|A list of sequential numbers.|قائمة أعداد متتابعة.
FACT|Math|FACT(number)|Factorial.|مضروب العدد.
GCD|Math|GCD(number1, [number2], …)|Greatest common divisor.|القاسم المشترك الأكبر.
LCM|Math|LCM(number1, [number2], …)|Least common multiple.|المضاعف المشترك الأصغر.
SIN|Math|SIN(number)|Sine of an angle in radians.|جيب الزاوية.
COS|Math|COS(number)|Cosine of an angle in radians.|جيب تمام الزاوية.
TAN|Math|TAN(number)|Tangent of an angle in radians.|ظل الزاوية.
IF|Logical|IF(condition, value_if_true, [value_if_false])|Returns one value or another depending on a condition.|يعيد قيمة أو أخرى بحسب شرط.
IFS|Logical|IFS(condition1, value1, …)|Checks several conditions in order.|يفحص عدة شروط بالترتيب.
IFERROR|Logical|IFERROR(value, value_if_error)|Replaces an error with another value.|يستبدل الخطأ بقيمة أخرى.
IFNA|Logical|IFNA(value, value_if_na)|Replaces #N/A with another value.|يستبدل #N/A بقيمة أخرى.
AND|Logical|AND(logical1, [logical2], …)|TRUE when all conditions are true.|صحيح عند تحقق كل الشروط.
OR|Logical|OR(logical1, [logical2], …)|TRUE when any condition is true.|صحيح عند تحقق أي شرط.
NOT|Logical|NOT(logical)|Reverses TRUE and FALSE.|يعكس صح وخطأ.
XOR|Logical|XOR(logical1, [logical2], …)|TRUE for an odd number of true conditions.|صحيح لعدد فردي من الشروط.
SWITCH|Logical|SWITCH(expression, value1, result1, …, [default])|Matches a value against a list.|يطابق قيمة مع قائمة.
LET|Logical|LET(name1, value1, …, calculation)|Names values to reuse inside a formula.|يسمّي قيماً لاستخدامها داخل الصيغة.
LAMBDA|Logical|LAMBDA(parameter, …, calculation)|Creates a custom function.|ينشئ دالة مخصصة.
MAP|Logical|MAP(array, lambda)|Applies a function to each value.|يطبّق دالة على كل قيمة.
REDUCE|Logical|REDUCE(initial, array, lambda)|Folds an array into one value.|يختصر مصفوفة إلى قيمة واحدة.
VLOOKUP|Lookup|VLOOKUP(lookup_value, table, col_index, [exact])|Looks up a value in the first column of a table.|يبحث عن قيمة في العمود الأول من جدول.
HLOOKUP|Lookup|HLOOKUP(lookup_value, table, row_index, [exact])|Looks up a value in the top row of a table.|يبحث عن قيمة في الصف الأول من جدول.
XLOOKUP|Lookup|XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found], [match_mode], [search_mode])|Finds a value and returns a matching result.|يجد قيمة ويعيد النتيجة المقابلة.
XMATCH|Lookup|XMATCH(lookup_value, lookup_array, [match_mode], [search_mode])|Position of a value in a list.|موضع قيمة في قائمة.
MATCH|Lookup|MATCH(lookup_value, lookup_array, [match_type])|Position of a value in a list.|موضع قيمة في قائمة.
INDEX|Lookup|INDEX(array, row, [column])|Value at a position in a range.|القيمة عند موضع في نطاق.
LOOKUP|Lookup|LOOKUP(lookup_value, lookup_vector, [result_vector])|Simple lookup in a sorted vector.|بحث بسيط في متجه مرتّب.
CHOOSE|Lookup|CHOOSE(index, value1, [value2], …)|Picks a value by position.|يختار قيمة حسب الموضع.
OFFSET|Lookup|OFFSET(reference, rows, cols, [height], [width])|Reference shifted from another.|مرجع مُزاح عن مرجع آخر.
INDIRECT|Lookup|INDIRECT(ref_text)|Reference from text.|مرجع من نص.
ROW|Lookup|ROW([reference])|Row number.|رقم الصف.
COLUMN|Lookup|COLUMN([reference])|Column number.|رقم العمود.
ROWS|Lookup|ROWS(array)|Number of rows.|عدد الصفوف.
COLUMNS|Lookup|COLUMNS(array)|Number of columns.|عدد الأعمدة.
ADDRESS|Lookup|ADDRESS(row, column, [abs], [a1], [sheet])|Cell address as text.|عنوان خلية كنص.
TRANSPOSE|Lookup|TRANSPOSE(array)|Swaps rows and columns.|يبدّل الصفوف والأعمدة.
UNIQUE|Lookup|UNIQUE(array, [by_col], [exactly_once])|Unique rows or values.|القيم أو الصفوف الفريدة.
SORT|Lookup|SORT(array, [sort_index], [order], [by_col])|Sorts a range.|يرتّب نطاقاً.
SORTBY|Lookup|SORTBY(array, by_array1, [order1], …)|Sorts by another range.|يرتّب حسب نطاق آخر.
FILTER|Lookup|FILTER(array, include, [if_empty])|Keeps rows that meet a condition.|يُبقي الصفوف التي تحقق شرطاً.
TAKE|Lookup|TAKE(array, rows, [columns])|First or last rows and columns.|أول أو آخر الصفوف والأعمدة.
DROP|Lookup|DROP(array, rows, [columns])|Removes rows and columns.|يحذف صفوفاً وأعمدة.
VSTACK|Lookup|VSTACK(array1, [array2], …)|Stacks ranges vertically.|يرصّ النطاقات عمودياً.
HSTACK|Lookup|HSTACK(array1, [array2], …)|Joins ranges side by side.|يضم النطاقات أفقياً.
TOCOL|Lookup|TOCOL(array, [ignore], [scan_by_col])|Array as one column.|المصفوفة في عمود واحد.
TOROW|Lookup|TOROW(array, [ignore], [scan_by_col])|Array as one row.|المصفوفة في صف واحد.
HYPERLINK|Lookup|HYPERLINK(url, [label])|Creates a link.|ينشئ رابطاً.
CONCAT|Text|CONCAT(text1, [text2], …)|Joins text.|يدمج النصوص.
CONCATENATE|Text|CONCATENATE(text1, [text2], …)|Joins text.|يدمج النصوص.
TEXTJOIN|Text|TEXTJOIN(delimiter, ignore_empty, text1, …)|Joins text with a separator.|يدمج النصوص بفاصل.
LEFT|Text|LEFT(text, [count])|First characters of text.|أول أحرف من النص.
RIGHT|Text|RIGHT(text, [count])|Last characters of text.|آخر أحرف من النص.
MID|Text|MID(text, start, count)|Characters from the middle of text.|أحرف من وسط النص.
LEN|Text|LEN(text)|Number of characters.|عدد الأحرف.
LOWER|Text|LOWER(text)|Converts to lowercase.|يحوّل إلى أحرف صغيرة.
UPPER|Text|UPPER(text)|Converts to uppercase.|يحوّل إلى أحرف كبيرة.
PROPER|Text|PROPER(text)|Capitalizes each word.|يكبّر أول حرف من كل كلمة.
TRIM|Text|TRIM(text)|Removes extra spaces.|يزيل المسافات الزائدة.
CLEAN|Text|CLEAN(text)|Removes non-printing characters.|يزيل الأحرف غير المطبوعة.
SUBSTITUTE|Text|SUBSTITUTE(text, old_text, new_text, [instance])|Replaces text by matching.|يستبدل نصاً بالمطابقة.
REPLACE|Text|REPLACE(text, start, count, new_text)|Replaces text by position.|يستبدل نصاً بحسب الموضع.
FIND|Text|FIND(find_text, within_text, [start])|Position of text (case-sensitive).|موضع نص (يراعي الحالة).
SEARCH|Text|SEARCH(find_text, within_text, [start])|Position of text (case-insensitive).|موضع نص (لا يراعي الحالة).
REPT|Text|REPT(text, times)|Repeats text.|يكرّر النص.
EXACT|Text|EXACT(text1, text2)|TRUE when texts are identical.|صحيح إذا تطابق النصان.
TEXT|Text|TEXT(value, format)|Formats a value as text.|يحوّل قيمة إلى نص بتنسيق.
VALUE|Text|VALUE(text)|Converts text to a number.|يحوّل النص إلى عدد.
NUMBERVALUE|Text|NUMBERVALUE(text, [decimal], [group])|Converts text to a number by locale.|يحوّل النص إلى عدد.
TEXTBEFORE|Text|TEXTBEFORE(text, delimiter, [instance])|Text before a delimiter.|النص قبل فاصل.
TEXTAFTER|Text|TEXTAFTER(text, delimiter, [instance])|Text after a delimiter.|النص بعد فاصل.
TEXTSPLIT|Text|TEXTSPLIT(text, col_delimiter, [row_delimiter])|Splits text into cells.|يقسّم النص إلى خلايا.
SPLIT|Text|SPLIT(text, delimiter)|Splits text into cells.|يقسّم النص إلى خلايا.
REGEXMATCH|Text|REGEXMATCH(text, pattern)|TRUE when text matches a pattern.|صحيح إذا طابق النص نمطاً.
REGEXEXTRACT|Text|REGEXEXTRACT(text, pattern)|Extracts text by pattern.|يستخرج نصاً بنمط.
REGEXREPLACE|Text|REGEXREPLACE(text, pattern, replacement)|Replaces text by pattern.|يستبدل نصاً بنمط.
CHAR|Text|CHAR(code)|Character from a code.|الحرف من رمزه.
CODE|Text|CODE(text)|Code of the first character.|رمز أول حرف.
SPELLNUMBER|Text|SPELLNUMBER(number, [language], [currency])|Writes a number in words, in Arabic or English, with a currency such as SAR.|يكتب العدد بالحروف بالعربية أو الإنجليزية مع عملة مثل SAR.
TODAY|Date & time|TODAY()|Today's date.|تاريخ اليوم.
NOW|Date & time|NOW()|Current date and time.|التاريخ والوقت الآن.
DATE|Date & time|DATE(year, month, day)|Builds a date.|ينشئ تاريخاً.
TIME|Date & time|TIME(hour, minute, second)|Builds a time.|ينشئ وقتاً.
YEAR|Date & time|YEAR(date)|Year of a date.|سنة التاريخ.
MONTH|Date & time|MONTH(date)|Month of a date.|شهر التاريخ.
DAY|Date & time|DAY(date)|Day of a date.|يوم التاريخ.
HOUR|Date & time|HOUR(time)|Hour of a time.|ساعة الوقت.
MINUTE|Date & time|MINUTE(time)|Minute of a time.|دقيقة الوقت.
SECOND|Date & time|SECOND(time)|Second of a time.|ثانية الوقت.
WEEKDAY|Date & time|WEEKDAY(date, [type])|Day of the week as a number.|يوم الأسبوع كرقم.
WEEKNUM|Date & time|WEEKNUM(date, [type])|Week number of the year.|رقم الأسبوع في السنة.
EDATE|Date & time|EDATE(start_date, months)|Date some months away.|تاريخ بعد عدد من الأشهر.
EOMONTH|Date & time|EOMONTH(start_date, months)|Last day of a month.|آخر يوم في الشهر.
DATEDIF|Date & time|DATEDIF(start, end, unit)|Difference between dates in years, months or days.|الفرق بين تاريخين بالسنوات أو الأشهر أو الأيام.
DAYS|Date & time|DAYS(end_date, start_date)|Days between two dates.|الأيام بين تاريخين.
NETWORKDAYS|Date & time|NETWORKDAYS(start, end, [holidays])|Working days between dates.|أيام العمل بين تاريخين.
NETWORKDAYS.INTL|Date & time|NETWORKDAYS.INTL(start, end, [weekend], [holidays])|Working days with a custom weekend (7 = Friday and Saturday).|أيام العمل بعطلة نهاية أسبوع مخصصة (7 = الجمعة والسبت).
WORKDAY|Date & time|WORKDAY(start_date, days, [holidays])|Date after some working days.|تاريخ بعد عدد من أيام العمل.
WORKDAY.INTL|Date & time|WORKDAY.INTL(start, days, [weekend], [holidays])|Working day with a custom weekend.|يوم عمل بعطلة نهاية أسبوع مخصصة.
YEARFRAC|Date & time|YEARFRAC(start, end, [basis])|Fraction of a year between dates.|جزء من السنة بين تاريخين.
DATEVALUE|Date & time|DATEVALUE(text)|Date from text.|تاريخ من نص.
HIJRI|Date & time|HIJRI(date, [format])|A Gregorian date written as a Hijri date (Umm al-Qura).|تاريخ ميلادي مكتوباً بالهجري (أم القرى).
HIJRIYEAR|Date & time|HIJRIYEAR(date)|Hijri year of a date.|السنة الهجرية للتاريخ.
HIJRIMONTH|Date & time|HIJRIMONTH(date)|Hijri month of a date.|الشهر الهجري للتاريخ.
HIJRIDAY|Date & time|HIJRIDAY(date)|Hijri day of a date.|اليوم الهجري للتاريخ.
HIJRIDATE|Date & time|HIJRIDATE(year, month, day)|Gregorian date from a Hijri date.|التاريخ الميلادي من تاريخ هجري.
PMT|Financial|PMT(rate, nper, pv, [fv], [type])|Loan payment per period.|قسط القرض لكل فترة.
IPMT|Financial|IPMT(rate, per, nper, pv, [fv], [type])|Interest part of a payment.|جزء الفائدة من القسط.
PPMT|Financial|PPMT(rate, per, nper, pv, [fv], [type])|Principal part of a payment.|جزء الأصل من القسط.
FV|Financial|FV(rate, nper, pmt, [pv], [type])|Future value of an investment.|القيمة المستقبلية لاستثمار.
PV|Financial|PV(rate, nper, pmt, [fv], [type])|Present value.|القيمة الحالية.
NPV|Financial|NPV(rate, value1, [value2], …)|Net present value.|صافي القيمة الحالية.
IRR|Financial|IRR(values, [guess])|Internal rate of return.|معدل العائد الداخلي.
XNPV|Financial|XNPV(rate, values, dates)|Net present value for dated cash flows.|صافي القيمة الحالية لتدفقات بتواريخ.
XIRR|Financial|XIRR(values, dates, [guess])|Internal rate of return for dated cash flows.|معدل العائد الداخلي لتدفقات بتواريخ.
RATE|Financial|RATE(nper, pmt, pv, [fv], [type], [guess])|Interest rate per period.|معدل الفائدة لكل فترة.
NPER|Financial|NPER(rate, pmt, pv, [fv], [type])|Number of payment periods.|عدد فترات السداد.
SLN|Financial|SLN(cost, salvage, life)|Straight-line depreciation.|الإهلاك بالقسط الثابت.
EFFECT|Financial|EFFECT(nominal_rate, periods)|Effective annual rate.|المعدل السنوي الفعلي.
ISBLANK|Information|ISBLANK(value)|TRUE when the cell is empty.|صحيح إذا كانت الخلية فارغة.
ISNUMBER|Information|ISNUMBER(value)|TRUE for numbers.|صحيح للأعداد.
ISTEXT|Information|ISTEXT(value)|TRUE for text.|صحيح للنصوص.
ISERROR|Information|ISERROR(value)|TRUE for any error.|صحيح لأي خطأ.
ISNA|Information|ISNA(value)|TRUE for #N/A.|صحيح للخطأ #N/A.
ISEVEN|Information|ISEVEN(number)|TRUE for even numbers.|صحيح للأعداد الزوجية.
ISODD|Information|ISODD(number)|TRUE for odd numbers.|صحيح للأعداد الفردية.
ISFORMULA|Information|ISFORMULA(reference)|TRUE when a cell holds a formula.|صحيح إذا احتوت الخلية صيغة.
NA|Information|NA()|The #N/A error.|الخطأ #N/A.
N|Information|N(value)|Converts a value to a number.|يحوّل قيمة إلى عدد.
SHEET|Information|SHEET([value])|Sheet number.|رقم الورقة.
NORM.DIST|Statistical|NORM.DIST(x, mean, standard_dev, cumulative)|Normal distribution.|التوزيع الطبيعي.
NORM.S.DIST|Statistical|NORM.S.DIST(z, cumulative)|Standard normal distribution.|التوزيع الطبيعي المعياري.
NORM.INV|Statistical|NORM.INV(probability, mean, standard_dev)|Inverse normal distribution.|معكوس التوزيع الطبيعي.
MMULT|Math|MMULT(array1, array2)|Matrix product.|ضرب المصفوفات.
MINVERSE|Math|MINVERSE(array)|Matrix inverse.|معكوس مصفوفة.
MDETERM|Math|MDETERM(array)|Matrix determinant.|محدد مصفوفة.
`.trim();

export const FN_DOCS = new Map();
for (const line of RAW.split('\n')) { const [name, cat, sig, en, ar] = line.split('|'); FN_DOCS.set(name, { name, cat, sig, en, ar }); }
export const CATEGORIES = ['Math', 'Statistical', 'Logical', 'Lookup', 'Text', 'Date & time', 'Financial', 'Information'];
export const CATEGORY_AR = { Math: 'رياضية', Statistical: 'إحصائية', Logical: 'منطقية', Lookup: 'بحث ومراجع', Text: 'نصية', 'Date & time': 'تاريخ ووقت', Financial: 'مالية', Information: 'معلومات' };
