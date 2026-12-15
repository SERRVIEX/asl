#nullable enable
using System;
using System.Buffers.Binary;
using System.Collections.Concurrent;
using System.Globalization;
using System.Security.Cryptography;
using System.Collections.Generic;

namespace ASL.Forge;

using ASL.Runtime;
using ASL.Semantics;

/// <summary>System's externs: <c>Guid</c>, <c>Random</c>, <c>Platform</c>, and the runtime's own (a style's sameness, the
/// event loop's wake).</summary>
internal static unsafe partial class ForgeLibrary
{
    // ---- Multicast -------------------------------------------------------------------------------------
    //
    // What a function was made on (a delegate block's [1]: the object of `hud.onHp`, a closure's captures, a joined
    // function's Multicast), null for anything else. B is the function.
    private static ForgeInstruction* MulticastTargetOf(ForgeInstruction* ip, ulong* f)
    {
        var value = (ulong*)f[ip->B];
        f[ip->A] = value != null && Sweeper.KindOf(*value) == Sweeper.KindDelegate ? value[1] : 0UL;
        return ip + 1;
    }

    // ---- Random ---------------------------------------------------------------------------------------
    //
    // splitmix64, its state the script object's own `state` field: a seed gives the same sequence it always did,
    // two generators never interfere, and nothing has to be freed. B is the generator.

    private const long Gamma = unchecked((long)0x9E3779B97F4A7C15UL);
    private const double TwoToMinus53 = 0.00000000000000011102230246251565;
    private const double Tau = 6.28318530717958647692;

    // Where a generator's `state` sits, by its class (a class extending Random has its own layout)
    private static readonly ConcurrentDictionary<int, int> StateSlots = new();

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> SystemNamed(string name) => name switch
    {
        "System.Guid.text" => &GuidText,
        "System.Guid.randomHigh" => &GuidRandomHigh,
        "System.Guid.randomLow" => &GuidRandomLow,
        "System.Guid.timeHigh" => &GuidTimeHigh,

        "System.Random.nextLong" => &RandomNextLong,
        "System.Random.nextInt" => &RandomNextInt,
        "System.Random.nextDouble" => &RandomNextDouble,
        "System.Random.value" => &RandomValue,
        "System.Random.nextBool" => &RandomNextBool,
        "System.Random.nextByte" => &RandomNextByte,
        "System.Random.range(ii)i" => &RandomRangeInt,
        "System.Random.range(ll)l" => &RandomRangeLong,
        "System.Random.range(ff)f" => &RandomRangeFloat,
        "System.Random.range(dd)d" => &RandomRangeDouble,
        "System.Random.chance" => &RandomChance,
        "System.Random.gaussian" => &RandomGaussian,
        "System.Random.nextChar" => &RandomNextChar,
        "System.Random.nextString" => &RandomNextString,
        "System.Random.fill" => &RandomFill,

        "System.Platform.unixMilliseconds" => &PlatformUnixMilliseconds,
        "System.Arrays.sortItems" or "System.Collections.Sorting.sortItems" => &ForgeSorting.SortItems,
        "System.Collections.Copying.copyItems" => &ForgeBulk.CopyItems,
        "System.Collections.Sorting.orderOf" => &ForgeSorting.OrderOf,
        "System.Platform.randomBits" => &PlatformRandomBits,
        "React.Commit.sameValues" => &ForgeJSONObjects.Same,
        "React.Commit.changes" => &ForgeStyleChanges.Changes,
        "React.Commit.bitsOf" => &SharedBits,
        "System.EventLoop.wake" => &ForgeEventLoop.Wake,
        "System.Multicasts.targetOf" => &MulticastTargetOf,
        _ => null,
    };

    // ---- Guid -----------------------------------------------------------------------------------------

