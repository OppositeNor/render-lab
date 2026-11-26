"""The review notes ledger (notes.py): its form, each row's fields, and the verdict on open P0 notes."""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import notes  # noqa: E402

BOARD: dict[str, Any] = {'chapters': [{'id': 'c1', 'beats': [{'id': 'c1-opens'}, {'id': 'c1-probes'}]}]}
HEADER = '| Id | Sev | Beat | Where | Problem | Change | Keeps | Status |\n|---|---|---|---|---|---|---|---|\n'


def run(rows: str) -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / 'notes.md'
        path.write_text('# Review notes\n\n' + HEADER + rows)
        return notes.check(path, BOARD)


class NotesTest(unittest.TestCase):
    def test_an_open_p0_fails(self) -> None:
        report = run('| n1 | P0 | c1-probes | 0:41 | probes hidden | move the camera | the sweep | open |\n')
        self.assertFalse(report['ok'])
        self.assertEqual(report['problems'], [])
        self.assertEqual([note['id'] for note in report['open']['P0']], ['n1'])

    def test_closed_notes_and_open_p1_pass(self) -> None:
        report = run('| n1 | P0 | c1-probes | 0:41 | probes hidden | move the camera | | fixed: camera moved |\n'
                     '| n2 | P1 | c1 | the chapter | a still stretch | add a sweep | | open |\n'
                     '| n3 | P2 | * | captions | a long line | split it | | kept: the term is one word |\n')
        self.assertTrue(report['ok'], report)
        self.assertEqual(len(report['open']['P1']), 1)

    def test_malformed_rows_fail(self) -> None:
        report = run('| n1 | P3 | c9 | | probes hidden | move | | fixed |\n'
                     '| n1 | P1 | c1 | here | a | b | | later |\n'
                     '| n2 | P1 | c1 | too few |\n')
        self.assertFalse(report['ok'])
        joined = '\n'.join(report['problems'])
        for expected in ('not P0, P1, or P2', '"c9" is not a beat', 'where is empty', 'fixed gives no how',
                         'used before', 'is not open, fixed', '4 cells, not 8'):
            self.assertIn(expected, joined)

    def test_a_missing_ledger_or_header_fails(self) -> None:
        self.assertFalse(notes.check(Path('/nonexistent/notes.md'), BOARD)['ok'])
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'notes.md'
            path.write_text('| Id | Severity |\n|---|---|\n')
            self.assertIn('header', notes.check(path, BOARD)['problems'][0])


if __name__ == '__main__':
    unittest.main()
