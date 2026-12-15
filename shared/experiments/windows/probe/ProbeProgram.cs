// The tfii experiment probe: one small Windows program, built on the machine
// by the experiment kit with the .NET Framework compiler, with one mode for
// each experiment that needs a real executable (9 to 13 of the
// specification's section 17). It is built as a windowless program, so it
// never shows a window and never holds the foreground, except in the summon
// modes of the rerun of experiment 12, which show one small window of their
// own for two seconds to see whether it can come to the front.
//
// Every mode writes its findings to standard output, one record per line: a
// record kind, then name=value fields, separated by tabs, with backslash,
// tab, carriage return and line feed escaped. The kit reads them, redacts
// them and writes the results; the probe itself writes no file, except the
// heartbeat mode, which the scheduled task starts and which writes only into
// the folder the kit names.
//
// Arguments: the mode, then name=value pairs. A mode that waits stops when
// the line stop arrives on standard input, when standard input closes, or
// at its time limit, whichever is first.

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using System.Threading;

namespace TfiiExperimentProbe
{
    internal static class ProbeProgram
    {
        [STAThread]
        private static int Main(string[] arguments)
        {
            ProbeOutput output = new ProbeOutput();
            if (arguments.Length == 0)
            {
                output.Write("error", "step", "read the mode", "messageText", "no mode was given");
                return 2;
            }
            ProbeArguments probeArguments = new ProbeArguments(arguments);
            string modeName = arguments[0];
            try
            {
                switch (modeName)
                {
                    case "windows":
                        WindowSurvey.WriteSurvey(output);
                        return 0;
                    case "window-events":
                        WindowEventWatch.Watch(output, probeArguments);
                        return 0;
                    case "focus":
                        ForegroundProbe.TryFocus(output, probeArguments);
                        return 0;
                    case "provider-focus":
                        ForegroundProbe.ServeFocus(output, probeArguments);
                        return 0;
                    case "summon-hot-key":
                        SummonProbe.SummonOnHotKey(output, probeArguments);
                        return 0;
                    case "summon-double-tap":
                        SummonProbe.SummonOnDoubleTap(output, probeArguments);
                        return 0;
                    case "pipe-server":
                        PipeProbe.Serve(output, probeArguments);
                        return 0;
                    case "pipe-client":
                        PipeProbe.Connect(output, probeArguments);
                        return 0;
                    case "pipe-create":
                        PipeProbe.CreateInstance(output, probeArguments);
                        return 0;
                    case "keyboard-hook":
                        KeyboardProbe.WatchModifiers(output, probeArguments);
                        return 0;
                    case "hot-keys":
                        KeyboardProbe.RegisterChords(output, probeArguments);
                        return 0;
                    case "heartbeat":
                        return HeartbeatProbe.Beat(probeArguments);
                    default:
                        output.Write("error", "step", "read the mode", "messageText", "unknown mode " + modeName);
                        return 2;
                }
            }
            catch (Exception caughtException)
            {
                output.Write("error", "step", "mode " + modeName, "exceptionText", caughtException.GetType().FullName, "messageText", caughtException.Message);
                return 2;
            }
        }
    }

    // The arguments after the mode, as name=value pairs.
    internal sealed class ProbeArguments
    {
        private readonly Dictionary<string, string> namedValues = new Dictionary<string, string>(StringComparer.Ordinal);
        private readonly List<string> repeatedValues = new List<string>();

        internal ProbeArguments(string[] arguments)
        {
            for (int argumentIndex = 1; argumentIndex < arguments.Length; argumentIndex += 1)
            {
                string argument = arguments[argumentIndex];
                int separatorIndex = argument.IndexOf('=');
                if (separatorIndex < 1)
                {
                    continue;
                }
                string argumentName = argument.Substring(0, separatorIndex);
                string argumentValue = argument.Substring(separatorIndex + 1);
                namedValues[argumentName] = argumentValue;
                repeatedValues.Add(argumentName + "=" + argumentValue);
            }
        }

        internal string Text(string argumentName, string defaultValue)
        {
            string argumentValue;
            return namedValues.TryGetValue(argumentName, out argumentValue) ? argumentValue : defaultValue;
        }

        internal long Number(string argumentName, long defaultValue)
        {
            string argumentValue;
            long parsedValue;
            if (namedValues.TryGetValue(argumentName, out argumentValue) && long.TryParse(argumentValue, NumberStyles.Integer, CultureInfo.InvariantCulture, out parsedValue))
            {
                return parsedValue;
            }
            return defaultValue;
        }

