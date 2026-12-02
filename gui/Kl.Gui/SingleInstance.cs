using System;
using System.Diagnostics;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Threading;

namespace Kl.Gui;

/// <summary>
/// Keeps a single GUI process. A second launch nudges the first window to
/// the front and exits without showing anything.
/// </summary>
public static class SingleInstance
{
    private const string MutexName = @"Local\KL-GUI-Single-Instance";
    private const string PipeName = "kl-gui-show";
    private static Mutex? _held;

    public static bool TryFirstInstance()
    {
        var mutex = new Mutex(false, MutexName);
        try
        {
            if (!mutex.WaitOne(0, false))
            {
                mutex.Dispose();
                return false;
            }
        }
        catch (AbandonedMutexException)
        {
            // Previous owner crashed. We now own the mutex.
        }
        _held = mutex;
        return true;
    }

    public static void SignalExisting()
    {
        try
        {
            using var client = new NamedPipeClientStream(".", PipeName, PipeDirection.Out);
            client.Connect(2000);
            client.WriteByte(1);
            client.Flush();
            return;
        }
        catch (Exception)
        {
            // No listener yet. Fall through to a best-effort foreground nudge.
        }
        ActivateOtherWindow();
    }

    public static void StartServer(Action onShow)
    {
        var thread = new Thread(() =>
        {
            while (true)
            {
                try
                {
                    using var server = new NamedPipeServerStream(PipeName, PipeDirection.In);
                    server.WaitForConnection();
                    if (server.ReadByte() >= 0)
                    {
                        onShow();
                    }
                }
                catch (Exception)
                {
                    Thread.Sleep(500);
                }
            }
        });
        thread.IsBackground = true;
        thread.Start();
    }

    private static void ActivateOtherWindow()
    {
        try
        {
            var current = Process.GetCurrentProcess().Id;
            foreach (var process in Process.GetProcessesByName("kl"))
            {
                if (process.Id == current)
                {
                    continue;
                }
                var handle = process.MainWindowHandle;
                if (handle == IntPtr.Zero)
                {
                    continue;
                }
                ShowWindow(handle, 9);
                SetForegroundWindow(handle);
                return;
            }
        }
        catch (Exception)
        {
            // Best effort only. The other instance is already running.
        }
    }

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hwnd, int cmdShow);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hwnd);
}

