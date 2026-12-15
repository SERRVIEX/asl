#nullable enable
using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Numerics;
using System.Security.Cryptography;

namespace ASL.Forge;

/// <summary>Security's externs: <c>Bytes</c>, <c>CRC32</c>, <c>MD5</c>, <c>SHA1</c>, <c>SHA256</c>.</summary>
internal static unsafe partial class ForgeLibrary
{
    private static readonly uint[] CrcTable = MakeCrcTable();

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> SecurityNamed(string name) => name switch
    {
        "System.Security.Bytes.utf8" => &BytesUtf8,
        "System.Security.Bytes.hex" => &BytesHex,
        "System.Security.Bytes.shift" => &BytesShift,
        "System.Security.Bytes.rotate" => &BytesRotate,
        "System.Security.CRC32.ofBytes" => &Crc32OfBytes,
        "System.Security.CRC32.ofText" => &Crc32OfText,
        "System.Security.CRC32.hexOfText" => &Crc32HexOfText,
        "System.Security.MD5.ofBytes" => &Md5OfBytes,
        "System.Security.MD5.ofText" => &Md5OfText,
        "System.Security.SHA1.ofBytes" => &Sha1OfBytes,
        "System.Security.SHA1.ofText" => &Sha1OfText,
        "System.Security.SHA256.ofBytes" => &Sha256OfBytes,
        "System.Security.SHA256.ofText" => &Sha256OfText,
        _ => null,
    };

    // UTF-8 of each code point, a lone surrogate as the three bytes of its own value (the script's own UTF-8)
    private static byte[] Utf8(ReadOnlySpan<char> units)
    {
        var bytes = new List<byte>(units.Length);
        foreach (int c in CodePoints(units))
        {
            if (c < 0x80)
            {
                bytes.Add((byte)c);
            }
            else if (c < 0x800)
            {
                bytes.Add((byte)(0xC0 | (c >> 6)));
                bytes.Add((byte)(0x80 | (c & 0x3F)));
            }
            else if (c < 0x10000)
            {
                bytes.Add((byte)(0xE0 | (c >> 12)));
                bytes.Add((byte)(0x80 | ((c >> 6) & 0x3F)));
                bytes.Add((byte)(0x80 | (c & 0x3F)));
            }
            else
            {
                bytes.Add((byte)(0xF0 | (c >> 18)));
                bytes.Add((byte)(0x80 | ((c >> 12) & 0x3F)));
                bytes.Add((byte)(0x80 | ((c >> 6) & 0x3F)));
                bytes.Add((byte)(0x80 | (c & 0x3F)));
            }
        }

        return [.. bytes];
    }

    private static string Hex(ReadOnlySpan<byte> bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    private static ForgeInstruction* BytesUtf8(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, (ulong)NewBytes(f, Utf8(ForgeStrings.Span(text))));
    }

    // An int's four bytes as hex, the high byte first or the low byte first
    private static ForgeInstruction* BytesHex(ForgeInstruction* ip, ulong* f)
    {
        Span<byte> bytes = stackalloc byte[4];
        int value = (int)(long)f[ip->B];
        if (f[ip->C] != 0)
        {
            BinaryPrimitives.WriteInt32BigEndian(bytes, value);
        }
        else
        {
            BinaryPrimitives.WriteInt32LittleEndian(bytes, value);
        }

        return Answer(ip, f, Hex(bytes));
    }

    // Right shift with no sign; by 0 is the value itself
    private static ForgeInstruction* BytesShift(ForgeInstruction* ip, ulong* f)
    {
        int value = (int)(long)f[ip->B];
        int by = (int)(long)f[ip->C];
        return Answer(ip, f, (long)(by == 0 ? value : (int)((uint)value >> by)));
    }

    // Left rotation
    private static ForgeInstruction* BytesRotate(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, (long)(int)BitOperations.RotateLeft((uint)(int)(long)f[ip->B], (int)(long)f[ip->C]));

    // The reversed polynomial, which is what makes this the CRC zip, png and gzip mean
    private static uint[] MakeCrcTable()
    {
        var table = new uint[256];
        for (uint i = 0; i < 256; i++)
        {
            uint c = i;
            for (int bit = 0; bit < 8; bit++)
            {
                c = (c & 1) != 0 ? 0xEDB88320 ^ (c >> 1) : c >> 1;
            }

            table[i] = c;
        }

        return table;
    }

    private static int Crc32(ReadOnlySpan<byte> bytes)
    {
        uint crc = 0xFFFFFFFF;
        foreach (byte b in bytes)
        {
            crc = CrcTable[(crc ^ b) & 0xFF] ^ (crc >> 8);
        }

        return (int)(crc ^ 0xFFFFFFFF);
    }

    private static ForgeInstruction* Crc32OfBytes(ForgeInstruction* ip, ulong* f)
    {
        ulong* array = Ref(f, ip->B);
        return array == null ? NoArray(ip, f) : Answer(ip, f, (long)Crc32(Bytes(array)));
    }

    private static ForgeInstruction* Crc32OfText(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, (long)Crc32(Utf8(ForgeStrings.Span(text))));
    }

    private static ForgeInstruction* Crc32HexOfText(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        if (text == null)
        {
            return NoString(ip, f);
        }

        Span<byte> bytes = stackalloc byte[4];
        BinaryPrimitives.WriteInt32BigEndian(bytes, Crc32(Utf8(ForgeStrings.Span(text))));
        return Answer(ip, f, Hex(bytes));
    }

    // A digest as the library's words: SHA's big-endian, MD5's little-endian
    private static ForgeInstruction* Words(ForgeInstruction* ip, ulong* f, ReadOnlySpan<byte> digest, bool bigEndian)
    {
        Span<int> words = stackalloc int[digest.Length / 4];
        for (int i = 0; i < words.Length; i++)
        {
            ReadOnlySpan<byte> four = digest.Slice(i * 4, 4);
            words[i] = bigEndian ? BinaryPrimitives.ReadInt32BigEndian(four) : BinaryPrimitives.ReadInt32LittleEndian(four);
        }

        return Answer(ip, f, (ulong)NewInts(f, words));
    }

    private static ForgeInstruction* Md5OfBytes(ForgeInstruction* ip, ulong* f)
    {
        ulong* array = Ref(f, ip->B);
        return array == null ? NoArray(ip, f) : Words(ip, f, MD5.HashData(Bytes(array)), bigEndian: false);
    }

    private static ForgeInstruction* Md5OfText(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, Hex(MD5.HashData(Utf8(ForgeStrings.Span(text)))));
    }

    private static ForgeInstruction* Sha1OfBytes(ForgeInstruction* ip, ulong* f)
    {
        ulong* array = Ref(f, ip->B);
        return array == null ? NoArray(ip, f) : Words(ip, f, SHA1.HashData(Bytes(array)), bigEndian: true);
    }

    private static ForgeInstruction* Sha1OfText(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, Hex(SHA1.HashData(Utf8(ForgeStrings.Span(text)))));
    }

    private static ForgeInstruction* Sha256OfBytes(ForgeInstruction* ip, ulong* f)
    {
        ulong* array = Ref(f, ip->B);
        return array == null ? NoArray(ip, f) : Words(ip, f, SHA256.HashData(Bytes(array)), bigEndian: true);
    }

    private static ForgeInstruction* Sha256OfText(ForgeInstruction* ip, ulong* f)
    {
        ulong* text = Ref(f, ip->B);
        return text == null ? NoString(ip, f) : Answer(ip, f, Hex(SHA256.HashData(Utf8(ForgeStrings.Span(text)))));
    }
}
