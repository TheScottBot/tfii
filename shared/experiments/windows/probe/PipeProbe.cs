// Experiment 11's named pipe (WD15): a server whose pipe admits only the
// current user's SID and which reads each client's user from its token, a
// client that connects as the user, as the anonymous identity or with a
// restricted token in which the user's SID is deny only, and a bare pipe
// creation for testing whether a name another process holds is refused. No
// second account and no administrator rights are needed.

using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using System.Threading;

namespace TfiiExperimentProbe
{
    internal static class PipeProbe
    {
        private const uint PipeBufferSize = 4096;
        private const int ExchangeLimit = 256;
        private const int BusyRetryLimit = 10;

        private static uint OpenMode(bool firstInstance)
        {
            return NativeMethods.PipeAccessDuplex | (firstInstance ? NativeMethods.FileFlagFirstPipeInstance : 0);
        }

        private static uint PipeMode()
        {
            return NativeMethods.PipeTypeByte | NativeMethods.PipeWait | NativeMethods.PipeRejectRemoteClients;
        }

        private static string FullPipeName(ProbeArguments probeArguments)
        {
            return "\\\\.\\pipe\\" + probeArguments.Text("name", "tfii-experiment-11");
        }

        internal static void Serve(ProbeOutput output, ProbeArguments probeArguments)
        {
            string pipeName = FullPipeName(probeArguments);
            long timeLimitSeconds = probeArguments.Number("seconds", 300);
            string userSid = WindowsIdentity.GetCurrent().User.Value;
            string requestedDescriptor = "D:P(A;;GA;;;" + userSid + ")";
            int createError;
            IntPtr firstInstance = CreateRestrictedInstance(pipeName, requestedDescriptor, true, out createError);
            bool created = firstInstance != NativeMethods.InvalidHandleValue;
            output.Write("server",
                "userSidText", userSid,
                "requestedSddlText", requestedDescriptor,
                "created", created,
                "errorCode", createError,
                "errorText", createError != 0 ? Win32Error.Describe(createError) : null,
                "firstPipeInstanceFlag", true,
                "rejectRemoteClients", true,
                "maximumInstances", NativeMethods.PipeUnlimitedInstances);
            if (!created)
            {
                output.Write("ready", "created", false);
                return;
            }
            int descriptorReadError;
            string descriptorText = ReadDescriptor(firstInstance, out descriptorReadError);
            output.Write("descriptor", "sddlText", descriptorText, "readError", descriptorReadError);
            Thread acceptor = new Thread(delegate ()
            {
                AcceptClients(output, pipeName, requestedDescriptor, userSid, firstInstance);
            });
            acceptor.IsBackground = true;
            acceptor.Start();
            output.Write("ready", "created", true);
            MessageLoop.WaitUntilStopped(timeLimitSeconds);
        }

        private static IntPtr CreateRestrictedInstance(string pipeName, string descriptorText, bool firstInstance, out int createError)
        {
            IntPtr securityDescriptor;
            uint descriptorSize;
            if (!NativeMethods.ConvertStringSecurityDescriptorToSecurityDescriptor(descriptorText, NativeMethods.SecurityDescriptorRevision, out securityDescriptor, out descriptorSize))
            {
                createError = Marshal.GetLastWin32Error();
                return NativeMethods.InvalidHandleValue;
            }
            try
            {
                SecurityAttributes attributes = new SecurityAttributes();
                attributes.Length = Marshal.SizeOf(typeof(SecurityAttributes));
                attributes.SecurityDescriptor = securityDescriptor;
                attributes.InheritHandle = 0;
                IntPtr instance = NativeMethods.CreateNamedPipe(pipeName, OpenMode(firstInstance), PipeMode(), NativeMethods.PipeUnlimitedInstances, PipeBufferSize, PipeBufferSize, 0, ref attributes);
                createError = instance == NativeMethods.InvalidHandleValue ? Marshal.GetLastWin32Error() : 0;
                return instance;
            }
            finally
            {
                NativeMethods.LocalFree(securityDescriptor);
            }
        }

