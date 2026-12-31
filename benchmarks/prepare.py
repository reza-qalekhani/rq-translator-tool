"""Stage pinned Rust libraries without downloading upstream model collections."""
import csv
import hashlib
import json
import io
import tarfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
stage = root / 'src-tauri/target/phase3'
stage.mkdir(parents=True, exist_ok=True)


def fetch(url):
    return subprocess.check_output(['curl.exe', '-fsSL', '--max-time', '60', '--retry', '2', url])


def source(entry):
    name = entry['path']
    if '..' in name or '\\' in name or ':' in name:
        raise ValueError(name)
    data = fetch(f'https://raw.githubusercontent.com/dkaraush/{engine}/{revision}/{name}')
    if hashlib.sha1(f'blob {len(data)}\0'.encode() + data).hexdigest() != entry['sha']:
        raise ValueError(f'Unexpected source contents: {name}')
    dest = stage / engine / name
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_bytes(data)


with (root / 'tools/models.csv').open(encoding='utf8') as manifest:
    for row in csv.DictReader(manifest):
        path = root / 'models' / row['name']
        if hashlib.sha256(path.read_bytes()).hexdigest().upper() != row['sha256']:
            raise ValueError(f'Invalid model: {path}')
        if path.suffix != '.wasm':
            continue
        engine = path.stem
        revision = row['url'].split('/')[5]
        tree = json.loads(fetch(f'https://api.github.com/repos/dkaraush/{engine}/git/trees/{revision}?recursive=1'))
        if tree['sha'] != revision or tree['truncated']:
            raise ValueError('Incomplete upstream source tree')
        with ThreadPoolExecutor(6) as pool:
            list(pool.map(source, (e for e in tree['tree'] if e['type'] == 'blob' and
                                   (e['path'].startswith('src/') or e['path'] in ('Cargo.toml', 'LICENSE', 'README.md')))))
        print(engine, revision)

# FLEURS fa_ir test, row ID 1966. Fetch only the archive prefix containing this clip.

archive = subprocess.check_output([
    'curl.exe', '-fsSL', '--max-time', '60', '--range', '0-2097151', '--max-filesize', '2097152',
    'https://huggingface.co/datasets/google/fleurs/resolve/main/data/fa_ir/audio/test.tar.gz',
])
with tarfile.open(fileobj=io.BytesIO(archive), mode='r|gz') as stream:
    member = next(m for m in stream if m.name == 'test/10051486205118679596.wav')
    wav = stream.extractfile(member).read()
if hashlib.sha256(wav).hexdigest() != '41f59b02714adaedcf9f3dfb6fcb7ca6843df254c634762f718bba76f743c255':
    raise ValueError('FLEURS recording changed')
(stage / 'real.f32').write_bytes(wav[58:])  # This pinned WAV contains mono 16 kHz float32 PCM.
