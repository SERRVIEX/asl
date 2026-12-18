#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace ASL.Runtime;

using System.Globalization;
using System.Text;

/// <summary>One host type's members, as a script sees them and as the host performs them.</summary>
public sealed class ForeignEntry
{
    private readonly ForeignRegistry _registry;
    private readonly List<Member> _members = [];

    /// <summary>The host type.</summary>
    public Type Target { get; }

    /// <summary>What a script calls it.</summary>
    public string Name { get; }

    /// <summary>Which ASL module it is declared in.</summary>
    public string Module { get; }

    /// <summary>What the script sees it as: a class, or an interface.</summary>
    /// <remarks>
    /// Read from the type rather than asked for, because the type already knows and a second place to
    /// say it is a second place to say it wrong. Reading a flag is not reflection over members, so it
    /// costs nothing ahead of time.
    /// </remarks>
    public string Kind => Target.IsInterface ? "interface" : "class";

    /// <summary>What a script sees it deriving from, or null when nothing it can see.</summary>
    /// <remarks>
    /// <b>Read from the type, like <see cref="Kind"/>, and for the same reason.</b> The host type already
    /// knows what it derives from; asking whoever registers it to say so again is a second place to get
    /// it wrong. Bases that were never registered are skipped rather than named, because a script
    /// cannot see them — a control whose base is internal still derives from <c>Widget</c> as far as
    /// anybody scripting is concerned, and that is the honest thing to write.
    /// </remarks>
    public string? Base
    {
        get
        {
            for (Type? at = Target.BaseType; at is not null; at = at.BaseType)
            {
                if (_registry.Names(at) is { } named)
                {
                    return named;
                }
            }

            return null;
        }
    }

    internal ForeignEntry(ForeignRegistry registry, Type target, string name, string module)
    {
        _registry = registry;
        Target = target;
        Name = name;
        Module = module;
    }

    /// <summary>A property a script can read.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="type">What it is.</param>
    /// <param name="read">What reading it does.</param>
    /// <returns>This, so members chain.</returns>
    public ForeignEntry Get(string member, Type type, Func<object, Value> read)
    {
        ArgumentNullException.ThrowIfNull(read);

        // One argument, the receiver — the setter of the same property takes two, which is the only
        // thing telling them apart.
        _members.Add(new Member(member, type, [], 1, (_, a) =>
            read(Self(a, member)))
        {
            IsProperty = true,
        });

        return this;
    }

    /// <summary>A property a script can write.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="type">What it is.</param>
    /// <param name="write">What writing it does.</param>
    /// <returns>This, so members chain.</returns>
    public ForeignEntry Set(string member, Type type, Action<object, Value> write)
    {
        ArgumentNullException.ThrowIfNull(write);

        _members.Add(new Member(member, type, [type], 2, (_, a) =>
        {
            write(Self(a, member), At(a, 1));
            return default;
        })
        {
            IsProperty = true,
            IsSetter = true,
        });

        return this;
    }

    /// <summary>A method called on an instance.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="returns">What it hands back.</param>
    /// <param name="takes">What it takes.</param>
    /// <param name="body">What it does.</param>
    /// <returns>This, so members chain.</returns>
    /// <param name="names">
    /// What the parameters are called. Only the generated declaration reads them, and that is what
    /// somebody writing a script against this will be looking at.
    /// </param>
    public ForeignEntry Method(
        string member,
        Type returns,
        Type[] takes,
        Func<object, Value[], Value> body,
        params string[] names)
    {
        ArgumentNullException.ThrowIfNull(takes);
        ArgumentNullException.ThrowIfNull(body);

        _members.Add(new Member(member, returns, takes, takes.Length + 1, (_, a) =>
            body(Self(a, member), a[1..]))
        {
            Names = names,
        });

        return this;
    }

