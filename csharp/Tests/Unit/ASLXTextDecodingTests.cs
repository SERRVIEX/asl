namespace ASL.Tests.Unit;

using ASL.Image;

public class ASLXTextDecodingTests
{
    [Fact]
    public void AllAsciiBytesIncludingNullArePreserved()
    {
        byte[] bytes = Enumerable.Range(0, 128).Select(value => (byte)value).ToArray();
        string expected = new(bytes.Select(value => (char)value).ToArray());
        Assert.Equal(expected, WTF8.Decode(bytes));
        Assert.Equal(string.Empty, WTF8.Decode([]));
    }

    [Theory]
    [InlineData("names/caf\u00e9/\u6c34")]
    [InlineData("ascii\ud83d\ude00tail")]
    public void NonAsciiKeepsItsWtf8Semantics(string text)
        => Assert.Equal(text, WTF8.Decode(WTF8.Encode(text)));

    [Theory]
    [InlineData(0xd800)]
    [InlineData(0xdc00)]
    public void UnpairedSurrogatesAreNotReplaced(int codeUnit)
    {
        // Construct at runtime: custom-attribute strings cannot preserve lone surrogates.
        string text = "prefix" + (char)codeUnit + "suffix";
        Assert.Equal(text, WTF8.Decode(WTF8.Encode(text)));
    }

    [Theory]
    [InlineData(new byte[] { 0x61, 0x80 })]
    [InlineData(new byte[] { 0x61, 0xc0, 0x80 })]
    [InlineData(new byte[] { 0x61, 0xe2, 0x82 })]
    [InlineData(new byte[] { 0xed, 0xa0, 0x80, 0xed, 0xb0, 0x80 })]
    public void AnAsciiPrefixDoesNotHideInvalidTrailingEncoding(byte[] bytes)
        => Assert.Null(WTF8.Decode(bytes));
}
