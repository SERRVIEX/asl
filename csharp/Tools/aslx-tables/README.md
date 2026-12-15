# ASLX verifier tables

`Image/ASLXShapes.cs` (the shape of each opcode) and `Image/ASLXOrigins.cs` (the value classes each opcode takes and
makes) are generated from what the compiler actually emits across the whole test suite. Regenerate them when the
compiler starts emitting a new instruction shape.

```sh
cd csharp
ASLX_RECORD_SHAPES=/tmp/rec.txt dotnet test Tests -c Release --filter "FullyQualifiedName!~Refused&FullyQualifiedName!~Flipped"
grep -E '^[@^]' /tmp/rec.txt > /tmp/classes.txt
grep -vE '^[@^=]' /tmp/rec.txt > /tmp/shapes.txt
python Tools/aslx-tables/gen_shapes.py /tmp/shapes.txt > /tmp/table.txt
python Tools/aslx-tables/make_shapes.py /tmp/table.txt Tools/aslx-tables/shapes_template.txt Image/ASLXShapes.cs
python Tools/aslx-tables/make_origins.py /tmp/classes.txt Bytecode/Op.cs Image/ASLXShapes.cs Image/ASLXOrigins.cs
```

The filter leaves out the tests that load damaged files on purpose, which would otherwise record their damage.
