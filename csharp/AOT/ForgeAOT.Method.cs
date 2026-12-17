#nullable enable
using System;
using System.Collections.Generic;

namespace ASL.AOT;

using System.Globalization;
using System.Linq;
using System.Text;
using ASL.Forge;

// One function, as host code
public static unsafe partial class ForgeAOT
{
    // One instruction as the writer sees it: the words it reads and writes, and where it goes
    private sealed class Step
    {
        public Handler Handler;
        public int A, B, C, D;
        public long Bits;
        public int Taken = -1, NotTaken = -1;
        public int[] Uses = [];
        public int[] Writes = [];
        public int[] Arguments = [];
        public bool Virtual;

        // The function a direct call calls
        public nint Callee;
        public string Function = string.Empty;
        public List<(long Value, int Target)> Cases = [];

        // A struct instruction's: the words of a struct kept in the frame, from its pointer on, and where each is in memory
        public int[] Data = [];
        public int[] Places = [];

        public HandlerKind Kind => Handler.Kind;

        // Run by the handler, with no telling what it reads and writes
        public bool Opaque => Kind is HandlerKind.Other;

        // Run by the handler, which may go past the next instruction
        public bool Skips => Kind is HandlerKind.Handled or HandlerKind.Override && Handler.Fit == "skip";
    }

    // What a call by name may take for granted of the function: its method, how many parameters it has, and that it never throws
    private readonly record struct Known(string Name, int Parameters, bool Quiet);

    private sealed class Method
    {
        // A function up to this many instructions that calls nothing is written into its callers
        private const int LargestInlined = 16;

        private readonly ForgeCallee* _callee;
        private readonly Step[] _steps;
        private readonly int _frame;

        // By frame word: kept in the frame only (something may hold its address), a reference, and kept as a real
        private readonly bool[] _memory;
        private readonly bool[] _reference;

        // The references something is live in while a collection can run: written to the frame as they change
        private readonly bool[] _rooted;
        private readonly bool[] _real;

        // The reals that only ever hold a float: kept as one, and worked out as floats
        private readonly bool[] _single;
        private readonly bool[] _owned;
        private readonly bool[] _isTarget;
        private readonly bool[] _reachable;
        private readonly List<int>[] _before;

        // By instruction: the words whose local is newer than the frame before it, and those read after it
        private readonly ulong[][] _dirty;
        private readonly ulong[][] _live;
        private readonly bool _opaque;
        private readonly bool _handled;

        // Whether it has a frame of Forge's while it runs: one that keeps nothing there for anyone is given one only to fault
        private readonly bool _framed;

        // The instruction it begins at for real, with its checks and its frame: those before it only look whether there is
        // anything to do, and return when there is not
        private readonly int _start;
        private string _name = string.Empty;
        private Dictionary<nint, Known> _names = [];
        private readonly StringBuilder _slow = new();
        private StringBuilder _text = new();

        public Method(ForgeModule module, ForgeCallee* callee, int count)
        {
            _callee = callee;
            _frame = callee->FrameWords;
            _memory = new bool[_frame];
            _reference = new bool[_frame];
            _rooted = new bool[_frame];
            _real = new bool[_frame];
            _single = new bool[_frame];
            _owned = new bool[_frame];
            _isTarget = new bool[count + 2];
            for (int i = 0; i < callee->ReferenceCount; i++) _reference[callee->ReferenceWords[i]] = true;
            for (int i = 0; i < callee->ConstantCount; i++) _owned[callee->ConstantsAt + i] = module.Owns(callee->Constants[i]);
            for (int i = 0; i < ForgeStack.FirstParameter; i++) _memory[i] = true;

            _steps = new Step[count];
            for (int i = 0; i < count; i++) _steps[i] = Read(callee->Code, i);
            _opaque = _steps.Any(s => s.Opaque);
            _handled = _opaque || _steps.Any(s => s.Kind is HandlerKind.Handled or HandlerKind.Override);
            FindMemory();
            FindReals();
            FindSingles();
            _reachable = Reach();
            _before = Before();
            _dirty = Sets();
            _live = Sets();
            if (_opaque)
            {
                _reference.CopyTo(_rooted, 0);
                FindDirty();
                FindLive();
            }
            else
            {
                FindLive();
                FindRooted();
                FindDirty();
            }

            _framed = NeedsFrame();
            _start = FindStart();
        }

        /// <summary>Whether it never throws: it calls nothing, and nothing in it has a fault.</summary>
        public bool IsQuiet => IsLeaf && Reached.All(static s => Quiet(s.Kind));

        // Whether it calls nothing, has no frame and does not loop, so begins with no checks
        private bool IsLeaf => !_framed && !Reached.Any(static s => Calls(s) || s.Handler.Ticks);

        private IEnumerable<Step> Reached => _steps.Where((_, i) => _reachable[i]);

        private bool IsParameter(int word) => word >= ForgeStack.FirstParameter && word < ForgeStack.FirstParameter + _callee->Parameters;

        private static bool Calls(Step step)
            => step.Kind is HandlerKind.Call or HandlerKind.CallReal or HandlerKind.CallDelegate or HandlerKind.CallDelegateReal;

        // Whether a collection can run inside an instruction, or a catch go on after one
        private static bool Stops(Step step) => step.Kind switch
        {
            HandlerKind.BranchInt or HandlerKind.BranchIntK or HandlerKind.BranchReal or HandlerKind.BranchRealK
                or HandlerKind.BranchIf or HandlerKind.SwitchDense or HandlerKind.SwitchSparse => false,
            HandlerKind.NewObject or HandlerKind.NewArray or HandlerKind.Landing or HandlerKind.ThrowTo or HandlerKind.Rethrow
                or HandlerKind.Handled or HandlerKind.Override or HandlerKind.Other => true,
            _ => Calls(step) || step.NotTaken >= 0,
        };

        // A reference read again after such an instruction: what one only reads itself is stored for it
        private void FindRooted()
        {
            for (int i = 0; i < _steps.Length; i++)
            {
                if (!_reachable[i] || !Stops(_steps[i])) continue;
                ulong[] after = After(i);
                for (int word = 0; word < _frame; word++)
                {
                    _rooted[word] |= _reference[word] && Has(after, word) && !_steps[i].Writes.Contains(word);
                }
            }
        }

        // Whether the collector or a handler may look for something in its frame: it allocates, holds a reference while it
        // calls, catches, or leaves an instruction to its handler
        private bool NeedsFrame()
        {
            if (_handled || _frame > ForgeStack.Spare || _memory.AsSpan(ForgeStack.FirstParameter).Contains(true) || _rooted.Contains(true)) return true;
            for (int i = 0; i < _steps.Length; i++)
            {
                if (_reachable[i] && Stops(_steps[i]) && (_steps[i].NotTaken >= 0 || !Calls(_steps[i]))) return true;
            }

            return false;
        }

        // Instructions that can neither throw nor need a frame
        private static bool Quiet(HandlerKind kind) => kind
            is HandlerKind.Int or HandlerKind.IntK or HandlerKind.IntLeft or HandlerKind.IntRight or HandlerKind.AndNeg or HandlerKind.AndNot
            or HandlerKind.Real or HandlerKind.RealK or HandlerKind.RealLeft or HandlerKind.RealRight
            or HandlerKind.CompareInt or HandlerKind.CompareIntK or HandlerKind.CompareReal or HandlerKind.CompareRealK
            or HandlerKind.Copy or HandlerKind.CopyReal or HandlerKind.Negate or HandlerKind.NegateReal or HandlerKind.Complement
            or HandlerKind.IntToReal or HandlerKind.IntToSingle or HandlerKind.RealToInt or HandlerKind.ToBool or HandlerKind.NotBool
            or HandlerKind.LoadStatic or HandlerKind.LoadStaticReal
            or HandlerKind.BranchInt or HandlerKind.BranchIntK or HandlerKind.BranchReal or HandlerKind.BranchRealK or HandlerKind.BranchIf
            or HandlerKind.SwitchDense or HandlerKind.SwitchSparse or HandlerKind.Jump or HandlerKind.Return or HandlerKind.ReturnNothing;

        // Those that can come before the function's checks too: their fault is raised in a frame made for it
        private static bool Early(Step step) => Quiet(step.Kind) || (step.NotTaken < 0 && step.Kind
            is HandlerKind.LoadField or HandlerKind.LoadFieldReal or HandlerKind.LoadCell or HandlerKind.ArrayLength or HandlerKind.LoadElement
            or HandlerKind.LoadArrayField or HandlerKind.LoadArrayFieldReal or HandlerKind.LoadArrayCell);

        // After the last return before which nothing needs the checks: every way on from there passes the instruction found
        private int FindStart()
        {
            if (_opaque || _frame > ForgeStack.Spare || !(_framed || Reached.Any(Calls))) return 0;
            int start = 0, furthest = 0;
            bool returned = false;
            for (int i = 0; i < _steps.Length; i++)
            {
                if (!_reachable[i]) continue;
                if (returned && furthest <= i) start = i;
                Step step = _steps[i];
                if (!Early(step) || step.Handler.Ticks || step.Uses.Any(word => _memory[word]) || step.Writes.Any(word => _memory[word] || _rooted[word])) break;
                returned |= step.Kind is HandlerKind.Return or HandlerKind.ReturnNothing;
                foreach (int next in Next(i)) furthest = Math.Max(furthest, next);
            }

            // Nothing may come back to before it
            return Enumerable.Range(0, _steps.Length).Any(i => _reachable[i] && Next(i).Any(next => next <= i && next < start)) ? 0 : start;
        }