        private static string ReadDescriptor(IntPtr instance, out int readError)
        {
            uint wantedParts = NativeMethods.OwnerSecurityInformation | NativeMethods.GroupSecurityInformation | NativeMethods.DaclSecurityInformation | NativeMethods.LabelSecurityInformation;
            IntPtr owner;
            IntPtr group;
            IntPtr dacl;
            IntPtr sacl;
            IntPtr securityDescriptor;
            uint result = NativeMethods.GetSecurityInfo(instance, NativeMethods.KernelObjectType, wantedParts, out owner, out group, out dacl, out sacl, out securityDescriptor);
            if (result != 0)
            {
                readError = (int)result;
                return null;
            }
            try
            {
                IntPtr descriptorText;
                uint descriptorTextLength;
                if (!NativeMethods.ConvertSecurityDescriptorToStringSecurityDescriptor(securityDescriptor, NativeMethods.SecurityDescriptorRevision, wantedParts, out descriptorText, out descriptorTextLength))
                {
                    readError = Marshal.GetLastWin32Error();
                    return null;
                }
                try
                {
                    readError = 0;
                    return Marshal.PtrToStringUni(descriptorText);
                }
                finally
                {
                    NativeMethods.LocalFree(descriptorText);
                }
            }
            finally
            {
                NativeMethods.LocalFree(securityDescriptor);
            }
        }

        // Serves one client at a time. The next instance is created before the
        // current one is closed, so the name is held throughout.
        private static void AcceptClients(ProbeOutput output, string pipeName, string descriptorText, string userSid, IntPtr firstInstance)
        {
            IntPtr instance = firstInstance;
            while (true)
            {
                bool connected = NativeMethods.ConnectNamedPipe(instance, IntPtr.Zero);
                int connectError = connected ? 0 : Marshal.GetLastWin32Error();
                if (!connected && connectError != NativeMethods.ErrorPipeConnected)
                {
                    output.Write("connectionFailed", "errorCode", connectError);
                    return;
                }
                ExamineClient(output, instance, userSid);
                int createError;
                IntPtr nextInstance = CreateRestrictedInstance(pipeName, descriptorText, false, out createError);
                NativeMethods.DisconnectNamedPipe(instance);
                NativeMethods.CloseHandle(instance);
                if (nextInstance == NativeMethods.InvalidHandleValue)
                {
                    output.Write("nextInstanceFailed", "errorCode", createError);
                    return;
                }
                instance = nextInstance;
            }
        }

        private static void ExamineClient(ProbeOutput output, IntPtr instance, string userSid)
        {
            byte[] request = new byte[ExchangeLimit];
            uint bytesRead;
            bool readSucceeded = NativeMethods.ReadFile(instance, request, (uint)request.Length, out bytesRead, IntPtr.Zero);
            int readError = readSucceeded ? 0 : Marshal.GetLastWin32Error();

            bool impersonated = NativeMethods.ImpersonateNamedPipeClient(instance);
            int impersonateError = impersonated ? 0 : Marshal.GetLastWin32Error();
            string impersonatedSid = null;
            int impersonationLevel = -1;
            int threadTokenError = 0;
            if (impersonated)
            {
                try
                {
                    IntPtr threadToken;
                    if (NativeMethods.OpenThreadToken(NativeMethods.GetCurrentThread(), NativeMethods.TokenQuery, true, out threadToken))
                    {
                        try
                        {
                            impersonatedSid = TokenFacts.UserSidText(threadToken);
                            impersonationLevel = TokenFacts.ReadInteger(threadToken, NativeMethods.TokenInformationImpersonationLevel);
                        }
                        finally
                        {
                            NativeMethods.CloseHandle(threadToken);
                        }
                    }
                    else
                    {
                        threadTokenError = Marshal.GetLastWin32Error();
                    }
                }
                finally
                {
                    NativeMethods.RevertToSelf();
                }
            }

            uint clientProcessId;
            bool clientProcessIdRead = NativeMethods.GetNamedPipeClientProcessId(instance, out clientProcessId);
            string processSid = null;
            int processTokenError = 0;
            if (clientProcessIdRead)
            {
                processSid = ProcessUserSid(clientProcessId, out processTokenError);
            }

            byte[] reply = Encoding.UTF8.GetBytes("served\n");
            uint bytesWritten;
            bool replySent = NativeMethods.WriteFile(instance, reply, (uint)reply.Length, out bytesWritten, IntPtr.Zero);
            output.Write("connection",
                "readSucceeded", readSucceeded,
                "readError", readError,
                "requestText", readSucceeded ? Encoding.UTF8.GetString(request, 0, (int)bytesRead).Trim() : null,
                "impersonated", impersonated,
                "impersonateError", impersonateError,
                "impersonatedSidText", impersonatedSid,
                "impersonationLevel", impersonationLevel,
                "threadTokenError", threadTokenError,
                "impersonatedMatchesUser", impersonatedSid == userSid,
                "clientProcessIdRead", clientProcessIdRead,
                "clientProcessId", clientProcessId,
                "processSidText", processSid,
                "processTokenError", processTokenError,
                "processMatchesUser", processSid == userSid,
                "replySent", replySent,
                "unixMilliseconds", ProbeClock.UnixMilliseconds());
        }

