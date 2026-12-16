#nullable enable
using System.Collections.Generic;

namespace ASL.Bytecode;

using ASL.Semantics;

/// <summary>Replaces a small local aggregate with scalar slots until a path needs its identity.</summary>
internal static class PartialEscape
{
    private const int MaxMembers = 8;
    private const int MaxScalars = 32;

    // Restrict the region to the defining block and single-entry arms of an if.
    // A child can therefore materialize the object once without a split edge or phi.
    private readonly record struct Site(int Block, int Index);
    private readonly record struct Use(Site Site, int Operand);
    private sealed class Plan
    {
        public readonly List<Site> References = [];
        public readonly List<(Site Site, int Member)> Accesses = [];
        public Site? Binding;
        public Site? Declaration;
        public int Escape = -1;
    }

    public static int Run(BytecodeFunction function)
    {
        var roots = new List<Site>();
        for (int b = 0; b < function.Blocks.Count; b++)
        {
            var code = function.Blocks[b].Instructions;
            for (int i = 0; i < code.Count; i++)
                if (Candidate(code[i])) roots.Add(new(b, i));
        }
        if (roots.Count == 0) return 0;

        var uses = new Dictionary<int, List<Use>>();
        var locals = new Dictionary<int, Site>();
        var incoming = new int[function.Blocks.Count];
        for (int b = 0; b < function.Blocks.Count; b++)
        {
            var code = function.Blocks[b].Instructions;
            for (int i = 0; i < code.Count; i++)
            {
                var ip = code[i];
                // Slot promotion has already run on a revisited function. Its frame
                // indices must stay stable when inserting or deleting declarations.
                if (ip.ResultIsSlot) return 0;
                if (b == 0 && ip.Op == Op.Alloca && ip.IntConstant <= 1)
                    locals.Add(ip.Result, new(b, i));
                if (ip.Unwind != null) incoming[ip.Unwind.Index]++;
                foreach (var target in ip.CaseTargets) incoming[target.Index]++;
                for (int k = 0; k < ip.Operands.Count; k++)
                {
                    var input = ip.Operands[k];
                    if (input.Kind == OperandKind.Slot) return 0;
                    if (input.Block != null) incoming[input.Block.Index]++;
                    if (input.Kind != OperandKind.Register) continue;
                    if (!uses.TryGetValue(input.Index, out var list)) uses.Add(input.Index, list = []);
                    list.Add(new(new(b, i), k));
                }
            }
        }

        var declarations = new List<BytecodeInstruction>();
        var removed = new HashSet<Site>();
        var insert = new Dictionary<Site, List<BytecodeInstruction>>();
        int changed = 0;
        foreach (Site root in roots)
        {
            if (declarations.Count + MaxMembers > MaxScalars) break;
            var plan = Analyse(function, root, uses, locals, incoming);
            if (plan == null) continue;
            Replace(function, root, plan, declarations, removed, insert);
            changed++;
        }
        if (changed == 0) return 0;

        // Apply structural edits only after the use index is no longer needed.
        for (int b = 0; b < function.Blocks.Count; b++)
        {
            var code = function.Blocks[b].Instructions;
            var kept = new List<BytecodeInstruction>(code.Count);
            for (int i = 0; i < code.Count; i++)
            {
                var site = new Site(b, i);
                if (insert.TryGetValue(site, out var before)) kept.AddRange(before);
                if (!removed.Contains(site)) kept.Add(code[i]);
            }
            code.Clear();
            code.AddRange(kept);
        }
        var entry = function.Blocks[0].Instructions;
        int first = 0;
        while (first < entry.Count && entry[first].Op == Op.Alloca) first++;
        entry.InsertRange(first, declarations);
        function.InvalidateSlotLimit();
        return changed;
    }

