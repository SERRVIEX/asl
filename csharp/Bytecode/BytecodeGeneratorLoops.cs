#nullable enable
namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>Lowering <c>foreach</c>, which the bytecode has no notion of.</summary>
public sealed partial class BytecodeGenerator
{
    /// <summary>
    /// A type with <c>GetIterator()</c> iterates by calling it; an array does not.
    /// </summary>
    /// <remarks>
    /// An array iterates by index, because a bounds check and an increment are cheaper than two calls
    /// per element — and this is the loop that game code spends its time in.
    /// </remarks>
    private void GenerateForeach(BoundForeach statement)
    {
        BytecodeOperand collection = GenerateExpression(statement.Collection);

        if (statement.GetIterator is not null)
        {
            GenerateForeachOverIterator(statement, collection);
            return;
        }

        if (statement.Collection.Type is ArrayType)
        {
            GenerateForeachOverArray(statement, collection);
        }
    }

    private void GenerateForeachOverIterator(BoundForeach statement, BytecodeOperand collection)
    {
        BytecodeType iteratorType = TypeOf(statement.IteratorType);

        // Instantiated, like any other call. Going through the generic runs a body in which the
        // element type is still a parameter, and the cursor it builds holds the wrong shape.
        MethodSymbol? getIterator =
            Instantiated(statement.GetIterator, Concrete(statement.Collection.Type), []);
        MethodSymbol? next = Instantiated(statement.Next, Concrete(statement.IteratorType!), []);
        MethodSymbol? current = Instantiated(statement.Current, Concrete(statement.IteratorType!), []);

        BytecodeOperand iterator = _builder.EmitCall(
            BytecodeBuilder.DispatchOpFor(getIterator), iteratorType, getIterator, collection);

        // In an async function the iterator is a field of the machine: an await in the body returns
        LocalSymbol? kept = Kept(statement.KeptCursor);
        BytecodeOperand iteratorSlot = default;
        if (kept is null || !StoreHoisted(kept, iteratorType, iterator))
        {
            iteratorSlot = _builder.EmitAlloca(iteratorType);
            _builder.EmitVoid(Op.Store, iteratorType, null, iterator, iteratorSlot);
        }

        BytecodeBlock conditionBlock = _builder.NewBlock("each.cond");
        BytecodeBlock bodyBlock = _builder.NewBlock("each.body");
        BytecodeBlock endBlock = _builder.NewBlock("each.end");
        BytecodeBlock breaking = _builder.NewBlock("each.break");

        BytecodeBlock? outerUnwind = _builder.CurrentUnwind;
        BytecodeBlock landing = _builder.NewBlock("each.unwind");
        void Close()
        {
            BytecodeOperand value = kept is not null ? HoistedField(kept, iteratorType, false) : _builder.Emit(Op.Load, iteratorType, iteratorSlot);
            _builder.EmitVoid(Op.IteratorClose, BytecodeType.Void, null, value);
        }

        _builder.EmitBranch(conditionBlock);

        _builder.Block = conditionBlock;
        BytecodeOperand cursor = kept is not null ? HoistedField(kept, iteratorType, false) : _builder.Emit(Op.Load, iteratorType, iteratorSlot);
        BytecodeOperand advanced = _builder.EmitCall(
            BytecodeBuilder.DispatchOpFor(next), BytecodeType.Bool, next, cursor);
        _builder.EmitBranchIf(advanced, bodyBlock, endBlock);

        _builder.Block = bodyBlock;
        // The element as this iterator gives it: an interface's `Current` is not instantiated (the
        // receiver decides which body runs), so its `T` is read through the iterator's own arguments.
        // Left as `T`, an Iterator<int>'s int would be taken for a reference.
        ASLType? elementType = statement.Current?.ReturnType;
        if (elementType is not null && Concrete(statement.IteratorType!) is AggregateType { TypeArguments.Count: > 0 } iterating)
        {
            elementType = _types.Substitute(elementType, iterating.TypeArguments);
        }

        BytecodeOperand reading = kept is not null ? HoistedField(kept, iteratorType, false) : _builder.Emit(Op.Load, iteratorType, iteratorSlot);
        BytecodeOperand element = _builder.EmitCall(
            BytecodeBuilder.DispatchOpFor(current),
            TypeOf(elementType),
            current,
            reading);

        _finallies.Add(new FinallyFrame(Close, _breakTargets.Count, _continueTargets.Count, _builder.UnwindDepth));
        _builder.PushUnwind(landing);
        BindLoopVariables(statement, element);
        GenerateLoopBody(statement.Body, breaking, conditionBlock);
        _builder.EmitBranch(conditionBlock);
        _builder.PopUnwind();
        _finallies.RemoveAt(_finallies.Count - 1);

        _builder.Block = breaking;
        Close();
        _builder.EmitBranch(endBlock);

        _builder.Block = landing;
        BytecodeOperand exception = _builder.Emit(Op.LandingPad, BytecodeType.Pointer);
        // IteratorClose preserves a body's throw even if the iterator's return also throws.
        BytecodeBlock closeFailed = _builder.NewBlock("each.close.failed");
        BytecodeBlock rethrow = _builder.NewBlock("each.rethrow");
        _builder.PushUnwind(closeFailed);
        Close();
        _builder.PopUnwind();
        _builder.EmitBranch(rethrow);
        _builder.Block = closeFailed;
        _builder.Emit(Op.LandingPad, BytecodeType.Pointer);
        _builder.EmitBranch(rethrow);
        _builder.Block = rethrow;
        EmitUnwindOnward(exception, outerUnwind);
        _builder.Block = endBlock;
    }

