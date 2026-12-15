#nullable enable
using System;
using System.Collections.Generic;
using System.Text.Json;

namespace ASL.Forge;

/// <summary>
/// Reanimated's UI thread, native (<c>Reanimated.Engine</c> in Reanimated.asl): a script's shared values, and the
/// animations that move them — timing along an easing, spring, decay, and sequence, delay, repeat and clamp around them —
/// stepped here once a frame, so a moving value costs the script nothing until something reads it. An animation comes as
/// the JSON its <c>withTiming</c>, <c>withSpring</c>... made (once, when it starts); a frame answers which values moved
/// and which animations' callbacks are due. Each script (its owner) has its own values.
/// </summary>
internal static unsafe partial class ForgeLibrary
{
    private static readonly Dictionary<int, SharedValues> SharedByOwner = new();

    // The host's animations: run on no value of the script's, their callbacks not the engine's to tell
    private static readonly SharedValues Detached = new() { Quiet = true };

    // Curves read once each (by their JSON), evaluated natively for the script: CSS animations' per-keyframe easing
    private static readonly List<SharedEasing> Curves = new();
    private static readonly Dictionary<string, int> CurveIds = new(StringComparer.Ordinal);

    /// <summary>One of an owner's shared values, read by the host (0 when there is none).</summary>
    internal static double SharedValueOf(int owner, int id)
        => SharedByOwner.TryGetValue(owner, out SharedValues? values) ? values.Get(id) : 0;

    /// <summary>A script is gone: its shared values with it.</summary>
    internal static void ForgetSharedValues(int owner) => SharedByOwner.Remove(owner);

    // A callback the host ran the animation for (an entering or exiting animation's withCallback): due in the script's
    // next frame, as one of its own animations' would be
    internal static void SharedCallbackFor(int owner, int callback, bool finished)
    {
        if (!SharedByOwner.TryGetValue(owner, out SharedValues? values)) SharedByOwner[owner] = values = new SharedValues();
        values.Due(callback, finished, 0);
    }

    internal static IReanimatedRun? StartDetached(string json, double from, double velocity, bool reduceMotion)
    {
        SharedAnimation? animation;
        try
        {
            using JsonDocument document = JsonDocument.Parse(json);
            animation = SharedAnimation.Read(document.RootElement);
        }
        catch (JsonException)
        {
            return null;
        }

        if (animation == null) return null;
        Detached.ReduceMotion = reduceMotion;
        return new DetachedRun(animation.Start(Detached, 0, from, velocity, null));
    }

    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> ReanimatedNamed(string name) => name switch
    {
        "Reanimated.Engine.make" => &SharedMake,
        "Reanimated.Engine.free" => &SharedFree,
        "Reanimated.Engine.get" => &SharedGet,
        "Reanimated.Engine.velocity" => &SharedVelocity,
        "Reanimated.Engine.set" => &SharedSet,
        "Reanimated.Engine.animate" => &SharedAnimate,
        "Reanimated.Engine.stop" => &SharedStop,
        "Reanimated.Engine.isAnimating" => &SharedIsAnimating,
        "Reanimated.Engine.step" => &SharedStep,
        "Reanimated.Engine.busy" => &SharedBusy,
        "Reanimated.Engine.setReduceMotion" => &SharedReduceMotion,
        "Reanimated.Engine.bits" => &SharedBits,
        "Reanimated.Engine.number" => &SharedBits,
        "Reanimated.Engine.easing" => &SharedEasingMake,
        "Reanimated.Engine.easeAt" => &SharedEaseAt,
        _ => null,
    };

    private static SharedValues Shared(ulong* f)
    {
        int owner = ((ForgeContext*)f[ForgeStack.ContextWord])->Owner;
        if (!SharedByOwner.TryGetValue(owner, out SharedValues? values)) SharedByOwner[owner] = values = new SharedValues();
        return values;
    }

    private static int IntAt(ulong* f, int word) => (int)(long)f[word];

    // make(value: double): int — a new shared value
    private static ForgeInstruction* SharedMake(ForgeInstruction* ip, ulong* f) => Answer(ip, f, (long)Shared(f).Make(Real(f, ip->B)));

    // free(id: int) — it is gone (its animation stops, no callback)
    private static ForgeInstruction* SharedFree(ForgeInstruction* ip, ulong* f)
    {
        Shared(f).Free(IntAt(f, ip->B));
        return ip + 1;
    }

    private static ForgeInstruction* SharedGet(ForgeInstruction* ip, ulong* f) => Answer(ip, f, Shared(f).Get(IntAt(f, ip->B)));

    private static ForgeInstruction* SharedVelocity(ForgeInstruction* ip, ulong* f) => Answer(ip, f, Shared(f).Velocity(IntAt(f, ip->B)));

    // set(id: int, value: double) — there at once (an animation moving it stops: its callback hears false)
    private static ForgeInstruction* SharedSet(ForgeInstruction* ip, ulong* f)
    {
        Shared(f).Set(IntAt(f, ip->B), Real(f, ip->C));
        return ip + 1;
    }

