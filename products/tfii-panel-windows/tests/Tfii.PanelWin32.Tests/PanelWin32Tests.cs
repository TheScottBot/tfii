using System;
using System.Diagnostics;
using System.Globalization;
using System.IO.Pipes;
using System.Security.Principal;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Tfii.PanelCore.Daemon;
using Tfii.PanelCore.Triggers;
using Tfii.PanelWin32;
using Tfii.Protocol;

[assembly: DoNotParallelize]

namespace Tfii.PanelWin32.Tests;

/// <summary>The thin layer against Windows and the tfii C ABI library, on Windows only.</summary>
[TestClass]
public sealed class PanelWin32Tests
{
    [TestMethod]
    public void TheSharedLendingRuleIsReachedThroughTheCAbi()
    {
        RustPanelRules rules = new();
        ProviderSummaryList providers = Listing(Environment.ProcessId);
        LendingOutcome outcome = rules.LendTo(new ProviderId("win32-windows"), providers);

        // A test process may or may not hold the foreground; either way the
        // process lent to, or refused for, is the session's own.
        Assert.IsTrue(outcome.Status is LendingStatus.Lent or LendingStatus.Refused, outcome.Status.ToString());
        Assert.AreEqual((uint)Environment.ProcessId, outcome.ProcessId);

        LendingOutcome unknown = rules.LendTo(new ProviderId("not-listed"), providers);
        Assert.AreEqual(new LendingOutcome(LendingStatus.NoProcessKnown, 0), unknown);
    }

    [TestMethod]
    public void ProviderTextIsShownByTheSharedRule()
    {
        RustPanelRules rules = new();
        Assert.AreEqual("Planning[2J", rules.Displayable("Plan\u200b\u202ening\u001b[2J"));
        Assert.AreEqual(string.Empty, rules.Displayable(string.Empty));

        // Text the rule keeps whole fills the destination exactly, so a
        // capacity one byte short is caught.
        Assert.AreEqual("Inbox", rules.Displayable("Inbox"));
        Assert.AreEqual("Café ✓", rules.Displayable("Café ✓"));
    }

    /// <summary>What stands behind a wait, only to end a test that would otherwise never end.</summary>
    private static readonly TimeSpan Backstop = TimeSpan.FromSeconds(30);

    [TestMethod]
    public void TheOwnUserAndSessionAreRead()
    {
        Win32AccountIdentity identity = new();
        StringAssert.StartsWith(identity.OwnUserSecurityIdentifier() ?? string.Empty, "S-1-");
        using Process current = Process.GetCurrentProcess();
        Assert.AreEqual((uint)current.SessionId, identity.SessionId());
    }

    [TestMethod]
    public void NoDaemonPipeIsReportedMissing()
    {
        PipeOpening opening = new Win32PipeOpener().Open(@"\\.\pipe\tfii-test-" + Guid.NewGuid().ToString("N"));
        Assert.AreEqual(PipeOpenStatus.Missing, opening.Status);
        Assert.IsNull(opening.Pipe);
    }

    [TestMethod]
    public async Task TheServerUserIsReadFromARealPipeOfThisUser()
    {
        using NamedPipeServerStream server = OneInstanceServer(out string pipePath);
        Task connected = server.WaitForConnectionAsync();
        PipeOpening opening = new Win32PipeOpener().Open(pipePath);
        Assert.AreEqual(PipeOpenStatus.Opened, opening.Status, opening.SystemErrorCode.ToString(CultureInfo.InvariantCulture));
        using IDaemonPipe pipe = opening.Pipe!;
        await connected.WaitAsync(Backstop);

        using WindowsIdentity current = WindowsIdentity.GetCurrent();
        Assert.IsNotNull(current.User);
        Assert.AreEqual(current.User.Value, pipe.ServerUserSecurityIdentifier());
        // Made with no descriptor of its own, the pipe belongs to whatever
        // this token gives what it makes to: the user, or for an administrator
        // the Administrators group.
        Assert.IsNotNull(current.Owner);
        Assert.AreEqual(current.Owner.Value, pipe.OwnerSecurityIdentifier());

        // The opened handle carries bytes to the server. The server has no
        // buffer, so a write completes only as it is read: the read starts
        // first.
        byte[] sent = [0x7B, 0x7D, 0x0A];
        Task<byte[]> reading = ReadExactly(server, sent.Length);
        await pipe.WriteAsync(sent, CancellationToken.None).WaitAsync(Backstop);
        CollectionAssert.AreEqual(sent, await reading.WaitAsync(Backstop));
    }

    [TestMethod]
    public async Task APipeWhoseEveryInstanceIsConnectedIsReportedBusy()
    {
        using NamedPipeServerStream server = OneInstanceServer(out string pipePath);
        Task connected = server.WaitForConnectionAsync();
        Win32PipeOpener opener = new();
        PipeOpening first = opener.Open(pipePath);
        using IDaemonPipe firstPipe = first.Pipe!;
        await connected.WaitAsync(Backstop);

        PipeOpening second = opener.Open(pipePath);
        Assert.AreEqual(PipeOpenStatus.Busy, second.Status);
        Assert.AreEqual(NativeMethods.ErrorPipeBusy, second.SystemErrorCode);
        Assert.IsNull(second.Pipe);
    }

    [TestMethod]
    public void AChordRegistersOnceAndASecondRegistrationIsRefusedWith1409()
    {
        Win32HotKeyRegistrar registrar = new();
        KeyChord chord = ((SummonTrigger.Chord)SummonTrigger.Parse("control+alt+shift+f19")).KeyChord;
        HotKeyRegistrationResult first = SummonHotKey.Register(registrar, chord);
        try
        {
            Assert.IsTrue(first is HotKeyRegistrationResult.Registered, first.ToString());
            int secondIdentifier = SummonHotKey.Identifier + 1;
            int refused = registrar.Register(secondIdentifier, chord.HotKeyModifierFlags, chord.Key.VirtualKey);
            Assert.AreEqual(SummonHotKey.HotKeyAlreadyRegistered, refused);
        }
        finally
        {
            registrar.Unregister(SummonHotKey.Identifier);
        }
    }

    private static async Task<byte[]> ReadExactly(NamedPipeServerStream server, int byteCount)
    {
        byte[] received = new byte[byteCount];
        int filled = 0;
        while (filled < byteCount)
        {
            int read = await server.ReadAsync(received.AsMemory(filled));
            Assert.AreNotEqual(0, read, "the pipe closed early");
            filled += read;
        }

        return received;
    }

    /// <summary>A pipe this process serves with a single instance, under a name no other test uses.</summary>
    private static NamedPipeServerStream OneInstanceServer(out string pipePath)
    {
        string name = "tfii-test-" + Guid.NewGuid().ToString("N");
        pipePath = @"\\.\pipe\" + name;
        return new NamedPipeServerStream(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous);
    }

    private static ProviderSummaryList Listing(int processId)
    {
        string json = """[{"provider_id":"win32-windows","display_name":"Windows","sessions":[{"instance_label":"main","status":{"state":"healthy"},"process_id":"""
            + processId.ToString(CultureInfo.InvariantCulture)
            + "}]}]";
        return ProviderSummaryList.FromJson(JsonDocument.Parse(json).RootElement);
    }
}