        private ulong[][] Sets()
        {
            var sets = new ulong[_steps.Length][];
            for (int i = 0; i < sets.Length; i++) sets[i] = new ulong[(_frame + 63) / 64];
            return sets;
        }

        private static Step Read(ForgeInstruction* code, int i)
        {
            ForgeInstruction* ip = code + i;
            var step = new Step
            {
                Handler = ForgeHandlers.Of(ip->Handler),
                A = ip->A,
                B = ip->B,
                C = ip->C,
                D = ip->D,
                Bits = (long)ip->Real,
                Taken = ip->Taken == null ? -1 : (int)(ip->Taken - code),
                NotTaken = ip->NotTaken == null ? -1 : (int)(ip->NotTaken - code),
            };

            int a = step.A, b = step.B, c = step.C, d = step.D;
            switch (step.Kind)
            {
                case HandlerKind.Int or HandlerKind.IntChecked or HandlerKind.Real or HandlerKind.CompareInt or HandlerKind.CompareReal
                    or HandlerKind.AndNeg or HandlerKind.AndNot or HandlerKind.LoadElement or HandlerKind.LoadArrayField or HandlerKind.LoadArrayFieldReal
                    or HandlerKind.LoadArrayCell or HandlerKind.LoadArrayInside or HandlerKind.LoadArrayInsideReal or HandlerKind.ElementStruct:
                    (step.Uses, step.Writes) = ([b, c], [a]);
                    break;
                case HandlerKind.IntK or HandlerKind.RealK or HandlerKind.CompareIntK or HandlerKind.CompareRealK or HandlerKind.Copy
                    or HandlerKind.CopyReal or HandlerKind.Negate or HandlerKind.NegateReal or HandlerKind.IntToReal or HandlerKind.IntToSingle
                    or HandlerKind.RealToInt or HandlerKind.ToBool or HandlerKind.NotBool or HandlerKind.Complement or HandlerKind.NewArray
                    or HandlerKind.ArrayLength or HandlerKind.LoadField or HandlerKind.LoadFieldReal or HandlerKind.LoadCell
                    or HandlerKind.LoadAt or HandlerKind.LoadAtReal or HandlerKind.LoadAtCell:
                    (step.Uses, step.Writes) = ([b], [a]);
                    break;
                case HandlerKind.RealLeft or HandlerKind.RealRight or HandlerKind.IntLeft or HandlerKind.IntRight:
                    (step.Uses, step.Writes) = ([b, c, d], [a]);
                    break;
                case HandlerKind.BranchInt or HandlerKind.BranchReal:
                    step.Uses = [b, c];
                    break;
                case HandlerKind.BranchIntK or HandlerKind.BranchRealK or HandlerKind.ThrowOut or HandlerKind.ThrowTo:
                    step.Uses = [b];
                    break;
                case HandlerKind.BranchIf or HandlerKind.Return:
                    step.Uses = [a];
                    break;
                case HandlerKind.Plain:
                    step.Uses = step.Handler.Second == "b" ? [b] : [b, c];
                    step.Writes = [a];
                    break;
                case HandlerKind.Handled or HandlerKind.Override:
                    step.Uses = ForgeHandlers.Reads(ip, step.Handler);
                    step.Writes = step.Handler.Second switch
                    {
                        "a" => [a],
                        "an" => [a, ip[1].A],
                        "c" when c >= 0 => [c],
                        _ => [],
                    };
                    break;
                case HandlerKind.Math:
                    step.Uses = step.Handler.Second switch { "1" => [b], "2" => [b, c], _ => [b, c, d] };
                    step.Writes = [a];
                    step.Function = ForgeLibrary.MathName(ip->Table);
                    break;
                case HandlerKind.StoreElement:
                    step.Uses = [b, c, d];
                    break;
                case HandlerKind.StoreField or HandlerKind.StoreFieldReal or HandlerKind.StoreCell
                    or HandlerKind.StoreAtWord or HandlerKind.StoreAtWordReal or HandlerKind.StoreAtCell or HandlerKind.MoveWords:
                    step.Uses = [b, d];
                    break;
                case HandlerKind.StoreStatic or HandlerKind.StoreStaticReal:
                    step.Uses = [d];
                    break;
                case HandlerKind.NewObject or HandlerKind.LoadStatic or HandlerKind.LoadStaticReal or HandlerKind.Landing or HandlerKind.AddressOfSlot
                    or HandlerKind.AddressOfStatic:
                    step.Writes = [a];
                    break;
                case HandlerKind.FrameStruct:
                    step.Data = Words(b);
                    step.Writes = [a, .. step.Data.Select(word => c + word)];
                    break;
                case HandlerKind.FrameStructLocal:
                    step.Data = Words(b);
                    step.Writes = [.. step.Data.Select(word => c + word)];
                    break;
                case HandlerKind.Embedded:
                    (step.Uses, step.Writes) = ([b], [a]);
                    break;
                case HandlerKind.LoadWords:
                    step.Data = Words(d);
                    step.Places = ForgeCompiled.Places(ip, step.Kind).ToArray();

                    // From nothing (which only a static may hold), what is there stays: so it is read too
                    step.Writes = [.. step.Data.Select(word => c + word)];
                    step.Uses = a != 0 ? [b, .. step.Writes] : [b];
                    break;
                case HandlerKind.SaveWords:
                    step.Data = Words(c);
                    step.Places = ForgeCompiled.Places(ip, step.Kind).ToArray();
                    step.Uses = [b, .. step.Data.Select(word => d + word)];
                    break;
                case HandlerKind.CopyWords:
                    step.Data = Words(c);
                    (step.Uses, step.Writes) = ([.. step.Data.Select(word => b + word)], [.. step.Data.Select(word => a + word)]);
                    break;
                case HandlerKind.SwitchDense or HandlerKind.SwitchSparse:
                    step.Uses = [b];
                    step.Cases = ForgeCompiled.Cases(code, ip, step.Kind);
                    break;
                case HandlerKind.Call or HandlerKind.CallReal or HandlerKind.CallDelegate or HandlerKind.CallDelegateReal:
                    var site = (ForgeCallSite*)ip->Table;
                    step.Virtual = site->Callee == null;
                    step.Callee = (nint)site->Callee;
                    step.Arguments = new ReadOnlySpan<int>(ForgeCallSite.Arguments(site), site->ArgumentCount).ToArray();
                    step.Uses = step.Arguments;
                    step.Writes = [a];
                    break;
            }

            return step;
        }

        private static int[] Words(int count) => [.. Enumerable.Range(1, count)];

        // The words something may hold the address of stay in the frame: a local passed by reference, a struct kept there
        // whole. One whose words are only read, written and copied (FrameStructLocal) has no address
        private void FindMemory()
        {
            foreach (Step step in _steps)
            {
                switch (step.Kind)
                {
                    case HandlerKind.AddressOfSlot:
                        _memory[step.C] = true;
                        break;
                    case HandlerKind.FrameStruct:
                        for (int k = 0; k <= step.B; k++) _memory[step.C + k] = true;
                        break;
                }
            }
        }

