import sys
table = open(sys.argv[1], encoding='utf-8').read().rstrip('\n')
extra = '''        [Op.ConstBool] = new(2, "-", [], "", 0, 0, 3),
        [Op.ConstFloat] = new(2, "-", [], "", 0, 0, 3),
        [Op.CharsToString] = new(2, "-", ["v"], "", 1, 1, 0),
        [Op.Unreachable] = new(1, "-", [], "", 0, 0, 0),'''
src = open(sys.argv[2], encoding='utf-8').read().replace('@@TABLE@@', table + '\n' + extra)
open(sys.argv[3], 'wb').write(src.encode('utf-8'))