        // Every value given under one name, in order, for a name that repeats.
        internal List<string> All(string argumentName)
        {
            List<string> matchingValues = new List<string>();
            string prefix = argumentName + "=";
            foreach (string repeatedValue in repeatedValues)
            {
                if (repeatedValue.StartsWith(prefix, StringComparison.Ordinal))
                {
                    matchingValues.Add(repeatedValue.Substring(prefix.Length));
                }
            }
            return matchingValues;
        }
    }

    // Writes records to standard output as UTF-8, whatever the console's code
    // page, so titles keep every character.
    internal sealed class ProbeOutput
    {
        private readonly StreamWriter writer;
        private readonly object writeLock = new object();

        internal ProbeOutput()
        {
            writer = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false));
        }

        internal void Write(string recordKind, params object[] namesAndValues)
        {
            StringBuilder line = new StringBuilder(Escape(recordKind));
            for (int fieldIndex = 0; fieldIndex + 1 < namesAndValues.Length; fieldIndex += 2)
            {
                line.Append('\t');
                line.Append(Convert.ToString(namesAndValues[fieldIndex], CultureInfo.InvariantCulture));
                line.Append('=');
                line.Append(Escape(FormatValue(namesAndValues[fieldIndex + 1])));
            }
            lock (writeLock)
            {
                writer.WriteLine(line.ToString());
                writer.Flush();
            }
        }

        private static string FormatValue(object fieldValue)
        {
            if (fieldValue == null)
            {
                return string.Empty;
            }
            if (fieldValue is bool)
            {
                return (bool)fieldValue ? "true" : "false";
            }
            if (fieldValue is IntPtr)
            {
                return ((IntPtr)fieldValue).ToInt64().ToString(CultureInfo.InvariantCulture);
            }
            return Convert.ToString(fieldValue, CultureInfo.InvariantCulture);
        }

        private static string Escape(string fieldText)
        {
            if (fieldText == null)
            {
                return string.Empty;
            }
            StringBuilder escaped = new StringBuilder(fieldText.Length);
            foreach (char character in fieldText)
            {
                switch (character)
                {
                    case '\\':
                        escaped.Append("\\\\");
                        break;
                    case '\t':
                        escaped.Append("\\t");
                        break;
                    case '\r':
                        escaped.Append("\\r");
                        break;
                    case '\n':
                        escaped.Append("\\n");
                        break;
                    default:
                        escaped.Append(character);
                        break;
                }
            }
            return escaped.ToString();
        }
    }

    // A message loop on the calling thread that ends at a time limit or when
    // the kit says stop, for the modes whose callbacks need one.
    internal static class MessageLoop
    {
        internal static void RunUntilStopped(long timeLimitSeconds, Action<ThreadMessage> onMessage)
        {
            ThreadMessage message;
            // Creates this thread's message queue before anything posts to it.
            NativeMethods.PeekMessage(out message, IntPtr.Zero, 0, 0, NativeMethods.PeekNoRemove);
            uint loopThreadId = NativeMethods.GetCurrentThreadId();
            Thread stopReader = new Thread(delegate ()
            {
                try
                {
                    string inputLine;
                    while ((inputLine = StandardInputSignal.Input.ReadLine()) != null)
                    {
                        if (StandardInputSignal.IsCommand(inputLine, "stop"))
                        {
                            break;
                        }
                    }
                }
                catch (IOException)
                {
                    // A closed or missing standard input also means stop.
                }
                NativeMethods.PostThreadMessage(loopThreadId, NativeMethods.WindowMessageQuit, IntPtr.Zero, IntPtr.Zero);
            });
            stopReader.IsBackground = true;
            stopReader.Start();
            using (new Timer(delegate (object timerState)
            {
                NativeMethods.PostThreadMessage(loopThreadId, NativeMethods.WindowMessageQuit, IntPtr.Zero, IntPtr.Zero);
            }, null, TimeSpan.FromSeconds(timeLimitSeconds), TimeSpan.FromMilliseconds(-1)))
            {
                while (NativeMethods.GetMessage(out message, IntPtr.Zero, 0, 0) > 0)
                {
                    if (onMessage != null)
                    {
                        onMessage(message);
                    }
                    NativeMethods.TranslateMessage(ref message);
                    NativeMethods.DispatchMessage(ref message);
                }
            }
        }

        // Blocks until the kit says stop, standard input closes, or the time
        // limit passes, for the modes that need no message loop.
        internal static void WaitUntilStopped(long timeLimitSeconds)
        {
            ManualResetEvent stopped = new ManualResetEvent(false);
            Thread stopReader = new Thread(delegate ()
            {
                try
                {
                    string inputLine;
                    while ((inputLine = StandardInputSignal.Input.ReadLine()) != null && !StandardInputSignal.IsCommand(inputLine, "stop"))
                    {
                    }
                }
                catch (IOException)
                {
                    // A closed or missing standard input also means stop.
                }
                stopped.Set();
            });
            stopReader.IsBackground = true;
            stopReader.Start();
            stopped.WaitOne(TimeSpan.FromSeconds(timeLimitSeconds));
        }
    }

    // Standard input as the kit writes it, and one line from it within a
    // time limit, for a mode that waits for a signal rather than running a
    // message loop.
    internal static class StandardInputSignal
    {
        private static readonly object InputLock = new object();
        private static TextReader input;

        // The kit's .NET Framework writer to the probe's input uses the
        // kit's console code page, and on a UTF-8 console starts with a byte
        // order mark. Console.In would decode those bytes with the probe's
        // own console code page (the probe has its own hidden console), so
        // the mark arrives as three other characters and the first line
        // never matches. The raw stream is read as UTF-8 instead, with the
        // mark detected and dropped; the kit writes only ASCII lines.
        internal static TextReader Input
        {
            get
            {
                lock (InputLock)
                {
                    if (input == null)
                    {
                        input = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false), true);
                    }
                    return input;
                }
            }
        }

        internal static bool IsCommand(string inputLine, string commandText)
        {
            return inputLine != null && inputLine.Trim().TrimStart('\uFEFF').Trim() == commandText;
        }

        // Null at the limit or when the input closes; endOfInput says which.
        internal static string ReadLine(long timeLimitSeconds, out bool endOfInput)
        {
            string receivedLine = null;
            bool inputEnded = false;
            ManualResetEvent received = new ManualResetEvent(false);
            Thread lineReader = new Thread(delegate ()
            {
                try
                {
                    receivedLine = Input.ReadLine();
                    inputEnded = receivedLine == null;
                }
                catch (IOException)
                {
                    // A closed or missing standard input is no signal.
                    inputEnded = true;
                }
                received.Set();
            });
            lineReader.IsBackground = true;
            lineReader.Start();
            bool finished = received.WaitOne(TimeSpan.FromSeconds(timeLimitSeconds));
            endOfInput = finished && inputEnded;
            return finished ? receivedLine : null;
        }

        // The line's first code units in hex, at most eight, so a record
        // shows what arrived without carrying more of it.
        internal static string LeadingCodeUnits(string inputLine)
        {
            if (inputLine == null)
            {
                return "";
            }
            StringBuilder codeUnits = new StringBuilder();
            for (int unitIndex = 0; unitIndex < Math.Min(8, inputLine.Length); unitIndex += 1)
            {
                if (unitIndex > 0)
                {
                    codeUnits.Append(' ');
                }
                // U+ keeps a lone unit such as 0067 from reading as a number.
                codeUnits.Append("U+").Append(((int)inputLine[unitIndex]).ToString("X4"));
            }
            return codeUnits.ToString();
        }
    }

    internal static class ProbeClock
    {
        private static readonly long EpochTicks = new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc).Ticks;

        // Milliseconds since 1970 in UTC, which the kit's script can compute too,
        // so the probe's times and the script's prompts line up.
        internal static long UnixMilliseconds()
        {
            return (DateTime.UtcNow.Ticks - EpochTicks) / TimeSpan.TicksPerMillisecond;
        }
    }

    // What a token says about its user, elevation and integrity.
    internal static class TokenFacts
    {
        internal static string UserSidText(IntPtr tokenHandle)
        {
            return WithInformation<string>(tokenHandle, NativeMethods.TokenInformationUser, ReadLeadingSid, null);
        }

        // Whether the token's user SID is marked deny only
        // (SE_GROUP_USE_FOR_DENY_ONLY in TOKEN_USER's attributes), as in a
        // restricted token; -1 when it cannot be read.
        internal static int UserSidDenyOnly(IntPtr tokenHandle)
        {
            return WithInformation<int>(tokenHandle, NativeMethods.TokenInformationUser, delegate (IntPtr information)
            {
                return (Marshal.ReadInt32(information, IntPtr.Size) & 0x10) != 0 ? 1 : 0;
            }, -1);
        }

        internal static int ReadInteger(IntPtr tokenHandle, int informationClass)
        {
            return WithInformation<int>(tokenHandle, informationClass, delegate (IntPtr information)
            {
                return Marshal.ReadInt32(information);
            }, -1);
        }

        internal static string IntegrityLevelName(IntPtr tokenHandle)
        {
            string labelSid = WithInformation<string>(tokenHandle, NativeMethods.TokenInformationIntegrityLevel, ReadLeadingSid, null);
            if (labelSid == null)
            {
                return null;
            }
            int labelRid;
            string ridText = labelSid.Substring(labelSid.LastIndexOf('-') + 1);
            if (!int.TryParse(ridText, NumberStyles.Integer, CultureInfo.InvariantCulture, out labelRid))
            {
                return "unknown";
            }
            if (labelRid >= 0x4000)
            {
                return "system";
            }
            if (labelRid >= 0x3000)
            {
                return "high";
            }
            if (labelRid > 0x2000)
            {
                return "medium plus";
            }
            if (labelRid == 0x2000)
            {
                return "medium";
            }
            return labelRid >= 0x1000 ? "low" : "untrusted";
        }

        // TOKEN_USER and TOKEN_MANDATORY_LABEL both begin with a pointer to a
        // SID inside the same buffer, so it is read while the buffer lives.
        private static string ReadLeadingSid(IntPtr information)
        {
            return new SecurityIdentifier(Marshal.ReadIntPtr(information)).Value;
        }

        private static T WithInformation<T>(IntPtr tokenHandle, int informationClass, Func<IntPtr, T> readInformation, T fallback)
        {
            int neededLength;
            NativeMethods.GetTokenInformation(tokenHandle, informationClass, IntPtr.Zero, 0, out neededLength);
            if (neededLength <= 0)
            {
                return fallback;
            }
            IntPtr buffer = Marshal.AllocHGlobal(neededLength);
            try
            {
                if (!NativeMethods.GetTokenInformation(tokenHandle, informationClass, buffer, neededLength, out neededLength))
                {
                    return fallback;
                }
                return readInformation(buffer);
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
        }
    }

    // A process's program file name, never its folder, and its token facts.
    internal sealed class ProgramFacts
    {
        internal string ProgramText;
        internal int ProgramReadError;
        internal string IntegrityText;
        internal int Elevated = -1;
        internal int TokenReadError;

        private static readonly Dictionary<uint, ProgramFacts> KnownPrograms = new Dictionary<uint, ProgramFacts>();

        internal static ProgramFacts ForProcess(uint processId)
        {
            ProgramFacts knownFacts;
            if (KnownPrograms.TryGetValue(processId, out knownFacts))
            {
                return knownFacts;
            }
            ProgramFacts facts = new ProgramFacts();
            IntPtr processHandle = NativeMethods.OpenProcess(NativeMethods.ProcessQueryLimitedInformation, false, processId);
            if (processHandle == IntPtr.Zero)
            {
                facts.ProgramReadError = Marshal.GetLastWin32Error();
                facts.TokenReadError = facts.ProgramReadError;
                KnownPrograms[processId] = facts;
                return facts;
            }
            try
            {
                StringBuilder imageName = new StringBuilder(1024);
                uint imageNameLength = (uint)imageName.Capacity;
                if (NativeMethods.QueryFullProcessImageName(processHandle, 0, imageName, ref imageNameLength))
                {
                    facts.ProgramText = Path.GetFileName(imageName.ToString());
                }
                else
                {
                    facts.ProgramReadError = Marshal.GetLastWin32Error();
                }
                IntPtr tokenHandle;
                if (NativeMethods.OpenProcessToken(processHandle, NativeMethods.TokenQuery, out tokenHandle))
                {
                    try
                    {
                        facts.Elevated = TokenFacts.ReadInteger(tokenHandle, NativeMethods.TokenInformationElevation);
                        facts.IntegrityText = TokenFacts.IntegrityLevelName(tokenHandle);
                    }
                    finally
                    {
                        NativeMethods.CloseHandle(tokenHandle);
                    }
                }
                else
                {
                    facts.TokenReadError = Marshal.GetLastWin32Error();
                }
            }
            finally
            {
                NativeMethods.CloseHandle(processHandle);
            }
            KnownPrograms[processId] = facts;
            return facts;
        }
    }

    internal static class Win32Error
    {
        internal static string Describe(int errorCode)
        {
            return new Win32Exception(errorCode).Message;
        }
    }
}