    // animate(id: int, spec: string): bool — starts the animation the JSON says; false when it does not read
    private static ForgeInstruction* SharedAnimate(ForgeInstruction* ip, ulong* f)
        => Answer(ip, f, Shared(f).Animate(IntAt(f, ip->B), TextAt(f, ip->C).ToString()));

    private static ForgeInstruction* SharedStop(ForgeInstruction* ip, ulong* f)
    {
        Shared(f).Stop(IntAt(f, ip->B));
        return ip + 1;
    }

    private static ForgeInstruction* SharedIsAnimating(ForgeInstruction* ip, ulong* f) => Answer(ip, f, Shared(f).IsAnimating(IntAt(f, ip->B)));

    // step(seconds: double): int[] — a frame: [moved, their ids..., callbacks due, (callback, finished, id) each...], or
    // null when nothing moved and nothing is due
    private static ForgeInstruction* SharedStep(ForgeInstruction* ip, ulong* f)
    {
        SharedValues values = Shared(f);
        if (!values.Step(Real(f, ip->B))) return Answer(ip, f, 0UL);
        return Answer(ip, f, (ulong)NewInts(f, values.Report()));
    }

    private static ForgeInstruction* SharedBusy(ForgeInstruction* ip, ulong* f) => Answer(ip, f, Shared(f).Busy);

    private static ForgeInstruction* SharedReduceMotion(ForgeInstruction* ip, ulong* f)
    {
        Shared(f).ReduceMotion = f[ip->B] != 0;
        return ip + 1;
    }

    // bits(value: double): long — a double's bits, as a commit carries a number
    private static ForgeInstruction* SharedBits(ForgeInstruction* ip, ulong* f) => Answer(ip, f, f[ip->B]);

    // easing(spec: string): int — a curve's id
    private static ForgeInstruction* SharedEasingMake(ForgeInstruction* ip, ulong* f)
    {
        string spec = TextAt(f, ip->B).ToString();
        if (!CurveIds.TryGetValue(spec, out int id))
        {
            SharedEasing curve;
            try
            {
                using JsonDocument document = JsonDocument.Parse(spec);
                curve = SharedEasing.Read(document.RootElement);
            }
            catch (JsonException)
            {
                curve = SharedEasing.Read(default);
            }

            id = Curves.Count;
            Curves.Add(curve);
            CurveIds[spec] = id;
        }

        return Answer(ip, f, (long)id);
    }

    // easeAt(id: int, t: double): double — the curve at t
    private static ForgeInstruction* SharedEaseAt(ForgeInstruction* ip, ulong* f)
    {
        int id = IntAt(f, ip->B);
        double t = Real(f, ip->C);
        return Answer(ip, f, (uint)id < (uint)Curves.Count ? Curves[id].At(t) : t);
    }

    /// <summary>An animation of the engine's started for the host, stepped by it.</summary>
    internal sealed class DetachedRun(SharedRun run) : IReanimatedRun
    {
        public bool Step(double seconds, ref double value, ref double velocity) => run.Step(Detached, seconds, ref value, ref velocity);
    }

    // ---- the values ------------------------------------------------------------------------------------------

    internal sealed class SharedValues
    {
        // Ids from 1; a freed id is given again
        private double[] _values = new double[16];
        private double[] _velocities = new double[16];
        private SharedRun?[] _runs = new SharedRun?[16];
        private bool[] _alive = new bool[16];
        private int _next = 1;
        private readonly Stack<int> _free = new();
        private readonly List<int> _moving = new();
        private readonly List<int> _stepping = new();
        private readonly List<int> _moved = new();
        private bool[] _marked = new bool[16];
        private readonly List<int> _due = new();
        private int[] _report = new int[64];
        private int _reportLength;

        /// <summary>The system asks for less motion: animations that follow it end where they are going at once.</summary>
        public bool ReduceMotion;

        // Its callbacks are no one's to tell (the host's animations)
        public bool Quiet;

        /// <summary>Whether anything moves, or a callback waits.</summary>
        public bool Busy => _moving.Count > 0 || _due.Count > 0;

        public int Make(double value)
        {
            int id = _free.Count > 0 ? _free.Pop() : _next++;
            if (id >= _values.Length)
            {
                int size = _values.Length * 2;
                Array.Resize(ref _values, size);
                Array.Resize(ref _velocities, size);
                Array.Resize(ref _runs, size);
                Array.Resize(ref _alive, size);
                Array.Resize(ref _marked, size);
            }

            _values[id] = value;
            _velocities[id] = 0;
            _runs[id] = null;
            _alive[id] = true;
            return id;
        }

        public void Free(int id)
        {
            if (!Has(id)) return;
            _runs[id] = null;
            _moving.Remove(id);
            _alive[id] = false;
            _free.Push(id);
        }

        public double Get(int id) => Has(id) ? _values[id] : 0;

        public double Velocity(int id) => Has(id) ? _velocities[id] : 0;

        public bool IsAnimating(int id) => Has(id) && _runs[id] != null;