    // 8-4-4-4-12 lowercase hex of the two halves, most significant digit first
    private static ForgeInstruction* GuidText(ForgeInstruction* ip, ulong* f)
    {
        string high = f[ip->B].ToString("x16", CultureInfo.InvariantCulture);
        string low = f[ip->C].ToString("x16", CultureInfo.InvariantCulture);
        return Answer(ip, f, $"{high[..8]}-{high[8..12]}-{high[12..]}-{low[..4]}-{low[4..]}");
    }

    // Sixty-four of the platform's cryptographic random bits
    private static long SecureLong()
    {
        Span<byte> bytes = stackalloc byte[8];
        RandomNumberGenerator.Fill(bytes);
        return BinaryPrimitives.ReadInt64LittleEndian(bytes);
    }

    // Random, its version in bits 12..15
    private static ForgeInstruction* GuidRandomHigh(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, (SecureLong() & ~(0xFL << 12)) | (((long)f[ip->B] & 0xF) << 12));

    // Random, its top two bits RFC 9562's variant, 10
    private static ForgeInstruction* GuidRandomLow(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, (SecureLong() & 0x3FFFFFFFFFFFFFFF) | unchecked((long)0x8000000000000000));

    // 48 bits of Unix milliseconds, version 7, then 12 random bits
    private static ForgeInstruction* GuidTimeHigh(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, (DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() << 16) | 0x7000 | (SecureLong() & 0xFFF));

    private static long* State(ulong* generator)
    {
        int id = (int)(*generator & 0xFFFFFFFF);
        int slot = StateSlots.GetOrAdd(id, static id =>
        {
            TypeSymbol type = ForgeTypes.TypeOf(id);
            var field = (FieldSymbol)type.Lookup("state")[0];
            return RuntimeLayout.IndexOf(type, field);
        });
        return (long*)(generator + 1 + slot);
    }

    // SplitMix64's finaliser: the state's bits avalanched
    private static long Mixed(long state)
    {
        ulong z = unchecked((ulong)state);
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9UL;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EBUL;
        return unchecked((long)(z ^ (z >> 31)));
    }

    // 64 fresh bits: the state advanced by the constant, then mixed (seed 0 gives 0xe220a8397b1dcdaf first, as
    // splitmix64 does everywhere)
    private static long Next(long* state)
    {
        *state = unchecked(*state + Gamma);
        return Mixed(*state);
    }

    // [0, 1): the top 53 bits, every bit a double holds
    private static double NextDouble(long* state) => (double)(long)((ulong)Next(state) >> 11) * TwoToMinus53;

    // [min, max): an empty or backwards range is min. The span in long, so a range wider than an int holds (the whole
    // of int's) spreads over all of it
    private static int RangeInt(long* state, int min, int max)
    {
        if (max <= min)
        {
            return min;
        }

        long span = (long)max - min;
        return (int)(min + ((Next(state) & long.MaxValue) % span));
    }

    // [min, max) of longs; a range wider than a long holds is taken as the unsigned span it is
    private static long RangeLong(long* state, long min, long max)
    {
        if (max <= min)
        {
            return min;
        }

        long span = unchecked(max - min);
        return span > 0
            ? min + ((Next(state) & long.MaxValue) % span)
            : unchecked(min + (long)((ulong)Next(state) % (ulong)span));
    }

    // The generator's state, or null for no generator
    private static long* StateOf(ulong* f, int word)
    {
        ulong* generator = Ref(f, word);
        return generator == null ? null : State(generator);
    }

