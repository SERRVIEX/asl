namespace ASL.Tests.Unit;

using ASL.Forge;

[Collection("Limits")]
public sealed class ForgeOwnerStorageTests
{
    [Fact]
    public void AccountingStaysIndependentAcrossOwnerPages()
    {
        WithOwners(600, owners =>
        {
            Assert.True(owners.Select(owner => owner >> 8).Distinct().Count() >= 3);
            for (int i = 0; i < owners.Length; i++)
            {
                ForgeLimits.Kept(owners[i], i + 1);
                ForgeLimits.Spent(owners[i], 2 * i);
            }

            for (int i = 0; i < owners.Length; i++)
            {
                Assert.Equal(i + 1, ForgeLimits.LiveOf(owners[i]));
                Assert.Equal(4096 - (3 * i + 1), ForgeLimits.RoomOf(owners[i]));
            }

            ForgeLimits.Recount();
            foreach (int owner in owners)
            {
                Assert.Equal(0, ForgeLimits.LiveOf(owner));
                Assert.Equal(4096, ForgeLimits.RoomOf(owner));
            }
        });
    }

    [Fact]
    public void CancellationCrossesPagesForBothTheCallerAndCallee()
    {
        WithOwners(300, owners =>
        {
            int caller = owners[0];
            int callee = owners.First(owner => (owner >> 8) != (caller >> 8));
            Task.Run(() => ForgeLimits.Cancel(caller)).GetAwaiter().GetResult();
            Assert.Equal(ASLLimit.Cancelled, Assert.Throws<ASLLimitException>(() => Tick(callee, caller)).Limit);
            Tick(callee, caller);
            Task.Run(() => ForgeLimits.Cancel(callee)).GetAwaiter().GetResult();
            Assert.Equal(ASLLimit.Cancelled, Assert.Throws<ASLLimitException>(() => Tick(callee, caller)).Limit);
            Tick(callee, caller);
        });
    }

    [Fact]
    public unsafe void AReusedOwnerHasFreshLimitsAccountingAndCancellation()
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        int owner = ForgeLimits.Take(4096, TimeSpan.FromSeconds(1));
        ForgeLimits.Kept(owner, 123);
        ForgeLimits.Spent(owner, 456);
        ForgeLimits.Cancel(owner);
        ForgeLimits.Give(owner);
        int reused = ForgeLimits.Take(1024, TimeSpan.Zero);
        try
        {
            Assert.Equal(owner, reused);
            Assert.Equal(0, ForgeLimits.LiveOf(reused));
            Assert.Equal(1024, ForgeLimits.RoomOf(reused));
            ForgeContext context = default;
            ForgeLimits.Start(&context, reused);
            Assert.Equal(0, context.Deadline);
            Tick(reused, reused);
        }
        finally
        {
            ForgeLimits.Give(reused);
            ASLRuntime.Collect();
        }
    }

    private static void WithOwners(int count, Action<int[]> body)
    {
        using ForgeGate.Hold gate = ForgeGate.Enter();
        var owners = new List<int>();
        try
        {
            for (int i = 0; i < count; i++) owners.Add(ForgeLimits.Take(4096, TimeSpan.Zero));
            body(owners.ToArray());
        }
        finally
        {
            foreach (int owner in owners) ForgeLimits.Give(owner);
            ASLRuntime.Collect();
        }
    }

    private static unsafe void Tick(int owner, int caller)
    {
        ForgeContext context = new() { Countdown = 1, Owner = caller };
        ForgeCallee callee = new() { Owner = owner };
        ulong* frame = stackalloc ulong[ForgeStack.FirstParameter];
        frame[ForgeStack.ContextWord] = (ulong)&context;
        frame[ForgeStack.CalleeWord] = (ulong)&callee;
        ForgeLimits.Tick(frame);
    }
}