    private static bool Candidate(BytecodeInstruction ip)
    {
        if (!ip.HasResult || ip.ResultIsSlot || ip.Unwind != null || !ip.Type.IsManagedPointer) return false;
        if (ip.Op == Op.ArrayNew) return ip.SecondType.IsNumeric
            && ip.Operands is [{ Kind: OperandKind.Immediate, Constant: >= 0 and <= MaxMembers }];
        if (ip.Op != Op.New || ip.Symbol is not TypeSymbol { AggregateKind: AggregateKind.Class, BaseSymbol: null,
            InstantiatedFrom: null, Arity: 0 } type || type.Members.Count > MaxMembers + 1) return false;
        int fields = 0;
        foreach (var member in type.Members)
        {
            if (member is MethodSymbol { Name: Binder.CreateFunction, IsStatic: true }) continue;
            if (member is not FieldSymbol field || field.IsStatic || !BytecodeType.Of(field.Type).IsNumeric) return false;
            fields++;
        }
        return fields is > 0 and <= MaxMembers;
    }

    private static BytecodeInstruction At(BytecodeFunction f, Site site) => f.Blocks[site.Block].Instructions[site.Index];

    private static Plan? Analyse(BytecodeFunction f, Site root, Dictionary<int, List<Use>> uses,
        Dictionary<int, Site> locals, int[] incoming)
    {
        var allocation = At(f, root);
        if (!uses.TryGetValue(allocation.Result, out var direct)) return null;
        var plan = new Plan();
        var parent = f.Blocks[root.Block].Instructions;
        var branch = parent[^1];
        bool InRegion(Site at) => at.Block == root.Block ? at.Index > root.Index
            : at.Block > root.Block && incoming[at.Block] == 1 && branch.Op == Op.BrIf
                && (branch.Operands[1].Block?.Index == at.Block || branch.Operands[2].Block?.Index == at.Block);

        bool Observe(Use use)
        {
            var ip = At(f, use.Site);
            if (!InRegion(use.Site) || ip.Unwind != null) return false;
            if (use.Operand == 0 && Member(allocation, ip) is int member)
            {
                plan.Accesses.Add((use.Site, member));
                return true;
            }
            if (use.Site.Block == root.Block || plan.Escape >= 0 && plan.Escape != use.Site.Block) return false;
            plan.Escape = use.Site.Block;
            return true;
        }

        foreach (Use use in direct)
        {
            var ip = At(f, use.Site);
            if (ip.Op != Op.Store || use.Operand != 0 || use.Site.Block != root.Block)
            {
                if (!Observe(use)) return null;
                continue;
            }

            // One local binding, with all reads dominated by its only assignment.
            // Any other address use (including ref/out) makes the object observable.
            if (plan.Binding.HasValue || use.Site.Index <= root.Index || ip.Unwind != null
                || ip.Operands is not [_, { Kind: OperandKind.Register } address]
                || !locals.TryGetValue(address.Index, out Site declaration) || !At(f, declaration).Type.IsManagedPointer) return null;
            plan.Binding = use.Site;
            plan.Declaration = declaration;
            foreach (Use reader in uses[address.Index])
            {
                if (reader.Site == use.Site) continue;
                var load = At(f, reader.Site);
                if (load.Op != Op.Load || load.Unwind != null || !load.Type.IsManagedPointer
                    || !InRegion(reader.Site) || reader.Site.Block == root.Block && reader.Site.Index <= use.Site.Index) return null;
                plan.References.Add(reader.Site);
                if (!uses.TryGetValue(load.Result, out var reads)) continue;
                foreach (Use read in reads)
                    if (read.Site.Block != reader.Site.Block || !Observe(read)) return null;
            }
        }

        if (plan.Escape >= 0)
        {
            // Sink only allocation and direct initializer stores. Their numeric inputs
            // are snapshots. Never move a call, load through an alias or possible fault.
            for (int i = root.Index + 1; i < parent.Count - 1; i++)
            {
                var ip = parent[i];
                if (ip.Unwind != null) return null;
                if (ip.Op is Op.ConstInt or Op.ConstBool or Op.ConstFloat || CommonExpressions.Pure(ip)
                    || plan.Binding == new Site(root.Block, i)) continue;
                if (ip.Op is Op.ArrayStore or Op.FieldStore && ip.Operands[0].Kind == OperandKind.Register
                    && ip.Operands[0].Index == allocation.Result) continue;
                if (ip.Op == Op.Load && ip.Type.IsNumeric && ip.Operands[0].Kind == OperandKind.Register
                    && locals.ContainsKey(ip.Operands[0].Index)) continue;
                return null;
            }
        }
        return plan;
    }

