// Experiment 9's event watch: out of context window event hooks for a timed
// period while the author acts, checked against a poll of every top level
// window once a second. A change the poll sees with no matching event is a
// gap in the hooks. The same changes are also counted for the windows the
// publishing rule would publish only, which is what tfii's provider follows.
// A ready record says when the hooks are installed. Only counts, kinds and
// times are written; no title.
//
// An event's time is stored for its window before the top level test, since
// a create can arrive after its window is already gone, when the test can no
// longer say it was top level; and a destroy counts as top level when either
// of the last two polls knew the window, since it can arrive after the next
// poll has dropped it.

using System;
using System.Collections.Generic;

namespace TfiiExperimentProbe
{
    internal sealed class EventTally
    {
        internal string KindText;
        internal bool Installed;
        internal int InstallError;
        internal long AllCount;
        internal long TopLevelCount;
        internal long CurrentSecond = -1;
        internal long CountInCurrentSecond;
        internal long MaximumPerSecond;
        internal long DelaySum;
        internal long DelayCount;
        internal long MaximumDelay;
    }

    internal sealed class PollChange
    {
        internal long PolledAt;
        internal long PreviousPollAt;
        internal IntPtr WindowHandle;
        internal string KindText;
    }

    internal static class WindowEventWatch
    {
        private const int StoredTimeLimit = 200000;
        private const int ProgramTallyLimit = 25;
        private const long MatchSlackMilliseconds = 1500;

        private static readonly Dictionary<uint, EventTally> Tallies = new Dictionary<uint, EventTally>();
        private static readonly Dictionary<string, List<long>> EventTimes = new Dictionary<string, List<long>>(StringComparer.Ordinal);
        private static readonly Dictionary<string, long> NameChangesByProgram = new Dictionary<string, long>(StringComparer.OrdinalIgnoreCase);
        private static readonly Dictionary<IntPtr, long> AppearedAt = new Dictionary<IntPtr, long>();
        private static readonly List<PollChange> Changes = new List<PollChange>();
        private static Dictionary<IntPtr, WindowState> lastSnapshot = new Dictionary<IntPtr, WindowState>();
        private static Dictionary<IntPtr, WindowState> earlierSnapshot = new Dictionary<IntPtr, WindowState>();
        private static HashSet<IntPtr> lastPublishable = new HashSet<IntPtr>();
        private static readonly List<PollChange> PublishableChanges = new List<PollChange>();
        private static IntPtr lastForeground;
        private static long watchStartedAt;
        private static long lastEventAt;
        private static long longestQuietMilliseconds;
        private static long lastPollAt;
        private static long pollCount;
        private static int storedTimeCount;
        private static long droppedTimeCount;
        private static long shortLivedUnderOneSecond;
        private static long shortLivedUnderFiveSeconds;
        private static WinEventCallback eventCallback;

        // 0x0020 is the switch of the input desktop (the lock screen, a UAC
        // prompt), not a switch between virtual desktops, which raises
        // cloaked and uncloaked events instead.
        private static readonly uint[] WatchedEvents = { 0x0003, 0x0016, 0x0017, 0x0020, 0x8000, 0x8001, 0x8002, 0x8003, 0x800C, 0x8017, 0x8018 };
        private static readonly string[] WatchedEventNames = { "foreground", "minimiseStart", "minimiseEnd", "inputDesktopSwitch", "create", "destroy", "show", "hide", "nameChange", "cloaked", "uncloaked" };

        // Which event kinds account for each kind of change the poll sees.
        private static readonly string[][] ChangeKindsAndEvents =
        {
            new[] { "appeared", "create", "show" },
            new[] { "disappeared", "destroy", "hide" },
            new[] { "titleChanged", "nameChange" },
            new[] { "visibilityChanged", "show", "hide" },
            new[] { "minimisedChanged", "minimiseStart", "minimiseEnd" },
            new[] { "cloakedChanged", "cloaked", "uncloaked" },
            new[] { "foregroundChanged", "foreground" }
        };

        // For the windows the publishing rule would publish: a new window
        // that is publishable, a publishable one that went, and a known one
        // that became or stopped being publishable, with the events a
        // provider would re-evaluate a window on.
        private static readonly string[][] PublishableKindsAndEvents =
        {
            new[] { "appeared", "create", "show", "uncloaked" },
            new[] { "disappeared", "destroy", "hide", "cloaked" },
            new[] { "becamePublishable", "show", "uncloaked", "nameChange", "minimiseEnd", "create", "foreground" },
            new[] { "stoppedBeingPublishable", "hide", "cloaked", "nameChange", "minimiseStart", "destroy" }
        };

