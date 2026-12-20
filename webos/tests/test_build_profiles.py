"""Exercise the offline browser driver with simulated compiler and provider outputs."""
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

spec = importlib.util.spec_from_file_location('deckcraft_build', Path(__file__).resolve().parents[1] / 'build.py')
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)


class BrowserProfiles(unittest.TestCase):
    def drive(self, profile=None, inherited=None, *, stale=False, changed=False):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            site, target, fonts = base / 'site', base / 'target', base / 'fonts'
            fonts.mkdir()
            release_dir = target / 'wasm32-unknown-unknown' / 'release'
            if stale:
                release_dir.mkdir(parents=True)
                (release_dir / 'old-artifact').write_bytes(b'old')
            overlay = {'crate': 'craft-text', 'patchedSHA256': '6' * 64}
            argv = ['build.py', '--output', str(site), '--target-dir', str(target), '--fonts', str(fonts)]
            for name in ('craft-libs', 'egui', 'winit'):
                argv.extend(['--' + name + '-origin', str(base / name)])
            if profile:
                argv.extend(['--profile', profile])
            env = {'HOME': str(base / 'home'), 'CARGO_HOME': str(base / 'cargo'), **(inherited or {})}
            registry = b'[{"name":"inspect_presentation"}]\n'

            def git(root, *args):
                if args == ('rev-parse', '--is-bare-repository'):
                    return 'true'
                if args == ('rev-parse', 'HEAD'):
                    return build.FONT_PIN if root == fonts else 'a' * 40
                if args[0] == 'ls-tree':
                    return args[-1] + 'UFL.txt' if root == base / 'egui' else ''
                self.assertIn(args[0], ('status', 'cat-file'))
                return ''

            def read(command, **kwargs):
                if command[:2] == ['cargo', 'run']:
                    self.assertEqual(command, ['cargo', 'run', '--locked', '--offline', '--quiet',
                                               '-p', 'deckcraft-mcp', '--example', 'webos_registry'])
                    if profile == 'release':
                        self.assertFalse(any(k.startswith('CARGO_PROFILE_RELEASE_') for k in kwargs['env']))
                    return registry
                if command[0] == 'rustup':
                    return '/rustup/toolchain/bin/' + command[-1]
                if command[0] == 'git':
                    return b'font notice'
                return 'wasm-bindgen ' + build.BINDGEN if command[0] == 'wasm-bindgen' else 'test version'

            def run(command, **kwargs):
                if command[0] == 'wasm-bindgen':
                    (site / 'deckcraft_bg.wasm').write_bytes(b'fixture')
                    (site / 'deckcraft.js').write_text('export default function init() {}')

            with (patch('sys.argv', argv), patch.dict(os.environ, env, clear=True),
                  patch.object(build, 'git', side_effect=git), patch.object(os, 'umask'),
                  patch.object(build.shutil, 'disk_usage', return_value=Mock(free=12 * 1024**3)),
                  patch.object(build.subprocess, 'check_output', side_effect=read),
                  patch.object(build.subprocess, 'run', side_effect=run) as commands,
                  patch.object(build, 'verify_notes', side_effect=[
                      overlay, {} if changed else overlay]) as verify_notes,
                  patch('builtins.print')):
                build.main()
            cargo, bindgen = commands.call_args_list
            release = profile == 'release'
            wasm = target / 'wasm32-unknown-unknown' / ('release' if release else 'debug') / 'deckcraft-web.wasm'
            flags = ['--release'] if release else []
            self.assertEqual(cargo.args[0], ['cargo', 'build', *flags, '--locked', '--offline', '-p',
                                             'deckcraft-web', '--target', 'wasm32-unknown-unknown'])
            flags = ['--remove-name-section'] if release else []
            self.assertEqual(bindgen.args[0], ['wasm-bindgen', '--target', 'web', *flags, '--out-name',
                                               'deckcraft', '--out-dir', str(site), str(wasm)])
            actual = cargo.kwargs['env']
            self.assertEqual(actual['CARGO_NET_OFFLINE'], 'true')
            self.assertIn('=/webos/toolchain', actual['CARGO_ENCODED_RUSTFLAGS'])
            self.assertEqual((site / 'mcp-tools.json').read_bytes(), registry)
            receipt = json.loads((site / 'component-build.json').read_bytes())
            self.assertEqual(receipt['sourceCommit'], 'a' * 40)
            self.assertEqual(receipt['profile'], profile or 'development')
            self.assertEqual(receipt['buildInputs']['fonts']['commit'], build.FONT_PIN)
            self.assertTrue(receipt['dependencyNotices'])
            config = receipt['tools']['buildConfiguration']
            self.assertIs(config['removeNameSection'], release)
            self.assertEqual(config['incremental'], actual.get('CARGO_INCREMENTAL'))
            if release:
                applied = {k: v for k, v in actual.items() if k.startswith('CARGO_PROFILE_RELEASE_')}
                self.assertEqual(applied, config.get('wasmProfile', {}))
            if release:
                self.assertEqual(config['speakerNotes'], overlay)
                self.assertEqual([item.args for item in verify_notes.call_args_list],
                                 [(base / 'cargo',), (base / 'cargo', release_dir)])
            else:
                self.assertNotIn('speakerNotes', config)
                verify_notes.assert_not_called()
            return receipt

    def test_release_needs_a_fresh_renderer_target(self):
        with self.assertRaisesRegex(ValueError, 'fresh'):
            self.drive('release', stale=True)

    def test_release_rejects_changed_notes_during_compile(self):
        with self.assertRaisesRegex(ValueError, 'notes'):
            self.drive('release', changed=True)

    def test_default_preserves_development_commands_and_symbols(self):
        receipt = self.drive()
        self.assertEqual(self.drive('development'), receipt)
        self.assertIsNone(receipt['tools']['buildConfiguration']['incremental'])

    def test_release_uses_manifest_settings_and_removes_only_names(self):
        receipt = self.drive('release', {'CARGO_PROFILE_RELEASE_OPT_LEVEL': '0', 'CARGO_PROFILE_DEV_DEBUG': '2',
                                         'CARGO_PROFILE_RELEASE_LTO': 'off', 'CARGO_INCREMENTAL': '1'})
        self.assertEqual(receipt['packagingSourceCommit'], receipt['sourceCommit'])
        config = receipt['tools']['buildConfiguration']
        self.assertEqual(config['profileOverrides'], {'CARGO_PROFILE_DEV_DEBUG': '0'})
        self.assertEqual(config['incremental'], '0')

    def test_browser_release_uses_size_flags_only_for_wasm(self):
        inherited = {'CARGO_PROFILE_RELEASE_OPT_LEVEL': '0', 'CARGO_PROFILE_RELEASE_PANIC': 'unwind',
                     'CARGO_PROFILE_RELEASE_CODEGEN_UNITS': '128', 'CARGO_PROFILE_RELEASE_LTO': 'off'}
        settings = self.drive('release', inherited)['tools']['buildConfiguration']['wasmProfile']
        self.assertEqual(settings, {
            'CARGO_PROFILE_RELEASE_OPT_LEVEL': 'z',
            'CARGO_PROFILE_RELEASE_LTO': 'fat',
            'CARGO_PROFILE_RELEASE_CODEGEN_UNITS': '1',
            'CARGO_PROFILE_RELEASE_PANIC': 'abort',
        })
        self.assertEqual(self.drive()['tools']['buildConfiguration']['wasmProfile'], {})

    def test_release_refuses_profile_overrides_in_cargo_configuration(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            home = root / 'cargo'
            home.mkdir()
            (root / '.cargo').mkdir()
            config = root / '.cargo/config.toml'
            with patch.object(build, 'ROOT', root / 'source'):
                config.write_text('[net]\noffline = true\n')
                build.check_release_config(home)
                (home / 'config').write_text('[profile.release]\nopt-level = 0\n')
                with self.assertRaisesRegex(ValueError, 'profile'):
                    build.check_release_config(home)
                (home / 'config').unlink()
                config.write_text('include = ["other.toml"]\n')
                with self.assertRaisesRegex(ValueError, 'include'):
                    build.check_release_config(home)

    def test_release_refuses_relabelled_source(self):
        with patch.object(build, 'git', return_value='b' * 40):
            with self.assertRaisesRegex(ValueError, 'source'):
                build.finalize(None, None, {}, 'a' * 40, None, None, profile='release')
