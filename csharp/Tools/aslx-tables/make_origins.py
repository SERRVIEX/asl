"""Makes Image/ASLXOrigins.cs from recorded operand classes (ASLX_RECORD_SHAPES lines starting with '@').

usage: make_origins.py <recorded.txt> <Op.cs> <ASLXShapes.cs> <out.cs>
A recorded line is '@<op text> <op number> <operand> <class>'.
"""
import re
import sys

recorded, op_cs, shapes_cs, out = sys.argv[1:5]
op_src = open(op_cs, encoding='utf-8').read()
enum_body = op_src[op_src.index('public enum Op'):]
enum_body = enum_body[enum_body.index('{') + 1:enum_body.index('\n}')]
enum_names = re.findall(r'^\s+([A-Z][A-Za-z0-9]*),?\s*$', enum_body, re.M)

# Fixed operand counts from the shapes table: positions past them share one entry
fixed = {}
tail = {}
for m in re.finditer(r'\[Op\.(\w+)\] = new\(\d+, "[^"]*", \[([^\]]*)\], "([^"]*)"', open(shapes_cs, encoding='utf-8').read()):
    fixed[m.group(1)] = len(re.findall(r'"', m.group(2))) // 2
    tail[m.group(1)] = m.group(3) != ''

seen = {}
makes = {}
for line in open(recorded, encoding='utf-8'):
    if line.startswith('^'):
        _, number, kind = line[1:].split()
        makes.setdefault(enum_names[int(number)], set()).add(kind)
        continue
    if not line.startswith('@'):
        continue
    _, number, position, kind = line[1:].split()
    name = enum_names[int(number)]
    if name not in fixed:
        continue
    p = int(position)
    if tail[name] and p >= fixed[name]:
        p = fixed[name]
    classes = seen.setdefault(name, {}).setdefault(p, set())
    classes.add('r' if kind == 'h' else kind)

# What the compiler makes of one class it may make of its like: a parameter holds what a register of its type does, a
# constant is a number
for positions in seen.values():
    for classes in positions.values():
        for c in list(classes):
            if c in 'nrsv':
                classes.add(c.upper())
            if c == 'n':
                classes.add('k')

# A comparison or a branch reads a word as a number, which a reference's word is too (a null test, an equality)
for name, positions in seen.items():
    if name.startswith('Cmp') or name.startswith('Br'):
        for classes in positions.values():
            if 'n' in classes:
                classes.update('rR')

# A call passes whatever its callee takes (the class of each parameter is checked against the callee's, an address
# against the parameters it takes by address): every call opcode takes at each operand what any of them takes
CALLS = ('Call', 'CallVirt', 'CallIface', 'Invoke', 'CallDelegate')
union = set()
for name in CALLS:
    for classes in seen.get(name, {}).values():
        union |= classes
for name in CALLS:
    if name in seen:
        for classes in seen[name].values():
            classes |= union

# A field of an object or of a struct (a struct's value is where it is kept): what reads a field from one reaches the
# other's the same way
for name in ('FieldAddr', 'FieldLoad', 'FieldStore'):
    classes = seen.get(name, {}).get(0)
    if classes is not None and set('rsRS') & classes:
        classes.update('rsRS')

# What is written somewhere may be any value: whether it fits where it goes is checked against the place's type
for name, position in (('Store', 0), ('FieldStore', 1), ('StaticStore', 0), ('ArrayStore', 2), ('Ret', 0)):
    classes = seen.get(name, {}).get(position)
    if classes is not None:
        classes.update('nkrsNRS')

# Where an address is read or written through, a parameter taken by address may be of any type (the linker checks that
# such a parameter is one)
for name, position in (('Load', 0), ('Store', 1), ('StructStore', 0)):
    classes = seen.get(name, {}).get(position)
    if classes is not None and 'a' in classes:
        classes.update('NRS')

# Opcodes the runtime runs that the recorded suite may not make: what they take and make, by hand. Without an entry an
# opcode takes any class, so one the shapes table lets through must be here (a character array read as text)
BY_HAND = {'CharsToString': ([set('rR')], set('r'))}
for name, (takes, made) in BY_HAND.items():
    if name not in seen:
        seen[name] = {p: set(c) for p, c in enumerate(takes)}
    makes.setdefault(name, set()).update(made)

ORDER = 'nkrsavNRSVwub-y'
rows = []
for name in enum_names:
    if name not in seen:
        continue
    positions = seen[name]
    count = (fixed[name] + 1) if tail[name] else max(fixed[name], max(positions) + 1)
    entries = []
    for p in range(count):
        classes = positions.get(p, set())
        entries.append('"' + ''.join(c for c in ORDER if c in classes) + '"')
    rows.append(f'        [Op.{name}] = [{", ".join(entries)}],')

# A call makes what its callee returns, whichever that is
for name in ('Call', 'CallVirt', 'CallIface', 'Invoke', 'CallDelegate'):
    makes.setdefault(name, set()).update('nrs')

made_rows = [f'        [Op.{name}] = "{"".join(c for c in ORDER if c in makes[name])}",' for name in enum_names if name in makes]

src = '''#nullable enable
using System.Collections.Generic;
using ASL.Bytecode;

namespace ASL.Image;

/// <summary>
/// The class of value each operand of each opcode is given, as the compiler makes them. Made from every operand the
/// compiler produced over the whole test suite (<c>ASLX_RECORD_SHAPES=path</c> records them, <c>make_origins.py</c>
/// writes this file), a parameter then taken as the register of its type, a constant as a number. A value's class is
/// what wrote it (<c>Docs/ASLX.md</c>, "Value classes"). An operand given a class it never takes is refused: a number
/// is not dereferenced as a reference, nothing is stored through a comparison's result.
/// </summary>
internal static class ASLXOrigins
{
    // Per opcode, per operand: the classes it takes. An opcode with operands past its fixed ones shares one entry for
    // them all, the last
    private static readonly Dictionary<Op, string[]> Table = new()
    {
@@ROWS@@
    };

    // Per opcode: the classes of what it makes
    private static readonly Dictionary<Op, string> Results = new()
    {
@@MADE@@
    };

    /// <summary>Whether an opcode makes a class of value (an addition no reference, whatever its type says); true for
    /// an opcode the table does not describe.</summary>
    public static bool Makes(Op op, char kind) => !Results.TryGetValue(op, out string? classes) || classes.Contains(kind);

    /// <summary>Whether an opcode's operand may be of a class; true for an opcode the table does not describe (the
    /// shapes table refuses what the runtime does not run).</summary>
    public static bool Takes(Op op, int operand, char kind)
    {
        if (!Table.TryGetValue(op, out string[]? entries) || entries.Length == 0) return true;
        return entries[operand < entries.Length ? operand : entries.Length - 1].Contains(kind);
    }

    /// <summary>A class in words.</summary>
    public static string Describe(char kind) => kind switch
    {
        'n' => "a number",
        'k' => "a constant",
        'r' => "a reference",
        's' => "a struct",
        'a' => "an address",
        'v' => "nothing",
        'N' => "a number parameter",
        'R' => "a reference parameter",
        'S' => "a struct parameter",
        'V' => "a parameter of nothing",
        'w' => "a slot no local holds",
        'u' => "a register never written",
        'b' => "a block",
        'y' => "a symbol",
        _ => "no value",
    };
}
'''.replace('@@ROWS@@', '\n'.join(rows)).replace('@@MADE@@', '\n'.join(made_rows))
open(out, 'wb').write(src.encode('utf-8'))
print(len(rows), 'opcodes')
