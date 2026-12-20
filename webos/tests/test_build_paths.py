"""Exercise DeckCraft build paths with a tiny, generated offline Cargo project."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('deckcraft_build', Path(__file__).resolve().parents[1] / 'build.py')
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)


class CompilerPaths(unittest.TestCase):
    def test_file_locations_are_neutral_in_native_registry_build(self):
        # This example is entirely synthetic. A source, dependency and generated
        # module each expose file!() just as a Rust diagnostic would.
        with tempfile.TemporaryDirectory(prefix='editor build ') as tmp:
            home = Path(tmp)
            app = home / 'checkout'
            cargo = home / 'private cargo'
            cache = home / 'cache'
            (app / 'examples').mkdir(parents=True)
            (app / 'Cargo.toml').write_text(
                '[workspace]\n[package]\nname="probe"\nversion="0.0.0"\nedition="2021"\n')
            modules = []
            for name, folder in [('source', app), ('dependency', cargo), ('generated', cache)]:
                folder.mkdir(exist_ok=True)
                path = folder / (name + '.rs')
                path.write_text('pub const SOURCE: &str = file!();')
                modules.append(f'#[path={json.dumps(str(path))}] mod {name};')
            (app / 'examples/registry.rs').write_text(
                '\n'.join(modules) +
                '\nfn main() { println!("{}\\n{}\\n{}", source::SOURCE, dependency::SOURCE, generated::SOURCE); }')
            # Keep the existing rustup installation while using a disposable Cargo home.
            config = dict(os.environ, CARGO_HOME=str(cargo), CARGO_TARGET_DIR=str(cache))
            config.setdefault('RUSTUP_HOME', str(Path.home() / '.rustup'))
            config['HOME'] = str(home)
            with patch.object(build, 'ROOT', app):
                build.remap_compiler_paths(config, cache, home / 'fonts')
            result = subprocess.check_output(
                ['cargo', 'run', '--offline', '--quiet', '--example', 'registry'],
                cwd=app, env=config, text=True)
            self.assertNotIn(str(home), result)
            self.assertEqual(result.splitlines(), [
                '/webos/source/source.rs', '/webos/cargo/dependency.rs', '/webos/target/generated.rs'])

    def test_canonical_and_logical_dependency_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            physical = home / 'physical'
            physical.mkdir()
            alias = home / 'alias'
            alias.symlink_to(physical, target_is_directory=True)
            config = {'HOME': str(home), 'CARGO_HOME': str(alias), 'RUSTUP_HOME': str(home / 'toolchains')}
            build.remap_compiler_paths(config, home / 'out', home / 'fonts')
            flags = config['CARGO_ENCODED_RUSTFLAGS'].split('\x1f')
            generic = flags.index(f'--remap-path-prefix={home}=/webos/home')
            for local, label in [(alias, 'cargo'), (physical, 'cargo'), (home / 'toolchains', 'rustup')]:
                self.assertGreater(flags.index(f'--remap-path-prefix={local}=/webos/{label}'), generic)
