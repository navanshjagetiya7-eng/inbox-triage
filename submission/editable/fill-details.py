"""Fill in your name, roll number and faculty in the four documents.

    python fill-details.py "Your Name" "Roll number" "Faculty name"

Writes filled copies into the folder `filled/`. Open a filled file in Chrome or Edge, type over any other yellow
field (the AI-use declaration, section 6, has several), then Print -> Save as PDF.
Print settings: Headers and footers OFF, Background graphics ON. Documents 2, 3 and 5: A4, margins Default.
Presentation (4): paper size Custom 338.67 x 190.5 mm (13.33 x 7.5 in), margins None.
"""
import pathlib
import sys

if len(sys.argv) != 4:
    sys.exit(__doc__)
name, roll, faculty = sys.argv[1:]
here = pathlib.Path(__file__).parent
out = here / "filled"
out.mkdir(exist_ok=True)
fields = {"[Student name]": name, "[Roll number]": roll, "[Faculty name]": faculty}
for src in sorted(here.glob("*.html")):
    text = src.read_text(encoding="utf-8")
    for placeholder, value in fields.items():
        text = text.replace(f'<span class="ph">{placeholder}</span>', value).replace(placeholder, value)
    (out / src.name).write_text(text, encoding="utf-8")
    print("wrote", (out / src.name).name)
