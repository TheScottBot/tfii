// The bounded line codec (WD4), the C# counterpart of tfii_protocol::codec
// and of the macOS panel's MessageCodec.swift. A message is one line of
// JSON-RPC 2.0. Its length is checked before any parsing, and every message is
// read into the generated types, which refuse unknown fields and check every
// bound. No protocol type is written here.

using System;
using System.IO;
using System.Text;
using System.Text.Json;

namespace Tfii.Protocol;

/// <summary>What a line from the daemon held, once read into the generated types.</summary>
public abstract record IncomingMessage
{
    private IncomingMessage()
    {
    }

    /// <summary>The answer to a request.</summary>
    public sealed record ResponseLine(Response Response) : IncomingMessage;

    /// <summary>A notification, such as a change event.</summary>
    public sealed record NotificationLine(Notification Notification) : IncomingMessage;

    /// <summary>A request, which a daemon never sends a consumer.</summary>
    public sealed record RequestLine(Request Request) : IncomingMessage;
}

/// <summary>Why a line was refused, as a category a caller counts.</summary>
public enum LineRefusal
{
    /// <summary>Longer than the largest message.</summary>
    Oversized,

    /// <summary>Not UTF-8 JSON holding one object.</summary>
    Unparseable,

    /// <summary>JSON, but not a message the schema allows.</summary>
    Invalid,
}

/// <summary>A refused line. It never repeats what the line held.</summary>
public sealed class LineRefusedException : Exception
{
    public LineRefusedException()
        : this(LineRefusal.Invalid, "the line was refused")
    {
    }

    public LineRefusedException(string message)
        : this(LineRefusal.Invalid, message)
    {
    }

    public LineRefusedException(string message, Exception innerException)
        : base(message, innerException)
    {
        Refusal = LineRefusal.Invalid;
    }

    public LineRefusedException(LineRefusal refusal, string explanation)
        : base(explanation)
    {
        Refusal = refusal;
    }

    public LineRefusal Refusal { get; }
}

/// <summary>Writes and reads one protocol message per line.</summary>
public static class ProtocolLine
{
    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    private static readonly JsonDocumentOptions DocumentOptions = new()
    {
        AllowTrailingCommas = false,
        CommentHandling = JsonCommentHandling.Disallow,
        MaxDepth = 64,
    };

    /// <summary>
    /// The request as one line, its line feed included.
    /// </summary>
    /// <exception cref="LineRefusedException">When the message would be over the largest message.</exception>
    public static byte[] Encode(Request request)
    {
        ArgumentNullException.ThrowIfNull(request);
        using MemoryStream encoded = new();
        using (Utf8JsonWriter writer = new(encoded, new JsonWriterOptions { Indented = false }))
        {
            request.WriteJson(writer);
        }

        if (encoded.Length > ProtocolConstants.MaximumMessageBytes)
        {
            throw new LineRefusedException(
                LineRefusal.Oversized,
                $"the request is {encoded.Length} bytes, over the limit of {ProtocolConstants.MaximumMessageBytes}");
        }

        encoded.WriteByte((byte)'\n');
        return encoded.ToArray();
    }

    /// <summary>
    /// Reads one line, without its line feed: its length first, then its
    /// encoding, then the message by the schema.
    /// </summary>
    /// <exception cref="LineRefusedException">When the line is not a message.</exception>
    public static IncomingMessage Decode(ReadOnlySpan<byte> line)
    {
        if (line.Length > ProtocolConstants.MaximumMessageBytes)
        {
            throw new LineRefusedException(
                LineRefusal.Oversized,
                $"{line.Length} bytes is over the limit of {ProtocolConstants.MaximumMessageBytes}");
        }

        try
        {
            _ = StrictUtf8.GetCharCount(line);
        }
        catch (DecoderFallbackException)
        {
            throw new LineRefusedException(LineRefusal.Unparseable, "the line is not UTF-8");
        }

        JsonDocument document;
        try
        {
            document = JsonDocument.Parse(line.ToArray(), DocumentOptions);
        }
        catch (JsonException)
        {
            throw new LineRefusedException(LineRefusal.Unparseable, "the line is not JSON");
        }

        using (document)
        {
            JsonElement message = document.RootElement;
            if (message.ValueKind != JsonValueKind.Object)
            {
                throw new LineRefusedException(LineRefusal.Invalid, "a message is a JSON object");
            }

            try
            {
                // Comparing names unescapes them, and System.Text.Json throws
                // on an escaped lone surrogate, so the lookups are guarded too.
                bool hasMethod = message.TryGetProperty("method", out _);
                bool hasId = message.TryGetProperty("id", out _);
                if (hasMethod && hasId)
                {
                    return new IncomingMessage.RequestLine(Request.FromJson(message));
                }

                if (hasMethod)
                {
                    return new IncomingMessage.NotificationLine(Notification.FromJson(message));
                }

                return new IncomingMessage.ResponseLine(Response.FromJson(message));
            }
            catch (ProtocolBoundException refusal)
            {
                throw new LineRefusedException(LineRefusal.Invalid, refusal.Message);
            }
            catch (InvalidOperationException)
            {
                throw new LineRefusedException(LineRefusal.Invalid, "a name in the line is not valid Unicode text");
            }
        }
    }
}