        public void Set(int id, double value)
        {
            if (!Has(id)) return;
            Interrupt(id);
            _values[id] = value;
            _velocities[id] = 0;
        }

        public void Stop(int id)
        {
            if (!Has(id)) return;
            Interrupt(id);
            _velocities[id] = 0;
        }

        public bool Animate(int id, string spec)
        {
            if (!Has(id)) return false;
            SharedAnimation? animation;
            try
            {
                using JsonDocument document = JsonDocument.Parse(spec);
                animation = SharedAnimation.Read(document.RootElement);
            }
            catch (JsonException)
            {
                return false;
            }

            if (animation == null) return false;

            // From where it is and as fast as it goes: an interrupted animation hands its velocity on
            Interrupt(id);
            _runs[id] = animation.Start(this, id, _values[id], _velocities[id], null);
            if (!_moving.Contains(id)) _moving.Add(id);
            return true;
        }

        /// <summary>A callback due: (its id, whether the animation finished, the value's id).</summary>
        public void Due(int callback, bool finished, int id)
        {
            if (callback <= 0 || Quiet) return;
            _due.Add(callback);
            _due.Add(finished ? 1 : 0);
            _due.Add(id);
        }

        /// <summary>A frame: every moving value stepped. Whether anything moved or is due.</summary>
        public bool Step(double seconds)
        {
            _moved.Clear();
            if (_moving.Count > 0)
            {
                // A step can end one and (through nothing native) start none; a copy all the same
                _stepping.Clear();
                _stepping.AddRange(_moving);
                foreach (int id in _stepping)
                {
                    if (_runs[id] is not { } run) continue;
                    double value = _values[id], velocity = _velocities[id];
                    bool finished = run.Step(this, seconds, ref value, ref velocity);
                    if (value != _values[id] && !_marked[id])
                    {
                        _marked[id] = true;
                        _moved.Add(id);
                    }

                    _values[id] = value;
                    _velocities[id] = finished ? 0 : velocity;
                    if (!finished) continue;
                    if (ReferenceEquals(_runs[id], run)) _runs[id] = null;
                    _moving.Remove(id);
                    run.Finished(this);
                }
            }

            foreach (int id in _moved) _marked[id] = false;
            return _moved.Count > 0 || _due.Count > 0;
        }

        /// <summary>The frame's report: the values that moved, then the callbacks due (taken).</summary>
        public ReadOnlySpan<int> Report()
        {
            int length = 2 + _moved.Count + _due.Count;
            if (_report.Length < length) _report = new int[Math.Max(length, _report.Length * 2)];
            int at = 0;
            _report[at++] = _moved.Count;
            foreach (int id in _moved) _report[at++] = id;
            _report[at++] = _due.Count / 3;
            foreach (int word in _due) _report[at++] = word;
            _due.Clear();
            _reportLength = at;
            return new ReadOnlySpan<int>(_report, 0, _reportLength);
        }

        private bool Has(int id) => id > 0 && id < _next && _alive[id];

        // What moved it stops: its callbacks (and those of what it was running) hear false
        private void Interrupt(int id)
        {
            SharedRun? run = _runs[id];
            if (run == null) return;
            _runs[id] = null;
            _moving.Remove(id);
            run.Interrupt(this);
        }
    }

    // ---- the animations ----------------------------------------------------------------------------------------

    /// <summary>An animation as its JSON said: started on a value as often as it is needed.</summary>
    internal abstract class SharedAnimation
    {
        /// <summary>The script's callback for it (0 for none).</summary>
        public int Callback;

        /// <summary>"system": it follows the system's reduce motion; "always", "never".</summary>
        public string Reduce = "system";

        /// <summary>
        /// Starts it on value <paramref name="id"/>, at <paramref name="from"/> going at <paramref name="velocity"/>;
        /// <paramref name="target"/> instead of its own target (a repeat going back).
        /// </summary>
        public abstract SharedRun Start(SharedValues values, int id, double from, double velocity, double? target);