    private void GenerateForeachOverArray(BoundForeach statement, BytecodeOperand collection)
    {
        BytecodeType indexType = BytecodeType.Int;
        BytecodeType arrayType = TypeOf(statement.Collection.Type);

        // In an async function the array and the index are fields of the machine: an await in the
        // body returns, and a frame's registers do not come back
        LocalSymbol? keptArray = Kept(statement.KeptCollection);
        LocalSymbol? keptIndex = Kept(statement.KeptCursor);
        bool kept = keptArray is not null && keptIndex is not null;
        BytecodeOperand index = default;
        if (kept)
        {
            StoreHoisted(keptArray!, arrayType, collection);
            StoreHoisted(keptIndex!, indexType, _builder.ConstInt(0, indexType));
        }
        else
        {
            index = _builder.EmitAlloca(indexType);
            _builder.EmitVoid(Op.Store, indexType, null, _builder.ConstInt(0, indexType), index);
        }

        BytecodeOperand Index() => kept ? HoistedField(keptIndex!, indexType, false) : _builder.Emit(Op.Load, indexType, index);
        BytecodeOperand Array() => kept ? HoistedField(keptArray!, arrayType, false) : collection;

        BytecodeBlock conditionBlock = _builder.NewBlock("each.cond");
        BytecodeBlock bodyBlock = _builder.NewBlock("each.body");
        BytecodeBlock stepBlock = _builder.NewBlock("each.step");
        BytecodeBlock endBlock = _builder.NewBlock("each.end");

        _builder.EmitBranch(conditionBlock);

        _builder.Block = conditionBlock;
        BytecodeOperand current = Index();
        BytecodeOperand length = _builder.Emit(Op.ArrayLen, indexType, Array());
        BytecodeOperand test = _builder.Emit(Op.CmpLt, indexType, current, length);
        _builder.EmitBranchIf(test, bodyBlock, endBlock);

        _builder.Block = bodyBlock;
        BytecodeType elementType = TypeOf((statement.Collection.Type as ArrayType)?.Element);
        BytecodeOperand position = Index();
        BytecodeOperand element = _builder.Emit(Op.ArrayLoad, elementType, Array(), position);

        BindLoopVariables(statement, element);
        GenerateLoopBody(statement.Body, endBlock, stepBlock);
        _builder.EmitBranch(stepBlock);

        _builder.Block = stepBlock;
        BytecodeOperand previous = Index();
        BytecodeOperand next = _builder.Emit(
            Op.Add, indexType, previous, _builder.ConstInt(1, indexType));
        if (kept)
        {
            StoreHoisted(keptIndex!, indexType, next);
        }
        else
        {
            _builder.EmitVoid(Op.Store, indexType, null, next, index);
        }
        _builder.EmitBranch(conditionBlock);

        _builder.Block = endBlock;
    }

    // A kept local that really is a field here (it is, in the async function it was made for)
    private LocalSymbol? Kept(LocalSymbol? local) => local is not null && _capturedFields.ContainsKey(local) ? local : null;

    /// <summary>Writes one element into the loop's variables.</summary>
    /// <remarks>
    /// A destructuring loop reads the element's fields into several; an ordinary one writes it whole.
    /// The field reads go through a <see cref="Place"/>, so a field declared in terms of a type
    /// parameter is read exactly the way an ordinary member access reads it — rather than a second
    /// spelling of it that forgot something.
    /// </remarks>
    private void BindLoopVariables(BoundForeach statement, BytecodeOperand element)
    {
        if (statement.DestructuredFields.Count > 0)
        {
            for (int i = 0; i < statement.Locals.Count; i++)
            {
                if (i >= statement.DestructuredFields.Count
                    || statement.DestructuredFields[i] is not { } field)
                {
                    continue;
                }

                ASLType declared = statement.Locals[i].Type;
                BytecodeOperand value = _builder.LoadFrom(Place.OfField(element, field), declared);
                StoreLoopLocal(statement.Locals[i], TypeOf(declared), value);
            }

            return;
        }

        if (statement.Locals.Count > 0)
        {
            StoreLoopLocal(statement.Locals[0], TypeOf(statement.Locals[0].Type), element);
        }
    }

    /// <summary>The loop variable: already a field inside an iterator, a fresh slot otherwise.</summary>
    private void StoreLoopLocal(LocalSymbol local, BytecodeType type, BytecodeOperand value)
    {
        if (StoreHoisted(local, type, value))
        {
            return;
        }

        BytecodeOperand slot = _builder.EmitAlloca(type);
        _locals[local] = slot;
        _builder.EmitVoid(Op.Store, type, null, value, slot);
    }
}