        // The lifecycle event alone for a window that appeared or went, as
        // create and destroy reliability is asked about on its own.
        private static readonly string[][] PublishableLifecycleEvents =
        {
            new[] { "appeared", "create" },
            new[] { "disappeared", "destroy" }
        };

        internal static void Watch(ProbeOutput output, ProbeArguments probeArguments)
        {
            long timeLimitSeconds = probeArguments.Number("seconds", 180);
            uint pollMilliseconds = (uint)probeArguments.Number("poll", 1000);
            watchStartedAt = ProbeClock.UnixMilliseconds();
            eventCallback = OnEvent;
            List<IntPtr> eventHooks = new List<IntPtr>();
            for (int eventIndex = 0; eventIndex < WatchedEvents.Length; eventIndex += 1)
            {
                EventTally tally = new EventTally();
                tally.KindText = WatchedEventNames[eventIndex];
                IntPtr eventHook = NativeMethods.SetWinEventHook(WatchedEvents[eventIndex], WatchedEvents[eventIndex], IntPtr.Zero, eventCallback, 0, 0, NativeMethods.WinEventOutOfContext | NativeMethods.WinEventSkipOwnProcess);
                tally.Installed = eventHook != IntPtr.Zero;
                tally.InstallError = tally.Installed ? 0 : System.Runtime.InteropServices.Marshal.GetLastWin32Error();
                Tallies[WatchedEvents[eventIndex]] = tally;
                if (tally.Installed)
                {
                    eventHooks.Add(eventHook);
                }
            }
            Poll(false);
            // Says when the hooks are installed and the first poll is taken,
            // so a caller can act on windows only after that; counts only.
            output.Write("ready", "installedHooks", eventHooks.Count, "watchedKinds", WatchedEvents.Length, "unixMilliseconds", ProbeClock.UnixMilliseconds());
            UIntPtr pollTimer = NativeMethods.SetTimer(IntPtr.Zero, UIntPtr.Zero, pollMilliseconds, IntPtr.Zero);
            try
            {
                MessageLoop.RunUntilStopped(timeLimitSeconds, delegate (ThreadMessage message)
                {
                    if (message.MessageKind == NativeMethods.WindowMessageTimer)
                    {
                        Poll(true);
                    }
                });
            }
            finally
            {
                NativeMethods.KillTimer(IntPtr.Zero, pollTimer);
                foreach (IntPtr eventHook in eventHooks)
                {
                    NativeMethods.UnhookWinEvent(eventHook);
                }
            }
            long watchEndedAt = ProbeClock.UnixMilliseconds();
            if (lastEventAt > 0)
            {
                longestQuietMilliseconds = Math.Max(longestQuietMilliseconds, watchEndedAt - lastEventAt);
            }
            WriteFindings(output, watchEndedAt, pollMilliseconds);
        }

        private static void OnEvent(IntPtr eventHook, uint eventType, IntPtr windowHandle, int objectId, int childId, uint eventThread, uint eventTime)
        {
            long eventAt = ProbeClock.UnixMilliseconds();
            EventTally tally;
            if (!Tallies.TryGetValue(eventType, out tally))
            {
                return;
            }
            tally.AllCount += 1;
            long deliveryDelay = unchecked((uint)Environment.TickCount - eventTime);
            if (deliveryDelay < 60000)
            {
                tally.DelaySum += deliveryDelay;
                tally.DelayCount += 1;
                tally.MaximumDelay = Math.Max(tally.MaximumDelay, deliveryDelay);
            }
            bool isWholeWindow = objectId == 0 && childId == 0 && windowHandle != IntPtr.Zero;
            if (!isWholeWindow)
            {
                return;
            }
            StoreTime(windowHandle, tally.KindText, eventAt);
            // A destroyed window has no ancestor left to ask, so it counts as
            // top level when either of the last two polls knew it as one.
            bool isTopLevel = tally.KindText == "destroy"
                ? lastSnapshot.ContainsKey(windowHandle) || earlierSnapshot.ContainsKey(windowHandle)
                : NativeMethods.GetAncestor(windowHandle, NativeMethods.AncestorRoot) == windowHandle;
            if (!isTopLevel)
            {
                return;
            }
            tally.TopLevelCount += 1;
            long secondOfWatch = (eventAt - watchStartedAt) / 1000;
            if (secondOfWatch != tally.CurrentSecond)
            {
                tally.CurrentSecond = secondOfWatch;
                tally.CountInCurrentSecond = 0;
            }
            tally.CountInCurrentSecond += 1;
            tally.MaximumPerSecond = Math.Max(tally.MaximumPerSecond, tally.CountInCurrentSecond);
            if (lastEventAt > 0)
            {
                longestQuietMilliseconds = Math.Max(longestQuietMilliseconds, eventAt - lastEventAt);
            }
            lastEventAt = eventAt;
            if (tally.KindText == "nameChange")
            {
                string programText = ProgramFacts.ForProcess(WindowSurvey.ProcessOf(windowHandle)).ProgramText ?? "(unreadable)";
                long knownCount;
                NameChangesByProgram.TryGetValue(programText, out knownCount);
                NameChangesByProgram[programText] = knownCount + 1;
            }
        }

