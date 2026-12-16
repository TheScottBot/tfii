using System;
using System.Linq;
using System.Text;
using System.Text.Json;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.Protocol;

namespace Tfii.PanelCore.Tests;

/// <summary>
/// The generated readers' rules beyond unknown and repeated keys, each read
/// from a whole line where a line can carry it, and from the type itself
/// where the rule lives in one place of the shared reader.
/// </summary>
[TestClass]
public sealed class GeneratedReaderTests
{
    // JSON's escape for a lone high surrogate, which is no Unicode text.
    private const string LoneSurrogate = "\\ud800";

    [TestMethod]
    public void ALoneSurrogateInAMethodIsAnInvalidLine()
    {
        string line = """{"jsonrpc":"2.0","id":1,"result":{"method":""" + "\"" + LoneSurrogate + "\"}}";
        Assert.AreEqual(LineRefusal.Invalid, RefusalOf(line));
    }

    [TestMethod]
    public void ALoneSurrogateInAMemberNameIsRefusedWhereObjectsAreRead()
    {
        // ReadObject, for a record's members.
        RefuseAsBound(() => ProtocolVersion.FromJson(Parse("""{"major":0,""" + "\"" + LoneSurrogate + "\":1}")));

        // PresentNames, for a choice told apart by which key is present.
        RefuseAsBound(() => Response.FromJson(Parse("""{"jsonrpc":"2.0","id":1,""" + "\"" + LoneSurrogate + "\":1}")));
        Assert.AreEqual(
            LineRefusal.Invalid,
            RefusalOf("""{"jsonrpc":"2.0","id":1,""" + "\"" + LoneSurrogate + "\":1}"));
    }

    [TestMethod]
    public void ALoneSurrogateInADiscriminatorOrAConstantIsRefused()
    {
        // ReadDiscriminator.
        RefuseAsBound(() => Notification.FromJson(Parse("""{"jsonrpc":"2.0","method":""" + "\"" + LoneSurrogate + "\",\"params\":{}}")));

        // CheckConstant, the jsonrpc of a request read by its method.
        RefuseAsBound(() => Request.FromJson(Parse("""{"jsonrpc":""" + "\"" + LoneSurrogate + "\",\"id\":1,\"method\":\"providers.list\",\"params\":{}}")));
    }

    [TestMethod]
    public void AStringOverItsLengthIsAnInvalidLine()
    {
        string overLong = new('a', InstanceLabel.MaximumLength + 1);
        string line = DaemonLines.Providers(1).Replace("\"main\"", "\"" + overLong + "\"", StringComparison.Ordinal);
        Assert.AreEqual(LineRefusal.Invalid, RefusalOf(line));

        string atTheBound = new('a', InstanceLabel.MaximumLength);
        Assert.AreEqual(atTheBound, InstanceLabel.FromJson(Parse("\"" + atTheBound + "\"")).Value);
    }

    [TestMethod]
    public void AnIntegerOutsideItsRangeIsAnInvalidLine()
    {
        foreach (string processId in new[] { "4294967296", "-1" })
        {
            string line = DaemonLines.Providers(1).Replace("4242", processId, StringComparison.Ordinal);
            Assert.AreEqual(LineRefusal.Invalid, RefusalOf(line), processId);
        }

        Assert.AreEqual(4_294_967_295L, ProcessId.FromJson(Parse("4294967295")).Value);
    }

    [TestMethod]
    public void AFractionAnExponentOrNegativeZeroIsNoWholeNumber()
    {
        foreach (string number in new[] { "1.5", "1.0", "1e3", "1E3", "-0" })
        {
            ProtocolBoundException refusal = RefuseAsBound(() => ProcessId.FromJson(Parse(number)));
            Assert.AreEqual("is not a whole number", refusal.Explanation, number);
        }

        Assert.AreEqual(0L, ProcessId.FromJson(Parse("0")).Value);
    }

    [TestMethod]
    public void AListOverItsCountIsRefusedBeforeAnyElementIsRead()
    {
        // Every element is invalid, so only a count checked first gives the
        // count's refusal.
        string elements = string.Join(",", Enumerable.Repeat("null", AliasNameList.MaximumCount + 1));
        ProtocolBoundException refusal = RefuseAsBound(() => AliasNameList.FromJson(Parse("[" + elements + "]")));
        Assert.AreEqual(
            $"{AliasNameList.MaximumCount + 1} elements is over the maximum of {AliasNameList.MaximumCount}",
            refusal.Explanation);

        string fullList = string.Join(",", Enumerable.Repeat("\"alias\"", AliasNameList.MaximumCount));
        Assert.AreEqual(AliasNameList.MaximumCount, AliasNameList.FromJson(Parse("[" + fullList + "]")).Elements.Count);
    }

    [TestMethod]
    public void NullForAnOptionalFieldIsAnInvalidLineNotAnAbsentField()
    {
        string line = DaemonLines.Providers(1).Replace("\"process_id\":4242", "\"process_id\":null", StringComparison.Ordinal);
        Assert.AreEqual(LineRefusal.Invalid, RefusalOf(line));

        string absent = DaemonLines.Providers(1).Replace(",\"process_id\":4242", string.Empty, StringComparison.Ordinal);
        Assert.IsInstanceOfType(ProtocolLine.Decode(Encoding.UTF8.GetBytes(absent)), typeof(IncomingMessage.ResponseLine));
    }

    [TestMethod]
    public void AnUnknownDiscriminatorValueMatchesNoAlternative()
    {
        string line = DaemonLines.Focused(1).Replace("\"focused\"", "\"vanished\"", StringComparison.Ordinal);
        Assert.AreEqual(LineRefusal.Invalid, RefusalOf(line));

        ProtocolBoundException refusal = RefuseAsBound(() => FocusOutcome.FromJson(Parse("""{"result":"vanished"}""")));
        Assert.AreEqual("matches no alternative", refusal.Explanation);
    }

    private static LineRefusal RefusalOf(string line)
    {
        return Assert.ThrowsException<LineRefusedException>(() => ProtocolLine.Decode(Encoding.UTF8.GetBytes(line))).Refusal;
    }

    private static ProtocolBoundException RefuseAsBound(Action read)
    {
        // ThrowsException wants this exact type, so an InvalidOperationException
        // from System.Text.Json fails the test rather than passing it.
        return Assert.ThrowsException<ProtocolBoundException>(read);
    }

    private static JsonElement Parse(string json)
    {
        using JsonDocument document = JsonDocument.Parse(json);
        return document.RootElement.Clone();
    }
}
