"""Collect notices for the locked Windows build. Build tool only, never shipped as a runtime."""
from pathlib import Path
import json
import subprocess


def collect():
    metadata = json.loads(subprocess.check_output([
        'cargo', '+stable', 'metadata', '--format-version', '1', '--locked',
        '--filter-platform', 'x86_64-pc-windows-msvc',
    ]))
    resolved = {node['id'] for node in metadata['resolve']['nodes']}
    texts = {}
    inventory = []
    for package in sorted(metadata['packages'], key=lambda p: (p['name'], p['version'])):
        if package['id'] not in resolved or package['source'] is None:
            continue
        name = f"{package['name']} {package['version']}"
        folder = Path(package['manifest_path']).parent
        notices = []
        for f in sorted(folder.iterdir()):
            if (not f.is_file() or f.is_symlink() or
                    not f.name.upper().startswith(('LICENSE', 'COPYING', 'LICENCE', 'NOTICE', 'COPYRIGHT', 'UNLICENSE'))):
                continue
            body = f.read_bytes().decode('utf-8', errors='replace').replace('\r\n', '\n').strip()
            if body:
                ref = texts.setdefault(body, len(texts) + 1)
                notices.append(f"{f.name} [{ref}]")
        license_name = package['license'] or 'see upstream'
        inventory.append(f"{name} | {license_name} | {', '.join(notices) or 'see source in Cargo.lock'}")
    if len(inventory) < 10 or not texts:
        raise ValueError('Incomplete Cargo package inventory')
    dest = Path('target/preview-stage/Rust-dependency-notices.txt')
    header = 'DigiThrone Rust Preview - Cargo dependencies including build dependencies\nSee the corresponding source revision and Cargo.lock for dependencies and original licenses.\n\n'
    dest.write_text(header + '\n'.join(inventory) +
                    ''.join(f'\n\n[{ref}]\n{body}' for body, ref in texts.items()),
                    encoding='utf-8')
    print(f'{len(inventory)} packages, {len(texts)} distinct notice files')


if __name__ == '__main__':
    collect()
