#nullable enable
using System.Collections.Generic;

namespace ASL.Forge;

/// <summary>What an instruction's handler does, for the code a build writes out ahead of time.</summary>
internal enum HandlerKind
{
    /// <summary>One only its own code describes: compiled code runs it with the handler, every word of the frame up to date.</summary>
    Other,

    /// <summary>One run with its handler, knowing which words it reads (<see cref="Handler.First"/>: the instruction's
    /// operands that are words, by letter, <c>p</c> the pieces of its table, <c>s</c> its call site's arguments, <c>h</c>
    /// its host site's) and that it writes A or nothing (<see cref="Handler.Second"/>). It goes on to the next
    /// instruction, or past it (<see cref="Handler.Fit"/> is <c>skip</c>), or to its catch.</summary>
    Handled,

    /// <summary>A call of a method the runtime also has: as <see cref="Handled"/>, run only when the receiver's class has one
    /// of its own; otherwise the next instruction is the runtime's.</summary>
    Override,

    /// <summary>One that only works a value out (<see cref="Handler.First"/>: its function in <see cref="ForgeCompiled"/>;
    /// <see cref="Handler.Second"/>: the operands it takes): it cannot fault, allocate or call.</summary>
    Plain,
    Math,
    Int, IntK, IntChecked, Real, RealK,
    CompareInt, CompareIntK, CompareReal, CompareRealK,
    BranchInt, BranchIntK, BranchReal, BranchRealK, BranchIf, Jump, Tick,
    Copy, CopyReal, Negate, NegateReal, IntToReal, IntToSingle, RealToInt, ToBool, NotBool, Complement, AndNeg, AndNot,
    RealLeft, RealRight, IntLeft, IntRight,
    NewArray, LoadElement, StoreElement, ArrayLength, LoadArrayField, LoadArrayFieldReal, LoadArrayCell, LoadArrayInside, LoadArrayInsideReal,
    SwitchDense, SwitchSparse,
    Call, CallReal, CallDelegate, CallDelegateReal,
    NewObject, LoadField, LoadFieldReal, LoadCell, StoreField, StoreFieldReal, StoreCell,
    LoadStatic, LoadStaticReal, StoreStatic, StoreStaticReal,
    LoadAt, LoadAtReal, LoadAtCell, StoreAtWord, StoreAtWordReal, StoreAtCell, AddressOfSlot,
    AddressOfStatic, ElementStruct, FrameStruct, FrameStructLocal, Embedded, LoadWords, SaveWords, CopyWords, MoveWords,
    Landing, ThrowOut, ThrowTo, Rethrow, Unreachable, Return, ReturnNothing,
}

/// <summary>A handler described: its kind, its operations, the width its result is kept at, and whether it counts a
/// tick of the script's time first.</summary>
internal readonly record struct Handler(HandlerKind Kind, string First = "", string Second = "", string Fit = "", bool Ticks = false);

/// <summary>Every handler compiled code writes out itself, by its address. The generator reads an instruction's meaning
/// here and the runtime checks a loaded function against the same table, so the two cannot differ.</summary>
internal static unsafe class ForgeHandlers
{
    internal static readonly HandlerTable<Handler> Known = new(Fill);

    /// <summary>What a handler does; <see cref="HandlerKind.Other"/> when only its own code says.</summary>
    public static Handler Of(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler)
        => Known.Of((nint)handler);

    /// <summary>Describes one of the library's own: its operands B, C and D are words, A its result. Said where a call is
    /// lowered to one, so every handler the library has or gains is known by the time its function is looked at.</summary>
    public static void Library(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler)
    {
        if (Of(handler).Kind == HandlerKind.Other) Known.Add((nint)handler, new Handler(HandlerKind.Handled, "bcd", "a"));
    }

    /// <summary>The frame words an instruction run with its handler reads.</summary>
    public static int[] Reads(ForgeInstruction* ip, in Handler handler)
    {
        var words = new List<int>();
        foreach (char operand in handler.First)
        {
            switch (operand)
            {
                case 'a': words.Add(ip->A); break;
                case 'b': words.Add(ip->B); break;
                case 'c': words.Add(ip->C); break;
                case 'd': words.Add(ip->D); break;
                case 'n': words.Add(ip[1].A); break;
                case 'h': words.AddRange(ForgeHostCalls.WordsOf(ip->D)); break;
                case 'p':
                    foreach (int piece in new System.ReadOnlySpan<int>(ip->Table, ip->B)) words.Add(piece < 0 ? ~piece : piece);
                    break;
                case 's':
                    var site = (ForgeCallSite*)ip->Table;
                    words.AddRange(new System.ReadOnlySpan<int>(ForgeCallSite.Arguments(site), site->ArgumentCount).ToArray());
                    break;
            }
        }

        return [.. words];
    }

