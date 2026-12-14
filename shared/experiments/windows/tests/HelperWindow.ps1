<#
For the continuous integration tests only: a helper window the tests open,
retitle, minimise and close themselves, so the probe's window modes meet a
real top level window whose handle and title the test knows. It is an
ordinary Windows Forms window on a thread of its own in the test's
PowerShell process, never a user application. Dot source it, then:

    $helperWindow = Open-HelperWindow -TitleText 'tfii helper window 1'
    $helperWindow.SetTitle('tfii helper window 2')
    $helperWindow.Minimise()
    Close-HelperWindow -HelperWindow $helperWindow

Windows PowerShell 5.1 only, which is what the CI stage runs these tests
with: Add-Type there compiles against the .NET Framework's Windows Forms.
Under PowerShell 7, Windows Forms is split over more assemblies, so it
stops at once with a message rather than failing to compile. Writes
nothing.
#>

if ($PSVersionTable.PSEdition -ne 'Desktop') {
    throw ('HelperWindow.ps1 runs only in Windows PowerShell 5.1 (powershell.exe), not in PowerShell ' + $PSVersionTable.PSVersion + '; run the test with powershell.exe')
}

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies @('System.Windows.Forms', 'System.Drawing') -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

public sealed class TestHelperWindow
{
    [DllImport("user32.dll")]
    private static extern bool IsWindow(IntPtr windowHandle);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(IntPtr windowHandle);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr windowHandle);

    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();

    private readonly ManualResetEvent shownEvent = new ManualResetEvent(false);
    private Form helperForm;
    private Thread windowThread;
    private long windowHandle;
    private string startProblemText;

    // Opens the window on a thread of its own, which runs its message loop,
    // and returns once Windows has shown it.
    public static TestHelperWindow Open(string titleText, int timeLimitMilliseconds)
    {
        TestHelperWindow helperWindow = new TestHelperWindow();
        helperWindow.windowThread = new Thread(helperWindow.RunWindow);
        helperWindow.windowThread.SetApartmentState(ApartmentState.STA);
        helperWindow.windowThread.IsBackground = true;
        helperWindow.windowThread.Start(titleText);
        if (!helperWindow.shownEvent.WaitOne(timeLimitMilliseconds))
        {
            throw new TimeoutException("the helper window was not shown within " + timeLimitMilliseconds + " ms");
        }
        if (helperWindow.startProblemText != null)
        {
            throw new InvalidOperationException("the helper window could not be opened: " + helperWindow.startProblemText);
        }
        return helperWindow;
    }

    private void RunWindow(object titleObject)
    {
        try
        {
            helperForm = new Form();
            helperForm.Text = (string)titleObject;
            helperForm.StartPosition = FormStartPosition.Manual;
            helperForm.Left = 120;
            helperForm.Top = 120;
            helperForm.Width = 420;
            helperForm.Height = 220;
            helperForm.ShowInTaskbar = true;
            helperForm.Shown += delegate
            {
                windowHandle = helperForm.Handle.ToInt64();
                shownEvent.Set();
            };
            Application.Run(helperForm);
        }
        catch (Exception caughtException)
        {
            startProblemText = caughtException.GetType().FullName + ": " + caughtException.Message;
            shownEvent.Set();
        }
    }

    public long WindowHandle
    {
        get { return windowHandle; }
    }

    public bool Exists
    {
        get { return IsWindow(new IntPtr(windowHandle)); }
    }

    public bool Minimised
    {
        get { return IsIconic(new IntPtr(windowHandle)); }
    }

    public bool Visible
    {
        get { return IsWindowVisible(new IntPtr(windowHandle)); }
    }

    public bool InFront
    {
        get { return GetForegroundWindow() == new IntPtr(windowHandle); }
    }

    public void SetTitle(string titleText)
    {
        helperForm.Invoke((MethodInvoker)delegate { helperForm.Text = titleText; });
    }

    public void Hide()
    {
        helperForm.Invoke((MethodInvoker)delegate { helperForm.Hide(); });
    }

    public void Minimise()
    {
        helperForm.Invoke((MethodInvoker)delegate { helperForm.WindowState = FormWindowState.Minimized; });
    }

    // Closes the window, which ends its message loop and its thread; true
    // once the thread has ended within the time limit.
    public bool Close(int timeLimitMilliseconds)
    {
        if (windowThread == null)
        {
            return true;
        }
        if (windowThread.IsAlive && Exists)
        {
            try
            {
                helperForm.Invoke((MethodInvoker)delegate { helperForm.Close(); });
            }
            catch (ObjectDisposedException)
            {
            }
            catch (InvalidOperationException)
            {
            }
        }
        return windowThread.Join(timeLimitMilliseconds);
    }
}
'@

function Open-HelperWindow {
    <# Opens a helper window with a title and returns it once it is shown. #>
    param([string]$TitleText)
    return [TestHelperWindow]::Open($TitleText, 15000)
}

function Close-HelperWindow {
    <# Closes a helper window if it is still open; true when it is gone. #>
    param($HelperWindow)
    if ($null -eq $HelperWindow) { return $true }
    $threadEnded = $HelperWindow.Close(10000)
    return $threadEnded -and -not $HelperWindow.Exists
}
