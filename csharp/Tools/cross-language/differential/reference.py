"""Build a reference aslc in a private directory. No shipping compiler flags."""
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[4]


def build_reference(work):
    # Copy only compiler inputs. The checked-in library catalog and the runtime
    # are shared with release builds. Only the pass schedule differs.
    src = ROOT / "csharp"
    dest = work / "reference"
    ignore = shutil.ignore_patterns("Tests", "Tools", "Frame", "bin", "obj", ".git")
    shutil.copytree(src, dest, ignore=ignore)
    shutil.copytree(src / "Tools/aslc", dest / "Tools/aslc", ignore=ignore)

    opt = dest / "Bytecode/Optimise.cs"
    code = opt.read_text()
    start = code.index("        int changed = 0;", code.index("public static int Run(BytecodeFunction function)"))
    end = code.index("        Renumber(function);", start)
    # Forge requires distinct real opcodes. Without type lowering, a negative
    # double is compared as its signed bit pattern. Keep that translation,
    # block numbering and freezing, but no value or control-flow passes.
    opt.write_text(code[:start] + "        int changed = SpecialiseByType(function);\n" + code[end:])

    generator = dest / "Bytecode/BytecodeGenerator.cs"
    code = generator.read_text()
    for name in ("Inline", "ReturnFacts", "ScriptLocals"):
        call = f"        {name}.Run(_module);"
        if code.count(call) != 1:
            raise RuntimeError(f"Review the {name} pass in BytecodeGenerator.cs")
        code = code.replace(call, "")
    generator.write_text(code)
    build = subprocess.run(["dotnet", "build", dest / "Tools/aslc", "-c", "Release",
                            "-p:SkipStandardLibraryMetadataCheck=true"], capture_output=True, text=True)
    if build.returncode:
        raise RuntimeError(build.stdout + build.stderr)
    return dest / "Tools/aslc/bin/Release/net8.0/aslc.dll"
