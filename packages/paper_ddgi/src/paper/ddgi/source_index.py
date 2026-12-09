"""Writes the DDGI investigation's citation index, packages/paper_ddgi/source-index.json, from the paper's PDF.

Each entry cites the paper by section, page (the article's printed pages, 1 to 30, page n of the PDF), and the
equation or figure it rests on, and keeps a short quote that locates the passage; this script finds each quote on its
page in the PDF's text (`pdftotext`, reading order) and records its hash, so a citation never drifts by hand. The PDF
is wherever the user keeps it: `DDGI_PAPER_PDF`, or asked. Run from anywhere:

    DDGI_PAPER_PDF=/path/to/paper.pdf python3 packages/paper_ddgi/src/paper/ddgi/source_index.py
"""

import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from source_tables import CHAPTERS, DEMOS, ENTRIES, MAPPINGS, PASSES, REFERENCES  # noqa: E402

PACKAGE = Path(__file__).resolve().parents[3]
PDF_SHA256 = 'd5e27ff2eb43ab197127f2911f1fac49e475274e1effed9d9a28a4ed8eab411d'

PAPER = {
    'key': 'majercik2019',
    'short': 'Majercik et al. 2019',
    'title': 'Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields',
    'venue': 'JCGT 8(2)',
    'doi': 'http://jcgt.org/published/0008/02/01/',
    'sha256': PDF_SHA256,
    'note': 'Pages are the article\'s printed pages, 1 to 30 (page n of the PDF). quoteHash is the first 16 hex digits of the SHA-256 of the quote with its whitespace collapsed.',
}

def asked(variable: str, question: str) -> Path:
    """A location from its variable, else asked."""
    given = os.environ.get(variable, '')
    if not given:
        given = input(question + ' ').strip()
    return Path(given).expanduser().resolve()


def collapse(text: str) -> str:
    """Whitespace collapsed, and a word hyphenated across a line joined."""
    return re.sub(r'\s+', ' ', re.sub(r'-\n(?=[a-z])', '', text)).strip()


def page_text(pdf: Path, page: int) -> str:
    out = subprocess.run(['pdftotext', '-f', str(page), '-l', str(page), str(pdf), '-'], check=True, capture_output=True, text=True)
    return collapse(out.stdout)


def short_hash(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()[:16]


def paper_entries(pdf: Path) -> tuple[dict[str, dict[str, object]], list[str]]:
    """Each paper entry with its quote found on its page and hashed, and the quotes not found."""
    pages: dict[int, str] = {}
    out: dict[str, dict[str, object]] = {}
    missing: list[str] = []
    for key, section, page, symbol, quote, inspect in ENTRIES:
        # Each quote must be on the page it cites.
        text = pages.setdefault(page, page_text(pdf, page))
        if collapse(quote) not in text:
            missing.append(f'{key} (p. {page}): {quote!r}')
            continue
        entry: dict[str, object] = {'page': str(page), 'symbol': symbol, 'quote': quote, 'quoteHash': short_hash(collapse(quote)), 'inspect': inspect, 'details': []}
        if section != 'Abstract':
            entry['section'] = section
        out[key] = entry
    return out, missing


def main() -> None:
    pdf = asked('DDGI_PAPER_PDF', 'Where is the PDF of "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields" (Majercik et al. 2019)?')
    digest = hashlib.sha256(pdf.read_bytes()).hexdigest()
    if digest != PDF_SHA256:
        raise SystemExit(f'{pdf} is not the edition the index cites (SHA-256 {digest}, expected {PDF_SHA256})')
    paper, missing = paper_entries(pdf)
    if missing:
        raise SystemExit('not found:\n  ' + '\n  '.join(missing))
    index = {
        'schema': 1,
        'paper': PAPER,
        'references': [{'key': k, 'apa': apa} for k, apa in REFERENCES],
        'entries': paper,
        'chapters': [{'number': n, 'title': t, 'reading': r} for n, (t, r) in enumerate(CHAPTERS, 1)],
        'demos': DEMOS,
        'mappings': MAPPINGS,
        'passes': PASSES,
    }
    (PACKAGE / 'source-index.json').write_text(json.dumps(index, ensure_ascii=False, indent=2) + '\n')
    print(f'wrote {len(index["entries"])} entries to {PACKAGE / "source-index.json"}', file=sys.stderr)


if __name__ == '__main__':
    main()
