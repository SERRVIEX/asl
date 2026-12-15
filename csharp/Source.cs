#nullable enable
using System;
using System.Collections.Generic;
using System.IO;

namespace ASL;

/// <summary>A half-open range of characters in a source file.</summary>
/// <remarks>
/// Offsets rather than line and column, because that is what every phase actually compares and
/// stores. Turning one into a line and column costs a binary search and happens once, when a
/// diagnostic is printed.
/// </remarks>
/// <param name="Start">The first character.</param>
/// <param name="End">One past the last.</param>
public readonly record struct Span(int Start, int End)
{
    /// <summary>How many characters the span covers.</summary>
    public int Length => End - Start;

    /// <summary>True when the span covers nothing.</summary>
    public bool IsEmpty => End <= Start;

    /// <summary>The smallest span covering both.</summary>
    /// <param name="other">The other span.</param>
    /// <returns>The union.</returns>
    public Span To(Span other) => new(System.Math.Min(Start, other.Start), System.Math.Max(End, other.End));

    /// <inheritdoc/>
    public override string ToString() => $"[{Start}..{End})";
}

/// <summary>A position a person can act on.</summary>
/// <param name="Line">The one-based line.</param>
/// <param name="Column">The one-based column.</param>
public readonly record struct LineColumn(int Line, int Column)
{
    /// <inheritdoc/>
    public override string ToString() => $"{Line}:{Column}";
}

/// <summary>One source file, and the line table that turns offsets into positions.</summary>
/// <remarks>
/// The line starts are computed once when the file is created rather than each time a diagnostic
/// needs them. A file with an error usually has several, and scanning for newlines per diagnostic
/// turns a hundred errors into a hundred passes over the text.
/// </remarks>
public sealed class SourceFile
{
    private readonly int[] _lineStarts;

    /// <summary>What to call this file in a diagnostic.</summary>
    public string Name { get; }

    /// <summary>The file's text.</summary>
    public string Text { get; }

    /// <summary>How many lines it has.</summary>
    public int LineCount => _lineStarts.Length;

    /// <summary>Creates a file.</summary>
    /// <param name="name">What to call it in a diagnostic.</param>
    /// <param name="text">Its contents.</param>
    public SourceFile(string name, string text)
    {
        Name = name;
        Text = text;
        _lineStarts = BuildLineStarts(text);
    }

    /// <summary>Reads a file from disk.</summary>
    /// <param name="path">Where it is.</param>
    /// <returns>The file.</returns>
    public static SourceFile Load(string path) => new(path, File.ReadAllText(path));

    /// <summary>The text a span covers.</summary>
    /// <param name="span">The span.</param>
    /// <returns>The text.</returns>
    public ReadOnlySpan<char> TextOf(Span span)
        => Text.AsSpan(span.Start, System.Math.Min(span.Length, Text.Length - span.Start));

    /// <summary>Where an offset falls, as a person would say it.</summary>
    /// <param name="offset">The character offset.</param>
    /// <returns>The one-based line and column.</returns>
    public LineColumn PositionOf(int offset)
    {
        offset = System.Math.Clamp(offset, 0, Text.Length);

        int low = 0;
        int high = _lineStarts.Length - 1;
        while (low < high)
        {
            int middle = (low + high + 1) / 2;
            if (_lineStarts[middle] <= offset)
            {
                low = middle;
            }
            else
            {
                high = middle - 1;
            }
        }

        return new LineColumn(low + 1, offset - _lineStarts[low] + 1);
    }

    /// <summary>The text of one line, without its terminator.</summary>
    /// <param name="line">The one-based line number.</param>
    /// <returns>The line's text.</returns>
    public ReadOnlySpan<char> LineText(int line)
    {
        if (line < 1 || line > _lineStarts.Length)
        {
            return default;
        }

        int start = _lineStarts[line - 1];
        int end = line < _lineStarts.Length ? _lineStarts[line] : Text.Length;
        while (end > start && (Text[end - 1] == '\n' || Text[end - 1] == '\r'))
        {
            end--;
        }

        return Text.AsSpan(start, end - start);
    }

    private static int[] BuildLineStarts(string text)
    {
        var starts = new List<int> { 0 };
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '\n')
            {
                starts.Add(i + 1);
            }
        }

        return [.. starts];
    }
}