        private static string ProcessUserSid(uint processId, out int tokenError)
        {
            tokenError = 0;
            IntPtr processHandle = NativeMethods.OpenProcess(NativeMethods.ProcessQueryLimitedInformation, false, processId);
            if (processHandle == IntPtr.Zero)
            {
                tokenError = Marshal.GetLastWin32Error();
                return null;
            }
            try
            {
                IntPtr processToken;
                if (!NativeMethods.OpenProcessToken(processHandle, NativeMethods.TokenQuery, out processToken))
                {
                    tokenError = Marshal.GetLastWin32Error();
                    return null;
                }
                try
                {
                    return TokenFacts.UserSidText(processToken);
                }
                finally
                {
                    NativeMethods.CloseHandle(processToken);
                }
            }
            finally
            {
                NativeMethods.CloseHandle(processHandle);
            }
        }

        // Takes on the identity, opens the pipe and goes back to the process's
        // own user straight away: under the anonymous token even loading a
        // .NET type or reading configuration can be refused, so nothing but
        // the open runs between taking on the identity and reverting. The
        // records are written afterwards, and anything that throws on the way
        // is recorded as the step it stopped.
        internal static void Connect(ProbeOutput output, ProbeArguments probeArguments)
        {
            string pipeName = FullPipeName(probeArguments);
            string identityText = probeArguments.Text("identity", "user");
            string processUserSid = WindowsIdentity.GetCurrent().User.Value;
            IntPtr restrictedToken = IntPtr.Zero;
            bool impersonating = false;
            string impersonationStep = "none";
            int impersonationError = 0;
            ThreadIdentity threadIdentity = new ThreadIdentity();
            PipeOpening opening = new PipeOpening();
            string currentStep = "take on the identity";
            Exception failure = null;
            try
            {
                if (identityText == "anonymous")
                {
                    impersonationStep = "ImpersonateAnonymousToken";
                    impersonating = NativeMethods.ImpersonateAnonymousToken(NativeMethods.GetCurrentThread());
                    impersonationError = impersonating ? 0 : Marshal.GetLastWin32Error();
                }
                else if (identityText == "restricted")
                {
                    restrictedToken = CreateUserDenyOnlyToken(out impersonationStep, out impersonationError);
                    if (restrictedToken != IntPtr.Zero)
                    {
                        impersonationStep = "ImpersonateLoggedOnUser";
                        impersonating = NativeMethods.ImpersonateLoggedOnUser(restrictedToken);
                        impersonationError = impersonating ? 0 : Marshal.GetLastWin32Error();
                    }
                }
                if (identityText == "user" || impersonating)
                {
                    currentStep = "open the pipe";
                    opening = OpenPipe(pipeName);
                    if (impersonating)
                    {
                        currentStep = "open the thread token";
                        threadIdentity = OpenThreadIdentity();
                    }
                }
                currentStep = null;
            }
            catch (Exception caughtException)
            {
                failure = caughtException;
            }
            finally
            {
                if (impersonating)
                {
                    NativeMethods.RevertToSelf();
                }
                if (restrictedToken != IntPtr.Zero)
                {
                    NativeMethods.CloseHandle(restrictedToken);
                }
            }

            // As the process's own user from here on.
            try
            {
                if (failure != null)
                {
                    output.Write("error", "step", currentStep, "exceptionText", failure.GetType().FullName, "messageText", failure.Message);
                }
                WriteThreadIdentity(output, identityText, processUserSid, impersonating, impersonationStep, impersonationError, threadIdentity);
                if (identityText != "user" && !impersonating)
                {
                    output.Write("client", "attempted", false, "connected", false, "reasonText", "the identity could not be taken on, so connecting would only test the user's own identity");
                    return;
                }
                if (!opening.Attempted)
                {
                    output.Write("client", "attempted", false, "connected", false, "reasonText", "the open was not reached: " + currentStep);
                    return;
                }
                bool connected = opening.PipeEnd != NativeMethods.InvalidHandleValue;
                output.Write("client",
                    "attempted", true,
                    "identityText", identityText,
                    "connected", connected,
                    "errorCode", opening.OpenError,
                    "errorText", opening.OpenError != 0 ? Win32Error.Describe(opening.OpenError) : null,
                    "busyRetries", opening.BusyRetries,
                    "clientProcessId", Process.GetCurrentProcess().Id);
                if (connected)
                {
                    Exchange(output, opening.PipeEnd, identityText);
                }
            }
            finally
            {
                if (opening.Attempted && opening.PipeEnd != NativeMethods.InvalidHandleValue)
                {
                    NativeMethods.CloseHandle(opening.PipeEnd);
                }
            }
        }

