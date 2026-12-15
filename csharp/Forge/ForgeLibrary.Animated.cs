#nullable enable
using System;

namespace ASL.Forge;

/// <summary>React Native's Animated, the part worth doing natively: a spring's frame (SpringAnimation.onUpdate's
/// physics: the damped oscillator's closed form, under- or critically/over-damped, and whether it has come to
/// rest). The spring's state is a double[] the ASL side keeps (<c>SpringAnimation</c> in Animated.asl).</summary>
internal static unsafe partial class ForgeLibrary
{
    // The state's words, as Animated.asl's SpringAnimation lays them out
    private const int SpringTo = 0, SpringStart = 1, SpringStiffness = 2, SpringDamping = 3, SpringMass = 4,
        SpringInitialVelocity = 5, SpringFrameTime = 6, SpringLastTime = 7, SpringLastPosition = 8, SpringLastVelocity = 9,
        SpringOvershootClamping = 10, SpringRestDisplacement = 11, SpringRestSpeed = 12, SpringPosition = 13;

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> AnimatedNamed(string name) => name switch
    {
        "React.Native.SpringPhysics.step" => &SpringStep,
        _ => null,
    };

    // step(state: double[], now: double): bool — one frame at `now` (ms); the position in state[13], and whether
    // the spring has come to rest (or overshot, when clamping)
    private static ForgeInstruction* SpringStep(ForgeInstruction* ip, ulong* f)
    {
        ulong* array = Ref(f, ip->B);
        if (array == null || (long)array[1] < 14)
        {
            return NoObject(ip, f);
        }

        var s = (double*)(array + 2);
        double now = Real(f, ip->C);

        const double MaxSteps = 64;
        if (now > s[SpringLastTime] + MaxSteps)
        {
            now = s[SpringLastTime] + MaxSteps;
        }

        double deltaTime = (now - s[SpringLastTime]) / 1000;
        s[SpringFrameTime] += deltaTime;

        double c = s[SpringDamping];
        double m = s[SpringMass];
        double k = s[SpringStiffness];
        double v0 = -s[SpringInitialVelocity];
        double toValue = s[SpringTo];

        double zeta = c / (2 * Math.Sqrt(k * m));
        double omega0 = Math.Sqrt(k / m);
        double omega1 = omega0 * Math.Sqrt(1.0 - zeta * zeta);
        double x0 = toValue - s[SpringStart];

        double position;
        double velocity;
        double t = s[SpringFrameTime];
        if (zeta < 1)
        {
            double envelope = Math.Exp(-zeta * omega0 * t);
            position = toValue - envelope * ((v0 + zeta * omega0 * x0) / omega1 * Math.Sin(omega1 * t) + x0 * Math.Cos(omega1 * t));
            velocity = zeta * omega0 * envelope * (Math.Sin(omega1 * t) * (v0 + zeta * omega0 * x0) / omega1 + x0 * Math.Cos(omega1 * t))
                - envelope * (Math.Cos(omega1 * t) * (v0 + zeta * omega0 * x0) - omega1 * x0 * Math.Sin(omega1 * t));
        }
        else
        {
            double envelope = Math.Exp(-omega0 * t);
            position = toValue - envelope * (x0 + (v0 + omega0 * x0) * t);
            velocity = envelope * (v0 * (t * omega0 - 1) + t * x0 * (omega0 * omega0));
        }

        s[SpringLastTime] = now;
        s[SpringLastPosition] = position;
        s[SpringLastVelocity] = velocity;
        s[SpringPosition] = position;

        bool overshooting = false;
        if (s[SpringOvershootClamping] != 0 && k != 0)
        {
            overshooting = s[SpringStart] < toValue ? position > toValue : position < toValue;
        }

        bool resting = Math.Abs(velocity) <= s[SpringRestSpeed];
        bool still = k == 0 || Math.Abs(toValue - position) <= s[SpringRestDisplacement];
        return Answer(ip, f, overshooting || (resting && still));
    }
}
