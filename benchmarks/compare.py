"""Summarize fresh-load runs and compare complete outputs, not just throughput."""
import json
import statistics
from pathlib import Path

cases = ['text0', 'text1', 'text2', 'file', 'live']
results = {}
for name in ['wasm', 'native', 'native4']:
    rows = [json.loads(line) for line in Path(name + '.jsonl').read_text(encoding='utf8').splitlines()]
    assert [(r['round'], r['case']) for r in rows] == [(i, key) for i in range(6) for key in cases]
    results[name] = {key: [r for r in rows if r['case'] == key and r['round']] for key in cases}
    for key, group in results[name].items():
        times = [r['total'] for r in group]
        print(name, key, 'median, min, max ms:', *[round(t, 1) for t in (statistics.median(times), min(times), max(times))])
        assert all(t > 0 for t in times)
        if key == 'live':
            print('  ready ms:', round(statistics.median(r['init'] for r in group), 1))
            assert all(r['partials'] > 0 for r in group)
        if key.startswith('text'):
            assert all(r['text'] for r in group)
            print('  translations:', sorted({r['text'] for r in group}))
            continue
        matches, drift = 0, []
        for ref, run in zip(results['wasm'][key], group):
            a, b = ref['words'], run['words']
            assert a and b
            if [(w[0], w[3]) for w in a] == [(w[0], w[3]) for w in b]:
                matches += 1
                drift.extend(abs(x[i]-y[i]) for x,y in zip(a,b) for i in (1,2))
        print('  matching word sequences:',matches,'max timestamp delta ms:',round(max(drift)*1000,3) if drift else 'n/a')
        print('  unique transcripts:',len({tuple(w[0] for w in r['words']) for r in group}))

duration_ms = Path('real.f32').stat().st_size / 64
for name in ['wasm','1','4']:
    file, live = [json.loads(line) for line in Path('real-'+name+'.jsonl').read_text(encoding='utf8').splitlines()]
    assert file['case'] == 'file' and live['case'] == 'live' and live['partials'] > 0
    if name == 'wasm':
        reference = file['words']
    for row in [file, live]:
        words = row['words']
        assert len(words) == len(reference) > 0
        assert [(w[0], w[3]) for w in words] == [(w[0], w[3]) for w in reference]
        assert max(abs(x[i]-y[i]) for x,y in zip(words,reference) for i in (1,2)) <= .005
    print(name, 'FLEURS file / ready / final lag ms:', round(file['total'],1),
          round(live['init'],1), round(live['total'] - live['init'] - duration_ms,1))
