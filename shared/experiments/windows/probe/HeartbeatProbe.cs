// Experiment 13's task action (WD19): started by the per user scheduled task,
// it appends a start line to the heartbeat file in the folder the kit names,
// then waits. When the kit leaves an exit request file there, it removes it
// and exits with code 3, a failure distinct from being killed. It ends on its
// own after its time limit, so it never outlives the experiment for long.

using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using System.Threading;

namespace TfiiExperimentProbe
{
    internal static class HeartbeatProbe
    {
        private const int FailureExitCode = 3;
        private const int MissingFolderExitCode = 4;
        private const int WriteAttemptLimit = 20;

        internal static int Beat(ProbeArguments probeArguments)
        {
            string folderPath = probeArguments.Text("folder", null);
            if (folderPath == null || !Directory.Exists(folderPath))
            {
                return MissingFolderExitCode;
            }
            long timeLimitSeconds = probeArguments.Number("seconds", 1800);
            string heartbeatPath = Path.Combine(folderPath, "heartbeat.txt");
            string exitRequestPath = Path.Combine(folderPath, "exit-request.txt");
            int processId = Process.GetCurrentProcess().Id;
            AppendLine(heartbeatPath, "start", processId, 0);
            DateTime deadline = DateTime.UtcNow.AddSeconds(timeLimitSeconds);
            while (DateTime.UtcNow < deadline)
            {
                if (File.Exists(exitRequestPath))
                {
                    try
                    {
                        File.Delete(exitRequestPath);
                    }
                    catch (IOException)
                    {
                        // Removed by the kit already, or still being written;
                        // the exit goes ahead either way.
                    }
                    AppendLine(heartbeatPath, "exit", processId, FailureExitCode);
                    return FailureExitCode;
                }
                Thread.Sleep(250);
            }
            AppendLine(heartbeatPath, "limit", processId, 0);
            return 0;
        }

        private static void AppendLine(string heartbeatPath, string eventText, int processId, int exitCode)
        {
            string line = string.Join("\t", new string[]
            {
                eventText,
                ProbeClock.UnixMilliseconds().ToString(CultureInfo.InvariantCulture),
                processId.ToString(CultureInfo.InvariantCulture),
                exitCode.ToString(CultureInfo.InvariantCulture)
            });
            for (int attemptIndex = 0; attemptIndex < WriteAttemptLimit; attemptIndex += 1)
            {
                try
                {
                    using (FileStream stream = new FileStream(heartbeatPath, FileMode.Append, FileAccess.Write, FileShare.ReadWrite))
                    using (StreamWriter writer = new StreamWriter(stream, new UTF8Encoding(false)))
                    {
                        writer.WriteLine(line);
                    }
                    return;
                }
                catch (IOException)
                {
                    Thread.Sleep(50);
                }
            }
        }
    }
}