    private static void Fill(HandlerTable<Handler> known)
    {
        void Add(delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, HandlerKind kind, string first = "", string second = "", string fit = "", bool ticks = false)
            => known.Add((nint)handler, new Handler(kind, first, second, fit, ticks));

        void IntFits<TOp>(bool isChecked) where TOp : struct, IIntOp
        {
            string op = typeof(TOp).Name;
            if (isChecked)
            {
                Add(&ForgeOps.IntChecked<TOp, Whole>, HandlerKind.IntChecked, op, fit: nameof(Whole));
                Add(&ForgeOps.IntChecked<TOp, Int32Wide>, HandlerKind.IntChecked, op, fit: nameof(Int32Wide));
                Add(&ForgeOps.IntChecked<TOp, ByteWide>, HandlerKind.IntChecked, op, fit: nameof(ByteWide));
            }
            else
            {
                Add(&ForgeOps.Int<TOp, Whole>, HandlerKind.Int, op, fit: nameof(Whole));
                Add(&ForgeOps.Int<TOp, Int32Wide>, HandlerKind.Int, op, fit: nameof(Int32Wide));
                Add(&ForgeOps.Int<TOp, ByteWide>, HandlerKind.Int, op, fit: nameof(ByteWide));
            }

            Add(&ForgeOps.IntK<TOp, Whole>, HandlerKind.IntK, op, fit: nameof(Whole));
            Add(&ForgeOps.IntK<TOp, Int32Wide>, HandlerKind.IntK, op, fit: nameof(Int32Wide));
            Add(&ForgeOps.IntK<TOp, ByteWide>, HandlerKind.IntK, op, fit: nameof(ByteWide));
        }

        IntFits<AddI>(false);
        IntFits<SubI>(false);
        IntFits<MulI>(false);
        IntFits<AndI>(false);
        IntFits<OrI>(false);
        IntFits<XorI>(false);
        IntFits<ShlI>(false);
        IntFits<ShrI>(false);
        IntFits<UshrI>(false);
        IntFits<Shl32>(false);
        IntFits<Shr32>(false);
        IntFits<Ushr32>(false);
        IntFits<DivI>(true);
        IntFits<RemI>(true);

        void RealFits<TOp>() where TOp : struct, IRealOp
        {
            string op = typeof(TOp).Name;
            Add(&ForgeOps.Real<TOp, Double64>, HandlerKind.Real, op, fit: nameof(Double64));
            Add(&ForgeOps.Real<TOp, Single32>, HandlerKind.Real, op, fit: nameof(Single32));
            Add(&ForgeOps.RealK<TOp, Double64>, HandlerKind.RealK, op, fit: nameof(Double64));
            Add(&ForgeOps.RealK<TOp, Single32>, HandlerKind.RealK, op, fit: nameof(Single32));
            RealPairs<TOp, AddR>();
            RealPairs<TOp, SubR>();
            RealPairs<TOp, MulR>();
            RealPairs<TOp, DivR>();
            RealPairs<TOp, RemR>();
        }

        void RealPairs<TFirst, TSecond>() where TFirst : struct, IRealOp where TSecond : struct, IRealOp
        {
            string first = typeof(TFirst).Name, second = typeof(TSecond).Name;
            Add(&ForgeOps.RealLeft<TFirst, TSecond, Double64>, HandlerKind.RealLeft, first, second, nameof(Double64));
            Add(&ForgeOps.RealLeft<TFirst, TSecond, Single32>, HandlerKind.RealLeft, first, second, nameof(Single32));
            Add(&ForgeOps.RealRight<TFirst, TSecond, Double64>, HandlerKind.RealRight, first, second, nameof(Double64));
            Add(&ForgeOps.RealRight<TFirst, TSecond, Single32>, HandlerKind.RealRight, first, second, nameof(Single32));
        }

        RealFits<AddR>();
        RealFits<SubR>();
        RealFits<MulR>();
        RealFits<DivR>();
        RealFits<RemR>();

        void IntPairs<TFirst, TSecond>() where TFirst : struct, IIntOp where TSecond : struct, IIntOp
        {
            string first = typeof(TFirst).Name, second = typeof(TSecond).Name;
            Add(&ForgeOps.IntLeft<TFirst, TSecond, Whole>, HandlerKind.IntLeft, first, second, nameof(Whole));
            Add(&ForgeOps.IntLeft<TFirst, TSecond, Int32Wide>, HandlerKind.IntLeft, first, second, nameof(Int32Wide));
            Add(&ForgeOps.IntLeft<TFirst, TSecond, ByteWide>, HandlerKind.IntLeft, first, second, nameof(ByteWide));
            Add(&ForgeOps.IntRight<TFirst, TSecond, Whole>, HandlerKind.IntRight, first, second, nameof(Whole));
            Add(&ForgeOps.IntRight<TFirst, TSecond, Int32Wide>, HandlerKind.IntRight, first, second, nameof(Int32Wide));
            Add(&ForgeOps.IntRight<TFirst, TSecond, ByteWide>, HandlerKind.IntRight, first, second, nameof(ByteWide));
        }

        IntPairs<AddI, AddI>();
        IntPairs<AddI, SubI>();
        IntPairs<AddI, MulI>();
        IntPairs<SubI, AddI>();
        IntPairs<SubI, SubI>();
        IntPairs<SubI, MulI>();
        IntPairs<MulI, AddI>();
        IntPairs<MulI, SubI>();
        IntPairs<MulI, MulI>();
        IntPairs<OrI, OrI>();
        IntPairs<OrI, ShlI>();
        IntPairs<OrI, Shl32>();
        IntPairs<OrI, ShrI>();
        IntPairs<OrI, Shr32>();
        IntPairs<OrI, UshrI>();
        IntPairs<OrI, Ushr32>();
        IntPairs<ShrI, XorI>();
        IntPairs<Shr32, XorI>();
        IntPairs<UshrI, XorI>();
        IntPairs<Ushr32, XorI>();

        void IntTests<TTest>() where TTest : struct, IIntTest
        {
            string test = typeof(TTest).Name;
            Add(&ForgeOps.CompareInt<TTest, Whole>, HandlerKind.CompareInt, test);
            Add(&ForgeOps.CompareInt<TTest, Int32Wide>, HandlerKind.CompareInt, test);
            Add(&ForgeOps.CompareInt<TTest, ByteWide>, HandlerKind.CompareInt, test);
            Add(&ForgeOps.CompareIntK<TTest, Whole>, HandlerKind.CompareIntK, test);
            Add(&ForgeOps.CompareIntK<TTest, Int32Wide>, HandlerKind.CompareIntK, test);
            Add(&ForgeOps.CompareIntK<TTest, ByteWide>, HandlerKind.CompareIntK, test);
            Add(&ForgeOps.BranchInt<TTest>, HandlerKind.BranchInt, test);
            Add(&ForgeOps.BranchIntTick<TTest>, HandlerKind.BranchInt, test, ticks: true);
            Add(&ForgeOps.BranchIntK<TTest>, HandlerKind.BranchIntK, test);
            Add(&ForgeOps.BranchIntKTick<TTest>, HandlerKind.BranchIntK, test, ticks: true);
        }

        IntTests<LtI>();
        IntTests<LeI>();
        IntTests<GtI>();
        IntTests<GeI>();
        IntTests<EqI>();
        IntTests<NeI>();

        void RealTests<TTest>() where TTest : struct, IRealTest
        {
            string test = typeof(TTest).Name;
            Add(&ForgeOps.CompareReal<TTest, Whole>, HandlerKind.CompareReal, test);
            Add(&ForgeOps.CompareReal<TTest, Int32Wide>, HandlerKind.CompareReal, test);
            Add(&ForgeOps.CompareReal<TTest, ByteWide>, HandlerKind.CompareReal, test);
            Add(&ForgeOps.CompareRealK<TTest, Whole>, HandlerKind.CompareRealK, test);
            Add(&ForgeOps.CompareRealK<TTest, Int32Wide>, HandlerKind.CompareRealK, test);
            Add(&ForgeOps.CompareRealK<TTest, ByteWide>, HandlerKind.CompareRealK, test);
            Add(&ForgeOps.BranchReal<TTest>, HandlerKind.BranchReal, test);
            Add(&ForgeOps.BranchRealTick<TTest>, HandlerKind.BranchReal, test, ticks: true);
            Add(&ForgeOps.BranchRealK<TTest>, HandlerKind.BranchRealK, test);
            Add(&ForgeOps.BranchRealKTick<TTest>, HandlerKind.BranchRealK, test, ticks: true);
        }

        RealTests<LtR>();
        RealTests<LeR>();
        RealTests<GtR>();
        RealTests<GeR>();
        RealTests<EqR>();
        RealTests<NeR>();

        void Fits<TFit>() where TFit : struct, IFitInt
        {
            string fit = typeof(TFit).Name;
            Add(&ForgeOps.Copy<TFit>, HandlerKind.Copy, fit: fit);
            Add(&ForgeOps.Negate<TFit>, HandlerKind.Negate, fit: fit);
            Add(&ForgeOps.RealToInt<TFit>, HandlerKind.RealToInt, fit: fit);
            Add(&ForgeOps.ToBool<TFit>, HandlerKind.ToBool, fit: fit);
            Add(&ForgeOps.NotBool<TFit>, HandlerKind.NotBool, fit: fit);
            Add(&ForgeOps.Complement<TFit>, HandlerKind.Complement, fit: fit);
            Add(&ForgeBitwise.AndNeg<TFit>, HandlerKind.AndNeg, fit: fit);
            Add(&ForgeBitwise.AndNot<TFit>, HandlerKind.AndNot, fit: fit);
            Add(&ForgeOps.ArrayLength<TFit>, HandlerKind.ArrayLength, fit: fit);
            Add(&ForgeArrayFields.Load<TFit>, HandlerKind.LoadArrayField, fit: fit);
            Add(&ForgeOps.LoadField<TFit>, HandlerKind.LoadField, fit: fit);
            Add(&ForgeOps.StoreField<TFit>, HandlerKind.StoreField, fit: fit);
            Add(&ForgeOps.LoadStatic<TFit>, HandlerKind.LoadStatic, fit: fit);
            Add(&ForgeOps.StoreStatic<TFit>, HandlerKind.StoreStatic, fit: fit);
            Add(&ForgeStructs.LoadAt<TFit>, HandlerKind.LoadAt, fit: fit);
            Add(&ForgeStructs.StoreAtWord<TFit>, HandlerKind.StoreAtWord, fit: fit);
            Add(&ForgeOps.CallDelegate<TFit>, HandlerKind.CallDelegate, fit: fit);
            Add(&ForgeOps.CallOverride<TFit>, HandlerKind.Override, "sa", "a", "skip");
            Add(&ForgeDynamic.GetUnboxed<TFit>, HandlerKind.Handled, "bn", "an", "skip");
            Add(&ForgeCasts.Unbox<TFit>, HandlerKind.Handled, "b", "a");
            Add(&ForgeOps.Call<TFit, NoArguments>, HandlerKind.Call, nameof(NoArguments), fit: fit);
            Add(&ForgeOps.Call<TFit, OneArgument>, HandlerKind.Call, nameof(OneArgument), fit: fit);
            Add(&ForgeOps.Call<TFit, TwoArguments>, HandlerKind.Call, nameof(TwoArguments), fit: fit);
            Add(&ForgeOps.Call<TFit, ThreeArguments>, HandlerKind.Call, nameof(ThreeArguments), fit: fit);
            Add(&ForgeOps.Call<TFit, SiteArguments>, HandlerKind.Call, nameof(SiteArguments), fit: fit);
        }

        Fits<Whole>();
        Fits<Int32Wide>();
        Fits<ByteWide>();
        Fits<CharWide>();

        void FitsReal<TFit>() where TFit : struct, IFitReal
        {
            string fit = typeof(TFit).Name;
            Add(&ForgeOps.CopyReal<TFit>, HandlerKind.CopyReal, fit: fit);
            Add(&ForgeOps.NegateReal<TFit>, HandlerKind.NegateReal, fit: fit);
            Add(&ForgeOps.IntToReal<TFit>, HandlerKind.IntToReal, fit: fit);
            Add(&ForgeOps.IntToSingle<TFit>, HandlerKind.IntToSingle, fit: fit);
            Add(&ForgeArrayFields.LoadReal<TFit>, HandlerKind.LoadArrayFieldReal, fit: fit);
            Add(&ForgeArrayFields.LoadInsideReal<TFit>, HandlerKind.LoadArrayInsideReal, fit: fit);
            Add(&ForgeOps.LoadFieldReal<TFit>, HandlerKind.LoadFieldReal, fit: fit);
            Add(&ForgeOps.StoreFieldReal<TFit>, HandlerKind.StoreFieldReal, fit: fit);
            Add(&ForgeOps.LoadStaticReal<TFit>, HandlerKind.LoadStaticReal, fit: fit);
            Add(&ForgeOps.StoreStaticReal<TFit>, HandlerKind.StoreStaticReal, fit: fit);
            Add(&ForgeStructs.LoadAtReal<TFit>, HandlerKind.LoadAtReal, fit: fit);
            Add(&ForgeStructs.StoreAtWordReal<TFit>, HandlerKind.StoreAtWordReal, fit: fit);
            Add(&ForgeOps.CallDelegateReal<TFit>, HandlerKind.CallDelegateReal, fit: fit);
            Add(&ForgeOps.CallReal<TFit, NoArguments>, HandlerKind.CallReal, nameof(NoArguments), fit: fit);
            Add(&ForgeOps.CallReal<TFit, OneArgument>, HandlerKind.CallReal, nameof(OneArgument), fit: fit);
            Add(&ForgeOps.CallReal<TFit, TwoArguments>, HandlerKind.CallReal, nameof(TwoArguments), fit: fit);
            Add(&ForgeOps.CallReal<TFit, ThreeArguments>, HandlerKind.CallReal, nameof(ThreeArguments), fit: fit);
            Add(&ForgeOps.CallReal<TFit, SiteArguments>, HandlerKind.CallReal, nameof(SiteArguments), fit: fit);
        }

        FitsReal<Double64>();
        FitsReal<Single32>();

        void Elements<TElement>() where TElement : struct, IElement
        {
            string element = typeof(TElement).Name;
            Add(&ForgeOps.NewArray<TElement>, HandlerKind.NewArray, element);
            Add(&ForgeOps.StoreElement<TElement>, HandlerKind.StoreElement, element);
            Add(&ForgeOps.LoadElement<TElement, Whole>, HandlerKind.LoadElement, element, fit: nameof(Whole));
            Add(&ForgeOps.LoadElement<TElement, Int32Wide>, HandlerKind.LoadElement, element, fit: nameof(Int32Wide));
            Add(&ForgeOps.LoadElement<TElement, ByteWide>, HandlerKind.LoadElement, element, fit: nameof(ByteWide));
            Add(&ForgeArrayFields.LoadInside<TElement, Whole>, HandlerKind.LoadArrayInside, element, fit: nameof(Whole));
            Add(&ForgeArrayFields.LoadInside<TElement, Int32Wide>, HandlerKind.LoadArrayInside, element, fit: nameof(Int32Wide));
            Add(&ForgeArrayFields.LoadInside<TElement, ByteWide>, HandlerKind.LoadArrayInside, element, fit: nameof(ByteWide));
        }

        void Cells<TElement>() where TElement : struct, IElement
        {
            string element = typeof(TElement).Name;
            Add(&ForgeOps.LoadCell<TElement, Whole>, HandlerKind.LoadCell, element, fit: nameof(Whole));
            Add(&ForgeOps.LoadCell<TElement, ByteWide>, HandlerKind.LoadCell, element, fit: nameof(ByteWide));
            Add(&ForgeOps.StoreCell<TElement>, HandlerKind.StoreCell, element);
            Add(&ForgeArrayFields.LoadCell<TElement, Whole>, HandlerKind.LoadArrayCell, element, fit: nameof(Whole));
            Add(&ForgeArrayFields.LoadCell<TElement, ByteWide>, HandlerKind.LoadArrayCell, element, fit: nameof(ByteWide));
            Add(&ForgeStructs.LoadAtCell<TElement, Whole>, HandlerKind.LoadAtCell, element, fit: nameof(Whole));
            Add(&ForgeStructs.LoadAtCell<TElement, ByteWide>, HandlerKind.LoadAtCell, element, fit: nameof(ByteWide));
            Add(&ForgeStructs.StoreAtCell<TElement>, HandlerKind.StoreAtCell, element);
        }

        Elements<ByteElement>();
        Elements<IntElement>();
        Elements<LongElement>();
        Elements<SingleElement>();

        Cells<ByteElement>();
        Cells<IntElement>();
        Cells<SingleElement>();

        Add(&ForgeOps.BranchIf, HandlerKind.BranchIf);
        Add(&ForgeOps.BranchIfTick, HandlerKind.BranchIf, ticks: true);
        Add(&ForgeOps.Jump, HandlerKind.Jump);
        Add(&ForgeOps.JumpTick, HandlerKind.Jump, ticks: true);
        Add(&ForgeOps.Tick, HandlerKind.Tick, ticks: true);
        Add(&ForgeOps.SwitchDense, HandlerKind.SwitchDense);
        Add(&ForgeOps.SwitchSparse, HandlerKind.SwitchSparse);
        Add(&ForgeOps.TextOverride, HandlerKind.Override, "sa", "a", "skip");
        Add(&ForgeStringOps.Equal, HandlerKind.Plain, nameof(ForgeCompiled.SameText), "bc");
        Add(&ForgeStringOps.NotEqual, HandlerKind.Plain, nameof(ForgeCompiled.OtherText), "bc");
        Add(&ForgeStringOps.ReferenceEquals, HandlerKind.Plain, nameof(ForgeCompiled.SameValue), "bc");
        Add(&ForgeStringOps.ReferenceHash, HandlerKind.Plain, nameof(ForgeCompiled.HashOf), "b");
        Add(&ForgeStringOps.NumberHash, HandlerKind.Plain, nameof(ForgeCompiled.HashOfNumber), "b");
        Add(&ForgeOps.NewDelegate, HandlerKind.Handled, "b", "a");
        Add(&ForgeOps.AdaptDelegate, HandlerKind.Handled, "b", "a");
        Add(&ForgeHostCalls.Call, HandlerKind.Handled, "h", "a");
        Add(&ForgeStringOps.ConcatMany, HandlerKind.Handled, "p", "a");
        Add(&ForgeDynamic.Binary, HandlerKind.Handled, "bc", "a");
        Add(&ForgeDynamic.Set, HandlerKind.Handled, "bc");
        Add(&ForgeDynamic.SetItem, HandlerKind.Handled, "bcd");
        Add(&ForgeDynamic.SetBack, HandlerKind.Handled, "bc");
        Add(&ForgeDynamic.SetItemBack, HandlerKind.Handled, "bcd");
        Add(&ForgeDynamicCalls.CloseIterator, HandlerKind.Handled, "b");
        Add(&ForgeCasts.Is, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.As, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.Cast, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.IsPrimitive, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.AsPrimitive, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.CastPrimitive, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.CastArray, HandlerKind.Handled, "b", "a");
        Add(&ForgeCasts.Box, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.Box, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.Unbox, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.NewDeep, HandlerKind.Handled, "", "a");
        Add(&ForgeStructs.NewStructArray, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.StoreAt, HandlerKind.Handled, "bd");
        Add(&ForgeStructs.StoreLocal, HandlerKind.Handled, "d", "c");
        Add(&ForgeStructs.StoreInto, HandlerKind.Handled, "bd");
        Add(&ForgeStructs.AddressOfField, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.AddressOfCell, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.AddressOfElement, HandlerKind.Handled, "bc", "a");
        Add(&ForgeStructs.AddressOfOpenField, HandlerKind.Handled, "b", "a");
        Add(&ForgeStructs.StorePlainAt, HandlerKind.Handled, "bd");
        ForgeLibrary.DescribeMath(Add);
        Add(&ForgeOps.NewObject, HandlerKind.NewObject);
        Add(&ForgeStructs.AddressOfSlot, HandlerKind.AddressOfSlot);
        Add(&ForgeStructs.AddressOfStatic, HandlerKind.AddressOfStatic);
        Add(&ForgeStructs.ElementStruct, HandlerKind.ElementStruct);
        Add(&ForgeStructs.FrameStruct, HandlerKind.FrameStruct);
        Add(&ForgeStructs.FrameStructLocal, HandlerKind.FrameStructLocal);
        Add(&ForgeStructs.Embedded, HandlerKind.Embedded);
        Add(&ForgeStructs.LoadWords, HandlerKind.LoadWords);
        Add(&ForgeStructs.SaveWords, HandlerKind.SaveWords);
        Add(&ForgeStructs.CopyWords, HandlerKind.CopyWords);
        Add(&ForgeStructs.MoveWords, HandlerKind.MoveWords);
        Add(&ForgeOps.Landing, HandlerKind.Landing);
        Add(&ForgeOps.ThrowOut, HandlerKind.ThrowOut);
        Add(&ForgeOps.ThrowTo, HandlerKind.ThrowTo);
        Add(&ForgeOps.Rethrow, HandlerKind.Rethrow);
        Add(&ForgeOps.Unreachable, HandlerKind.Unreachable);
        Add(&ForgeOps.Return, HandlerKind.Return);
        Add(&ForgeOps.ReturnNothing, HandlerKind.ReturnNothing);
    }
}