    // -1 is the immutable array length. Unknown indices and incompatible shape
    // views must still go through Forge's checked operations.
    private static int? Member(BytecodeInstruction allocation, BytecodeInstruction ip)
    {
        if (allocation.Op == Op.ArrayNew)
        {
            if (ip.Op == Op.ArrayLen) return -1;
            if (ip.Op is Op.ArrayLoad or Op.ArrayStore && ip.Type == allocation.SecondType
                && ip.Operands[1] is { Kind: OperandKind.Immediate, Constant: >= 0 } index
                && index.Constant < allocation.Operands[0].Constant) return (int)index.Constant;
        }
        else if (ip.Op is Op.FieldLoad or Op.FieldStore && ip.Symbol is FieldSymbol field
            && ip.Type == BytecodeType.Of(field.Type) && ((TypeSymbol)allocation.Symbol!).Members.IndexOf(field) is >= 0 and var member)
            return member;
        return null;
    }

    private static void Replace(BytecodeFunction f, Site root, Plan plan, List<BytecodeInstruction> declarations,
        HashSet<Site> removed, Dictionary<Site, List<BytecodeInstruction>> insert)
    {
        var allocation = At(f, root);
        removed.Add(root);
        if (plan.Binding is { } binding) removed.Add(binding);
        if (plan.Escape < 0 && plan.Declaration is { } declaration) removed.Add(declaration);
        foreach (Site site in plan.References)
            if (site.Block != plan.Escape) removed.Add(site);

        if (plan.Escape >= 0)
        {
            var materialize = new List<BytecodeInstruction> { allocation };
            var parent = f.Blocks[root.Block].Instructions;
            for (int i = root.Index + 1; i < parent.Count - 1; i++)
                if (parent[i].Op is Op.ArrayStore or Op.FieldStore or Op.Store) materialize.Add(parent[i]);
            insert.Add(new(plan.Escape, 0), materialize);
        }

        var slots = new Dictionary<int, BytecodeOperand>();
        var initial = new List<BytecodeInstruction>();
        // Direct and local uses were discovered separately. Put the defining
        // block first, so an initial store there dominates all later reads.
        plan.Accesses.Sort((a, b) => a.Site.Block == b.Site.Block
            ? a.Site.Index.CompareTo(b.Site.Index) : a.Site.Block.CompareTo(b.Site.Block));
        foreach (var (site, member) in plan.Accesses)
        {
            if (site.Block == plan.Escape) continue;
            var code = f.Blocks[site.Block].Instructions;
            var ip = code[site.Index];
            if (member < 0)
            {
                code[site.Index] = new() { Op = Op.ConstInt, Result = ip.Result, Type = ip.Type,
                    IntConstant = allocation.Operands[0].Constant, Span = ip.Span };
                continue;
            }
            if (!slots.TryGetValue(member, out var address))
            {
                address = BytecodeOperand.Register(f.NextRegister());
                slots.Add(member, address);
                declarations.Add(new() { Op = Op.Alloca, Result = address.Index, Type = ip.Type, IntConstant = 1, Span = allocation.Span });
                // An allocation inside a loop resets each member on every iteration.
                if (site.Block != root.Block || ip.Op is Op.FieldLoad or Op.ArrayLoad)
                {
                    var zero = ip.Type.IsFloat ? BytecodeOperand.ImmediateReal(0) : BytecodeOperand.Immediate(0);
                    initial.Add(new() { Op = Op.Store, Type = ip.Type, Span = allocation.Span, Operands = { zero, address } });
                }
            }
            code[site.Index] = ip.Op is Op.FieldLoad or Op.ArrayLoad
                ? new() { Op = Op.Load, Type = ip.Type, Result = ip.Result, Span = ip.Span, Operands = { address } }
                : new() { Op = Op.Store, Type = ip.Type, Span = ip.Span, Operands = { ip.Operands[^1], address } };
        }
        if (initial.Count != 0)
        {
            if (!insert.TryGetValue(root, out var atRoot)) insert.Add(root, initial);
            else atRoot.AddRange(initial);
        }
    }
}