        private static void StoreTime(IntPtr windowHandle, string kindText, long eventAt)
        {
            if (storedTimeCount >= StoredTimeLimit)
            {
                droppedTimeCount += 1;
                return;
            }
            string timeKey = windowHandle.ToInt64().ToString(System.Globalization.CultureInfo.InvariantCulture) + " " + kindText;
            List<long> times;
            if (!EventTimes.TryGetValue(timeKey, out times))
            {
                times = new List<long>();
                EventTimes[timeKey] = times;
            }
            times.Add(eventAt);
            storedTimeCount += 1;
        }

        private static void Poll(bool compare)
        {
            long polledAt = ProbeClock.UnixMilliseconds();
            Dictionary<IntPtr, WindowState> currentSnapshot = new Dictionary<IntPtr, WindowState>();
            foreach (WindowState state in WindowSurvey.TakeSnapshot())
            {
                currentSnapshot[state.WindowHandle] = state;
            }
            IntPtr foregroundWindow = NativeMethods.GetForegroundWindow();
            HashSet<IntPtr> currentPublishable = new HashSet<IntPtr>();
            foreach (WindowState state in currentSnapshot.Values)
            {
                if (PublishingRule.Publishes(state))
                {
                    currentPublishable.Add(state.WindowHandle);
                }
            }
            if (compare)
            {
                pollCount += 1;
                ComparePublishable(polledAt, currentSnapshot, currentPublishable);
                foreach (KeyValuePair<IntPtr, WindowState> currentEntry in currentSnapshot)
                {
                    WindowState before;
                    if (!lastSnapshot.TryGetValue(currentEntry.Key, out before))
                    {
                        AppearedAt[currentEntry.Key] = polledAt;
                        AddChange(polledAt, currentEntry.Key, "appeared");
                        continue;
                    }
                    WindowState after = currentEntry.Value;
                    if (!string.Equals(before.TitleText, after.TitleText, StringComparison.Ordinal))
                    {
                        AddChange(polledAt, currentEntry.Key, "titleChanged");
                    }
                    if (before.Visible != after.Visible)
                    {
                        AddChange(polledAt, currentEntry.Key, "visibilityChanged");
                    }
                    if (before.Minimised != after.Minimised)
                    {
                        AddChange(polledAt, currentEntry.Key, "minimisedChanged");
                    }
                    if (before.CloakedValue >= 0 && after.CloakedValue >= 0 && before.CloakedValue != after.CloakedValue)
                    {
                        AddChange(polledAt, currentEntry.Key, "cloakedChanged");
                    }
                }
                foreach (IntPtr earlierWindow in lastSnapshot.Keys)
                {
                    if (!currentSnapshot.ContainsKey(earlierWindow))
                    {
                        AddChange(polledAt, earlierWindow, "disappeared");
                        long appearedAt;
                        if (AppearedAt.TryGetValue(earlierWindow, out appearedAt))
                        {
                            long lifetime = polledAt - appearedAt;
                            shortLivedUnderOneSecond += lifetime <= 1000 + MatchSlackMilliseconds ? 1 : 0;
                            shortLivedUnderFiveSeconds += lifetime <= 5000 ? 1 : 0;
                        }
                    }
                }
                if (foregroundWindow != lastForeground)
                {
                    AddChange(polledAt, foregroundWindow, "foregroundChanged");
                }
            }
            earlierSnapshot = lastSnapshot;
            lastSnapshot = currentSnapshot;
            lastPublishable = currentPublishable;
            lastForeground = foregroundWindow;
            lastPollAt = polledAt;
        }

        private static void ComparePublishable(long polledAt, Dictionary<IntPtr, WindowState> currentSnapshot, HashSet<IntPtr> currentPublishable)
        {
            foreach (IntPtr publishableWindow in currentPublishable)
            {
                if (lastPublishable.Contains(publishableWindow))
                {
                    continue;
                }
                AddChange(PublishableChanges, polledAt, publishableWindow, lastSnapshot.ContainsKey(publishableWindow) ? "becamePublishable" : "appeared");
            }
            foreach (IntPtr earlierPublishable in lastPublishable)
            {
                if (currentPublishable.Contains(earlierPublishable))
                {
                    continue;
                }
                AddChange(PublishableChanges, polledAt, earlierPublishable, currentSnapshot.ContainsKey(earlierPublishable) ? "stoppedBeingPublishable" : "disappeared");
            }
        }

