# Generalises recorded instruction shapes (ASLX_RECORD_SHAPES) into ASLXShapes' table.
# Record line: Op \t resultFlags(0..3) \t symbolKind \t typeKind \t operand letters \t extras
# Operand letters: r p s i f n (values / none), b block, symbol kinds u t q x e a m
import sys, collections
VALUE = set('rpsifn')
ops = collections.OrderedDict()
for line in open(sys.argv[1], encoding='utf-8'):
    parts = line.rstrip('\n').split('\t')
    if len(parts) != 6: continue
    op, res, sym, typ, operands, extras = parts
    d = ops.setdefault(op, {'res': set(), 'sym': set(), 'pats': set(), 'extras': 0})
    d['res'].add(int(res)); d['sym'].add(sym); d['pats'].add(operands); d['extras'] |= int(extras)
def cls(c):
    return 'v' if c in VALUE else c
out = []
for op in sorted(ops):
    d = ops[op]
    pats = d['pats']
    lens = [len(p) for p in pats]
    lo, hi = min(lens), max(lens)
    fixed = []
    for i in range(lo):
        fixed.append(''.join(sorted({cls(p[i]) for p in pats})))
    tail = ''.join(sorted({cls(p[i]) for p in pats for i in range(lo, len(p))}))
    res = sum(1 << r for r in d['res'])
    syms = ''.join(sorted(d['sym']))
    out.append(f'        [Op.{op}] = new({res}, "{syms}", [{", ".join(chr(34)+f+chr(34) for f in fixed)}], "{tail}", {lo}, {hi if not tail else 255}, {d["extras"]}),')
print('\n'.join(out))
