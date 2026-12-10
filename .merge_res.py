import re, subprocess, sys

PAIRS = [("artcraft_launcher", "flowapps_launcher"), ("FLOWAPPS_LAUNCHER_", "FLOWAPPS_LAUNCHER_"),
         ("artcraft-launcher", "flowapps-launcher"), ("ArtCraft Launcher", "FlowApps Launcher"),
         ("ArtCraft", "FlowApps"), ("storytold/craft-launcher", "reachneoagent-commits/FlowApps-Launcher")]


def norm(s):
    for a, b in PAIRS:
        s = s.replace(a, b)
    return s


pat = re.compile(r'^<<<<<<< [^\n]*\n(.*?)^\|\|\|\|\|\|\| [^\n]*\n(.*?)^=======\n(.*?)^>>>>>>> [^\n]*\n', re.S | re.M)


def stage(n, path):
    return subprocess.run(['git', 'show', ':%d:%s' % (n, path)], capture_output=True, text=True)


def merged(path):
    import tempfile, os
    d = tempfile.mkdtemp()
    ps = []
    for i in (2, 1, 3):
        r = stage(i, path)
        if r.returncode:
            raise Exception('no stage %d' % i)
        p = os.path.join(d, str(i))
        open(p, 'w').write(r.stdout)
        ps.append(p)
    return subprocess.run(['git', 'merge-file', '--diff3', '-p'] + ps, capture_output=True, text=True).stdout


def run(path, write):
    t = merged(path)
    n = [0, 0, 0]

    def f(m):
        o, b, th = m.groups()
        if norm(b) == norm(o):
            n[0] += 1
            return norm(th)
        if norm(b) == norm(th) or norm(th) == norm(o):
            n[1] += 1
            return o
        n[2] += 1
        return m.group(0)

    r = pat.sub(f, t)
    print(path, n)
    if write:
        open(path, 'w').write(r)


files = sorted({l.split('\t')[1] for l in subprocess.run(['git', 'ls-files', '-u'], capture_output=True, text=True).stdout.splitlines()})
for p in files:
    if p.endswith(('.rs', '.toml', '.md', '.json', '.ps1', '.wxs')):
        try:
            run(p, sys.argv[1] == 'w')
        except Exception as e:
            print('skip', p, e)
