namespace ASL.Tests.Unit;

using ASL.Forge;

[Collection("Limits")]
public sealed unsafe class SweeperLargeAllocationTests
{
    [Theory]
    [InlineData(2048, 2048)]
    [InlineData(2056, 2176)]
    [InlineData(65528, 65536)]
    [InlineData(65536, 65536)]
    [InlineData(65544, 69632)]
    [InlineData(65552, 69632)]
    [InlineData(69632, 69632)]
    [InlineData(69640, 73728)]
    [InlineData(16777208, 16777216)]
    [InlineData(16777216, 16777216)]
    [InlineData(16777224, 16777224)]
    public void HeadersAndPowerOfTwoBoundariesUseBoundedRoom(long bytes, long expected)
        => Assert.Equal(expected, Sweeper.LargeRoom(bytes));

    [Fact]
    public void EveryWordSizedRequestFitsWithLessThanOneSixteenthSlack()
    {
        long previous = 0;
        for (long bytes = 2056; bytes <= 16L << 20; bytes += 8)
        {
            long room = Sweeper.LargeRoom(bytes);
            Assert.True(room >= bytes && room >= previous);
            Assert.True(room - bytes < bytes / 16);
            Assert.Equal(0, room & 7);
            previous = room;
        }
    }

    [Fact]
    public void CachedBlocksAreZeroedWhenRequestedSizesShrinkThenGrow()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        Sweeper.Collect(null);
        // An earlier test can have filled the bounded cache. Consume one existing room in that
        // case, guaranteeing space to return it; a fresh process uses the chunk array's bucket.
        long room = Sweeper.LargestCachedLargeRoom is > 0 and var cached ? cached : 69632;
        long smaller = room - 8;
        Assert.Equal(room, Sweeper.LargeRoom(smaller));
        try
        {
            ulong* first = Allocate(room);
            new Span<byte>(first + 1, (int)room - 8).Fill(0xA5);
            Sweeper.Collect(null);

            ulong* second = Allocate(smaller);
            Assert.Equal((nint)first, (nint)second);
            AssertZero(second, smaller);
            new Span<byte>(second + 1, (int)smaller - 8).Fill(0x5A);
            Sweeper.Collect(null);

            ulong* third = Allocate(room);
            Assert.Equal((nint)first, (nint)third);
            AssertZero(third, room);
        }
        finally
        {
            Sweeper.Collect(null);
        }
    }

    [Fact]
    public void LimitsAndLiveAccountingUseRequestedBytesRatherThanBucketRoom()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        const long bytes = 65552;
        long previousLimit = ForgeLimits.HeapLimit;
        int root = -1;
        Sweeper.Collect(null);
        long live = Sweeper.Live;
        long allocated = Sweeper.Allocated;
        try
        {
            ForgeLimits.HeapLimit = live + bytes;
            ulong* block = Allocate(bytes);
            root = ForgeRoots.Hold(block);
            Assert.Equal(bytes, Sweeper.Allocated - allocated);
            Sweeper.Collect(null);
            Assert.Equal(live + bytes, Sweeper.Live);
            Assert.Equal(ASLLimit.Memory, Assert.Throws<ASLLimitException>(() => Allocate(bytes)).Limit);
        }
        finally
        {
            ForgeLimits.HeapLimit = previousLimit;
            if (root >= 0) ForgeRoots.Release(root);
            Sweeper.Collect(null);
        }
    }

    private static ulong* Allocate(long bytes)
        => Sweeper.Allocate(null, bytes / 8, Sweeper.Header(Sweeper.KindArray, 1));

    private static void AssertZero(ulong* block, long bytes)
    {
        // The collector writes only the first header word. Every other requested byte starts zero.
        Assert.True(new ReadOnlySpan<byte>(block + 1, (int)bytes - 8).IndexOfAnyExcept((byte)0) < 0);
    }
}