        // What the open of the pipe returned, kept as plain values so they can
        // be written once the identity is dropped.
        private struct PipeOpening
        {
            internal bool Attempted;
            internal IntPtr PipeEnd;
            internal int OpenError;
            internal int BusyRetries;
        }

        // The impersonated thread's token facts, read while impersonating.
        private struct ThreadIdentity
        {
            internal bool Read;
            internal int Level;
            internal int UserDenyOnly;
            internal string UserSid;
            internal int TokenError;
        }

        private static PipeOpening OpenPipe(string pipeName)
        {
            PipeOpening opening = new PipeOpening();
            opening.Attempted = true;
            opening.PipeEnd = NativeMethods.InvalidHandleValue;
            for (int attemptIndex = 0; attemptIndex < BusyRetryLimit; attemptIndex += 1)
            {
                // Identification level only: the server may read who the client
                // is, but may not act as the client.
                opening.PipeEnd = NativeMethods.CreateFile(pipeName, NativeMethods.GenericRead | NativeMethods.GenericWrite, 0, IntPtr.Zero, NativeMethods.OpenExisting, NativeMethods.SecurityQualityOfServicePresent | NativeMethods.SecurityIdentification, IntPtr.Zero);
                if (opening.PipeEnd != NativeMethods.InvalidHandleValue)
                {
                    opening.OpenError = 0;
                    break;
                }
                opening.OpenError = Marshal.GetLastWin32Error();
                if (opening.OpenError != NativeMethods.ErrorPipeBusy)
                {
                    break;
                }
                opening.BusyRetries += 1;
                NativeMethods.WaitNamedPipe(pipeName, 1000);
            }
            return opening;
        }

        private static ThreadIdentity OpenThreadIdentity()
        {
            ThreadIdentity threadIdentity = new ThreadIdentity();
            threadIdentity.Level = -1;
            threadIdentity.UserDenyOnly = -1;
            IntPtr threadToken;
            if (!NativeMethods.OpenThreadToken(NativeMethods.GetCurrentThread(), NativeMethods.TokenQuery, true, out threadToken))
            {
                threadIdentity.TokenError = Marshal.GetLastWin32Error();
                return threadIdentity;
            }
            try
            {
                threadIdentity.Level = TokenFacts.ReadInteger(threadToken, NativeMethods.TokenInformationImpersonationLevel);
                threadIdentity.UserSid = TokenFacts.UserSidText(threadToken);
                threadIdentity.UserDenyOnly = TokenFacts.UserSidDenyOnly(threadToken);
                threadIdentity.Read = true;
            }
            finally
            {
                NativeMethods.CloseHandle(threadToken);
            }
            return threadIdentity;
        }

        private static void WriteThreadIdentity(ProbeOutput output, string identityText, string processUserSid, bool impersonating, string impersonationStep, int impersonationError, ThreadIdentity threadIdentity)
        {
            output.Write("identity",
                "identityText", identityText,
                "impersonating", impersonating,
                "impersonationStepText", impersonationStep,
                "impersonationError", impersonationError,
                "threadTokenRead", threadIdentity.Read,
                "threadImpersonationLevel", threadIdentity.Read ? threadIdentity.Level : -1,
                "threadUserSidText", threadIdentity.UserSid,
                "threadUserDenyOnly", threadIdentity.Read ? threadIdentity.UserDenyOnly : -1,
                "threadTokenError", threadIdentity.TokenError,
                "processUserSidText", processUserSid,
                "threadUserMatchesProcessUser", threadIdentity.UserSid == processUserSid);
        }