        // Which words are kept as reals: those real instructions read and write and integer ones do not
        private void FindReals()
        {
            var whole = new bool[_frame];
            foreach (Step s in _steps)
            {
                switch (s.Kind)
                {
                    case HandlerKind.Real or HandlerKind.RealLeft or HandlerKind.RealRight or HandlerKind.RealK or HandlerKind.CopyReal or HandlerKind.NegateReal:
                        foreach (int w in s.Uses) _real[w] = true;
                        _real[s.A] = true;
                        break;
                    case HandlerKind.CompareReal or HandlerKind.CompareRealK or HandlerKind.RealToInt:
                        foreach (int w in s.Uses) _real[w] = true;
                        whole[s.A] = true;
                        break;
                    case HandlerKind.BranchReal or HandlerKind.BranchRealK:
                        foreach (int w in s.Uses) _real[w] = true;
                        break;
                    case HandlerKind.IntToReal or HandlerKind.IntToSingle:
                        whole[s.B] = true;
                        _real[s.A] = true;
                        break;
                    case HandlerKind.LoadArrayFieldReal or HandlerKind.LoadArrayInsideReal:
                        whole[s.B] = whole[s.C] = true;
                        _real[s.A] = true;
                        break;
                    case HandlerKind.LoadFieldReal or HandlerKind.LoadAtReal:
                        whole[s.B] = true;
                        _real[s.A] = true;
                        break;
                    case HandlerKind.LoadStaticReal or HandlerKind.CallReal or HandlerKind.CallDelegateReal:
                        _real[s.A] = true;
                        break;
                    case HandlerKind.StoreFieldReal or HandlerKind.StoreAtWordReal:
                        whole[s.B] = true;
                        _real[s.D] = true;
                        break;
                    case HandlerKind.StoreStaticReal:
                        _real[s.D] = true;
                        break;
                    case HandlerKind.LoadElement:
                        whole[s.B] = whole[s.C] = true;
                        if (s.Handler.First == nameof(SingleElement)) _real[s.A] = true;
                        else if (s.Handler.First != nameof(LongElement) || s.Handler.Fit != nameof(Whole)) whole[s.A] = true;
                        break;
                    case HandlerKind.StoreElement:
                        whole[s.B] = whole[s.C] = true;
                        if (s.Handler.First == nameof(SingleElement)) _real[s.D] = true;
                        else if (s.Handler.First != nameof(LongElement)) whole[s.D] = true;
                        break;
                    case HandlerKind.LoadCell or HandlerKind.LoadArrayCell or HandlerKind.LoadAtCell:
                    case HandlerKind.LoadArrayInside when s.Handler.First != nameof(LongElement):
                        foreach (int w in s.Uses) whole[w] = true;
                        (s.Handler.First == nameof(SingleElement) ? _real : whole)[s.A] = true;
                        break;
                    case HandlerKind.StoreCell or HandlerKind.StoreAtCell:
                        whole[s.B] = true;
                        (s.Handler.First == nameof(SingleElement) ? _real : whole)[s.D] = true;
                        break;
                    case HandlerKind.LoadField or HandlerKind.LoadArrayField or HandlerKind.LoadArrayInside or HandlerKind.LoadAt:
                        foreach (int w in s.Uses) whole[w] = true;
                        if (s.Handler.Fit != nameof(Whole)) whole[s.A] = true;
                        break;
                    case HandlerKind.StoreField or HandlerKind.StoreAtWord:
                        whole[s.B] = true;
                        if (s.Handler.Fit != nameof(Whole)) whole[s.D] = true;
                        break;
                    case HandlerKind.Copy when s.Handler.Fit == nameof(Whole):
                    case HandlerKind.Call or HandlerKind.CallDelegate or HandlerKind.Return or HandlerKind.LoadStatic or HandlerKind.StoreStatic:
                        break;
                    case HandlerKind.Math when s.Handler.First is "double" or "float":
                        foreach (int w in s.Uses) _real[w] = true;
                        _real[s.A] = true;
                        break;
                    case HandlerKind.Handled or HandlerKind.Override or HandlerKind.FrameStructLocal or HandlerKind.CopyWords:
                        break;
                    case HandlerKind.FrameStruct:
                        whole[s.A] = true;
                        break;
                    case HandlerKind.LoadWords or HandlerKind.SaveWords:
                        whole[s.B] = true;
                        foreach (int word in s.Data)
                        {
                            ForgeCell cell = ForgeCells.CellOf(s.Places[word - 1]);
                            if (cell == ForgeCell.Word) continue;
                            (cell == ForgeCell.Single ? _real : whole)[(s.Kind == HandlerKind.LoadWords ? s.C : s.D) + word] = true;
                        }

                        break;
                    default:
                        if (s.Opaque) break;
                        foreach (int w in s.Uses) whole[w] = true;
                        if (s.Writes.Length > 0) whole[s.A] = true;
                        break;
                }
            }

            for (int w = 0; w < _frame; w++) _real[w] &= !whole[w] && !_reference[w];

            // A word only ever copied is kept as what it is copied to or from
            for (bool changed = true; changed;)
            {
                changed = false;
                foreach (Step s in _steps)
                {
                    if (s.Kind == HandlerKind.Copy && s.Handler.Fit == nameof(Whole) && !IsConstant(s.B)) changed |= Alike(s.A, s.B, whole);
                    if (s.Kind != HandlerKind.CopyWords) continue;
                    foreach (int word in s.Data) changed |= Alike(s.A + word, s.B + word, whole);
                }
            }
        }

        private bool Alike(int a, int b, bool[] whole)
        {
            int other = _real[a] ? b : a;
            if (_real[a] == _real[b] || whole[other] || _reference[other]) return false;
            return _real[other] = true;
        }

        // Which reals are kept as floats: the registers of float type, and locals every write of which gives a float. A
        // parameter comes as a double, and an instruction nothing is known of may write any word
        private void FindSingles()
        {
            if (_opaque) return;
            for (int word = 0; word < _frame; word++) _single[word] = KeptReal(word) && !IsParameter(word);

            // A copy gives a float only while what it copies is one, so again until no word is found to be something else
            for (bool changed = true; changed;)
            {
                changed = false;
                foreach (Step s in _steps)
                {
                    foreach (int word in s.Writes)
                    {
                        if (!_single[word] || IsFloatRegister(word) || WritesSingle(s, word)) continue;
                        _single[word] = false;
                        changed = true;
                    }
                }
            }
        }

        private bool IsFloatRegister(int word) => word >= _callee->FloatsAt && word < _callee->FloatsAt + _callee->Floats;

        private bool WritesSingle(Step s, int word) => s.Kind switch
        {
            HandlerKind.Real or HandlerKind.RealK or HandlerKind.RealLeft or HandlerKind.RealRight
                or HandlerKind.IntToReal or HandlerKind.LoadFieldReal or HandlerKind.LoadAtReal or HandlerKind.LoadStaticReal
                or HandlerKind.LoadArrayFieldReal or HandlerKind.LoadArrayInsideReal or HandlerKind.CallReal
                or HandlerKind.CallDelegateReal => s.Handler.Fit == nameof(Single32),
            HandlerKind.Copy or HandlerKind.CopyReal or HandlerKind.NegateReal => s.Handler.Fit == nameof(Single32) || IsSingle(s.B),
            HandlerKind.CopyWords => IsSingle(s.B + word - s.A),
            HandlerKind.LoadWords => ForgeCells.CellOf(s.Places[word - s.C - 1]) == ForgeCell.Single,
            HandlerKind.LoadElement or HandlerKind.LoadCell or HandlerKind.LoadArrayCell or HandlerKind.LoadAtCell
                or HandlerKind.LoadArrayInside => s.Handler.First == nameof(SingleElement),
            HandlerKind.Math => s.Handler.First == "float",

            // A new struct's words are zeros
            HandlerKind.IntToSingle or HandlerKind.FrameStruct or HandlerKind.FrameStructLocal => true,
            _ => false,
        };

        // Whether a word always holds a float
        private bool IsSingle(int word) => IsConstant(word) ? !_owned[word] && IsSingle(RealConstant(word)) : _single[word];

        private static bool IsSingle(double value) => (float)value == value;

        private bool IsConstant(int word) => word >= _callee->ConstantsAt && word < _callee->ConstantsAt + _callee->ConstantCount;

        // Kept in a C# local (a constant is written where it is read)
        private bool IsLocal(int word) => !_memory[word] && !IsConstant(word) && word != _frame - 1;

        private IEnumerable<int> Next(int i)
        {
            Step s = _steps[i];
            switch (s.Kind)
            {
                case HandlerKind.Return or HandlerKind.ReturnNothing or HandlerKind.ThrowOut or HandlerKind.Rethrow:
                    yield break;
                case HandlerKind.Jump or HandlerKind.ThrowTo:
                    yield return s.Taken;
                    yield break;
                case HandlerKind.Unreachable:
                    if (s.NotTaken >= 0) yield return s.NotTaken;
                    yield break;
                case HandlerKind.SwitchDense or HandlerKind.SwitchSparse:
                    foreach ((_, int target) in s.Cases) yield return target;
                    yield return s.NotTaken;
                    yield break;
                case HandlerKind.BranchInt or HandlerKind.BranchIntK or HandlerKind.BranchReal or HandlerKind.BranchRealK or HandlerKind.BranchIf:
                    yield return s.Taken;
                    yield return s.NotTaken;
                    yield break;
                case HandlerKind.Handled or HandlerKind.Override:
                    // Not where it says it goes on to when there is a catch: its handler goes to the next instruction
                    if (i + 1 < _steps.Length) yield return i + 1;
                    if (s.Skips && i + 2 < _steps.Length) yield return i + 2;
                    if (s.NotTaken >= 0) yield return s.NotTaken;
                    yield break;
            }

            if (s.Taken >= 0) yield return s.Taken;
            if (s.NotTaken >= 0) yield return s.NotTaken;
            if ((s.Taken < 0 || s.Opaque) && i + 1 < _steps.Length) yield return i + 1;
        }

        private bool[] Reach()
        {
            var reached = new bool[_steps.Length];
            var waiting = new Stack<int>([0]);
            while (waiting.TryPop(out int i))
            {
                if (reached[i]) continue;
                reached[i] = true;
                foreach (int next in Next(i)) waiting.Push(next);
            }

            return reached;
        }

        // The instructions each can come right after
        private List<int>[] Before()
        {
            var before = new List<int>[_steps.Length];
            for (int i = 0; i < before.Length; i++) before[i] = [];
            for (int i = 0; i < _steps.Length; i++)
            {
                if (!_reachable[i]) continue;
                foreach (int next in Next(i)) before[next].Add(i);
            }

            return before;
        }