    /// <summary>A method called on the type.</summary>
    /// <param name="member">Its name.</param>
    /// <param name="returns">What it hands back.</param>
    /// <param name="takes">What it takes.</param>
    /// <param name="body">What it does.</param>
    /// <returns>This, so members chain.</returns>
    /// <param name="names">What the parameters are called, for the generated declaration.</param>
    public ForeignEntry Static(
        string member,
        Type returns,
        Type[] takes,
        Func<Value[], Value> body,
        params string[] names)
    {
        ArgumentNullException.ThrowIfNull(takes);
        ArgumentNullException.ThrowIfNull(body);

        _members.Add(new Member(member, returns, takes, takes.Length, (_, a) => body(a))
        {
            IsStatic = true,
            Names = names,
        });

        return this;
    }

    internal void BindTo(HostFunctions host)
    {
        string qualified = Module + "." + Name;
        foreach (Member member in _members)
        {
            // Getters, setters and instance methods (given a copy) never keep the argument array: Forge lends them one
            if (member.IsStatic) host.Bind(qualified + "." + member.Name, member.Arity, member.Body);
            else host.BindBorrowed(qualified + "." + member.Name, member.Arity, member.Body);
        }
    }

    internal void Declare(StringBuilder text)
    {
        text.Append("    public ").Append(Kind).Append(' ').Append(Name);

        // Inheritance, so a script may hand a Label to something that takes a Widget. Without this the
        // registrations would say two types are unrelated when the host knows they are not, and every
        // call taking a base would be refused at compile time.
        if (Base is { } based)
        {
            text.Append(" extends ").Append(based);
        }

        text.AppendLine().AppendLine("    {");

        // A property is one declaration however many accessors it has, so the getters lead and a
        // setter of the same name folds into the one already written.
        var written = new HashSet<string>(StringComparer.Ordinal);
        foreach (Member member in _members.Where(m => m.IsProperty && !m.IsSetter))
        {
            bool settable = _members.Exists(m => m.IsSetter && m.Name == member.Name);
            text.Append("        public extern ").Append(member.Name).Append(": ").Append(_registry.Spell(member.Returns))
                .Append(" { public get;")
                .Append(settable ? " public set;" : string.Empty).AppendLine(" }");
            written.Add(member.Name);
        }

        foreach (Member member in _members)
        {
            if (member.IsSetter || written.Contains(member.Name))
            {
                continue;
            }

            text.Append("        public extern ").Append(member.IsStatic ? "static " : string.Empty)
                .Append("function ").Append(member.Name).Append('(');

            for (int i = 0; i < member.Takes.Length; i++)
            {
                text.Append(i > 0 ? ", " : string.Empty)
                    .Append(i < member.Names.Length
                        ? member.Names[i]
                        : "a" + i.ToString(CultureInfo.InvariantCulture))
                    .Append(": ")
                    .Append(_registry.Spell(member.Takes[i]));
            }

            text.Append("): ").Append(_registry.Spell(member.Returns)).AppendLine(";");
        }

        text.AppendLine("    }").AppendLine();
    }

    // The object a member is used on: through a null it is the script's NullReferenceException, as a script object's is
    private static object Self(Value[] arguments, string member)
        => arguments.Length > 0 && arguments[0].Object is ScriptForeign { Target: { } target } ? target
            : throw new NullReferenceException($"'{member}' was used through a null");

    private static Value At(Value[] arguments, int index)
        => (uint)index < (uint)arguments.Length ? arguments[index] : default;

    private sealed class Member
    {
        public string Name { get; }

        public Type Returns { get; }

        public Type[] Takes { get; }

        public int Arity { get; }

        public HostFunction Body { get; }

        public bool IsStatic { get; init; }

        public bool IsSetter { get; init; }

        public bool IsProperty { get; init; }

        public string[] Names { get; init; } = [];

        public Member(string name, Type returns, Type[] takes, int arity, HostFunction body)
        {
            Name = name;
            Returns = returns;
            Takes = takes;
            Arity = arity;
            Body = body;
        }
    }
}
