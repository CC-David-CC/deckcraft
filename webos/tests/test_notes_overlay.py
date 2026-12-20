"""Check the hosted notes overlay with a one-line source and real git apply, offline."""
import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('prepare_notes', Path(__file__).resolve().parents[1] / 'prepare_notes.py')
notes = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notes)


class NotesOverlay(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.source = self.root / notes.CHECKOUT / notes.PATH
        self.source.parent.mkdir(parents=True)
        self.source.write_bytes(b'after\n')
        self.head = notes.PIN
        self.blob = b'before\n'
        delta = self.root / 'overlay.patch'
        delta.write_text(f'--- a/{notes.PATH}\n+++ b/{notes.PATH}\n@@ -1 +1 @@\n-before\n+after\n')
        self.enterContext(patch.multiple(
            notes, PATCH=delta, DELTA=hashlib.sha256(delta.read_bytes()).hexdigest(),
            BEFORE=hashlib.sha256(self.blob).hexdigest(), AFTER=hashlib.sha256(self.source.read_bytes()).hexdigest()))
        self.enterContext(patch.object(notes.subprocess, 'check_output', side_effect=self.read_git))

    def read_git(self, argv, **kwargs):
        self.assertEqual(argv[:4], ['git', '--no-optional-locks', '-C', str(self.root / notes.CHECKOUT)])
        if argv[4:] == ['rev-parse', 'HEAD']:
            return self.head
        self.assertEqual(argv[4:], ['cat-file', 'blob', f'{notes.PIN}:{notes.PATH}'])
        return self.blob

    def test_reconstructs_and_verifies_without_writing_the_checkout(self):
        self.assertEqual(notes.materialize(self.root / notes.CHECKOUT), self.source.read_bytes())
        self.assertEqual(notes.verify(self.root), {
            'crate': 'craft-text', 'commit': notes.PIN, 'path': str(notes.PATH),
            'originalSHA256': notes.BEFORE, 'patchedSHA256': notes.AFTER,
            'patch': 'webos/overlay.patch', 'patchSHA256': notes.DELTA,
        })
        self.source.write_bytes(self.blob)
        with self.assertRaises(ValueError):
            notes.verify(self.root)
        self.assertEqual(self.source.read_bytes(), self.blob)

    def test_rejects_unexpected_original_patch_and_result_hashes(self):
        for name in ('BEFORE', 'DELTA', 'AFTER'):
            with self.subTest(name=name), patch.object(notes, name, '0' * 64):
                with self.assertRaises(ValueError):
                    notes.verify(self.root)

    def test_rejects_other_checkout_even_with_expected_file(self):
        self.head = '0' * 40
        with self.assertRaises(ValueError):
            notes.verify(self.root)

    def test_requires_one_matching_browser_dependency_record(self):
        wasm = self.root / 'target/wasm32-unknown-unknown/release'
        dep = wasm / 'build/craft-text/test/out/craft_text-test.d'
        dep.parent.mkdir(parents=True)
        with self.assertRaises(ValueError):
            notes.verify(self.root, wasm)
        dep.write_text(str(self.root / 'wrong' / notes.PATH) + ':\n')
        with self.assertRaises(ValueError):
            notes.verify(self.root, wasm)
        dep.write_text(str(self.source) + ':\n')
        self.assertEqual(notes.verify(self.root, wasm), notes.verify(self.root))
        dep.with_name('craft_text-duplicate.d').write_bytes(dep.read_bytes())
        with self.assertRaises(ValueError):
            notes.verify(self.root, wasm)