        private static bool Has(ulong[] set, int word) => (set[word >> 6] >> word & 1) != 0;

        private static void Put(ulong[] set, int word) => set[word >> 6] |= 1UL << word;

        private static void Drop(ulong[] set, int word) => set[word >> 6] &= ~(1UL << word);

        // Forward: which words' locals the frame does not have yet. A rooted reference is
        // written to both (every one is, beside an instruction nothing is known of)
        private void FindDirty()
        {
            for (int k = 0; k < _callee->Parameters + _callee->Locals; k++)
            {
                int word = k < _callee->Parameters ? ForgeStack.FirstParameter + k : _callee->LocalsAt + k - _callee->Parameters;
                if (IsLocal(word) && !_reference[word]) Put(_dirty[0], word);
            }

            for (bool changed = true; changed;)
            {
                changed = false;
                for (int i = 0; i < _steps.Length; i++)
                {
                    if (!_reachable[i]) continue;
                    var after = new ulong[_dirty[i].Length];
                    if (!_steps[i].Opaque)
                    {
                        _dirty[i].CopyTo(after, 0);
                        if (_steps[i].Kind == HandlerKind.Handled)
                        {
                            foreach (int word in _steps[i].Uses) Drop(after, word);
                        }
                        else foreach (int word in _steps[i].Writes)
                        {
                            if (IsLocal(word) && !_rooted[word]) Put(after, word);
                        }
                    }

                    foreach (int next in Next(i)) changed |= Join(_dirty[next], after);
                }
            }
        }

        private static bool Join(ulong[] into, ulong[] from)
        {
            bool changed = false;
            for (int k = 0; k < into.Length; k++)
            {
                changed |= (from[k] & ~into[k]) != 0;
                into[k] |= from[k];
            }

            return changed;
        }

        // Backward: which locals are read before they are written again (stored to the frame counts as read). _live[i] is
        // what is live before instruction i
        private void FindLive()
        {
            for (bool changed = true; changed;)
            {
                changed = false;
                for (int i = _steps.Length - 1; i >= 0; i--)
                {
                    if (!_reachable[i]) continue;
                    Step step = _steps[i];
                    ulong[] before;
                    if (step.Opaque)
                    {
                        before = [.. _dirty[i]];
                    }
                    else
                    {
                        before = After(i);
                        foreach (int word in step.Writes) Drop(before, word);
                        foreach (int word in step.Uses)
                        {
                            if (IsLocal(word)) Put(before, word);
                        }

                        // A catch is reached with what was there before the instruction wrote anything
                        if (step.NotTaken >= 0) Join(before, _live[step.NotTaken]);
                    }

                    changed |= Join(_live[i], before);
                }
            }
        }

        private ulong[] After(int i)
        {
            var after = new ulong[_live[i].Length];
            foreach (int next in Next(i)) Join(after, _live[next]);
            return after;
        }

        // Its code as D<name>, and its entry from a frame as F<name>
        public void Write(StringBuilder to, string name, Dictionary<nint, Known> names)
        {
            (_name, _names) = (name, names);
            var body = new StringBuilder();
            _text = body;
            if (_start == 0) WriteBegin();
            Line("ForgeInstruction* c = t->Code;");
            WriteLocals();
            for (int i = 0; i < _steps.Length; i++)
            {
                if (_reachable[i]) WriteStep(i);
            }

            string[] words = [.. Enumerable.Range(ForgeStack.FirstParameter, _callee->Parameters).Select(static word => word.ToString(CultureInfo.InvariantCulture))];
            string given = string.Concat(words.Select(static word => $", (long)f[{word}]"));
            string taken = string.Concat(words.Select(static word => $", long a{word}"));
            to.Append($$"""
                    private static void F{{name}}(ForgeInstruction* c, ulong* f)
                    {
                        var x = (ForgeContext*)f[{{ForgeStack.ContextWord}}];
                        f[0] = (ulong)D{{name}}(x, (ForgeCallee*)f[{{ForgeStack.CalleeWord}}], f{{given}});
                        f[1] = (ulong)x->Threw;
                        x->Threw = null;
                    }

                    {{(IsLeaf && Reached.Count() <= LargestInlined ? Inlined : string.Empty)}}private static long D{{name}}(ForgeContext* x, ForgeCallee* t, ulong* f{{taken}})
                    {
                        unchecked
                        {

                """.ReplaceLineEndings("\n"));
            int at = 0;
            // The labels are known once every instruction is written: each is put where its instruction starts
            foreach (string line in body.ToString().Split('\n'))
            {
                if (line.StartsWith('\u0001'))
                {
                    at = int.Parse(line.AsSpan(1), CultureInfo.InvariantCulture);
                    if (_isTarget[at]) to.Append(CultureInfo.InvariantCulture, $"        L{at}:;\n");
                }
                else if (line.Length > 0)
                {
                    to.Append("            ").Append(line).Append('\n');
                }
            }

            to.Append("            return 0;\n").Append(_slow).Append("        }\n    }\n\n");
        }

        // Whether there is room for it, a call counted against the script's time, and its frame
        private void WriteBegin()
        {
            if (_framed || _steps.Any(Calls))
            {
                string full = _framed ? string.Create(CultureInfo.InvariantCulture, $"f + {_frame} > x->End || ") : string.Empty;
                Line("byte here;");
                Line($"if (({full}(nuint)(&here) < x->RoomTo) && !ForgeCompiled.Deeper(x, t, f, {(_framed ? _frame : 0)})) return 0;");
                Line("if ((x->Countdown = x->Countdown - 1) <= 0) ForgeCompiled.Charge(x, t, 0);");
            }

            if (_framed)
            {
                Line($"f[1] = 0; f[{ForgeStack.ContextWord}] = (ulong)x; f[{ForgeStack.CalleeWord}] = (ulong)t; f[{ForgeStack.ExceptionWord}] = 0;");

                // Its parameters its code does not keep as locals, and the references the collector finds there
                for (int k = 0; k < _callee->Parameters; k++)
                {
                    int word = ForgeStack.FirstParameter + k;
                    if (_memory[word] || _reference[word]) Line($"f[{word}] = (ulong)a{word};");
                }
            }

            for (int k = 0; _opaque && k < _callee->ConstantCount; k++) Line($"f[{_callee->ConstantsAt + k}] = {Raw(_callee->ConstantsAt + k)};");

            var zeroed = new SortedSet<int>();
            for (int k = _callee->ClearedReferencesFrom; _framed && k < _callee->ReferenceCount; k++) zeroed.Add(_callee->ReferenceWords[k]);
            for (int k = 0; k < _callee->Locals; k++)
            {
                if (_memory[_callee->LocalsAt + k]) zeroed.Add(_callee->LocalsAt + k);
            }

            foreach (int word in zeroed) Line($"f[{word}] = 0;");
        }

        private void WriteLocals()
        {
            var used = new HashSet<int>();
            foreach (Step step in Reached)
            {
                used.UnionWith(step.Uses);
                used.UnionWith(step.Writes);
            }

            for (int word = ForgeStack.FirstParameter; word < _callee->ConstantsAt; word++)
            {
                if (!IsLocal(word) || (!used.Contains(word) && !Has(_live[0], word) && !_dirty.Any(d => Has(d, word)))) continue;
                string start = !IsParameter(word) ? "0" : _real[word] ? $"BitConverter.Int64BitsToDouble(a{word})" : $"a{word}";
                Line($"{(_single[word] ? "float" : _real[word] ? "double" : "long")} w{word} = {start};");
            }

            if (_steps.Where((s, i) => _reachable[i] && s.Handler.Ticks && !CountsInPlace(i)).Any()) Line("int turns = 0;");
        }

        private string Loaded(int word)
        {
            if (!_real[word]) return $"(long)f[{word}]";
            return $"{(_single[word] ? "(float)" : "")}BitConverter.Int64BitsToDouble((long)f[{word}])";
        }

        private static string Text(long value)
            => value == long.MinValue ? "long.MinValue" : value < 0 ? $"({value.ToString(CultureInfo.InvariantCulture)}L)" : value.ToString(CultureInfo.InvariantCulture) + "L";

        private static string Text(double value)
            => IsWritten(value) ? Text(value, value.ToString("R", CultureInfo.InvariantCulture) + "D")
                : $"BitConverter.Int64BitsToDouble({Text(BitConverter.DoubleToInt64Bits(value))})";

        private static string Text(float value)
            => IsWritten(value) ? Text(value, value.ToString("R", CultureInfo.InvariantCulture) + "F") : $"(float){Text((double)value)}";

        private static string Text(double value, string digits) => value < 0 ? $"({digits})" : digits;

        // Whether C# has a literal for a real
        private static bool IsWritten(double value) => double.IsFinite(value) && !(value == 0 && double.IsNegative(value));

        // A constant the script's module made (a text): read where it is used, a local would keep a register through every call
        private string Owned(int word) => string.Create(CultureInfo.InvariantCulture, $"(long)t->Constants[{word - _callee->ConstantsAt}]");

        private long Constant(int word) => (long)_callee->Constants[word - _callee->ConstantsAt];

        private double RealConstant(int word) => BitConverter.Int64BitsToDouble(Constant(word));