        public static SharedAnimation? Read(JsonElement json)
        {
            if (json.ValueKind != JsonValueKind.Object || !json.TryGetProperty("k", out JsonElement kind)) return null;
            SharedAnimation? made = kind.GetString() switch
            {
                "timing" => new TimingSpec
                {
                    To = Number(json, "to", 0),
                    Duration = Number(json, "duration", 300) / 1000.0,
                    Curve = json.TryGetProperty("easing", out JsonElement easing) ? SharedEasing.Read(easing) : SharedEasing.InOutQuad,
                },
                "spring" => SpringSpec.Read(json),
                "decay" => new DecaySpec
                {
                    Velocity = Number(json, "velocity", 0),
                    Deceleration = Number(json, "deceleration", 0.998),
                    VelocityFactor = Number(json, "velocityFactor", 1),
                    Clamped = json.TryGetProperty("clamp", out JsonElement clamp) && clamp.ValueKind == JsonValueKind.Array && clamp.GetArrayLength() == 2,
                    Min = json.TryGetProperty("clamp", out JsonElement clamp1) && clamp1.ValueKind == JsonValueKind.Array && clamp1.GetArrayLength() == 2 ? clamp1[0].GetDouble() : double.NegativeInfinity,
                    Max = json.TryGetProperty("clamp", out JsonElement clamp2) && clamp2.ValueKind == JsonValueKind.Array && clamp2.GetArrayLength() == 2 ? clamp2[1].GetDouble() : double.PositiveInfinity,
                    RubberBand = json.TryGetProperty("rubberBandEffect", out JsonElement rubber) && rubber.ValueKind == JsonValueKind.True,
                    RubberBandFactor = Number(json, "rubberBandFactor", 0.6),
                },
                "sequence" => new SequenceSpec { Steps = List(json, "animations") },
                "delay" => new DelaySpec { Seconds = Number(json, "delay", 0) / 1000.0, Then = Child(json) },
                "repeat" => new RepeatSpec
                {
                    Then = Child(json),
                    Times = (int)Number(json, "numberOfReps", 2),
                    Reverse = json.TryGetProperty("reverse", out JsonElement reverse) && reverse.ValueKind == JsonValueKind.True,
                },
                "clamp" => new ClampSpec
                {
                    Then = Child(json),
                    Min = Number(json, "min", double.NegativeInfinity),
                    Max = Number(json, "max", double.PositiveInfinity),
                },
                _ => null,
            };
            if (made == null) return null;
            made.Callback = (int)Number(json, "callback", 0);
            if (json.TryGetProperty("reduceMotion", out JsonElement reduce) && reduce.ValueKind == JsonValueKind.String) made.Reduce = reduce.GetString()!;
            return made;
        }

        protected bool Reduced(SharedValues values) => Reduce == "always" || (Reduce == "system" && values.ReduceMotion);

        protected static double Number(JsonElement json, string name, double otherwise)
            => json.TryGetProperty(name, out JsonElement value) && value.ValueKind == JsonValueKind.Number ? value.GetDouble() : otherwise;

        private static SharedAnimation? Child(JsonElement json)
            => json.TryGetProperty("animation", out JsonElement child) ? Read(child) : null;

        private static SharedAnimation[] List(JsonElement json, string name)
        {
            if (!json.TryGetProperty(name, out JsonElement list) || list.ValueKind != JsonValueKind.Array) return [];
            var steps = new List<SharedAnimation>();
            foreach (JsonElement step in list.EnumerateArray())
            {
                if (Read(step) is { } read) steps.Add(read);
            }

            return [.. steps];
        }
    }

    /// <summary>One animation running on a value.</summary>
    internal abstract class SharedRun
    {
        protected readonly SharedAnimation Spec;
        protected readonly int Id;

        protected SharedRun(SharedAnimation spec, int id)
        {
            Spec = spec;
            Id = id;
        }

        /// <summary>Moves the value on by <paramref name="seconds"/>; true once it has finished.</summary>
        public abstract bool Step(SharedValues values, double seconds, ref double value, ref double velocity);

        /// <summary>It finished: its callback hears true.</summary>
        public void Finished(SharedValues values) => values.Due(Spec.Callback, true, Id);

        /// <summary>Stopped before it finished: its callback, and those of what it runs, hear false.</summary>
        public virtual void Interrupt(SharedValues values) => values.Due(Spec.Callback, false, Id);
    }

    // To a target in a time, along a curve
    private sealed class TimingSpec : SharedAnimation
    {
        public double To, Duration;
        public SharedEasing Curve = SharedEasing.InOutQuad;

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, id, from, target ?? To, Reduced(values) ? 0 : Duration);

        private sealed class Run(TimingSpec spec, int id, double from, double to, double duration) : SharedRun(spec, id)
        {
            private double _elapsed;

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                if (duration <= 0)
                {
                    value = to;
                    return true;
                }

