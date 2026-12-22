"""Run the same native scroll workload against two separate LVGL trees."""
import argparse
import concurrent.futures
import csv
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / 'scripts/fixtures/lvgl_scroll.c'
FLAGS = ['-std=c11', '-O2', '-DLV_CONF_SKIP=1', '-DLV_COLOR_FORMAT_DEFAULT=LV_COLOR_FORMAT_RGB888',
         '-DLV_USE_STDLIB_MALLOC=LV_STDLIB_CLIB', '-DLV_USE_STDLIB_STRING=LV_STDLIB_CLIB',
         '-DLV_USE_STDLIB_SPRINTF=LV_STDLIB_CLIB', '-DLV_USE_OS=LV_OS_NONE',
         '-DLV_USE_DRAW_SW=1', '-DLV_USE_LABEL=1', '-DLV_USE_FLEX=1', '-DLV_USE_GRID=1',
         '-DLV_USE_THEME_DEFAULT=0', '-DLV_FONT_MONTSERRAT_14=1', '-DLV_DRAW_BUF_STRIDE_ALIGN=1']


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(src, out, cc, jobs):
    files = sorted((src / 'src').rglob('*.c'))
    if not files or not (src / 'lvgl.h').exists():
        raise ValueError(f'No LVGL tree at {src}')
    flags = [cc, *FLAGS, '-I', str(src), '-I', str(src / 'src'), '-I', str(src / 'include')]
    with tempfile.TemporaryDirectory(dir=out) as directory:
        def compile_one(pair):
            i, source = pair
            obj = Path(directory) / f'{i}.o'
            subprocess.run([*flags, '-c', source, '-o', obj], check=True)
            return obj

        with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
            objects = list(pool.map(compile_one, enumerate([PROBE, *files])))
        subprocess.run([cc, *objects, '-lm', '-o', out / 'probe'], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--upstream', type=Path, required=True)
    parser.add_argument('--artifacts', type=Path, required=True)
    parser.add_argument('--jobs', type=int, default=min(8, os.cpu_count() or 1))
    args = parser.parse_args()
    cc = os.environ.get('CC', 'cc')
    out = args.artifacts.resolve()
    trees = {'vendor': ROOT / 'rs_lvgl_sys/vendor/lvgl-9.6', 'upstream': args.upstream.resolve()}
    meta = {'flags': FLAGS, 'cc': subprocess.check_output([cc, '--version'], text=True).splitlines()[0],
            'fixture': digest(PROBE)}
    for key, src in trees.items():
        folder = out / key
        folder.mkdir(parents=True, exist_ok=True)
        build(src, folder, cc, args.jobs)
        meta[key] = {'version': (src / 'include/lvgl/lv_version.h').read_text(),
                     'binary': digest(folder / 'probe')}
    (out / 'inputs.json').write_text(json.dumps(meta, indent=2))
    by_key = {}
    for trial in range(6):
        for key in list(trees)[::1 if trial % 2 == 0 else -1]:
            folder = out / key
            csv_path = folder / f'run{trial}.csv'
            with csv_path.open('w') as output:
                subprocess.run([folder / 'probe'], stdout=output, check=True, timeout=60)
            with csv_path.open() as handle:
                rows = list(csv.DictReader(handle))
            if len(rows) != 324:
                raise ValueError('incomplete run')
            by_key[key, trial] = rows
    summarize(by_key, out)


def summarize(by_key, out):
    cases = {}
    reference = by_key['vendor', 0]
    for i in range(18):
        if reference[i]['hash'] != reference[36 + i]['hash']:
            raise ValueError(f'pool differs from fixed rows at step {i}')
    if len({row['hash'] for row in reference[:36]}) < 18:
        raise ValueError('missing scroll content')
    for (key, trial), rows in by_key.items():
        for ref, row in zip(reference, rows, strict=True):
            if any(ref[f] != row[f] for f in ('case', 'count', 'step', 'hash')):
                raise ValueError(f'frame mismatch {key} {trial}: {ref} vs {row}')
            if int(row['step']) < 4:
                continue
            row['total_ns'] = int(row['update_ns']) + int(row['refresh_ns'])
            group = (row['case'], int(row['count']), key)
            cases.setdefault(group, []).append(row)
    with (out / 'summary.csv').open('w') as output:
        writer = csv.writer(output)
        fields = ['update_ns', 'refresh_ns', 'total_ns', 'pixels', 'flushes']
        writer.writerow(['case', 'count', 'source', 'samples', *fields])
        for group, samples in sorted(cases.items()):
            writer.writerow([*group, len(samples), *[statistics.median(int(s[k]) for s in samples)
                                                      for k in fields]])
    print((out / 'summary.csv').read_text())


if __name__ == '__main__':
    main()