        // A word read as an integer (or a reference), as a real, and as the bits the frame holds
        private string Int(int word)
        {
            if (IsConstant(word)) return _owned[word] ? Owned(word) : Text(Constant(word));
            if (!IsLocal(word)) return $"(long)f[{word}]";
            return _real[word] ? $"BitConverter.DoubleToInt64Bits(w{word})" : $"w{word}";
        }

        private string Real(int word) => Value(word).Double;

        // A real as C# code gives it: a float when its value is known to be one, else a double
        private readonly record struct Number(string Text, bool IsSingle)
        {
            public string Double => IsSingle ? $"(double){Text}" : Text;

            public string Single => IsSingle ? Text : $"(float)({Text})";
        }

        private static Number Value(double constant) => IsSingle(constant) ? new(Text((float)constant), true) : new(Text(constant), false);

        private Number Value(int word)
        {
            if (IsConstant(word)) return _owned[word] ? OfBits(Owned(word)) : Value(RealConstant(word));
            if (!IsLocal(word)) return OfBits($"(long)f[{word}]");
            return _real[word] ? new($"w{word}", _single[word]) : OfBits($"w{word}");
        }

        private static Number OfBits(string bits) => new($"BitConverter.Int64BitsToDouble({bits})", false);

        // A real stored at an instruction's width
        private static Number Fit(string fit, Number value) => fit == nameof(Single32) ? new(value.Single, true) : value;

        // Float arithmetic on floats, else a double's, rounded: the bits are the same
        private static Number Operation(string fit, string op, Number a, Number b)
        {
            string result = a.IsSingle && b.IsSingle && fit == nameof(Single32) ? Operation(op, a.Text, b.Text) : Operation(op, a.Double, b.Double);
            return fit == nameof(Single32) ? new($"(float){result}", true) : new(result, false);
        }

        private static Number Negated(Number value) => value with { Text = $"(-{value.Text})" };

        private static string Test(string test, Number a, Number b)
            => a.IsSingle && b.IsSingle ? Test(test, a.Text, b.Text) : Test(test, a.Double, b.Double);

        private string Raw(int word) => $"(ulong)({Int(word)})";

        private void Line(string line) => _text.Append(line).Append('\n');

        private void SetInt(int word, string value)
        {
            if (word == _frame - 1) Line($"_ = {value};");
            else if (!IsLocal(word)) Line($"f[{word}] = (ulong)({value});");
            else if (_rooted[word] && _framed) Line($"f[{word}] = (ulong)(w{word} = {value});");
            else Line(_real[word] ? $"w{word} = BitConverter.Int64BitsToDouble({value});" : $"w{word} = {value};");
        }

        private void SetReal(int word, Number value)
        {
            if (word == _frame - 1) Line($"_ = {value.Text};");
            else if (KeptReal(word)) Line($"w{word} = {(_single[word] ? value.Single : value.Double)};");
            else SetInt(word, $"BitConverter.DoubleToInt64Bits({value.Double})");
        }

        private bool KeptReal(int word) => IsLocal(word) && _real[word];

        private string To(int target)
        {
            _isTarget[target] = true;
            return $"goto L{target};";
        }

        private static string Fit(string fit, string value) => fit switch
        {
            nameof(Int32Wide) => $"(long)(int)({value})",
            nameof(ByteWide) => $"(long)(byte)({value})",
            nameof(CharWide) => $"(long)(ushort)({value})",
            _ => value,
        };

        private static string Operation(string op, string a, string b) => op switch
        {
            nameof(AddI) or nameof(AddR) => $"({a} + {b})",
            nameof(SubI) or nameof(SubR) => $"({a} - {b})",
            nameof(MulI) or nameof(MulR) => $"({a} * {b})",
            nameof(DivR) => $"({a} / {b})",
            nameof(RemR) => $"({a} % {b})",
            nameof(AndI) => $"({a} & {b})",
            nameof(OrI) => $"({a} | {b})",
            nameof(XorI) => $"({a} ^ {b})",
            nameof(ShlI) => $"({a} << (int)({b}))",
            nameof(ShrI) => $"({a} >> (int)({b}))",
            nameof(UshrI) => $"({a} >>> (int)({b}))",
            nameof(Shl32) => $"(long)((int)({a}) << (int)({b}))",
            nameof(Shr32) => $"(long)((int)({a}) >> (int)({b}))",
            nameof(Ushr32) => $"(long)((int)({a}) >>> (int)({b}))",

            // The divisor is known not to be zero here (a constant zero has thrown before it), and the host's division
            // faults on the least number by -1
            nameof(DivI) or nameof(RemI) when b == "0L" => "0L",
            nameof(DivI) => char.IsAsciiDigit(b[0]) ? $"({a} / {b})" : $"({b} == -1 ? -{a} : {a} / {b})",
            nameof(RemI) => char.IsAsciiDigit(b[0]) ? $"({a} % {b})" : $"({b} == -1 ? 0L : {a} % {b})",
            _ => throw new InvalidOperationException($"no host code for {op}"),
        };

        private static string Test(string test, string a, string b) => test switch
        {
            nameof(LtI) or nameof(LtR) => $"{a} < {b}",
            nameof(LeI) or nameof(LeR) => $"{a} <= {b}",
            nameof(GtI) or nameof(GtR) => $"{a} > {b}",
            nameof(GeI) or nameof(GeR) => $"{a} >= {b}",
            nameof(EqI) or nameof(EqR) => $"{a} == {b}",
            nameof(NeI) or nameof(NeR) => $"{a} != {b}",
            _ => throw new InvalidOperationException($"no host code for {test}"),
        };

        private void Branch(int i, Step s, string test)
        {
            if (s.NotTaken == i + 1) Line($"if ({test}) {To(s.Taken)}");
            else if (s.Taken == i + 1) Line($"if (!({test})) {To(s.NotTaken)}");
            else Line($"if ({test}) {To(s.Taken)} else {To(s.NotTaken)}");
        }

        // Where a fault goes: the catch of the instruction, or out of the function
        private string Out(Step s) => s.NotTaken >= 0 ? To(s.NotTaken) : "return ForgeCompiled.Out(x, f);";

        private bool HasFrame(int i) => _framed && i >= _start;

        // The frame a handler runs in, when the function has none (yet)
        private string FrameOf(int i) => HasFrame(i) ? string.Empty : "            ForgeCompiled.Frame(x, t, f);\n";

        // The instruction left to its handler, which raises its fault; its operands stored for it
        private string Fault(int i, Step s)
        {
            int[] uses = s.Kind == HandlerKind.SaveWords ? [s.B] : s.Uses;
            int[] words = [.. uses.Distinct().Where(word => word != _frame - 1 && (IsConstant(word) || IsLocal(word)))];
            if (s.NotTaken < 0 && words.Length <= 3 && words.All(static word => word <= ushort.MaxValue))
            {
                // Out of the function: one call that returns, so the function keeps no registers for it
                string packed = words.Select(static (word, at) => (long)word << (16 * at)).Sum().ToString(CultureInfo.InvariantCulture);
                string values = string.Concat(Enumerable.Range(0, 3).Select(at => at < words.Length ? $", {Raw(words[at])}" : ", 0"));
                _slow.Append(CultureInfo.InvariantCulture, $"        S{i}:;\n            return ForgeCompiled.{(HasFrame(i) ? "Fault" : "FaultOut")}(x, t, f, {i}, {packed}{values});\n");
                return $"goto S{i};";
            }

            _slow.Append(CultureInfo.InvariantCulture, $"        S{i}:;\n").Append(FrameOf(i));
            foreach (int word in words) _slow.Append(CultureInfo.InvariantCulture, $"            f[{word}] = {Raw(word)};\n");

            _slow.Append(CultureInfo.InvariantCulture, $"            c[{i}].Handler(c + {i}, f);\n            {Out(s)}\n");
            return $"goto S{i};";
        }

        // Whether a loop's turns (the jump back of it is i) are counted where the script's time is. Host functions leave the
        // clock to be looked at on the next tick, so a loop that may call them counts each turn there; so does a loop around
        // a call, which costs more than the count, and a local for it would keep a register through the call
        private bool CountsInPlace(int i)
            => _opaque || Loop(i).Any(at => Calls(_steps[at]) || _steps[at].Kind is HandlerKind.Handled or HandlerKind.Override);

        // The instructions of the loop a jump goes back in: those that lead to it without passing the loop's first
        private HashSet<int> Loop(int jump)
        {
            var loop = new HashSet<int> { Next(jump).Min() };
            var waiting = new Stack<int>([jump]);
            while (waiting.TryPop(out int i))
            {
                if (!loop.Add(i)) continue;
                foreach (int before in _before[i]) waiting.Push(before);
            }

            return loop;
        }

