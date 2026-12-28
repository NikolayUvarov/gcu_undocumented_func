#!/usr/bin/env python3
"""Makes tests/data/read/pdf/sheets.pdf (266-APP-0331): a document of eight pages with a cover, contents, headings, links, a
table and a page that lies on its side, packed by LibreOffice Writer as its users' files are.

Run: python3 -I scripts/pdf_sheets.py OUT.pdf
Needs: LibreOffice (made with 24.2.7.2) and the fonts of third_party/fonts known to fontconfig. The dates and the file's own
number are replaced by fixed ones of the same length; another version may give other bytes. The text is the project's own."""
import pathlib, re, subprocess, sys, tempfile

RUSSIAN = ("Программа показывает страницы так, как они заданы в файле: буквы стоят там же, где на бумаге, и ни одна строка не "
           "переносится иначе. Поэтому размер страницы выбирает читатель, а не программа.")
ENGLISH = ("A page is a list of steps: set a font, move to a place, show some letters, fill a shape. The reader goes through them "
           "in their order and paints each over what is there already. Nothing in the file is run as a program.")
CHAPTERS = [
    ("Как устроена страница", 5), ("What a page is made of", 6), ("Таблица размеров", 3), ("The page on its side", 2), ("Последняя глава", 4)]
SIZES = [("A4", "210 × 297", "595 × 842"), ("A5", "148 × 210", "420 × 595"), ("Letter", "216 × 279", "612 × 792"), ("Legal", "216 × 356", "612 × 1008")]


def text(words, style="Body"):
    return f'<text:p text:style-name="{style}">{words}</text:p>'


def heading(nth, words, style="H"):
    return f'<text:h text:style-name="{style}" text:outline-level="1"><text:bookmark-start text:name="c{nth}"/>{words}<text:bookmark-end text:name="c{nth}"/></text:h>'


def document():
    body = [text("Листы", "Cover"), text("A document to turn the pages of", "Under"), text("MIND Core, 2026", "Under")]
    body.append(text("Содержание", "Contents"))
    for nth, (title, _) in enumerate(CHAPTERS):
        body.append(text(f'<text:a xlink:type="simple" xlink:href="#c{nth}">{nth + 1}. {title}</text:a>'))
    body.append(text('The rules of the format are in <text:a xlink:type="simple" xlink:href="https://www.iso.org/standard/51502.html">ISO 32000-1</text:a>.'))
    for nth, (title, count) in enumerate(CHAPTERS):
        body.append(heading(nth, title, "Wide" if nth == 3 else "After" if nth == 4 else "H"))
        for one in range(count):
            body.append(text(f"{nth + 1}.{one + 1}. " + (RUSSIAN if (nth + one) % 2 == 0 else ENGLISH) + " " + (ENGLISH if one % 3 == 1 else RUSSIAN)))
        if nth == 2:
            cells = lambda row, style: "".join(f'<table:table-cell table:style-name="Cell">{text(cell, style)}</table:table-cell>' for cell in row)
            rows = [("Лист", "мм", "points")] + SIZES
            body.append('<table:table table:name="Sizes"><table:table-column table:number-columns-repeated="3"/>' + "".join(f"<table:table-row>{cells(row, 'Head' if i == 0 else 'In')}</table:table-row>" for i, row in enumerate(rows)) + "</table:table>")
            body += [text(f"3.{count + 1 + one}. {ENGLISH} {RUSSIAN} {ENGLISH}") for one in range(5)]
    body.append(text('<text:a xlink:type="simple" xlink:href="#c0">Back to the first chapter</text:a>'))
    para = lambda name, own, letters, more="": f'<style:style style:name="{name}" style:family="paragraph" {more}><style:paragraph-properties {own}/><style:text-properties style:font-name="PT Serif" fo:font-family="PT Serif" {letters}/></style:style>'
    styles = "".join([
        para("Body", 'fo:text-align="justify" fo:margin-bottom="0.25cm" fo:line-height="125%"', 'fo:font-size="11pt"'),
        para("Cover", 'fo:text-align="center" fo:margin-top="7cm"', 'fo:font-size="36pt" fo:font-weight="bold" fo:color="#5e2a14"'),
        para("Under", 'fo:text-align="center" fo:margin-top="0.6cm"', 'fo:font-size="14pt" fo:font-style="italic"'),
        para("Contents", 'fo:break-before="page" fo:margin-bottom="0.5cm"', 'fo:font-size="18pt" fo:font-weight="bold"'),
        para("H", 'fo:break-before="page" fo:margin-bottom="0.5cm"', 'fo:font-size="18pt" fo:font-weight="bold"'),
        para("Wide", 'fo:margin-bottom="0.5cm"', 'fo:font-size="18pt" fo:font-weight="bold"', 'style:master-page-name="Side"'),
        para("After", 'fo:margin-bottom="0.5cm"', 'fo:font-size="18pt" fo:font-weight="bold"', 'style:master-page-name="Standard"'),
        para("In", 'fo:padding="0.1cm"', 'fo:font-size="11pt"'), para("Head", 'fo:padding="0.1cm"', 'fo:font-size="11pt" fo:font-weight="bold"'),
        '<style:style style:name="Cell" style:family="table-cell"><style:table-cell-properties fo:border="0.5pt solid #000000" fo:padding="0.1cm"/></style:style>'])
    sheet = lambda name, w, h, way: (f'<style:page-layout style:name="{name}"><style:page-layout-properties fo:page-width="{w}cm" fo:page-height="{h}cm" style:print-orientation="{way}" fo:margin="2.2cm"/></style:page-layout>')
    return ('<?xml version="1.0" encoding="UTF-8"?><office:document office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text" '
            'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" '
            'xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/">'
            '<office:meta><dc:title>Листы: a document to turn the pages of</dc:title></office:meta>'
            f'<office:automatic-styles>{styles}{sheet("Up", 21, 29.7, "portrait")}{sheet("Lying", 29.7, 21, "landscape")}</office:automatic-styles>'
            '<office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Up"/><style:master-page style:name="Side" style:page-layout-name="Lying"/></office:master-styles>'
            f'<office:body><office:text>{"".join(body)}</office:text></office:body></office:document>')


def main():
    out = pathlib.Path(sys.argv[1])
    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp)
        (temp / "sheets.fodt").write_text(document(), encoding="utf-8")
        ways = '{"ExportBookmarks":{"type":"boolean","value":"true"},"UseTaggedPDF":{"type":"boolean","value":"false"}}'
        subprocess.run(["soffice", "--headless", f"-env:UserInstallation=file://{temp}/own", "--convert-to", f"pdf:writer_pdf_Export:{ways}", "--outdir", str(temp), str(temp / "sheets.fodt")], check=True, stdout=subprocess.DEVNULL)
        data = (temp / "sheets.pdf").read_bytes()
    same = lambda found: re.sub(rb"[0-9A-Fa-f]", b"0", found.group(0))
    data = re.sub(rb"/CreationDate\(D:\d{14}[^)]*\)", lambda found: b"/CreationDate(D:20261225120000Z".ljust(len(found.group(0)) - 1) + b")", data)
    data = re.sub(rb"/ID \[ <[0-9A-F]+>\s*<[0-9A-F]+> \]", same, data)
    data = re.sub(rb"/DocChecksum /[0-9A-F]+", lambda found: b"/DocChecksum /" + b"0" * (len(found.group(0)) - 14), data)
    out.write_bytes(data)
    print(f"{out}: {len(data)} bytes")


main()
