namespace ASL.Tests.Unit;

using ASL.Forge;

[Collection("Limits")]
public sealed unsafe class ForgeEventLoopStorageTests
{
    private static int _drained;

    [Fact]
    public void ForgettingAndCheckingUnregisteredOwnersNeverAllocatesPages()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        int before = ForgeEventLoop.AllocatedPages;
        for (int owner = 0; owner <= ForgeLimits.MostOwners; owner++)
        {
            ForgeEventLoop.Forget(owner);
            Assert.False(ForgeEventLoop.Waiting(owner));
            ForgeEventLoop.Drain(owner);
        }
        Assert.Equal(before, ForgeEventLoop.AllocatedPages);
    }

    [Theory]
    [InlineData(0, 1)]
    [InlineData(255, 256)]
    [InlineData(65534, 65535)]
    public void OwnerWakeAndRegistrationAreIndependentAcrossPages(int first, int second)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        ForgeCallee drain = default;
        int before = ForgeEventLoop.AllocatedPages;
        try
        {
            ForgeEventLoop.Forget(first);
            ForgeEventLoop.Forget(second);
            Wake(first);
            Assert.False(ForgeEventLoop.Waiting(first));
            ForgeEventLoop.Register(first, &drain);
            Assert.False(ForgeEventLoop.Waiting(first)); // Registration resets an earlier wake.
            ForgeEventLoop.Register(second, &drain);
            Wake(first);
            Assert.True(ForgeEventLoop.Waiting(first));
            Assert.False(ForgeEventLoop.Waiting(second));
            Wake(second);
            ForgeEventLoop.Forget(first);
            Assert.False(ForgeEventLoop.Waiting(first));
            Assert.True(ForgeEventLoop.Waiting(second));

            ForgeEventLoop.Register(first, &drain); // The same owner now belongs to another script.
            Assert.False(ForgeEventLoop.Waiting(first));
            Wake(first);
            Assert.True(ForgeEventLoop.Waiting(first));
            Assert.InRange(ForgeEventLoop.AllocatedPages - before, 0, 2);
        }
        finally
        {
            ForgeEventLoop.Forget(first);
            ForgeEventLoop.Forget(second);
        }
    }

    [Fact]
    public void DrainingExecutesNewlyQueuedWorkAndAReusedOwnerStartsAsleep()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        int owner = ForgeLimits.Take(0, TimeSpan.Zero);
        ForgeInstruction instruction = new() { Handler = &RewakeOnce };
        ForgeCallee drain = new() { Owner = owner, Code = &instruction, FrameWords = ForgeStack.FirstParameter };
        try
        {
            _drained = 0;
            ForgeEventLoop.Register(owner, &drain);
            Wake(owner);
            ForgeEventLoop.Drain(owner);
            Assert.Equal(2, _drained);
            Assert.False(ForgeEventLoop.Waiting(owner));
            ForgeEventLoop.Drain(owner);
            Assert.Equal(2, _drained);

            Wake(owner);
            ForgeEventLoop.Forget(owner);
            ForgeLimits.Give(owner);
            int reused = ForgeLimits.Take(0, TimeSpan.Zero);
            Assert.Equal(owner, reused);
            ForgeEventLoop.Register(reused, &drain);
            Assert.False(ForgeEventLoop.Waiting(reused));
        }
        finally
        {
            ForgeEventLoop.Forget(owner);
            ForgeLimits.Give(owner);
        }
    }

    private static void Wake(int owner)
    {
        ForgeCallee callee = new() { Owner = owner };
        ulong* frame = stackalloc ulong[ForgeStack.FirstParameter];
        frame[ForgeStack.CalleeWord] = (ulong)&callee;
        ForgeInstruction instruction = default;
        Assert.Equal((nint)(&instruction + 1), (nint)ForgeEventLoop.Wake(&instruction, frame));
    }

    private static ForgeInstruction* RewakeOnce(ForgeInstruction* instruction, ulong* frame)
    {
        if (++_drained == 1) ForgeEventLoop.Wake(instruction, frame);
        return null;
    }
}
