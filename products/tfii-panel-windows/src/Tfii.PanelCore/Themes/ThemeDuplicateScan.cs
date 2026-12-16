// The duplicate name rules of the theme format, read straight from the
// bytes, since a JSON document keeps whichever copy of a repeated name its
// reader chooses: a name appears once in its object, a name written with an
// escape is no name of the format, and format_version is written once at
// the top level whichever way its name is written.

using System;
using System.Collections.Generic;
using System.Text.Json;

namespace Tfii.PanelCore.Themes;

internal static class ThemeDuplicateScan
{
    private const string FormatVersionName = "format_version";

    /// <summary>Refuses a file that writes format_version at its top level more than once, in either way of writing it.</summary>
    internal static void CheckFormatVersionIsWrittenOnce(ReadOnlySpan<byte> bytes)
    {
        int written = 0;
        Scan(bytes, (depth, _, reader) =>
        {
            if (depth == 1 && reader.GetString() == FormatVersionName && ++written > 1)
            {
                throw ThemeRefusal.DuplicateField(FormatVersionName);
            }
        });
    }

    /// <summary>Refuses a repeated name in any object, and a name written with an escape.</summary>
    internal static void Check(ReadOnlySpan<byte> bytes)
    {
        Scan(bytes, (_, path, reader) =>
        {
            string name = reader.GetString()!;
            string field = ThemeRefusal.FieldPath(path.Parent, name);
            if (reader.ValueIsEscaped)
            {
                throw ThemeRefusal.UnknownField(field);
            }

            if (!path.Names.Add(name))
            {
                throw ThemeRefusal.DuplicateField(field);
            }
        });
    }

    private delegate void NameVisitor(int depth, ObjectPath path, Utf8JsonReader reader);

    private static void Scan(ReadOnlySpan<byte> bytes, NameVisitor visit)
    {
        Utf8JsonReader reader = new(bytes, new JsonReaderOptions { MaxDepth = 16 });
        Stack<ObjectPath> objects = new();
        string? pendingName = null;
        try
        {
            while (reader.Read())
            {
                switch (reader.TokenType)
                {
                    case JsonTokenType.StartObject:
                        string? parent = objects.Count == 0
                            ? null
                            : pendingName is null ? objects.Peek().Parent : ThemeRefusal.FieldPath(objects.Peek().Parent, pendingName);
                        objects.Push(new ObjectPath(parent));
                        pendingName = null;
                        break;
                    case JsonTokenType.EndObject:
                        objects.Pop();
                        break;
                    case JsonTokenType.PropertyName:
                        visit(objects.Count, objects.Peek(), reader);
                        pendingName = reader.GetString();
                        break;
                    default:
                        pendingName = null;
                        break;
                }
            }
        }
        catch (Exception failure) when (failure is JsonException or InvalidOperationException)
        {
            // InvalidOperationException: a name escaping a lone surrogate,
            // which no string can hold.
            throw ThemeRefusal.MalformedDocument();
        }
    }

    private sealed class ObjectPath(string? parent)
    {
        public string? Parent { get; } = parent;

        public HashSet<string> Names { get; } = new(StringComparer.Ordinal);
    }
}