        private static void AddChange(long polledAt, IntPtr windowHandle, string kindText)
        {
            AddChange(Changes, polledAt, windowHandle, kindText);
        }

        private static void AddChange(List<PollChange> changeList, long polledAt, IntPtr windowHandle, string kindText)
        {
            PollChange change = new PollChange();
            change.PolledAt = polledAt;
            change.PreviousPollAt = lastPollAt;
            change.WindowHandle = windowHandle;
            change.KindText = kindText;
            changeList.Add(change);
        }

        private static bool HasMatchingEvent(PollChange change, string[] changeKindAndEvents)
        {
            string windowText = change.WindowHandle.ToInt64().ToString(System.Globalization.CultureInfo.InvariantCulture) + " ";
            for (int eventIndex = 1; eventIndex < changeKindAndEvents.Length; eventIndex += 1)
            {
                List<long> times;
                if (!EventTimes.TryGetValue(windowText + changeKindAndEvents[eventIndex], out times))
                {
                    continue;
                }
                foreach (long eventAt in times)
                {
                    if (eventAt >= change.PreviousPollAt - MatchSlackMilliseconds && eventAt <= change.PolledAt + MatchSlackMilliseconds)
                    {
                        return true;
                    }
                }
            }
            return false;
        }

        // The changes of one kind, or, given the kind's events, those of them
        // with a matching event.
        private static long CountChanges(List<PollChange> changeList, string kindText, string[] changeKindAndEvents)
        {
            long changeCount = 0;
            foreach (PollChange change in changeList)
            {
                if (change.KindText == kindText && (changeKindAndEvents == null || HasMatchingEvent(change, changeKindAndEvents)))
                {
                    changeCount += 1;
                }
            }
            return changeCount;
        }

        private static void WriteFindings(ProbeOutput output, long watchEndedAt, uint pollMilliseconds)
        {
            output.Write("watch",
                "watchedMilliseconds", watchEndedAt - watchStartedAt,
                "pollMilliseconds", pollMilliseconds,
                "pollCount", pollCount,
                "longestQuietMilliseconds", longestQuietMilliseconds,
                "storedEventTimes", storedTimeCount,
                "droppedEventTimes", droppedTimeCount,
                "windowsLivingAboutOneSecondOrLess", shortLivedUnderOneSecond,
                "windowsLivingFiveSecondsOrLess", shortLivedUnderFiveSeconds);
            foreach (EventTally tally in Tallies.Values)
            {
                output.Write("eventKind",
                    "kind", tally.KindText,
                    "installed", tally.Installed,
                    "installError", tally.InstallError,
                    "allCount", tally.AllCount,
                    "topLevelCount", tally.TopLevelCount,
                    "maximumPerSecond", tally.MaximumPerSecond,
                    "averageDelayMilliseconds", tally.DelayCount > 0 ? tally.DelaySum / tally.DelayCount : -1,
                    "maximumDelayMilliseconds", tally.MaximumDelay);
            }
            foreach (string[] changeKindAndEvents in ChangeKindsAndEvents)
            {
                output.Write("pollChange", "kind", changeKindAndEvents[0], "count", CountChanges(Changes, changeKindAndEvents[0], null), "withMatchingEvent", CountChanges(Changes, changeKindAndEvents[0], changeKindAndEvents));
            }
            foreach (string[] publishableKindAndEvents in PublishableKindsAndEvents)
            {
                string kindText = publishableKindAndEvents[0];
                string[] lifecycleEvents = null;
                foreach (string[] lifecycleKindAndEvent in PublishableLifecycleEvents)
                {
                    if (lifecycleKindAndEvent[0] == kindText)
                    {
                        lifecycleEvents = lifecycleKindAndEvent;
                    }
                }
                output.Write("publishableChange",
                    "kind", kindText,
                    "count", CountChanges(PublishableChanges, kindText, null),
                    "withMatchingEvent", CountChanges(PublishableChanges, kindText, publishableKindAndEvents),
                    "withLifecycleEvent", lifecycleEvents == null ? -1 : CountChanges(PublishableChanges, kindText, lifecycleEvents));
            }
            List<KeyValuePair<string, long>> programCounts = new List<KeyValuePair<string, long>>(NameChangesByProgram);
            programCounts.Sort(delegate (KeyValuePair<string, long> first, KeyValuePair<string, long> second) { return second.Value.CompareTo(first.Value); });
            for (int programIndex = 0; programIndex < programCounts.Count && programIndex < ProgramTallyLimit; programIndex += 1)
            {
                output.Write("nameChanges", "programText", programCounts[programIndex].Key, "count", programCounts[programIndex].Value);
            }
        }
    }
}