    private static ForgeInstruction* RandomNextLong(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, Next(state));
    }

    // The whole 32-bit range, negatives included
    private static ForgeInstruction* RandomNextInt(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, (long)(int)Next(state));
    }

    private static ForgeInstruction* RandomNextDouble(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, NextDouble(state));
    }

    private static ForgeInstruction* RandomValue(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : AnswerFloat(ip, f, (float)NextDouble(state));
    }

    private static ForgeInstruction* RandomNextBool(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, (Next(state) & 1) == 1);
    }

    private static ForgeInstruction* RandomNextByte(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, Next(state) & 255);
    }

    private static ForgeInstruction* RandomRangeInt(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, (long)RangeInt(state, (int)(long)f[ip->C], (int)(long)f[ip->D]));
    }

    private static ForgeInstruction* RandomRangeLong(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        if (state == null)
        {
            return NoObject(ip, f);
        }

        return Answer(ip, f, RangeLong(state, (long)f[ip->C], (long)f[ip->D]));
    }

    // [min, max]: the upper bound included, as a float range's is
    private static ForgeInstruction* RandomRangeFloat(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        if (state == null)
        {
            return NoObject(ip, f);
        }

        float min = Single(f, ip->C), max = Single(f, ip->D);
        return AnswerFloat(ip, f, min + ((float)NextDouble(state) * (max - min)));
    }

    private static ForgeInstruction* RandomRangeDouble(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        if (state == null)
        {
            return NoObject(ip, f);
        }

        double min = Real(f, ip->C), max = Real(f, ip->D);
        return Answer(ip, f, min + (NextDouble(state) * (max - min)));
    }

    // True this often: chance(0) never, chance(1) always
    private static ForgeInstruction* RandomChance(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, NextDouble(state) < Single(f, ip->C));
    }

    // Bell-shaped: Box-Muller, one of the two it makes kept
    private static ForgeInstruction* RandomGaussian(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        if (state == null)
        {
            return NoObject(ip, f);
        }

        float mean = Single(f, ip->C), deviation = Single(f, ip->D);
        double u = 1 - NextDouble(state);
        double v = NextDouble(state);
        double radius = Math.Sqrt(-2 * Math.Log(u));
        return AnswerFloat(ip, f, mean + (deviation * (float)(radius * Math.Cos(v * Tau))));
    }

    // One of the alphabet's code points; a space when there are none
    private static int NextChar(long* state, int[] alphabet) => alphabet.Length == 0 ? ' ' : alphabet[RangeInt(state, 0, alphabet.Length)];

    private static ForgeInstruction* RandomNextChar(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        return state == null ? NoObject(ip, f) : Answer(ip, f, (long)NextChar(state, CodePoints(ForgeStrings.Span(Ref(f, ip->C)))));
    }

    private static ForgeInstruction* RandomNextString(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        if (state == null)
        {
            return NoObject(ip, f);
        }

        long length = (long)f[ip->C];
        int[] alphabet = CodePoints(ForgeStrings.Span(Ref(f, ip->D)));
        var made = new List<int>();
        for (long i = 0; i < length; i++)
        {
            made.Add(NextChar(state, alphabet));
        }

        return Answer(ip, f, TextOf(made.ToArray()));
    }

    // A whole buffer in one call: eight bytes from each of the generator's numbers, low byte first, so the sequence
    // goes on from where the buffer left it
    private static ForgeInstruction* RandomFill(ForgeInstruction* ip, ulong* f)
    {
        long* state = StateOf(f, ip->B);
        if (state == null)
        {
            return NoObject(ip, f);
        }

        ulong* buffer = Ref(f, ip->C);
        if (buffer != null)
        {
            var bytes = new Span<byte>((byte*)(buffer + 2), (int)buffer[1]);
            for (int i = 0; i < bytes.Length; i += 8)
            {
                ulong bits = (ulong)Next(state);
                for (int k = 0; k < 8 && i + k < bytes.Length; k++)
                {
                    bytes[i + k] = (byte)(bits >> (8 * k));
                }
            }
        }

        return ip + 1;
    }
    // ---- Platform -------------------------------------------------------------------------------------

    private static ForgeInstruction* PlatformUnixMilliseconds(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, DateTimeOffset.UtcNow.ToUnixTimeMilliseconds());

    // A seed, not a sequence
    private static ForgeInstruction* PlatformRandomBits(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, System.Random.Shared.NextInt64());
}