        // A copy of this process's token in which the user's SID is deny only,
        // so it can match deny entries but never an allow entry.
        private static IntPtr CreateUserDenyOnlyToken(out string failedStep, out int failureError)
        {
            failedStep = "OpenProcessToken";
            failureError = 0;
            IntPtr processToken;
            if (!NativeMethods.OpenProcessToken(NativeMethods.GetCurrentProcess(), NativeMethods.TokenDuplicate | NativeMethods.TokenQuery | NativeMethods.TokenImpersonate, out processToken))
            {
                failureError = Marshal.GetLastWin32Error();
                return IntPtr.Zero;
            }
            try
            {
                SecurityIdentifier userSid = WindowsIdentity.GetCurrent().User;
                byte[] sidBytes = new byte[userSid.BinaryLength];
                userSid.GetBinaryForm(sidBytes, 0);
                GCHandle pinnedSid = GCHandle.Alloc(sidBytes, GCHandleType.Pinned);
                try
                {
                    SidAndAttributes[] sidsToDisable = new SidAndAttributes[1];
                    sidsToDisable[0].Sid = pinnedSid.AddrOfPinnedObject();
                    sidsToDisable[0].Attributes = 0;
                    failedStep = "CreateRestrictedToken";
                    IntPtr restrictedToken;
                    if (!NativeMethods.CreateRestrictedToken(processToken, 0, 1, sidsToDisable, 0, IntPtr.Zero, 0, IntPtr.Zero, out restrictedToken))
                    {
                        failureError = Marshal.GetLastWin32Error();
                        return IntPtr.Zero;
                    }
                    return restrictedToken;
                }
                finally
                {
                    pinnedSid.Free();
                }
            }
            finally
            {
                NativeMethods.CloseHandle(processToken);
            }
        }

        private static void Exchange(ProbeOutput output, IntPtr pipeEnd, string identityText)
        {
            byte[] request = Encoding.UTF8.GetBytes("hello as " + identityText + "\n");
            uint bytesWritten;
            bool requestSent = NativeMethods.WriteFile(pipeEnd, request, (uint)request.Length, out bytesWritten, IntPtr.Zero);
            byte[] reply = new byte[ExchangeLimit];
            uint bytesRead = 0;
            bool replyRead = requestSent && NativeMethods.ReadFile(pipeEnd, reply, (uint)reply.Length, out bytesRead, IntPtr.Zero);
            uint serverProcessId;
            bool serverProcessIdRead = NativeMethods.GetNamedPipeServerProcessId(pipeEnd, out serverProcessId);
            output.Write("exchange",
                "requestSent", requestSent,
                "replyRead", replyRead,
                "replyText", replyRead ? Encoding.UTF8.GetString(reply, 0, (int)bytesRead).Trim() : null,
                "serverProcessIdRead", serverProcessIdRead,
                "serverProcessId", serverProcessId);
        }

        internal static void CreateInstance(ProbeOutput output, ProbeArguments probeArguments)
        {
            string pipeName = FullPipeName(probeArguments);
            bool firstInstance = probeArguments.Text("first", "true") == "true";
            long holdSeconds = probeArguments.Number("hold", 0);
            IntPtr instance = NativeMethods.CreateNamedPipeWithDefaultSecurity(pipeName, OpenMode(firstInstance), PipeMode(), NativeMethods.PipeUnlimitedInstances, PipeBufferSize, PipeBufferSize, 0, IntPtr.Zero);
            bool created = instance != NativeMethods.InvalidHandleValue;
            int createError = created ? 0 : Marshal.GetLastWin32Error();
            output.Write("instance",
                "firstPipeInstanceFlag", firstInstance,
                "created", created,
                "errorCode", createError,
                "errorText", createError != 0 ? Win32Error.Describe(createError) : null,
                "holdSeconds", holdSeconds);
            if (!created)
            {
                return;
            }
            try
            {
                if (holdSeconds > 0)
                {
                    output.Write("ready", "created", true);
                    MessageLoop.WaitUntilStopped(holdSeconds);
                }
            }
            finally
            {
                NativeMethods.CloseHandle(instance);
            }
        }
    }
}