                double before = value;
                _elapsed += seconds;
                double t = Math.Min(1, _elapsed / duration);
                value = t >= 1 ? to : from + (to - from) * spec.Curve.At(t);
                velocity = seconds > 0 ? (value - before) / seconds : velocity;
                return t >= 1;
            }
        }
    }

    // A damped spring, as Reanimated 4 moves one: stiffness, damping and mass, or a duration and a damping ratio (the
    // stiffness found that settles it in that time); stepped in closed form from where it is each frame, and stopped once
    // its energy is that small a part of what it started with
    private sealed class SpringSpec : SharedAnimation
    {
        public double To, Stiffness, Damping, Mass, DampingRatio, Duration, EnergyThreshold, Velocity;
        public double? ClampMin, ClampMax;
        public bool OvershootClamping, UseDuration, Skip;

        public static new SpringSpec Read(JsonElement json)
        {
            var spec = new SpringSpec
            {
                To = Number(json, "to", 0),
                Stiffness = Number(json, "stiffness", 900),
                Damping = Number(json, "damping", 120),
                Mass = Number(json, "mass", 4),
                DampingRatio = Number(json, "dampingRatio", 1),
                Duration = Number(json, "duration", 550),
                EnergyThreshold = Number(json, "energyThreshold", 6e-9),
                Velocity = Number(json, "velocity", 0),
                OvershootClamping = json.TryGetProperty("overshootClamping", out JsonElement clamp) && clamp.ValueKind == JsonValueKind.True,
                UseDuration = Number(json, "duration", 0) != 0 || Number(json, "dampingRatio", 0) != 0,
            };
            if (json.TryGetProperty("clamp", out JsonElement bounds) && bounds.ValueKind == JsonValueKind.Object)
            {
                if (bounds.TryGetProperty("min", out JsonElement min) && min.ValueKind == JsonValueKind.Number) spec.ClampMin = min.GetDouble();
                if (bounds.TryGetProperty("max", out JsonElement max) && max.ValueKind == JsonValueKind.Number) spec.ClampMax = max.GetDouble();
            }

            // As Reanimated: a config out of range, or no time at all, is no animation
            spec.Skip = spec.Stiffness <= 0 || spec.Damping <= 0 || spec.DampingRatio <= 0 || spec.Mass <= 0
                || spec.EnergyThreshold <= 0 || spec.Duration < 0 || (json.TryGetProperty("duration", out JsonElement d) && d.ValueKind == JsonValueKind.Number && d.GetDouble() == 0);
            return spec;
        }

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, id, from, target ?? To, velocity + Velocity, Reduced(values));

        private static double Energy(double displacement, double velocity, double stiffness, double mass)
            => 0.5 * stiffness * displacement * displacement + 0.5 * mass * velocity * velocity;

        // The stiffness that brings a spring of this damping ratio to rest in the duration (1.5 times it, perceptually)
        private double StiffnessFor(double x0, double v0)
        {
            double seconds = Duration * 1.5 / 1000.0;
            double Difference(double stiffness)
            {
                double omega0 = Math.Sqrt(stiffness / Mass) * DampingRatio;
                double decay = Math.Exp(-omega0 * seconds);
                double xt = (x0 + (v0 + x0 * omega0) * seconds) * decay;
                double vt = (x0 + (v0 + x0 * omega0) * seconds) * decay * -omega0 + (v0 + x0 * omega0) * decay;
                return Energy(xt, vt, stiffness, Mass) / Energy(x0, v0, stiffness, Mass) - EnergyThreshold;
            }

            // Bisection, as Reanimated
            double min = double.Epsilon, max = 8e3, precision = EnergyThreshold * 1e-3;
            double direction = Difference(max) >= Difference(min) ? 1 : -1;
            double current = (min + max) / 2;
            for (int i = 100; Math.Abs(Difference(current)) > precision && i > 0; i--)
            {
                if (Difference(current) * direction < 0) min = current;
                else max = current;
                current = (min + max) / 2;
            }

            return current;
        }

        private sealed class Run : SharedRun
        {
            private readonly SpringSpec _spec;
            private readonly double _to, _x0, _stiffness, _zeta, _omega0, _omega1, _initialEnergy, _startVelocity;
            private readonly bool _skip;
            private bool _started;

            public Run(SpringSpec spec, int id, double from, double to, double velocity, bool reduced) : base(spec, id)
            {
                _spec = spec;
                _to = to;
                _skip = spec.Skip || reduced;
                _x0 = from - to;
                _startVelocity = velocity;
                if (_skip) return;

                _stiffness = spec.UseDuration ? spec.StiffnessFor(_x0, velocity) : spec.Stiffness;
                _omega0 = Math.Sqrt(_stiffness / spec.Mass);
                _zeta = spec.UseDuration ? spec.DampingRatio : spec.Damping / (2 * Math.Sqrt(_stiffness * spec.Mass));
                _omega1 = _omega0 * Math.Sqrt(1 - _zeta * _zeta);
                if (spec.ClampMin != null || spec.ClampMax != null) _zeta = ZetaWithin(spec.ClampMin, spec.ClampMax);
                _omega1 = _omega0 * Math.Sqrt(1 - _zeta * _zeta);
                // As Reanimated: the energy it starts with counts the config's velocity, not the one it picked up
                _initialEnergy = Energy(_x0, spec.Velocity, _stiffness, spec.Mass);
            }

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                if (_skip)
                {
                    value = _to;
                    return true;
                }

                if (!_started)
                {
                    _started = true;
                    velocity = _startVelocity;
                }

                // A long frame counts as 64 ms, as Reanimated
                double t = Math.Min(seconds, 0.064);
                double x0 = value - _to, v0 = velocity;
                if (_zeta < 1)
                {
                    double sin = Math.Sin(_omega1 * t), cos = Math.Cos(_omega1 * t);
                    double envelope = Math.Exp(-_zeta * _omega0 * t);
                    double fragment = envelope * (sin * ((v0 + _zeta * _omega0 * x0) / _omega1) + x0 * cos);
                    value = _to + fragment;
                    velocity = -_zeta * _omega0 * fragment + envelope * (cos * (v0 + _zeta * _omega0 * x0) - _omega1 * x0 * sin);
                }
                else
                {
                    double envelope = Math.Exp(-_omega0 * t);
                    value = _to + envelope * (x0 + (v0 + _omega0 * x0) * t);
                    velocity = envelope * -_omega0 * (x0 + (v0 + _omega0 * x0) * t) + envelope * (v0 + _omega0 * x0);
                }

                bool done = false;
                if (_spec.OvershootClamping)
                {
                    double left = _x0 >= 0 ? _to : _to + _x0, right = left + Math.Abs(_x0);
                    done = value < left || value > right;
                }

                double energy = Energy(_to - value, velocity, _stiffness, _spec.Mass);
                if (done || _initialEnergy == 0 || energy / _initialEnergy <= _spec.EnergyThreshold)
                {
                    value = _to;
                    velocity = 0;
                    return true;
                }

                return false;
            }

            // Damped enough that its first bounces stay within the bounds
            private double ZetaWithin(double? min, double? max)
            {
                if (_x0 == 0) return _zeta;
                (double? first, double? second) = _x0 <= 0 ? (min, max) : (max, min);
                double zeta = _zeta;
                if (second is { } s) zeta = Math.Max(zeta, Math.Abs(Math.Log(Math.Abs((s - _to) / _x0)) / Math.PI));
                if (first is { } f) zeta = Math.Max(zeta, Math.Abs(Math.Log(Math.Abs((f - _to) / _x0)) / (2 * Math.PI)));
                return zeta;
            }
        }
    }

    // Coasting to a stop from the velocity it is given, as Reanimated 4: held at a bound it reaches, or (with the rubber
    // band) pulled back past one
    private sealed class DecaySpec : SharedAnimation
    {
        private const double SlopeFactor = 0.1, VelocityEpsilon = 1, DerivativeEpsilon = 0.1;
        public double Velocity, Deceleration, VelocityFactor, Min, Max, RubberBandFactor;
        public bool RubberBand, Clamped;

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, id, Reduced(values));

        private sealed class Run(DecaySpec spec, int id, bool reduced) : SharedRun(spec, id)
        {
            private double _elapsedMs, _speed = spec.Velocity;
            private bool _springing;

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                if (reduced)
                {
                    // Less motion: no coasting, only held within the bounds
                    if (spec.Clamped) value = Math.Clamp(value, spec.Min, spec.Max);
                    velocity = 0;
                    return true;
                }

                double frameMs = seconds * 1000;
                _elapsedMs += frameMs;
                double dt = Math.Min(frameMs, 64);
                double fading = Math.Exp(-(1 - spec.Deceleration) * _elapsedMs * SlopeFactor);
                if (spec.RubberBand && spec.Clamped)
                {
                    int nearer = Math.Abs(value - spec.Min) < Math.Abs(value - spec.Max) ? 0 : 1;
                    double bound = nearer == 0 ? spec.Min : spec.Max;
                    double derivative = value < spec.Min || value > spec.Max ? value - bound : 0;
                    double v = _speed * fading - derivative * spec.RubberBandFactor;
                    if (Math.Abs(derivative) > DerivativeEpsilon) _springing = true;
                    else if (_springing)
                    {
                        value = bound;
                        velocity = 0;
                        return true;
                    }
                    else if (Math.Abs(v) < VelocityEpsilon)
                    {
                        velocity = 0;
                        return true;
                    }

                    value += v * spec.VelocityFactor * dt / 1000;
                    _speed = velocity = v;
                    return false;
                }

                double speed = _speed * fading;
                value += speed * spec.VelocityFactor * dt / 1000;
                _speed = velocity = speed;
                if (spec.Clamped)
                {
                    if (spec.Velocity < 0 && value <= spec.Min)
                    {
                        value = spec.Min;
                        return true;
                    }

                    if (spec.Velocity > 0 && value >= spec.Max)
                    {
                        value = spec.Max;
                        return true;
                    }
                }

                return Math.Abs(speed) < VelocityEpsilon;
            }
        }
    }

    // One after another, each from where the last ended
    private sealed class SequenceSpec : SharedAnimation
    {
        public SharedAnimation[] Steps = [];

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, values, id, from, velocity);

        private sealed class Run : SharedRun
        {
            private readonly SequenceSpec _spec;
            private int _at = -1;
            private SharedRun? _current;

            public Run(SequenceSpec spec, SharedValues values, int id, double from, double velocity) : base(spec, id)
            {
                _spec = spec;
                Next(values, from, velocity);
            }

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                // Several short steps can end in one frame
                for (int guard = 0; _current != null && guard < 64; guard++)
                {
                    if (!_current.Step(values, seconds, ref value, ref velocity)) return false;
                    _current.Finished(values);
                    Next(values, value, velocity);
                    seconds = 0;
                }

                return _current == null;
            }

            public override void Interrupt(SharedValues values)
            {
                _current?.Interrupt(values);
                base.Interrupt(values);
            }

            private void Next(SharedValues values, double from, double velocity)
            {
                _at++;
                _current = _at < _spec.Steps.Length ? _spec.Steps[_at].Start(values, Id, from, velocity, null) : null;
            }
        }
    }

    // Waits, then runs its animation
    private sealed class DelaySpec : SharedAnimation
    {
        public double Seconds;
        public SharedAnimation? Then;

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, id, Reduced(values) ? 0 : Seconds, target);

        private sealed class Run(DelaySpec spec, int id, double wait, double? target) : SharedRun(spec, id)
        {
            private double _waited;
            private SharedRun? _then;

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                if (_then == null)
                {
                    _waited += seconds;
                    if (_waited < wait) return false;
                    if (spec.Then == null) return true;
                    _then = spec.Then.Start(values, Id, value, velocity, target);
                    seconds = _waited - wait;
                }

                if (!_then.Step(values, seconds, ref value, ref velocity)) return false;
                _then.Finished(values);
                return true;
            }

            public override void Interrupt(SharedValues values)
            {
                _then?.Interrupt(values);
                base.Interrupt(values);
            }
        }
    }

    // Again and again (so many times, or for ever when not above 0), from where it started or there and back
    private sealed class RepeatSpec : SharedAnimation
    {
        public SharedAnimation? Then;
        public int Times;
        public bool Reverse;

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, values, id, from, velocity, Reduced(values));

        private sealed class Run : SharedRun
        {
            private readonly RepeatSpec _spec;
            private readonly double _origin;
            private readonly int _times;
            private int _done;
            private bool _back;
            private SharedRun? _current;

            public Run(RepeatSpec spec, SharedValues values, int id, double from, double velocity, bool reduced) : base(spec, id)
            {
                _spec = spec;
                _origin = from;
                // Less motion: once, to its end (a loop for ever would never end)
                _times = reduced ? 1 : spec.Times;
                _current = spec.Then?.Start(values, id, from, velocity, null);
            }

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                for (int guard = 0; _current != null && guard < 64; guard++)
                {
                    if (!_current.Step(values, seconds, ref value, ref velocity)) return false;
                    _current.Finished(values);
                    _done++;
                    if (_times > 0 && _done >= _times) return true;

                    if (_spec.Reverse)
                    {
                        // There and back: going back aims at where it began, going on at its own target again
                        _back = !_back;
                        _current = _spec.Then!.Start(values, Id, value, 0, _back ? _origin : null);
                    }
                    else
                    {
                        value = _origin;
                        velocity = 0;
                        _current = _spec.Then!.Start(values, Id, _origin, 0, null);
                    }

                    seconds = 0;
                }

                return _current == null;
            }

            public override void Interrupt(SharedValues values)
            {
                _current?.Interrupt(values);
                base.Interrupt(values);
            }
        }
    }

    // Its animation, held between two bounds
    private sealed class ClampSpec : SharedAnimation
    {
        public SharedAnimation? Then;
        public double Min, Max;

        public override SharedRun Start(SharedValues values, int id, double from, double velocity, double? target)
            => new Run(this, values, id, from, velocity, target);

        private sealed class Run : SharedRun
        {
            private readonly ClampSpec _spec;
            private readonly SharedRun? _then;

            // The animation moves on as it would unclamped; only the value it shows is held within the bounds
            private double _value, _velocity;
            private bool _started;

            public Run(ClampSpec spec, SharedValues values, int id, double from, double velocity, double? target) : base(spec, id)
            {
                _spec = spec;
                _then = spec.Then?.Start(values, id, from, velocity, target);
            }

            public override bool Step(SharedValues values, double seconds, ref double value, ref double velocity)
            {
                if (_then == null) return true;
                if (!_started)
                {
                    _started = true;
                    _value = value;
                    _velocity = velocity;
                }

                bool finished = _then.Step(values, seconds, ref _value, ref _velocity);
                value = Math.Clamp(_value, _spec.Min, _spec.Max);
                velocity = value == _value ? _velocity : 0;
                if (finished) _then.Finished(values);
                return finished;
            }

            public override void Interrupt(SharedValues values)
            {
                _then?.Interrupt(values);
                base.Interrupt(values);
            }
        }
    }

    // ---- easing --------------------------------------------------------------------------------------------------

    /// <summary>
    /// Reanimated's Easing as data (the script's <c>Easing.out(Easing.cubic)</c> is <c>{"f":"out","e":{"f":"cubic"}}</c>):
    /// the curves of React Native's Easing, evaluated natively.
    /// </summary>
    private sealed class SharedEasing
    {
        public static readonly SharedEasing InOutQuad = new() { _name = "inOut", _inner = new SharedEasing { _name = "quad" } };

        private string _name = "linear";
        private double _a, _b, _c, _d;
        private SharedEasing? _inner;
        private float[]? _samples;
        private double[]? _points;

        public static SharedEasing Read(JsonElement json)
        {
            if (json.ValueKind == JsonValueKind.String) return new SharedEasing { _name = json.GetString() ?? "linear" };
            if (json.ValueKind != JsonValueKind.Object) return InOutQuad;
            var made = new SharedEasing
            {
                _name = json.TryGetProperty("f", out JsonElement name) ? name.GetString() ?? "linear" : "linear",
            };
            if (json.TryGetProperty("e", out JsonElement inner)) made._inner = Read(inner);
            if (json.TryGetProperty("a", out JsonElement args) && args.ValueKind == JsonValueKind.Array)
            {
                int n = args.GetArrayLength();
                if (n > 0) made._a = args[0].GetDouble();
                if (n > 1) made._b = args[1].GetDouble();
                if (n > 2) made._c = args[2].GetDouble();
                if (n > 3) made._d = args[3].GetDouble();
            }

            if (made._name == "bezier") made._samples = MakeBezierSamples(made._a, made._c);
            if (made._name == "points" && json.TryGetProperty("a", out JsonElement all) && all.ValueKind == JsonValueKind.Array)
            {
                made._points = new double[all.GetArrayLength()];
                for (int i = 0; i < made._points.Length; i++) made._points[i] = all[i].GetDouble();
            }

            return made;
        }

        public double At(double t)
        {
            switch (_name)
            {
                case "linear": return t;
                case "ease": return EaseEase(t);
                case "quad": return EaseQuad(t);
                case "cubic": return EaseCubic(t);
                case "sin": return EaseSin(t);
                case "circle": return EaseCircle(t);
                case "exp": return EaseExp(t);
                case "bounce": return EaseBounce(t);
                case "poly": return EasePoly(t, _a);
                case "elastic": return EaseElastic(t, _a);
                case "back": return EaseBack(t, _a);
                case "bezier": return BezierAt(t, _a, _b, _c, _d, _samples!);
                case "steps":
                    {
                        // steps(n, roundToNextStep = true)
                        double n = Math.Max(1, _a);
                        double value = Math.Min(Math.Max(t, 0), 1) * n;
                        return (_b != 0 ? Math.Ceiling(value) : Math.Floor(value)) / n;
                    }

                case "cssSteps":
                    {
                        // CSS's steps(n, jump-start 0 | jump-end 1 | jump-none 2 | jump-both 3)
                        int n = Math.Max(1, (int)_a);
                        double x = Math.Min(Math.Max(t, 0), 1);
                        switch ((int)_b)
                        {
                            case 0: return Math.Min(1, Math.Floor(x * n + 1e-9) + 1) / n;
                            case 2: return n <= 1 ? (x >= 1 ? 1 : 0) : Math.Min(n - 1, Math.Floor(x * n + 1e-9)) / (n - 1);
                            case 3: return Math.Min(n + 1, Math.Floor(x * n + 1e-9) + 1) / (n + 1);
                            default: return x >= 1 ? 1 : Math.Floor(x * n + 1e-9) / n;
                        }
                    }

                case "points":
                    {
                        // CSS's linear(): [input, output] pairs, increasing in input
                        double[] p = _points!;
                        if (p.Length < 4) return t;
                        if (t <= p[0]) return p[1] + (p.Length >= 4 && p[2] != p[0] ? (t - p[0]) * (p[3] - p[1]) / (p[2] - p[0]) : 0);
                        for (int i = 2; i < p.Length; i += 2)
                        {
                            if (t > p[i] && i + 2 < p.Length) continue;
                            double x0 = p[i - 2], y0 = p[i - 1], x1 = p[i], y1 = p[i + 1];
                            return x1 == x0 ? y1 : y0 + (t - x0) * (y1 - y0) / (x1 - x0);
                        }

                        return p[^1];
                    }

                case "in": return _inner?.At(t) ?? t;
                case "out": return 1 - (_inner?.At(1 - t) ?? 1 - t);
                case "inOut":
                    return t < 0.5 ? (_inner?.At(t * 2) ?? t * 2) / 2 : 1 - (_inner?.At((1 - t) * 2) ?? (1 - t) * 2) / 2;
                default: return t;
            }
        }
    }
}

/// <summary>
/// One of Reanimated's animations (the JSON its withTiming, withSpring, withSequence... make), run outside a script's
/// shared values: what a host steps for an entering, exiting or layout animation, so it moves exactly as the same animation
/// on a shared value would.
/// </summary>
public interface IReanimatedRun
{
    /// <summary>Moves the value on by <paramref name="seconds"/>; true once it has finished.</summary>
    bool Step(double seconds, ref double value, ref double velocity);
}

/// <summary>Starts Reanimated's animations for a host (<see cref="IReanimatedRun"/>).</summary>
public static class ReanimatedAnimations
{
    /// <summary>
    /// Starts the animation <paramref name="json"/> describes on a value at <paramref name="from"/>, moving at
    /// <paramref name="velocity"/>; null when it does not read. Reduced motion ends it at once (unless it says never).
    /// </summary>
    public static IReanimatedRun? Start(string json, double from, double velocity = 0, bool reduceMotion = false)
        => ForgeLibrary.StartDetached(json, from, velocity, reduceMotion);
}
