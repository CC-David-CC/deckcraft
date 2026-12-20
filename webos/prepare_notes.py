#!/usr/bin/env python3
"""Materialize DeckCraft's single reviewed source overlay outside a Cargo checkout."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

PIN = 'c7f3ca30aba60683533097983e3a3a18eace6348'
PATH = Path('crates/text/src/ui/notes.rs')
PATCH = Path(__file__).with_name('notes-caret.patch')
CHECKOUT = Path('git/checkouts/craft-libs-d830b991a08c6c3d/c7f3ca3')
BEFORE = '80682d2e7ebc26efea604d63bbb6e2217365f46dce053d5510e7f3781bd7c99a'
AFTER = '569cc4fe6eb388991e6e4d1b5ccb9a17b15392ef6a2a2388e7cdcfbcd49ab26e'
DELTA = '698b81300f2261ac7750ed06c41075744e492f491f1172229c4af805ca2acf8e'


def checked(data, digest):
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError('Unexpected speaker notes source or patch')
    return data


def materialize(origin):
    data = subprocess.check_output(['git', '--no-optional-locks', '-C', str(origin),
                                    'cat-file', 'blob', f'{PIN}:{PATH}'])
    patch = checked(PATCH.read_bytes(), DELTA)
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / PATH
        source.parent.mkdir(parents=True)
        source.write_bytes(checked(data, BEFORE))
        subprocess.run(['git', 'apply', '--no-index', '--whitespace=error', '-'],
                       input=patch, cwd=directory, check=True)
        return checked(source.read_bytes(), AFTER)


def verify(cargo_home, wasm_directory=None):
    # A git dependency's source files appear in its own rustc dep-info.
    checkout = cargo_home / CHECKOUT
    source = checkout / PATH
    head = subprocess.check_output(['git', '--no-optional-locks', '-C', str(checkout),
                                    'rev-parse', 'HEAD'], text=True).strip()
    if head != PIN or source.resolve() != source.absolute() or source.read_bytes() != materialize(checkout):
        raise ValueError('Expected the reviewed notes overlay in the private Cargo view')
    if wasm_directory is not None:
        deps = list(wasm_directory.glob('build/craft-text/*/out/craft_text-*.d'))
        if len(deps) != 1 or str(source) + ':' not in deps[0].read_text().splitlines():
            raise ValueError('Expected one browser dependency record for the patched speaker notes source')
    return {'crate': 'craft-text', 'commit': PIN, 'path': str(PATH), 'originalSHA256': BEFORE,
            'patch': 'webos/' + PATCH.name, 'patchSHA256': DELTA, 'patchedSHA256': AFTER}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--craft-libs-origin', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True, help='New scratch directory outside source and Cargo homes')
    args = parser.parse_args()
    out = args.output.absolute()
    if out.resolve() != out or any((d / '.git').exists() or (d / 'objects').is_dir() and (d / 'HEAD').is_file()
                                   for d in out.parents):
        parser.error('A new external temporary directory is required')
    result = materialize(args.craft_libs_origin)
    out.mkdir(mode=0o700)
    (out / 'notes.rs').write_bytes(result)
    print(json.dumps({'path': str(PATH), 'patchedSHA256': AFTER}))
