"""Writes the DDGI investigation's citation index, packages/paper_ddgi/source-index.json, from the paper's PDF and its
supplemental reference code.

Each paper entry cites the paper by section, page (the article's printed pages, 1 to 30, page n of the PDF), and the
equation or figure it rests on, and keeps a short quote that locates the passage; this script finds each quote on its
page in the PDF's text (`pdftotext`, reading order) and records its hash. Each code entry cites a file and line of the
supplement (the G3D shaders the paper names for its exact details, p11), found by a token on that line, with the
line's hash. Neither drifts by hand. The PDF and the supplement are wherever the user keeps them: `DDGI_PAPER_PDF` and
`DDGI_SUPPLEMENT_DIR` (the folder holding `supplement/code/`), or asked. Keep the archive `supplement.zip` in that
folder beside what was extracted from it: a full video's verification checks its SHA-256 there. Run from anywhere:

    DDGI_PAPER_PDF=/path/to/paper.pdf DDGI_SUPPLEMENT_DIR=/path/to/supplement python3 packages/paper_ddgi/src/paper/ddgi/source_index.py
"""

import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from source_tables import CHAPTERS, CODE, DEMOS, ENTRIES, MAPPINGS, PASSES, REFERENCES  # noqa: E402

PACKAGE = Path(__file__).resolve().parents[3]
PDF_SHA256 = 'd5e27ff2eb43ab197127f2911f1fac49e475274e1effed9d9a28a4ed8eab411d'
SUPPLEMENT_SHA256 = '51cbd6ba49cccb6f92114affc4fad8e4d3af74807e72d0eca5a74480d2255a46'
# The SHA-256 of each cited file of supplement/code/, as supplement.zip (SUPPLEMENT_SHA256) holds it: a changed
# supplement is refused before any of its lines is cited.
CODE_SHA256: dict[str, str] = {
    'IrradianceField.cpp': 'a05627b4b0192073eea0347a07eacc5588fafb99bb5f8534bc09ad1a34a6c4db',
    'IrradianceField.h': '308666cfb80aadd54e553b3431ef4150c0dd43ad9387dc905544ce8767a9f242',
    'IrradianceField_generateRandomRays.pix': '06ec94f6f1db90f017e3c753c0166d439e850e0761f17daa1d2cfb3f78523589',
    'IrradianceField_updateIrradianceProbe.pix': '85533ce927185fe6309398ed75dcbe66c983109fb44cac8fde1ce3122d99ef3c',
    'sampleIrradianceField.pix': 'f1d7fb06427fe38bf3c66e9e1047cb5d238b317621e9a481a327128895f02011',
}

PAPER = {
    'key': 'majercik2019',
    'short': 'Majercik et al. 2019',
    'title': 'Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields',
    'venue': 'JCGT 8(2)',
    'doi': 'http://jcgt.org/published/0008/02/01/',
    'sha256': PDF_SHA256,
    'note': 'Pages are the article\'s printed pages, 1 to 30 (page n of the PDF). Code entries cite the paper\'s supplemental reference code (supplement.zip, its files in supplement/code/), which the paper names for its exact details (p11). quoteHash is the first 16 hex digits of the SHA-256 of the quote with its whitespace collapsed; lineHash of the cited line, trimmed.',
}

# The code is an archive, not a git checkout: no commit, but the archive's name and SHA-256, which the video's
# verification checks in DDGI_SUPPLEMENT_DIR (tools/video/verify.py).
ENGINE = {
    'name': 'DDGI supplemental reference code (JCGT supplement.zip)',
    'version': '2019',
    'commit': '',
    'archive': 'supplement.zip',
    'sha256': SUPPLEMENT_SHA256,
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


def changed_files(code: Path) -> list[str]:
    """The cited files of the supplement whose SHA-256 is not the one recorded for supplement.zip."""
    changed: list[str] = []
    for path in sorted({c[1] for c in CODE}):
        # Each cited file must be pinned, and match its pin.
        digest = hashlib.sha256((code / path).read_bytes()).hexdigest()
        if CODE_SHA256.get(path) != digest:
            changed.append(f'{path}: SHA-256 {digest}, expected {CODE_SHA256.get(path, "a pinned digest")}')
    return changed


def code_entries(code: Path) -> tuple[dict[str, dict[str, object]], list[str]]:
    """Each code entry at the line of its file that holds its token, with the line's hash, and the tokens not found."""
    out: dict[str, dict[str, object]] = {}
    missing: list[str] = []
    for key, path, symbol, token, inspect in CODE:
        lines = (code / path).read_text(errors='replace').splitlines()
        found = [i for i, line in enumerate(lines) if token in line]
        # A token must name exactly one line of its file.
        if len(found) != 1:
            missing.append(f'{key} ({path}): {token!r} on {len(found)} lines')
            continue
        line = lines[found[0]].strip()
        out[key] = {'path': path, 'line': found[0] + 1, 'symbol': symbol, 'lineHash': short_hash(line), 'inspect': inspect, 'details': []}
    return out, missing


def main() -> None:
    pdf = asked('DDGI_PAPER_PDF', 'Where is the PDF of "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields" (Majercik et al. 2019)?')
    digest = hashlib.sha256(pdf.read_bytes()).hexdigest()
    if digest != PDF_SHA256:
        raise SystemExit(f'{pdf} is not the edition the index cites (SHA-256 {digest}, expected {PDF_SHA256})')
    supplement = asked('DDGI_SUPPLEMENT_DIR', 'Where is the paper\'s supplement (the folder holding supplement/code/)?')
    code = supplement / 'supplement' / 'code'
    if not code.is_dir():
        raise SystemExit(f'{code} is not the supplement\'s code folder')
    changed = changed_files(code)
    if changed:
        raise SystemExit('not the supplement the index cites:\n  ' + '\n  '.join(changed))
    paper, missing = paper_entries(pdf)
    lines, missing_lines = code_entries(code)
    if missing or missing_lines:
        raise SystemExit('not found:\n  ' + '\n  '.join(missing + missing_lines))
    index = {
        'schema': 1,
        'engine': ENGINE,
        'paper': PAPER,
        'references': [{'key': k, 'apa': apa} for k, apa in REFERENCES],
        'entries': {**paper, **lines},
        'chapters': [{'number': n, 'title': t, 'reading': r} for n, (t, r) in enumerate(CHAPTERS, 1)],
        'demos': DEMOS,
        'mappings': MAPPINGS,
        'passes': PASSES,
    }
    (PACKAGE / 'source-index.json').write_text(json.dumps(index, ensure_ascii=False, indent=2) + '\n')
    print(f'wrote {len(index["entries"])} entries to {PACKAGE / "source-index.json"}', file=sys.stderr)


if __name__ == '__main__':
    main()
