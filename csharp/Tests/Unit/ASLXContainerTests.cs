namespace ASL.Tests.Unit;

using System.Buffers.Binary;
using ASL.Image;

/// <summary>Structural checks on the same fixture and deterministic mutations as Rust's aslx_container tests.</summary>
public class ASLXContainerTests
{
    private const int EntrySize = 12;
    private static readonly byte[] Image = File.ReadAllBytes(Path.Combine(AppContext.BaseDirectory, "fixtures", "empty.aslx"));

    [Fact]
    public void DirectoryMutationsAreRefused()
    {
        Assert.Empty(ASLX.Check(Image));
        int count = BinaryPrimitives.ReadInt32LittleEndian(Image.AsSpan(12));
        Assert.Equal(10, count); // All section IDs are present, in order, including DEBUG.

        // Cover every ID, offset and length. Any change to one word breaks the contiguous directory.
        uint state = 0x41534C58;
        for (int at = ASLXFormat.HeaderSize; at < ASLXFormat.HeaderSize + count * EntrySize; at += 4)
        {
            uint value = BinaryPrimitives.ReadUInt32LittleEndian(Image.AsSpan(at));
            for (int i = 0; i < 20; i++)
            {
                state = unchecked(state * 1664525 + 1013904223);
                uint replacement = i switch
                {
                    0 => 0,
                    1 => value - 1,
                    2 => value + 1,
                    3 => uint.MaxValue,
                    _ => value ^ (state | 1),
                };
                byte[] image = (byte[])Image.Clone();
                BinaryPrimitives.WriteUInt32LittleEndian(image.AsSpan(at), replacement);
                Refused(image, "section", $"directory byte {at}, value {replacement}");
            }
        }
    }

    [Fact]
    public void HeaderAndDirectoryMustAgree()
    {
        byte[] flags = (byte[])Image.Clone();
        flags[10] ^= (byte)ASLXFormat.FlagDebug;
        Refused(flags, "DEBUG", "debug flag cleared");

        byte[] count = (byte[])Image.Clone();
        BinaryPrimitives.WriteUInt32LittleEndian(count.AsSpan(12), uint.MaxValue);
        Refused(count, "directory", "section count");

        byte[] trailing = [.. Image, 0];
        Refused(trailing, "after the last section", "trailing byte");
    }

    [Fact]
    public void StringCountMustUseCanonicalEncoding()
    {
        int strings = BinaryPrimitives.ReadInt32LittleEndian(Image.AsSpan(ASLXFormat.HeaderSize + EntrySize + 4));
        for (int length = 2; length <= 10; length++)
        {
            byte[] image = (byte[])Image.Clone();
            image.AsSpan(strings, length - 1).Fill(0x80);
            image[strings + length - 1] = 0;
            Refused(image, "overlong", $"string count encoded in {length} bytes");
        }

        byte[] overflow = (byte[])Image.Clone();
        overflow.AsSpan(strings, 9).Fill(0x80);
        overflow[strings + 9] = 2;
        Refused(overflow, "64 bits", "overflowing string count");
    }

    private static void Refused(byte[] image, string reason, string description)
    {
        // Reach the structural checks with a valid checksum. Check never runs initializers.
        ASLXCodec.ContentHash(image, image.AsSpan(48, 32));
        IReadOnlyList<string> problems = ASLX.Check(image);
        Assert.True(problems.Count == 1 && problems[0].Contains(reason, StringComparison.Ordinal),
            $"{description} expected '{reason}', got [{string.Join(", ", problems)}]");
    }
}
