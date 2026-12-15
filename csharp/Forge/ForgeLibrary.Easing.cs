#nullable enable
using System;

namespace ASL.Forge;

/// <summary>React Native's Easing (<c>React.Native.Easing</c>), native: the functions of
/// Libraries/Animated/Easing.js and the bezier-easing it uses, number for number, each call one instruction as
/// Math's are. The ones that take a parameter (<c>poly</c>, <c>elastic</c>, <c>back</c>) are made in ASL as a function
/// calling the native <c>...At(t, parameter)</c>.</summary>
internal static unsafe partial class ForgeLibrary
{
    private const string EasingPrefix = "React.Native.Easing.";

    // ease is bezier(0.42, 0, 1, 1): its sample table made once, as bezier-easing makes it (in a Float32Array)
    private static readonly float[] EaseSamples = MakeBezierSamples(0.42, 1.0);

    /// <summary>An Easing extern by its name and signature, as <see cref="FindMath"/> finds Math's.</summary>
    private static bool FindEasing(string qualifiedName, string arguments, char returns,
        out delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> handler, out long* table)
    {
        Native native = (qualifiedName[EasingPrefix.Length..] + "(" + arguments + ")" + returns) switch
        {
            "step0(d)d" => D1(&EaseStep0),
            "step1(d)d" => D1(&EaseStep1),
            "linear(d)d" => D1(&EaseLinear),
            "ease(d)d" => D1(&EaseEase),
            "quad(d)d" => D1(&EaseQuad),
            "cubic(d)d" => D1(&EaseCubic),
            "sin(d)d" => D1(&EaseSin),
            "circle(d)d" => D1(&EaseCircle),
            "exp(d)d" => D1(&EaseExp),
            "bounce(d)d" => D1(&EaseBounce),
            "polyAt(dd)d" => D2(&EasePoly),
            "elasticAt(dd)d" => D2(&EaseElastic),
            "backAt(dd)d" => D2(&EaseBack),
            _ => default,
        };
        handler = native.Handler;
        table = native.Table;
        return handler != null;
    }

    private static double EaseStep0(double n) => n > 0 ? 1 : 0;
    private static double EaseStep1(double n) => n >= 1 ? 1 : 0;
    private static double EaseLinear(double t) => t;
    private static double EaseQuad(double t) => t * t;
    private static double EaseCubic(double t) => t * t * t;
    private static double EaseSin(double t) => 1 - Math.Cos((t * Math.PI) / 2);
    private static double EaseCircle(double t) => 1 - Math.Sqrt(1 - t * t);
    private static double EaseExp(double t) => Math.Pow(2, 10 * (t - 1));
    private static double EasePoly(double t, double n) => Math.Pow(t, n);
    private static double EaseBack(double t, double s) => t * t * ((s + 1) * t - s);

    private static double EaseElastic(double t, double bounciness)
    {
        double p = bounciness * Math.PI;
        return 1 - Math.Pow(Math.Cos((t * Math.PI) / 2), 3) * Math.Cos(t * p);
    }

    private static double EaseBounce(double t)
    {
        if (t < 1 / 2.75)
        {
            return 7.5625 * t * t;
        }
        if (t < 2 / 2.75)
        {
            double t2 = t - 1.5 / 2.75;
            return 7.5625 * t2 * t2 + 0.75;
        }
        if (t < 2.5 / 2.75)
        {
            double t2 = t - 2.25 / 2.75;
            return 7.5625 * t2 * t2 + 0.9375;
        }
        double t3 = t - 2.625 / 2.75;
        return 7.5625 * t3 * t3 + 0.984375;
    }

    private static double EaseEase(double x) => BezierAt(x, 0.42, 0.0, 1.0, 1.0, EaseSamples);

    private static float[] MakeBezierSamples(double x1, double x2)
    {
        var samples = new float[11];
        for (int i = 0; i < samples.Length; i++)
        {
            samples[i] = (float)CalcBezier(i * 0.1, x1, x2);
        }
        return samples;
    }

    private static double BezierA(double a1, double a2) => 1.0 - 3.0 * a2 + 3.0 * a1;
    private static double BezierB(double a1, double a2) => 3.0 * a2 - 6.0 * a1;
    private static double BezierC(double a1) => 3.0 * a1;
    private static double CalcBezier(double t, double a1, double a2) => ((BezierA(a1, a2) * t + BezierB(a1, a2)) * t + BezierC(a1)) * t;
    private static double BezierSlope(double t, double a1, double a2) => 3.0 * BezierA(a1, a2) * t * t + 2.0 * BezierB(a1, a2) * t + BezierC(a1);

    private static double BezierAt(double x, double x1, double y1, double x2, double y2, float[] samples)
    {
        if (x1 == y1 && x2 == y2)
        {
            return x;
        }
        if (x == 0)
        {
            return 0;
        }
        if (x == 1)
        {
            return 1;
        }

        double intervalStart = 0.0;
        int current = 1;
        const int last = 10;
        for (; current != last && samples[current] <= x; ++current)
        {
            intervalStart += 0.1;
        }
        --current;
        double dist = (x - samples[current]) / (samples[current + 1] - samples[current]);
        double guess = intervalStart + dist * 0.1;
        double slope = BezierSlope(guess, x1, x2);
        double t;
        if (slope >= 0.001)
        {
            t = guess;
            for (int i = 0; i < 4; ++i)
            {
                double s = BezierSlope(t, x1, x2);
                if (s == 0.0)
                {
                    break;
                }
                t -= (CalcBezier(t, x1, x2) - x) / s;
            }
        }
        else if (slope == 0.0)
        {
            t = guess;
        }
        else
        {
            double a = intervalStart, b = intervalStart + 0.1, currentX;
            int i = 0;
            do
            {
                t = a + (b - a) / 2.0;
                currentX = CalcBezier(t, x1, x2) - x;
                if (currentX > 0.0)
                {
                    b = t;
                }
                else
                {
                    a = t;
                }
            }
            while (Math.Abs(currentX) > 0.0000001 && ++i < 10);
        }
        return CalcBezier(t, y1, y2);
    }
}