        private void WriteStep(int i)
        {
            Step s = _steps[i];
            Line("\u0001" + i.ToString(CultureInfo.InvariantCulture));
            if (i > 0 && i == _start) WriteBegin();
            if (s.Handler.Ticks)
            {
                Line(CountsInPlace(i) ? "if ((x->Countdown = x->Countdown - 1) <= 0) ForgeCompiled.Charge(x, t, 0);" : "if (++turns == 1024) { turns = 0; ForgeCompiled.Charge(x, t, 1024); }");
            }

            string fit = s.Handler.Fit;
            switch (s.Kind)
            {
                case HandlerKind.Int:
                    SetInt(s.A, Fit(fit, Operation(s.Handler.First, Int(s.B), Int(s.C))));
                    break;
                case HandlerKind.IntK:
                    SetInt(s.A, Fit(fit, Operation(s.Handler.First, Int(s.B), Text(s.D))));
                    break;
                case HandlerKind.IntChecked:
                    Line($"if ({Int(s.C)} == 0) {Fault(i, s)}");
                    SetInt(s.A, Fit(fit, Operation(s.Handler.First, Int(s.B), Int(s.C))));
                    break;
                case HandlerKind.Real:
                    SetReal(s.A, Operation(fit, s.Handler.First, Value(s.B), Value(s.C)));
                    break;
                case HandlerKind.RealK:
                    SetReal(s.A, Operation(fit, s.Handler.First, Value(s.B), Value(BitConverter.Int64BitsToDouble(s.Bits))));
                    break;
                case HandlerKind.RealLeft:
                    SetReal(s.A, Operation(fit, s.Handler.Second, Operation(fit, s.Handler.First, Value(s.B), Value(s.C)), Value(s.D)));
                    break;
                case HandlerKind.RealRight:
                    SetReal(s.A, Operation(fit, s.Handler.Second, Value(s.D), Operation(fit, s.Handler.First, Value(s.B), Value(s.C))));
                    break;
                case HandlerKind.IntLeft:
                    SetInt(s.A, Fit(fit, Operation(s.Handler.Second, Operation(s.Handler.First, Int(s.B), Int(s.C)), Int(s.D))));
                    break;
                case HandlerKind.IntRight:
                    SetInt(s.A, Fit(fit, Operation(s.Handler.Second, Int(s.D), Operation(s.Handler.First, Int(s.B), Int(s.C)))));
                    break;
                case HandlerKind.AndNeg:
                    SetInt(s.A, Fit(fit, $"({Int(s.C)} & {Fit(fit, $"(-{Int(s.B)})")})"));
                    break;
                case HandlerKind.AndNot:
                    SetInt(s.A, Fit(fit, $"({Int(s.C)} & {Fit(fit, $"(~{Int(s.B)})")})"));
                    break;
                case HandlerKind.CompareInt:
                    SetInt(s.A, $"({Test(s.Handler.First, Int(s.B), Int(s.C))} ? 1L : 0L)");
                    break;
                case HandlerKind.CompareIntK:
                    SetInt(s.A, $"({Test(s.Handler.First, Int(s.B), Text(s.D))} ? 1L : 0L)");
                    break;
                case HandlerKind.CompareReal:
                    SetInt(s.A, $"({Test(s.Handler.First, Value(s.B), Value(s.C))} ? 1L : 0L)");
                    break;
                case HandlerKind.CompareRealK:
                    SetInt(s.A, $"({Test(s.Handler.First, Value(s.B), Value(BitConverter.Int64BitsToDouble(s.Bits)))} ? 1L : 0L)");
                    break;
                case HandlerKind.BranchInt:
                    Branch(i, s, Test(s.Handler.First, Int(s.B), Int(s.C)));
                    break;
                case HandlerKind.BranchIntK:
                    Branch(i, s, Test(s.Handler.First, Int(s.B), Text(s.D)));
                    break;
                case HandlerKind.BranchReal:
                    Branch(i, s, Test(s.Handler.First, Value(s.B), Value(s.C)));
                    break;
                case HandlerKind.BranchRealK:
                    Branch(i, s, Test(s.Handler.First, Value(s.B), Value(BitConverter.Int64BitsToDouble(s.Bits))));
                    break;
                case HandlerKind.BranchIf:
                    Branch(i, s, $"{Int(s.A)} != 0");
                    break;
                case HandlerKind.Jump:
                    if (s.Taken != i + 1) Line(To(s.Taken));
                    break;
                case HandlerKind.Tick:
                    break;
                case HandlerKind.Copy when fit == nameof(Whole) && KeptReal(s.A):
                    SetReal(s.A, Value(s.B));
                    break;
                case HandlerKind.Copy:
                    SetInt(s.A, Fit(fit, Int(s.B)));
                    break;
                case HandlerKind.CopyReal:
                    SetReal(s.A, Fit(fit, Value(s.B)));
                    break;
                case HandlerKind.Negate:
                    SetInt(s.A, Fit(fit, $"(-{Int(s.B)})"));
                    break;
                case HandlerKind.NegateReal:
                    SetReal(s.A, Fit(fit, Negated(Value(s.B))));
                    break;
                case HandlerKind.IntToReal:
                    SetReal(s.A, Fit(fit, new Number($"(double)({Int(s.B)})", false)));
                    break;
                case HandlerKind.IntToSingle:
                    SetReal(s.A, new($"(float)({Int(s.B)})", true));
                    break;
                case HandlerKind.RealToInt:
                    SetInt(s.A, Fit(fit, $"ForgeCompiled.RealToInt({Real(s.B)})"));
                    break;
                case HandlerKind.ToBool:
                    SetInt(s.A, $"({Int(s.B)} != 0 ? 1L : 0L)");
                    break;
                case HandlerKind.NotBool:
                    SetInt(s.A, $"({Int(s.B)} == 0 ? 1L : 0L)");
                    break;
                case HandlerKind.Complement:
                    SetInt(s.A, Fit(fit, $"(~{Int(s.B)})"));
                    break;

                case HandlerKind.NewArray:
                    Line($"if ((ulong)({Int(s.B)}) > int.MaxValue) {Fault(i, s)}");
                    SetInt(s.A, $"ForgeCompiled.AllocateArray(f, {Int(s.B)}, {SizeOf(s.Handler.First)}, c[{i}].D)");
                    break;
                case HandlerKind.LoadElement:
                    Line("{");
                    Element(i, s);
                    if (s.Handler.First == nameof(SingleElement)) SetReal(s.A, new("((float*)(a + 2))[at]", true));
                    else if (s.Handler.First == nameof(LongElement) && fit == nameof(Whole) && KeptReal(s.A)) SetReal(s.A, new("((double*)(a + 2))[at]", false));
                    else SetInt(s.A, Fit(fit, $"(long)(({ElementType(s.Handler.First)}*)(a + 2))[at]"));
                    Line("}");
                    break;
                case HandlerKind.StoreElement:
                    Line("{");
                    Element(i, s);
                    Line(s.Handler.First switch
                    {
                        nameof(SingleElement) => $"((float*)(a + 2))[at] = {Value(s.D).Single};",
                        nameof(LongElement) when KeptReal(s.D) => $"((double*)(a + 2))[at] = {Real(s.D)};",
                        _ => $"(({ElementType(s.Handler.First)}*)(a + 2))[at] = ({ElementType(s.Handler.First)})({Int(s.D)});",
                    });
                    Line("}");
                    break;
                case HandlerKind.ArrayLength:
                    Line($"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    SetInt(s.A, Fit(fit, $"((long*)({Int(s.B)}))[1]"));
                    break;
                case HandlerKind.LoadArrayField or HandlerKind.LoadArrayFieldReal:
                    Line("{");
                    Element(i, s);
                    Line($"long* o = ((long**)(a + 2))[at]; if (o == null) goto S{i};");
                    LoadWord(s, $"o[{s.D}]", s.Kind == HandlerKind.LoadArrayFieldReal);
                    Line("}");
                    break;
                case HandlerKind.LoadArrayCell:
                    Line("{");
                    Element(i, s);
                    Line($"byte* o = ((byte**)(a + 2))[at]; if (o == null) goto S{i};");
                    LoadCell(s, $"o + {s.D}");
                    Line("}");
                    break;
                case HandlerKind.LoadArrayInside or HandlerKind.LoadArrayInsideReal:
                    Line("{");
                    Element(i, s);
                    string inside = $"(byte*)a + at * {s.Bits} + {sizeof(ulong) + s.D}";
                    if (s.Kind == HandlerKind.LoadArrayInsideReal || s.Handler.First == nameof(LongElement)) LoadWord(s, $"*(long*)({inside})", s.Kind == HandlerKind.LoadArrayInsideReal);
                    else LoadCell(s, inside);
                    Line("}");
                    break;
                case HandlerKind.ElementStruct:
                    Line("{");
                    Element(i, s);
                    SetInt(s.A, $"(long)a + at * {s.D} + {sizeof(ulong)}");
                    Line("}");
                    break;

                case HandlerKind.LoadField or HandlerKind.LoadFieldReal:
                    Line($"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    LoadWord(s, $"((long*)({Int(s.B)}))[{s.C}]", s.Kind == HandlerKind.LoadFieldReal);
                    break;
                case HandlerKind.StoreField or HandlerKind.StoreFieldReal:
                    Line($"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    StoreWord(s, Int(s.B), $"[{s.C}]", s.Kind == HandlerKind.StoreFieldReal);
                    break;
                case HandlerKind.LoadCell:
                    Line($"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    LoadCell(s, $"{Int(s.B)} + {s.C}");
                    break;
                case HandlerKind.StoreCell:
                    Line($"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    Line($"*({CellType(s.Handler.First)}*)({Int(s.B)} + {s.C}) = {CellValue(s.Handler.First, s.D)};");
                    break;
                case HandlerKind.LoadStatic or HandlerKind.LoadStaticReal:
                    LoadWord(s, $"c[{i}].Table[0]", s.Kind == HandlerKind.LoadStaticReal);
                    break;
                case HandlerKind.StoreStatic or HandlerKind.StoreStaticReal:
                    StoreWord(s, $"c[{i}].Table", "[0]", s.Kind == HandlerKind.StoreStaticReal);
                    break;
                case HandlerKind.LoadAt or HandlerKind.LoadAtReal:
                    LoadWord(s, $"((long*)({Int(s.B)}))[0]", s.Kind == HandlerKind.LoadAtReal);
                    break;
                case HandlerKind.StoreAtWord or HandlerKind.StoreAtWordReal:
                    StoreWord(s, Int(s.B), "[0]", s.Kind == HandlerKind.StoreAtWordReal);
                    break;
                case HandlerKind.LoadAtCell:
                    if (s.Handler.First == nameof(SingleElement)) SetReal(s.A, new($"ForgeCompiled.SingleAt({Int(s.B)})", true));
                    else SetInt(s.A, Fit(fit, $"ForgeCompiled.{(s.Handler.First == nameof(ByteElement) ? "ByteAt" : "IntAt")}({Int(s.B)})"));
                    break;
                case HandlerKind.StoreAtCell:
                    Line($"ForgeCompiled.PutAt({Int(s.B)}, {CellValue(s.Handler.First, s.D)});");
                    break;
                case HandlerKind.AddressOfSlot:
                    SetInt(s.A, $"(long)(f + {s.C})");
                    break;
                case HandlerKind.AddressOfStatic:
                    SetInt(s.A, $"(long)c[{i}].Table");
                    break;
                case HandlerKind.NewObject:
                    SetInt(s.A, $"ForgeCompiled.Allocate(f, {s.C}, c[{i}].D)");
                    break;
                case HandlerKind.FrameStruct or HandlerKind.FrameStructLocal:
                    foreach (int word in s.Data.Where(word => IsRead(i, s.C + word)))
                    {
                        if (KeptReal(s.C + word)) SetReal(s.C + word, Value(0D));
                        else SetInt(s.C + word, "0L");
                    }

                    if (s.Kind == HandlerKind.FrameStructLocal) break;
                    SetInt(s.A, $"(long)(f + {s.C})");
                    break;
                case HandlerKind.Embedded:
                    Line($"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    SetInt(s.A, $"{Int(s.B)} + {s.C}");
                    break;
                case HandlerKind.LoadWords:
                    Line(s.A != 0 ? $"if ({Int(s.B)} != 0)" : $"if ({Int(s.B)} == 0) {Fault(i, s)}");
                    Line("{");
                    foreach (int word in s.Data.Where(word => IsRead(i, s.C + word))) LoadPlace(s.C + word, Int(s.B), s.Places[word - 1]);
                    Line("}");
                    break;
                case HandlerKind.SaveWords:
                    Line("{");
                    Into(i, s);
                    foreach (int word in s.Data) StorePlace(s.D + word, s.Places[word - 1]);
                    Line("}");
                    break;
                case HandlerKind.CopyWords:
                    foreach (int word in s.Data.Where(word => IsRead(i, s.A + word)))
                    {
                        if (KeptReal(s.A + word)) SetReal(s.A + word, Value(s.B + word));
                        else SetInt(s.A + word, Int(s.B + word));
                    }

                    break;
                case HandlerKind.MoveWords:
                    Line($"if ({Int(s.D)} != 0)");
                    Line("{");
                    Into(i, s);
                    if (s.C > LargestWritten) Line($"ForgeCompiled.MoveBytes((long)o, {Int(s.D)}, {s.C});");
                    else WriteMove(s.C, Int(s.D));
                    Line("}");
                    break;

                case HandlerKind.SwitchDense or HandlerKind.SwitchSparse:
                    Line($"switch ({Int(s.B)})");
                    Line("{");
                    foreach (var group in s.Cases.GroupBy(one => one.Target))
                    {
                        foreach ((long value, _) in group) Line($"case {Text(value)}:");
                        Line(To(group.Key));
                    }

                    Line($"default: {To(s.NotTaken)}");
                    Line("}");
                    break;

                case HandlerKind.Call or HandlerKind.CallReal or HandlerKind.CallDelegate or HandlerKind.CallDelegateReal:
                    WriteCall(i, s);
                    break;

                case HandlerKind.Landing:
                    SetInt(s.A, $"(long)f[{ForgeStack.ExceptionWord}]");
                    break;
                case HandlerKind.ThrowOut or HandlerKind.Rethrow or HandlerKind.ThrowTo:
                    if (!_framed) Line("ForgeCompiled.Frame(x, t, f);");
                    foreach (int word in s.Uses)
                    {
                        if (IsConstant(word) || IsLocal(word)) Line($"f[{word}] = {Raw(word)};");
                    }

                    Line($"c[{i}].Handler(c + {i}, f);");
                    Line(s.Kind == HandlerKind.ThrowTo ? To(s.Taken) : "return ForgeCompiled.Out(x, f);");
                    break;
                case HandlerKind.Unreachable:
                    if (!_framed) Line("ForgeCompiled.Frame(x, t, f);");
                    Line($"c[{i}].Handler(c + {i}, f);");
                    Line(Out(s));
                    break;
                case HandlerKind.Return:
                    Line($"return {Int(s.A)};");
                    break;
                case HandlerKind.ReturnNothing:
                    Line("return 0;");
                    break;
                case HandlerKind.Handled:
                    WriteHandled(i, s);
                    break;
                case HandlerKind.Override:
                    // Its operands are put in the frame only on the way to the handler
                    Line($"if (ForgeCompiled.Overrides(c + {i}, {Int(s.Uses[0])})) {{");
                    WriteHandled(i, s);
                    Line("}");
                    break;
                case HandlerKind.Plain:
                    SetInt(s.A, $"ForgeCompiled.{s.Handler.First}({string.Join(", ", s.Uses.Select(Int))})");
                    break;
                case HandlerKind.Math:
                    WriteMath(i, s);
                    break;
                default:
                    WriteOpaque(i);
                    break;
            }
        }

        // A struct copy of more bytes than this is a call
        private const int LargestWritten = 24 * sizeof(ulong);

        // The struct an instruction copies into, as `o`
        private void Into(int i, Step s)
        {
            string fault = Fault(i, s);
            Line($"long* o = (long*)({Int(s.B)}); if (o == null) {fault}");
        }

        // The bytes of one struct copied to `o`, as many at a time as there are
        private void WriteMove(int bytes, string from)
        {
            Line($"byte* to = (byte*)(o + 1), n = (byte*)({from}) + {sizeof(ulong)};");
            for (int at = 0; at < bytes;)
            {
                (string type, int size) = (bytes - at) switch
                {
                    >= 16 => (nameof(ForgePair), 16),
                    >= 8 => ("long", 8),
                    >= 4 => ("int", 4),
                    _ => ("byte", 1),
                };
                Line($"*({type}*)(to + {at}) = *({type}*)(n + {at});");
                at += size;
            }
        }

        // Whether a word an instruction writes is read after it: a struct is copied whole, and often little of it is used
        private bool IsRead(int i, int word) => !IsLocal(word) || Has(After(i), word);

        // A value of the struct `from` points at read into a word of the frame
        private void LoadPlace(int word, string from, int place)
        {
            string at = $"({from} + {ForgeCells.OffsetOf(place)})";
            switch (ForgeCells.CellOf(place))
            {
                case ForgeCell.Single: SetReal(word, new($"*(float*){at}", true)); break;
                case ForgeCell.Int: SetInt(word, $"(long)*(int*){at}"); break;
                case ForgeCell.Byte: SetInt(word, $"(long)*(byte*){at}"); break;
                case ForgeCell.Word when KeptReal(word): SetReal(word, OfBits($"*(long*){at}")); break;
                default: SetInt(word, $"*(long*){at}"); break;
            }
        }

        // A word of the frame written into the struct `o`
        private void StorePlace(int word, int place)
        {
            string at = $"((byte*)o + {ForgeCells.OffsetOf(place)})";
            Line(ForgeCells.CellOf(place) switch
            {
                ForgeCell.Single => $"*(float*){at} = {Value(word).Single};",
                ForgeCell.Int => $"*(int*){at} = (int)({Int(word)});",
                ForgeCell.Byte => $"*(byte*){at} = (byte)({Int(word)});",
                ForgeCell.Word when KeptReal(word) => $"*(double*){at} = {Real(word)};",
                _ => $"*(long*){at} = {Int(word)};",
            });
        }

        // A value that takes less than a word, and what is written into the place of one
        private void LoadCell(Step s, string at)
        {
            if (s.Handler.First == nameof(SingleElement)) SetReal(s.A, new($"*(float*)({at})", true));
            else SetInt(s.A, Fit(s.Handler.Fit, $"(long)*({ElementType(s.Handler.First)}*)({at})"));
        }

        private string CellValue(string element, int word)
            => element == nameof(SingleElement) ? Value(word).Single : $"({ElementType(element)})({Int(word)})";

        private static string CellType(string element) => element == nameof(SingleElement) ? "float" : ElementType(element);

        private static string ElementType(string element) => element switch
        {
            nameof(ByteElement) => "byte",
            nameof(IntElement) => "int",
            _ => "long",
        };

        private static int SizeOf(string element) => element switch
        {
            nameof(ByteElement) => 1,
            nameof(IntElement) or nameof(SingleElement) => 4,
            _ => 8,
        };

        private void Element(int i, Step s)
        {
            Line($"ulong* a = (ulong*)({Int(s.B)}); long at = {Int(s.C)};");
            Line($"if (a == null || (ulong)at >= a[1]) {Fault(i, s)}");
        }

        private void LoadWord(Step s, string from, bool real)
        {
            if (real || (s.Handler.Fit == nameof(Whole) && KeptReal(s.A))) SetReal(s.A, Fit(s.Handler.Fit, OfBits(from)));
            else SetInt(s.A, Fit(s.Handler.Fit, from));
        }

        private void StoreWord(Step s, string target, string place, bool real)
        {
            if (real || (s.Handler.Fit == nameof(Whole) && KeptReal(s.D))) Line($"((double*)({target})){place} = {Fit(s.Handler.Fit, Value(s.D)).Double};");
            else Line($"((long*)({target})){place} = {Fit(s.Handler.Fit, Int(s.D))};");
        }

        // Calls the function's compiled code, its arguments and result passed as the host passes its own. What has none, or
        // is nothing to call, is left to the handler
        private void WriteCall(int i, Step s)
        {
            bool delegated = s.Kind is HandlerKind.CallDelegate or HandlerKind.CallDelegateReal;
            bool real = s.Kind is HandlerKind.CallReal or HandlerKind.CallDelegateReal;
            int next = s.Taken >= 0 ? s.Taken : i + 1;
            string[] given = [.. s.Arguments.Skip(delegated ? 1 : 0).Select(Int)];
            string place = _framed ? string.Create(CultureInfo.InvariantCulture, $"f + {_frame}") : "f";
            string Called(string function, params string[] values) => $"{function}({string.Join(", ", ["x", "u", place, .. values])})";
            static string Through(int parameters) => $"(({Signature(parameters)})u->Direct)";

            string caught = $"if (x->Threw != null) {{ {(s.NotTaken >= 0 ? "ForgeCompiled.Caught(x, f); " + To(s.NotTaken) : "return 0;")} }}";
            Line("{");
            if (delegated)
            {
                // What it captured comes first
                string captured = "(long)o[1]";
                Line($"ulong* o = (ulong*)({Int(s.Arguments[0])});");
                Line($"ForgeCallee* u = o != null && (*o >> 32 & 0x3F) == {Sweeper.KindDelegate} ? (ForgeCallee*)o[2] : null;");
                Line($"if (u == null || u->Direct == null) goto S{i};");
                Line($"long r = {captured} != 0 ? {Called(Through(given.Length + 1), [captured, .. given])} : {Called(Through(given.Length), given)};");
                Line(caught);
            }
            else if (s.Virtual)
            {
                // The one of the object's class; none when it is null or has none, for the handler to say
                Line($"ulong* o = (ulong*)({Int(s.Arguments[0])}); ForgeCallSite* site = (ForgeCallSite*)c[{i}].Table;");
                Line("ForgeCallee* u = o != null && (uint)*o < (uint)site->TargetCount ? site->Targets[(uint)*o] : null;");
                Line($"if (u == null || u->Direct == null) goto S{i};");
                Line($"long r = {Called(Through(given.Length), given)};");
                Line(caught);
            }
            else if (s.Callee == (nint)_callee)
            {
                Line($"long r = D{_name}({string.Join(", ", ["x", "t", place, .. given])});");
                Line(caught);
            }
            else if (_names.TryGetValue(s.Callee, out Known known) && known.Parameters == given.Length)
            {
                // Another function may be called from the same code in another script
                Line($"ForgeCallee* u = ((ForgeCallSite*)c[{i}].Table)->Callee; long r;");
                Line($"if (u->Direct == (void*)({Signature(given.Length)})&D{known.Name}) {{ r = {Called("D" + known.Name, given)};{(known.Quiet ? string.Empty : " " + caught)} }}");
                Line($"else {{ if (u->Direct == null) goto S{i}; r = {Called(Through(given.Length), given)}; {caught} }}");
            }
            else
            {
                Line($"ForgeCallee* u = ((ForgeCallSite*)c[{i}].Table)->Callee;");
                Line($"if (u->Direct == null) goto S{i};");
                Line($"long r = {Called(Through(given.Length), given)};");
                Line(caught);
            }

            if (s.A != _frame - 1) LoadWord(s, "r", real);
            Line("}");
            if (next != i + 1) Line(To(next));

            if (s.Callee == (nint)_callee) return;

            // The handler makes the call when this could not: it raises why, or the call returned and goes on
            _slow.Append(CultureInfo.InvariantCulture, $"        S{i}:;\n").Append(FrameOf(i));
            foreach (int word in s.Uses.Distinct())
            {
                if (IsConstant(word) || IsLocal(word)) _slow.Append(CultureInfo.InvariantCulture, $"            f[{word}] = {Raw(word)};\n");
            }

            _slow.Append(CultureInfo.InvariantCulture, $"            if (c[{i}].Handler(c + {i}, f) != c + {next}) {Out(s)}\n");
            if (IsLocal(s.A)) _slow.Append(CultureInfo.InvariantCulture, $"            w{s.A} = {Loaded(s.A)};\n");
            _slow.Append("            ").Append(To(next)).Append('\n');
        }

        // An instruction run by its handler, its operands in the frame for it and its result taken from there
        private void WriteHandled(int i, Step s)
        {
            foreach (int word in s.Uses.Distinct())
            {
                if (word == _frame - 1) continue;
                if (IsConstant(word) ? !_opaque : IsLocal(word) && Has(_dirty[i], word)) Line($"f[{word}] = {Raw(word)};");
            }

            string after = s.NotTaken >= 0 ? To(s.NotTaken) : "return ForgeCompiled.Out(x, f);";
            if (!s.Skips)
            {
                Line($"if (c[{i}].Handler(c + {i}, f) != c + {i + 1}) {after}");
                Load(i + 1, s);
                return;
            }

            // Past the next instruction when the handler did what that one does
            Line("{");
            Line($"ForgeInstruction* n = c[{i}].Handler(c + {i}, f);");
            Line($"if (n == c + {i + 2})");
            Line("{");
            Load(i + 2, s);
            Line(To(i + 2));
            Line("}");
            Line($"if (n != c + {i + 1}) {after}");
            Line("}");
            if (s.Kind != HandlerKind.Override) Load(i + 1, s);
        }

        private void Load(int next, Step s)
        {
            foreach (int word in s.Writes)
            {
                if (IsLocal(word) && Has(_live[next], word)) Line($"w{word} = {Loaded(word)};");
            }
        }

        // A math function called with its operands as they are
        private void WriteMath(int i, Step s)
        {
            string type = s.Handler.First;
            string function = s.Function.Length > 0 ? s.Function
                : $"((delegate*<{string.Join(", ", Enumerable.Repeat(type, s.Uses.Length + 1))}>)c[{i}].Table)";
            string value = $"{function}({string.Join(", ", s.Uses.Select(Given))})";
            if (type is "double" or "float") SetReal(s.A, new(value, type == "float"));
            else SetInt(s.A, $"(long){value}");

            string Given(int word) => type switch
            {
                "double" => Real(word),
                "float" => Value(word).Single,
                _ => $"({type})({Int(word)})",
            };
        }

        // An instruction only its handler describes: the frame brought up to date, the handler run, what is read later
        // loaded again. Somewhere this code does not expect, the rest of the function goes on as instructions
        private void WriteOpaque(int i)
        {
            for (int word = 0; word < _frame; word++)
            {
                if (Has(_dirty[i], word)) Line($"f[{word}] = {Raw(word)};");
            }

            Line("{");
            Line($"ForgeInstruction* n = c[{i}].Handler(c + {i}, f);");
            ulong[] after = After(i);
            for (int word = 0; word < _frame; word++)
            {
                if (Has(after, word) && IsLocal(word)) Line($"w{word} = {Loaded(word)};");
            }

            bool falls = i + 1 < _steps.Length;
            Line(falls ? $"if (n != c + {i + 1})" : "");
            Line("{");
            Line("if (n == null) return ForgeCompiled.Out(x, f);");
            foreach (int next in Next(i).Where(n => n != i + 1).Distinct()) Line($"if (n == c + {next}) {To(next)}");
            Line("ForgeCompiled.Resume(n, f);");
            Line("return ForgeCompiled.Out(x, f);");
            Line("}");
            Line("}");
        }
    }
}
