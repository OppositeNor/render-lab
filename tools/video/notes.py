"""A story's review notes: the ledger every review's rows go into, and its check.

The ledger is one Markdown table in `packages/<name>/story/reviews/notes.md`:

    | Id | Sev | Beat | Where | Problem | Change | Keeps | Status |
    |---|---|---|---|---|---|---|---|
    | n1 | P0 | c2-probes | the probe grid, 0:41 | the probes hide behind the wall | move the camera past the wall | the sweep | open |

Sev is P0 (breaks what the viewer understands, or is wrong), P1 (weakens it), or P2 (polish). Beat is a beat id, a
chapter id, or `*` for the whole story. Status is `open`, `fixed: <how>`, or `kept: <why>`. The check fails on a
malformed row and on an open P0; open P1 and P2 notes are reported.
"""
from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path
from typing import Any

Json = dict[str, Any]
COLUMNS = ['id', 'sev', 'beat', 'where', 'problem', 'change', 'keeps', 'status']
SEVERITIES = ('P0', 'P1', 'P2')
STATUS = re.compile(r'^(open|fixed|kept)(?::\s*(.*))?$')


@dataclass
class Note:
    line: int
    fields: dict[str, str]

    @property
    def state(self) -> str:
        match = STATUS.match(self.fields['status'])
        return match.group(1) if match else ''


def ledger(package: Path) -> Path:
    return package / 'story' / 'reviews' / 'notes.md'


def cells(row: str) -> list[str]:
    return [cell.strip() for cell in row.strip().strip('|').split('|')]


def parse(text: str) -> tuple[list[Note], list[str]]:
    """The ledger's rows, and the problems with its form (a missing or wrong header, a row of the wrong width)."""
    notes: list[Note] = []
    problems: list[str] = []
    header: list[str] | None = None
    for number, row in enumerate(text.splitlines(), 1):
        # Only table rows count; the separator under the header is skipped.
        if not row.lstrip().startswith('|') or re.fullmatch(r'[\s|:-]+', row):
            continue
        values = cells(row)
        if header is None:
            header = [value.lower() for value in values]
            if header != COLUMNS:
                problems.append(f'line {number}: the header must be | {" | ".join(c.capitalize() for c in COLUMNS)} |')
                return notes, problems
            continue
        if len(values) != len(COLUMNS):
            problems.append(f'line {number}: {len(values)} cells, not {len(COLUMNS)}')
            continue
        notes.append(Note(number, dict(zip(COLUMNS, values))))
    if header is None:
        problems.append('no table: the ledger holds one table of notes')
    return notes, problems


def row_problems(note: Note, places: set[str], seen: set[str]) -> list[str]:
    """What is wrong with one note: its id, severity, beat, status, and the fields every note fills."""
    fields = note.fields
    found: list[str] = []
    if not fields['id'] or fields['id'] in seen:
        found.append(f'id "{fields["id"]}" is empty or used before')
    if fields['sev'] not in SEVERITIES:
        found.append(f'severity "{fields["sev"]}" is not P0, P1, or P2')
    if fields['beat'] != '*' and fields['beat'] not in places:
        found.append(f'"{fields["beat"]}" is not a beat or chapter of the storyboard')
    for name in ('where', 'problem', 'change'):
        # A note is acted on from these three alone, so none may be left empty.
        if not fields[name]:
            found.append(f'{name} is empty')
    match = STATUS.match(fields['status'])
    if not match:
        found.append(f'status "{fields["status"]}" is not open, fixed: <how>, or kept: <why>')
    elif match.group(1) != 'open' and not (match.group(2) or '').strip():
        found.append(f'status {match.group(1)} gives no {"how" if match.group(1) == "fixed" else "why"}')
    return [f'line {note.line} ({fields["id"] or "no id"}): {problem}' for problem in found]


def places(board: Json) -> set[str]:
    """The ids a note may name: every chapter's and every beat's."""
    ids: set[str] = set()
    for chapter in board['chapters']:
        ids.add(chapter['id'])
        ids.update(beat['id'] for beat in chapter['beats'])
    return ids


def check(path: Path, board: Json) -> Json:
    """The ledger checked against the storyboard: its problems, its open notes by severity, and its verdict."""
    if not path.exists():
        return {'ok': False, 'ledger': str(path), 'problems': ['no ledger: save every review\'s rows in it'], 'open': {}}
    notes, problems = parse(path.read_text())
    known = places(board)
    seen: set[str] = set()
    for note in notes:
        problems += row_problems(note, known, seen)
        seen.add(note.fields['id'])
    open_notes: dict[str, list[Json]] = {severity: [] for severity in SEVERITIES}
    for note in notes:
        if note.state == 'open' and note.fields['sev'] in open_notes:
            open_notes[note.fields['sev']].append({'line': note.line, **note.fields})
    ok = not problems and not open_notes['P0']
    return {'ok': ok, 'ledger': str(path), 'notes': len(notes), 'problems': problems, 'open': open_notes}


def text(report: Json) -> str:
    lines = [f'review notes: {report["ledger"]}']
    lines += [f'  problem: {problem}' for problem in report['problems']]
    for severity, notes in report['open'].items():
        lines.append(f'  open {severity}: {len(notes)}')
        lines += [f'    {note["id"]} {note["beat"]} ({note["where"]}): {note["problem"]} -> {note["change"]}' for note in notes]
    lines.append('  passed: no open P0' if report['ok'] else '  failed: ' + ('an open P0' if not report['problems'] else 'the ledger is missing or malformed'))
    return '\n'.join(lines)
